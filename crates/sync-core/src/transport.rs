//! QUIC transport (`quinn` + `rustls`), mTLS TOFU pairing, and session multiplexing.

use crate::clipboard::ClipboardGuard;
use crate::error::SyncError;
use crate::framing::{
    now_millis, read_envelope, read_envelope_with_limit, read_stream_type, write_envelope,
    write_stream_type, StreamType, MAX_HANDSHAKE_FRAME_BYTES,
};
use crate::open_url::validate_open_url;
use crate::pairing::{
    cert_fingerprint, DeviceIdentity, PinnedServerCertVerifier, TofuClientCertVerifier,
    TofuQrPayload, TrustedPeers,
};
use crate::plugin::{FileTransferDirection, PluginRegistry};
use crate::stream_audio::{read_audio_frame, run_audio_sender, AudioSendQueue};
use crate::stream_video::{read_video_frame, run_video_sender, VideoSendQueue};
use crate::transfer::{
    receive_file_stream, send_file_stream, send_file_stream_from_file, FileResumeStore,
    FileSendResult, ProgressEmitter,
};
use crate::{MAX_MEDIA_ARTWORK_BYTES, PROTOCOL_VERSION};
use bytes::Bytes;
use prost::Message;
use quinn::{
    ClientConfig, Connection, Endpoint, RecvStream, SendStream, ServerConfig, TransportConfig,
};
use rustls::crypto::aws_lc_rs::default_provider;
use rustls::pki_types::CertificateDer;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use sync_proto::v1::{
    envelope, ClipboardPayload, DeviceStatus, Envelope, FileAck, FindMyPhone, Handshake,
    MediaControl, MediaState, MirrorControl, Notification, NotificationReply, OpenUrl, Ping,
    QuickActionList, QuickActionRequest, QuickActionResult, RemoteInputEvent, RemoteInputKind,
};
use tokio::sync::{mpsc, Mutex};
use tracing::{debug, warn};

/// Timeout enforced on pre-authentication handshake reads.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// Active QUIC session with an authenticated, certificate-pinned peer.
#[derive(Clone)]
pub struct PeerSession {
    pub local_device_id: String,
    pub peer_device_id: String,
    pub peer_device_name: String,
    pub peer_fingerprint: String,
    connection: Connection,
    control_send: Arc<Mutex<SendStream>>,
    clipboard_guard: Arc<ClipboardGuard>,
    next_msg_id: Arc<AtomicU64>,
    plugins: PluginRegistry,
}

impl PeerSession {
    fn next_envelope(&self, payload: envelope::Payload) -> Envelope {
        Envelope {
            message_id: self.next_msg_id.fetch_add(1, Ordering::Relaxed),
            timestamp_ms: now_millis(),
            payload: Some(payload),
        }
    }

    async fn send_control(&self, payload: envelope::Payload) -> Result<(), SyncError> {
        let env = self.next_envelope(payload);
        let mut send = self.control_send.lock().await;
        write_envelope(&mut send, &env).await
    }

    /// Sends a keepalive `Ping`.
    pub async fn ping(&self, seq: u64) -> Result<(), SyncError> {
        self.send_control(envelope::Payload::Ping(Ping {
            seq,
            is_pong: false,
        }))
        .await
    }

    /// Sends a [`DeviceStatus`] update (battery, charging, network type).
    pub async fn send_device_status(&self, status: DeviceStatus) -> Result<(), SyncError> {
        self.send_control(envelope::Payload::DeviceStatus(status))
            .await
    }

    /// Sends a [`Notification`] over the control stream.
    pub async fn send_notification(&self, notification: Notification) -> Result<(), SyncError> {
        self.send_control(envelope::Payload::Notification(notification))
            .await
    }

    /// Sends a [`NotificationReply`] over the control stream.
    pub async fn send_notification_reply(&self, reply: NotificationReply) -> Result<(), SyncError> {
        self.send_control(envelope::Payload::NotificationReply(reply))
            .await
    }

    /// Sends a local clipboard update if it passes the [`ClipboardGuard`] loop check.
    ///
    /// Returns `Ok(true)` if transmitted or `Ok(false)` if suppressed as a recent echo.
    pub async fn send_clipboard(
        &self,
        data: Vec<u8>,
        mime_type: impl Into<String>,
    ) -> Result<bool, SyncError> {
        let Some(sha256) = self.clipboard_guard.prepare_outgoing(&data) else {
            return Ok(false);
        };
        let payload = ClipboardPayload {
            source_device_id: self.local_device_id.clone(),
            sha256,
            mime_type: mime_type.into(),
            data,
        };
        self.send_control(envelope::Payload::Clipboard(payload))
            .await?;
        Ok(true)
    }

    /// Sends a raw [`ClipboardPayload`] bypassing the outgoing guard (useful for testing
    /// receiver-side duplicate filtering).
    pub async fn send_raw_clipboard(&self, payload: ClipboardPayload) -> Result<(), SyncError> {
        self.send_control(envelope::Payload::Clipboard(payload))
            .await
    }

    /// Transfers a byte buffer in 64 KB chunks over a dedicated `0x02` QUIC stream.
    pub async fn send_file_bytes(
        &self,
        transfer_id: &str,
        file_name: &str,
        data: &[u8],
    ) -> Result<FileAck, SyncError> {
        let (send, recv) = self.connection.open_bi().await?;
        send_file_stream(send, recv, transfer_id, file_name, data, 0).await
    }

    /// Streams a file from disk in 64 KB chunks without buffering it in memory.
    ///
    /// A streaming SHA-256 pass runs first, then the file is re-read and sent
    /// over a dedicated `0x02` QUIC stream. Progress callbacks are throttled.
    pub async fn send_file_from_path(
        &self,
        transfer_id: &str,
        file_name: &str,
        file_path: impl AsRef<Path>,
    ) -> Result<FileSendResult, SyncError> {
        let path = file_path.as_ref();
        let file = tokio::fs::File::open(path).await.map_err(|e| {
            SyncError::FileTransfer(format!("failed to open {}: {e}", path.display()))
        })?;
        let metadata = file.metadata().await.map_err(|e| {
            SyncError::FileTransfer(format!("failed to read metadata {}: {e}", path.display()))
        })?;
        let total_size = metadata.len();
        let (send, recv) = self.connection.open_bi().await?;
        let emitter = ProgressEmitter::new(
            self.plugins.clone(),
            &self.peer_device_id,
            transfer_id,
            file_name,
            total_size,
            "",
            FileTransferDirection::Send,
        );
        send_file_stream_from_file(
            send,
            recv,
            transfer_id,
            file_name,
            file,
            total_size,
            emitter,
        )
        .await
    }

    /// Streams a file from an owned `std::fs::File` handle in 64 KB chunks.
    pub async fn send_file_from_std_file(
        &self,
        transfer_id: &str,
        file_name: &str,
        std_file: std::fs::File,
        total_bytes_hint: Option<u64>,
    ) -> Result<FileSendResult, SyncError> {
        let file = tokio::fs::File::from_std(std_file);
        let total_size = match file.metadata().await {
            Ok(metadata) => {
                let len = metadata.len();
                if len == 0 {
                    total_bytes_hint.unwrap_or(0)
                } else {
                    len
                }
            }
            Err(_) => total_bytes_hint.unwrap_or(0),
        };
        let (send, recv) = self.connection.open_bi().await?;
        let emitter = ProgressEmitter::new(
            self.plugins.clone(),
            &self.peer_device_id,
            transfer_id,
            file_name,
            total_size,
            "",
            FileTransferDirection::Send,
        );
        send_file_stream_from_file(
            send,
            recv,
            transfer_id,
            file_name,
            file,
            total_size,
            emitter,
        )
        .await
    }

    /// Streams a file from an owned Unix file descriptor (e.g. Android PFD detachFd).
    ///
    /// Rust takes ownership of `raw_fd` and closes it when the transfer ends.
    #[cfg(unix)]
    pub async fn send_file_from_fd(
        &self,
        transfer_id: &str,
        file_name: &str,
        raw_fd: i32,
        total_bytes_hint: Option<u64>,
    ) -> Result<FileSendResult, SyncError> {
        use std::os::fd::FromRawFd;

        let std_file = unsafe { std::fs::File::from_raw_fd(raw_fd) };
        self.send_file_from_std_file(transfer_id, file_name, std_file, total_bytes_hint)
            .await
    }

    /// Sends a [`MediaState`] update, enforcing the 128 KB `artwork_jpeg` wire limit.
    pub async fn send_media_state(&self, state: MediaState) -> Result<(), SyncError> {
        if state.artwork_jpeg.len() > MAX_MEDIA_ARTWORK_BYTES {
            return Err(SyncError::Protocol(format!(
                "media artwork_jpeg size {} exceeds max {MAX_MEDIA_ARTWORK_BYTES}",
                state.artwork_jpeg.len()
            )));
        }
        self.send_control(envelope::Payload::MediaState(state))
            .await
    }

    /// Sends a [`MediaControl`] command (play/pause/seek/app-volume/auto-pause).
    pub async fn send_media_control(&self, control: MediaControl) -> Result<(), SyncError> {
        self.send_control(envelope::Payload::MediaControl(control))
            .await
    }

    /// Sends a [`QuickActionList`] advertising allowlisted desktop actions.
    pub async fn send_quick_action_list(&self, list: QuickActionList) -> Result<(), SyncError> {
        self.send_control(envelope::Payload::QuickActionList(list))
            .await
    }

    /// Sends a [`QuickActionRequest`] targeting an allowlisted desktop action.
    pub async fn send_quick_action_request(
        &self,
        request: QuickActionRequest,
    ) -> Result<(), SyncError> {
        self.send_control(envelope::Payload::QuickActionRequest(request))
            .await
    }

    /// Sends a [`QuickActionResult`] back to the requesting peer.
    pub async fn send_quick_action_result(
        &self,
        result: QuickActionResult,
    ) -> Result<(), SyncError> {
        self.send_control(envelope::Payload::QuickActionResult(result))
            .await
    }

    /// Sends a [`MirrorControl`] command (`START_MIRROR`, `STOP_MIRROR`, `REQUEST_KEYFRAME`).
    pub async fn send_mirror_control(&self, control: MirrorControl) -> Result<(), SyncError> {
        self.send_control(envelope::Payload::MirrorControl(control))
            .await
    }

    /// Validates and sends an [`OpenUrl`] request over the control stream.
    pub async fn send_open_url(&self, mut request: OpenUrl) -> Result<(), SyncError> {
        request.url = validate_open_url(&request.url)?.to_string();
        self.send_control(envelope::Payload::OpenUrl(request)).await
    }

    /// Sends a [`FindMyPhone`] start/stop request over the control stream.
    pub async fn send_find_my_phone(&self, request: FindMyPhone) -> Result<(), SyncError> {
        self.send_control(envelope::Payload::FindMyPhone(request))
            .await
    }

    /// Sends a [`RemoteInputEvent`], routing high-frequency `TOUCH_MOVE` over QUIC
    /// unreliable datagrams (`0x02` tag) with automatic fallback to control stream `0x01`.
    pub async fn send_remote_input(&self, event: RemoteInputEvent) -> Result<(), SyncError> {
        if event.kind == RemoteInputKind::TouchMove as i32 {
            let encoded = event.encode_to_vec();
            let mut dgram = Vec::with_capacity(1 + encoded.len());
            dgram.push(0x02);
            dgram.extend_from_slice(&encoded);
            if self.connection.send_datagram(Bytes::from(dgram)).is_ok() {
                return Ok(());
            }
        }
        self.send_control(envelope::Payload::RemoteInput(event))
            .await
    }

    /// Opens a unidirectional `0x04` QUIC audio stream backed by a bounded drop-oldest queue.
    pub async fn start_audio_stream(&self) -> Result<AudioSendQueue, SyncError> {
        let send = self.connection.open_uni().await?;
        let queue = AudioSendQueue::default();
        let queue_task = queue.clone();
        tokio::spawn(async move {
            if let Err(err) = run_audio_sender(send, queue_task).await {
                debug!("audio stream sender ended: {err}");
            }
        });
        Ok(queue)
    }

    /// Opens a unidirectional `0x03` QUIC video stream backed by a bounded [`VideoSendQueue`].
    pub async fn start_video_stream(&self) -> Result<VideoSendQueue, SyncError> {
        let send = self.connection.open_uni().await?;
        let queue = VideoSendQueue::default();
        let queue_task = queue.clone();
        tokio::spawn(async move {
            if let Err(err) = run_video_sender(send, queue_task).await {
                debug!("video stream sender ended: {err}");
            }
        });
        Ok(queue)
    }

    /// Gracefully closes the underlying QUIC connection.
    pub fn close(&self) {
        self.connection.close(0u32.into(), b"bye");
    }
}

/// Local QUIC node managing identity, mTLS TOFU pairing, plugins, and peer sessions.
pub struct SyncNode {
    identity: DeviceIdentity,
    endpoint: Endpoint,
    trusted_peers: Arc<TrustedPeers>,
    plugins: PluginRegistry,
    clipboard_guard: Arc<ClipboardGuard>,
    resume_store: Arc<FileResumeStore>,
    incoming_sessions: Mutex<mpsc::Receiver<PeerSession>>,
}

impl SyncNode {
    /// Binds a QUIC server endpoint on `bind_addr` with Ed25519 mTLS and TOFU support.
    pub async fn bind(
        bind_addr: SocketAddr,
        identity: DeviceIdentity,
        plugins: PluginRegistry,
    ) -> Result<Self, SyncError> {
        let staging_dir = std::env::temp_dir().join("rustylink-incoming");
        Self::bind_with_staging_dir(bind_addr, identity, plugins, staging_dir).await
    }

    /// Binds a QUIC server endpoint with a custom incoming `.part` staging directory.
    pub async fn bind_with_staging_dir(
        bind_addr: SocketAddr,
        identity: DeviceIdentity,
        plugins: PluginRegistry,
        staging_dir: impl Into<PathBuf>,
    ) -> Result<Self, SyncError> {
        let trusted_peers = Arc::new(TrustedPeers::new());
        let clipboard_guard = Arc::new(ClipboardGuard::default());
        let resume_store = Arc::new(FileResumeStore::with_staging_dir(staging_dir));

        let server_config = build_server_config(&identity, Arc::clone(&trusted_peers))?;
        let endpoint = Endpoint::server(server_config, bind_addr)?;

        let (tx, rx) = mpsc::channel(16);
        let accept_endpoint = endpoint.clone();
        let accept_identity = identity.clone();
        let accept_trusted = Arc::clone(&trusted_peers);
        let accept_plugins = plugins.clone();
        let accept_clipboard = Arc::clone(&clipboard_guard);
        let accept_resume = Arc::clone(&resume_store);

        tokio::spawn(async move {
            while let Some(incoming) = accept_endpoint.accept().await {
                let id = accept_identity.clone();
                let trusted = Arc::clone(&accept_trusted);
                let plugins = accept_plugins.clone();
                let clipboard = Arc::clone(&accept_clipboard);
                let resume = Arc::clone(&accept_resume);
                let tx = tx.clone();

                tokio::spawn(async move {
                    match handle_incoming_connection(
                        incoming, id, trusted, plugins, clipboard, resume,
                    )
                    .await
                    {
                        Ok(session) => {
                            let _ = tx.send(session).await;
                        }
                        Err(err) => {
                            warn!("incoming QUIC peer rejected: {err}");
                        }
                    }
                });
            }
        });

        Ok(Self {
            identity,
            endpoint,
            trusted_peers,
            plugins,
            clipboard_guard,
            resume_store,
            incoming_sessions: Mutex::new(rx),
        })
    }

    /// Returns the bound local socket address.
    pub fn local_addr(&self) -> Result<SocketAddr, SyncError> {
        Ok(self.endpoint.local_addr()?)
    }

    /// Returns a reference to this node's [`DeviceIdentity`].
    pub fn identity(&self) -> &DeviceIdentity {
        &self.identity
    }

    /// Returns the node's [`ClipboardGuard`].
    pub fn clipboard_guard(&self) -> Arc<ClipboardGuard> {
        Arc::clone(&self.clipboard_guard)
    }

    /// Returns the node's [`TrustedPeers`] store.
    pub fn trusted_peers(&self) -> Arc<TrustedPeers> {
        Arc::clone(&self.trusted_peers)
    }

    /// Generates a TOFU QR pairing payload. Call [`SyncNode::open_pairing_window`]
    /// explicitly before expecting incoming TOFU connections.
    pub fn generate_tofu_qr(
        &self,
        lan_ip: impl Into<String>,
        one_time_pin: impl Into<String>,
    ) -> Result<TofuQrPayload, SyncError> {
        let pin = one_time_pin.into();
        let port = self.local_addr()?.port();

        Ok(TofuQrPayload {
            v: PROTOCOL_VERSION,
            device_id: self.identity.device_id.clone(),
            device_name: self.identity.device_name.clone(),
            lan_ip: lan_ip.into(),
            port,
            cert_fingerprint: self.identity.fingerprint.clone(),
            one_time_pin: pin,
        })
    }

    /// Opens a time-boxed pairing window so an incoming TOFU handshake using `pin`
    /// can complete within `ttl`. Call explicitly before `pair_and_connect`.
    pub fn open_pairing_window(
        &self,
        ttl: Duration,
        pin: impl Into<String>,
    ) -> Result<(), SyncError> {
        self.trusted_peers.open_pairing_window(ttl, pin)
    }

    /// Closes the pairing window, rejecting any further TOFU handshakes.
    pub fn close_pairing_window(&self) {
        self.trusted_peers.close_pairing_window();
    }

    /// Waits for and returns the next authenticated incoming [`PeerSession`].
    pub async fn accept_session(&self) -> Result<PeerSession, SyncError> {
        let mut rx = self.incoming_sessions.lock().await;
        rx.recv().await.ok_or(SyncError::Closed)
    }

    /// Pairs with and connects to a remote peer described by `qr`, verifying its TLS
    /// certificate fingerprint against `qr.cert_fingerprint` and confirming
    /// `peer_hs.device_id == qr.device_id`.
    pub async fn pair_and_connect(&self, qr: &TofuQrPayload) -> Result<PeerSession, SyncError> {
        let addr = qr.socket_addr()?;
        let client_config = build_client_config(&self.identity, &qr.cert_fingerprint)?;
        let server_name = format!("{}.rustylink.local", qr.device_id);

        let connection = self
            .endpoint
            .connect_with(client_config, addr, &server_name)?
            .await?;

        let peer_fp = extract_peer_fingerprint(&connection)?;
        if !peer_fp.eq_ignore_ascii_case(&qr.cert_fingerprint) {
            connection.close(1u32.into(), b"cert mismatch");
            return Err(SyncError::Pairing(
                "connected server fingerprint mismatch".to_string(),
            ));
        }

        let (mut send, mut recv) = connection.open_bi().await?;
        write_stream_type(&mut send, StreamType::Control).await?;

        let hs = Envelope {
            message_id: 1,
            timestamp_ms: now_millis(),
            payload: Some(envelope::Payload::Handshake(Handshake {
                device_id: self.identity.device_id.clone(),
                device_name: self.identity.device_name.clone(),
                protocol_version: PROTOCOL_VERSION,
                one_time_pin: qr.one_time_pin.clone(),
                accepted: false,
            })),
        };
        write_envelope(&mut send, &hs).await?;

        let reply_env = tokio::time::timeout(
            HANDSHAKE_TIMEOUT,
            read_envelope_with_limit(&mut recv, MAX_HANDSHAKE_FRAME_BYTES),
        )
        .await
        .map_err(|_| SyncError::Pairing("timed out waiting for Handshake reply".to_string()))??
        .ok_or_else(|| SyncError::Pairing("peer closed control stream during handshake".into()))?;

        let peer_hs = match reply_env.payload {
            Some(envelope::Payload::Handshake(h)) => h,
            _ => {
                return Err(SyncError::Pairing(
                    "expected Handshake reply from peer".to_string(),
                ))
            }
        };

        if !peer_hs.accepted {
            connection.close(1u32.into(), b"handshake rejected");
            return Err(SyncError::Pairing(
                "peer rejected TOFU handshake".to_string(),
            ));
        }

        if peer_hs.protocol_version != PROTOCOL_VERSION {
            connection.close(1u32.into(), b"protocol version mismatch");
            return Err(SyncError::Pairing(format!(
                "incompatible protocol version: {}",
                peer_hs.protocol_version
            )));
        }

        if peer_hs.device_id != qr.device_id {
            connection.close(1u32.into(), b"device id mismatch");
            return Err(SyncError::Pairing(
                "paired peer device_id does not match QR payload".to_string(),
            ));
        }

        self.trusted_peers
            .pin_peer(peer_hs.device_id.clone(), peer_fp.clone());

        let send_arc = Arc::new(Mutex::new(send));
        let session = PeerSession {
            local_device_id: self.identity.device_id.clone(),
            peer_device_id: peer_hs.device_id.clone(),
            peer_device_name: peer_hs.device_name,
            peer_fingerprint: peer_fp,
            connection: connection.clone(),
            control_send: Arc::clone(&send_arc),
            clipboard_guard: Arc::clone(&self.clipboard_guard),
            next_msg_id: Arc::new(AtomicU64::new(2)),
            plugins: self.plugins.clone(),
        };

        spawn_session_loops(
            connection,
            self.identity.device_id.clone(),
            peer_hs.device_id,
            send_arc,
            recv,
            self.plugins.clone(),
            Arc::clone(&self.clipboard_guard),
            Arc::clone(&self.resume_store),
        );

        Ok(session)
    }

    /// Shuts down the QUIC endpoint cleanly.
    pub fn close(&self) {
        self.endpoint.close(0u32.into(), b"node shutdown");
    }
}

async fn handle_incoming_connection(
    incoming: quinn::Incoming,
    identity: DeviceIdentity,
    trusted_peers: Arc<TrustedPeers>,
    plugins: PluginRegistry,
    clipboard_guard: Arc<ClipboardGuard>,
    resume_store: Arc<FileResumeStore>,
) -> Result<PeerSession, SyncError> {
    let connection = incoming.await?;
    let peer_fp = extract_peer_fingerprint(&connection)?;

    let (mut send, mut recv) = connection.accept_bi().await?;
    let stream_type = tokio::time::timeout(HANDSHAKE_TIMEOUT, read_stream_type(&mut recv))
        .await
        .map_err(|_| SyncError::Pairing("timed out waiting for stream type".to_string()))??;
    if stream_type != StreamType::Control {
        return Err(SyncError::Protocol(
            "first incoming stream must be Control (0x01)".to_string(),
        ));
    }

    let first_env = tokio::time::timeout(
        HANDSHAKE_TIMEOUT,
        read_envelope_with_limit(&mut recv, MAX_HANDSHAKE_FRAME_BYTES),
    )
    .await
    .map_err(|_| SyncError::Pairing("timed out waiting for Handshake".to_string()))??
    .ok_or_else(|| SyncError::Pairing("client closed before Handshake".into()))?;

    let hs = match first_env.payload {
        Some(envelope::Payload::Handshake(h)) => h,
        _ => {
            return Err(SyncError::Pairing(
                "first message on control stream must be Handshake".to_string(),
            ))
        }
    };

    if hs.device_id.trim().is_empty() || hs.device_id == identity.device_id {
        connection.close(1u32.into(), b"invalid device id");
        return Err(SyncError::Pairing(
            "peer presented empty or colliding device_id".to_string(),
        ));
    }

    if hs.protocol_version != PROTOCOL_VERSION {
        connection.close(1u32.into(), b"protocol version mismatch");
        return Err(SyncError::Pairing(format!(
            "unsupported protocol version: {}",
            hs.protocol_version
        )));
    }

    let already_pinned = trusted_peers.verify_device_pin(&hs.device_id, &peer_fp);
    let pin_ok = if already_pinned {
        true
    } else {
        // Require an open, time-boxed pairing window and a valid one-time PIN.
        trusted_peers.verify_pairing_pin(&hs.one_time_pin).is_ok()
    };

    if !already_pinned && !pin_ok {
        let reject = Envelope {
            message_id: 1,
            timestamp_ms: now_millis(),
            payload: Some(envelope::Payload::Handshake(Handshake {
                device_id: identity.device_id.clone(),
                device_name: identity.device_name.clone(),
                protocol_version: PROTOCOL_VERSION,
                one_time_pin: String::new(),
                accepted: false,
            })),
        };
        let _ = write_envelope(&mut send, &reject).await;
        connection.close(1u32.into(), b"invalid pairing pin");
        return Err(SyncError::Pairing(format!(
            "untrusted peer {} failed TOFU pin check",
            hs.device_id
        )));
    }

    if pin_ok && !already_pinned {
        trusted_peers.pin_peer(hs.device_id.clone(), peer_fp.clone());
    }

    let ack = Envelope {
        message_id: 1,
        timestamp_ms: now_millis(),
        payload: Some(envelope::Payload::Handshake(Handshake {
            device_id: identity.device_id.clone(),
            device_name: identity.device_name.clone(),
            protocol_version: PROTOCOL_VERSION,
            one_time_pin: String::new(),
            accepted: true,
        })),
    };
    write_envelope(&mut send, &ack).await?;

    let send_arc = Arc::new(Mutex::new(send));
    let session = PeerSession {
        local_device_id: identity.device_id.clone(),
        peer_device_id: hs.device_id.clone(),
        peer_device_name: hs.device_name,
        peer_fingerprint: peer_fp,
        connection: connection.clone(),
        control_send: Arc::clone(&send_arc),
        clipboard_guard: Arc::clone(&clipboard_guard),
        next_msg_id: Arc::new(AtomicU64::new(2)),
        plugins: plugins.clone(),
    };

    spawn_session_loops(
        connection,
        identity.device_id,
        hs.device_id,
        send_arc,
        recv,
        plugins,
        clipboard_guard,
        resume_store,
    );

    Ok(session)
}

#[allow(clippy::too_many_arguments)]
fn spawn_session_loops(
    connection: Connection,
    local_device_id: String,
    peer_device_id: String,
    control_send: Arc<Mutex<SendStream>>,
    mut control_recv: RecvStream,
    plugins: PluginRegistry,
    clipboard_guard: Arc<ClipboardGuard>,
    resume_store: Arc<FileResumeStore>,
) {
    // Control stream loop
    let ctrl_peer = peer_device_id.clone();
    let ctrl_local = local_device_id;
    let ctrl_plugins = plugins.clone();
    tokio::spawn(async move {
        let mut msg_seq = 10_000u64;
        loop {
            match read_envelope(&mut control_recv).await {
                Ok(Some(env)) => {
                    if let Some(payload) = env.payload {
                        match payload {
                            envelope::Payload::Ping(ping) if !ping.is_pong => {
                                msg_seq += 1;
                                let pong = Envelope {
                                    message_id: msg_seq,
                                    timestamp_ms: now_millis(),
                                    payload: Some(envelope::Payload::Ping(Ping {
                                        seq: ping.seq,
                                        is_pong: true,
                                    })),
                                };
                                let mut s = control_send.lock().await;
                                if let Err(err) = write_envelope(&mut s, &pong).await {
                                    debug!("failed to send pong to {ctrl_peer}: {err}");
                                    break;
                                }
                            }
                            envelope::Payload::Ping(_) => {}
                            envelope::Payload::DeviceStatus(status) => {
                                if let Err(err) = ctrl_plugins
                                    .dispatch_device_status(&ctrl_peer, status)
                                    .await
                                {
                                    warn!("device_status plugin error: {err}");
                                }
                            }
                            envelope::Payload::Notification(notif) => {
                                if let Err(err) =
                                    ctrl_plugins.dispatch_notification(&ctrl_peer, notif).await
                                {
                                    warn!("notification plugin error: {err}");
                                }
                            }
                            envelope::Payload::NotificationReply(reply) => {
                                if let Err(err) = ctrl_plugins
                                    .dispatch_notification_reply(&ctrl_peer, reply)
                                    .await
                                {
                                    warn!("notification_reply plugin error: {err}");
                                }
                            }
                            envelope::Payload::Clipboard(clip) => {
                                if clip.source_device_id != ctrl_peer
                                    || clip.source_device_id == ctrl_local
                                {
                                    debug!(
                                        "dropped clipboard with mismatched source_device_id '{}' from {ctrl_peer}",
                                        clip.source_device_id
                                    );
                                } else if clipboard_guard.accept_incoming(&clip) {
                                    if let Err(err) =
                                        ctrl_plugins.dispatch_clipboard(&ctrl_peer, clip).await
                                    {
                                        warn!("clipboard plugin error: {err}");
                                    }
                                } else {
                                    debug!("dropped duplicate/invalid clipboard from {ctrl_peer}");
                                }
                            }
                            envelope::Payload::MediaState(state) => {
                                if state.artwork_jpeg.len() > MAX_MEDIA_ARTWORK_BYTES {
                                    warn!(
                                        "dropped MediaState from {ctrl_peer}: artwork_jpeg {} exceeds {MAX_MEDIA_ARTWORK_BYTES}",
                                        state.artwork_jpeg.len()
                                    );
                                } else if let Err(err) =
                                    ctrl_plugins.dispatch_media_state(&ctrl_peer, state).await
                                {
                                    warn!("media_state plugin error: {err}");
                                }
                            }
                            envelope::Payload::MediaControl(control) => {
                                if let Err(err) = ctrl_plugins
                                    .dispatch_media_control(&ctrl_peer, control)
                                    .await
                                {
                                    warn!("media_control plugin error: {err}");
                                }
                            }
                            envelope::Payload::QuickActionList(list) => {
                                if let Err(err) = ctrl_plugins
                                    .dispatch_quick_action_list(&ctrl_peer, list)
                                    .await
                                {
                                    warn!("quick_action_list plugin error: {err}");
                                }
                            }
                            envelope::Payload::QuickActionRequest(req) => {
                                if let Err(err) = ctrl_plugins
                                    .dispatch_quick_action_request(&ctrl_peer, req)
                                    .await
                                {
                                    warn!("quick_action_request plugin error: {err}");
                                }
                            }
                            envelope::Payload::QuickActionResult(res) => {
                                if let Err(err) = ctrl_plugins
                                    .dispatch_quick_action_result(&ctrl_peer, res)
                                    .await
                                {
                                    warn!("quick_action_result plugin error: {err}");
                                }
                            }
                            envelope::Payload::MirrorControl(ctrl) => {
                                if let Err(err) =
                                    ctrl_plugins.dispatch_mirror_control(&ctrl_peer, ctrl).await
                                {
                                    warn!("mirror_control plugin error: {err}");
                                }
                            }
                            envelope::Payload::RemoteInput(event) => {
                                if let Err(err) =
                                    ctrl_plugins.dispatch_remote_input(&ctrl_peer, event).await
                                {
                                    warn!("remote_input plugin error: {err}");
                                }
                            }
                            envelope::Payload::OpenUrl(request) => {
                                if validate_open_url(&request.url).is_err() {
                                    warn!("dropped invalid open_url from {ctrl_peer}");
                                } else if let Err(err) =
                                    ctrl_plugins.dispatch_open_url(&ctrl_peer, request).await
                                {
                                    warn!("open_url plugin error: {err}");
                                }
                            }
                            envelope::Payload::FindMyPhone(request) => {
                                if let Err(err) = ctrl_plugins
                                    .dispatch_find_my_phone(&ctrl_peer, request)
                                    .await
                                {
                                    warn!("find_my_phone plugin error: {err}");
                                }
                            }
                            _ => {
                                debug!("ignoring non-control payload on control stream");
                            }
                        }
                    }
                }
                Ok(None) => break,
                Err(err) => {
                    debug!("control stream closed for {ctrl_peer}: {err}");
                    break;
                }
            }
        }
    });

    // Secondary bidirectional stream loop (file transfer 0x02)
    let bi_conn = connection.clone();
    let bi_peer = peer_device_id.clone();
    let bi_plugins = plugins.clone();
    tokio::spawn(async move {
        loop {
            match bi_conn.accept_bi().await {
                Ok((send, mut recv)) => {
                    let peer_id = bi_peer.clone();
                    let plugins = bi_plugins.clone();
                    let resume = Arc::clone(&resume_store);
                    tokio::spawn(async move {
                        match read_stream_type(&mut recv).await {
                            Ok(StreamType::FileTransfer) => {
                                let progress_plugins = plugins.clone();
                                match receive_file_stream(
                                    &peer_id,
                                    send,
                                    recv,
                                    resume,
                                    progress_plugins,
                                )
                                .await
                                {
                                    Ok(completed) => {
                                        if let Err(err) = plugins
                                            .dispatch_file_received(&peer_id, completed)
                                            .await
                                        {
                                            warn!("file plugin error: {err}");
                                        }
                                    }
                                    Err(err) => {
                                        warn!("file transfer stream failed: {err}");
                                    }
                                }
                            }
                            Ok(other) => {
                                debug!("ignoring secondary stream type {other:?}");
                            }
                            Err(err) => {
                                debug!("failed to read stream type: {err}");
                            }
                        }
                    });
                }
                Err(err) => {
                    debug!("connection stream acceptor ended for {bi_peer}: {err}");
                    break;
                }
            }
        }
    });

    // Unidirectional stream loop (video 0x03 / audio 0x04)
    let uni_conn = connection.clone();
    let uni_peer = peer_device_id.clone();
    let uni_plugins = plugins.clone();
    tokio::spawn(async move {
        loop {
            match uni_conn.accept_uni().await {
                Ok(mut recv) => {
                    let peer_id = uni_peer.clone();
                    let plugins = uni_plugins.clone();
                    tokio::spawn(async move {
                        match read_stream_type(&mut recv).await {
                            Ok(StreamType::Video) => loop {
                                match read_video_frame(&mut recv).await {
                                    Ok(Some(frame)) => {
                                        if let Err(err) =
                                            plugins.dispatch_video_frame(&peer_id, frame).await
                                        {
                                            warn!("video plugin error: {err}");
                                        }
                                    }
                                    Ok(None) => break,
                                    Err(err) => {
                                        debug!("video stream read ended for {peer_id}: {err}");
                                        break;
                                    }
                                }
                            },
                            Ok(StreamType::Audio) => loop {
                                match read_audio_frame(&mut recv).await {
                                    Ok(Some(frame)) => {
                                        if let Err(err) =
                                            plugins.dispatch_audio_frame(&peer_id, frame).await
                                        {
                                            warn!("audio plugin error: {err}");
                                        }
                                    }
                                    Ok(None) => break,
                                    Err(err) => {
                                        debug!("audio stream read ended for {peer_id}: {err}");
                                        break;
                                    }
                                }
                            },
                            Ok(other) => {
                                debug!("ignoring uni stream type {other:?}");
                            }
                            Err(err) => {
                                debug!("failed to read uni stream type: {err}");
                            }
                        }
                    });
                }
                Err(err) => {
                    debug!("uni stream acceptor ended for {uni_peer}: {err}");
                    break;
                }
            }
        }
    });

    // Unreliable datagram loop (high-frequency TOUCH_MOVE RemoteInputEvent)
    tokio::spawn(async move {
        loop {
            match connection.read_datagram().await {
                Ok(bytes) => {
                    if bytes.first() == Some(&0x02) {
                        if let Ok(event) = RemoteInputEvent::decode(&bytes[1..]) {
                            if let Err(err) =
                                plugins.dispatch_remote_input(&peer_device_id, event).await
                            {
                                warn!("datagram remote_input plugin error: {err}");
                            }
                        }
                    }
                }
                Err(err) => {
                    debug!("datagram reader ended for {peer_device_id}: {err}");
                    break;
                }
            }
        }
    });
}

fn extract_peer_fingerprint(connection: &Connection) -> Result<String, SyncError> {
    let identity = connection
        .peer_identity()
        .ok_or_else(|| SyncError::Tls("peer did not present TLS certificate".to_string()))?;
    let certs = identity
        .downcast::<Vec<CertificateDer<'static>>>()
        .map_err(|_| SyncError::Tls("unexpected peer identity certificate type".to_string()))?;
    let end_entity = certs
        .first()
        .ok_or_else(|| SyncError::Tls("empty peer certificate chain".to_string()))?;
    Ok(cert_fingerprint(end_entity.as_ref()))
}

fn shared_transport_config() -> Arc<TransportConfig> {
    let mut cfg = TransportConfig::default();
    cfg.max_concurrent_bidi_streams(256u32.into());
    cfg.max_concurrent_uni_streams(32u32.into());
    cfg.datagram_receive_buffer_size(Some(256 * 1024));
    cfg.datagram_send_buffer_size(256 * 1024);
    cfg.keep_alive_interval(Some(Duration::from_secs(10)));
    Arc::new(cfg)
}

fn build_server_config(
    identity: &DeviceIdentity,
    trusted_peers: Arc<TrustedPeers>,
) -> Result<ServerConfig, SyncError> {
    let provider = Arc::new(default_provider());
    let client_verifier =
        Arc::new(TofuClientCertVerifier::new(trusted_peers).with_tofu_pairing_window());
    let tls = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|err| SyncError::Tls(err.to_string()))?
        .with_client_cert_verifier(client_verifier)
        .with_single_cert(
            vec![identity.cert_der.clone()],
            identity.key_der.clone_key(),
        )
        .map_err(|err| SyncError::Tls(err.to_string()))?;

    let quic_tls = quinn::crypto::rustls::QuicServerConfig::try_from(tls)
        .map_err(|err| SyncError::Tls(err.to_string()))?;
    let mut server_config = ServerConfig::with_crypto(Arc::new(quic_tls));
    server_config.transport_config(shared_transport_config());
    Ok(server_config)
}

fn build_client_config(
    identity: &DeviceIdentity,
    expected_server_fp: &str,
) -> Result<ClientConfig, SyncError> {
    let provider = Arc::new(default_provider());
    let server_verifier = Arc::new(PinnedServerCertVerifier::new(expected_server_fp));
    let tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|err| SyncError::Tls(err.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(server_verifier)
        .with_client_auth_cert(
            vec![identity.cert_der.clone()],
            identity.key_der.clone_key(),
        )
        .map_err(|err| SyncError::Tls(err.to_string()))?;

    let quic_tls = quinn::crypto::rustls::QuicClientConfig::try_from(tls)
        .map_err(|err| SyncError::Tls(err.to_string()))?;
    let mut client_config = ClientConfig::new(Arc::new(quic_tls));
    client_config.transport_config(shared_transport_config());
    Ok(client_config)
}
