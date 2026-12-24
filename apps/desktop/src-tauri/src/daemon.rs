//! Live `sync-core` daemon state, `SyncPlugin` event forwarder, and Tauri IPC commands.

use crate::os_hooks::actions::{
    build_quick_action_list, execute_quick_action, get_quick_actions_snapshot,
    save_custom_actions_to_disk, CustomQuickAction, QuickActionsConfigSnapshot,
};
use crate::os_hooks::clipboard::{write_os_clipboard_text, ClipboardWatcher};
use crate::os_hooks::media::{cap_artwork_jpeg, MediaService};
use async_trait::async_trait;
use aws_lc_rs::rand::{SecureRandom, SystemRandom};
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use sync_core::{
    sha256_hex, validate_open_url, AudioFrame, CompletedFileTransfer, DeviceIdentity,
    FileTransferDirection, FileTransferProgress, FileTransferStatus, MdnsDiscovery, PeerSession,
    PluginRegistry, SyncError, SyncNode, SyncPlugin, TofuQrPayload, VideoFrame,
    DEFAULT_CLIPBOARD_DEBOUNCE, FILE_CHUNK_SIZE, MDNS_SERVICE_TYPE,
};
use sync_proto::v1::{
    ClipboardPayload, DeviceStatus, FindMyPhone, MediaControl, MediaState, MirrorAction,
    MirrorControl, Notification, NotificationReply, OpenUrl, QuickActionRequest, RemoteInputEvent,
};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::RwLock;
use tokio::task::AbortHandle;
use tracing::{info, warn};

/// Default TTL for the time-boxed TOFU pairing window (120 seconds).
pub const DEFAULT_PAIRING_TTL_SECS: u64 = 120;

/// Event names emitted to the React frontend.
pub const EVT_PEER_CONNECTION: &str = "rustylink://peer-connection";
pub const EVT_DEVICE_STATUS: &str = "rustylink://device-status";
pub const EVT_NOTIFICATION: &str = "rustylink://notification";
pub const EVT_CLIPBOARD: &str = "rustylink://clipboard";
pub const EVT_TRANSFER_PROGRESS: &str = "rustylink://transfer-progress";
pub const EVT_SYNC_PAUSED: &str = "rustylink://sync-paused";
pub const EVT_PAIRING_COMPLETED: &str = "rustylink://pairing-completed";
pub const EVT_PHONE_MEDIA_STATE: &str = "rustylink://phone-media-state";
pub const EVT_PC_MEDIA_STATE: &str = "rustylink://pc-media-state";
pub const EVT_QUICK_ACTION_RESULT: &str = "rustylink://quick-action-result";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppVolumePayload {
    pub app_id: String,
    pub display_name: String,
    pub volume_0_to_100: u32,
    pub muted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaStatePayload {
    pub source_app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub is_playing: bool,
    pub artwork_base64: Option<String>,
    pub app_volumes: Vec<AppVolumePayload>,
    pub paused_by_call: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickActionResultEvent {
    pub request_id: String,
    pub action_id: String,
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerConnectionEvent {
    pub connected: bool,
    pub peer_device_id: String,
    pub peer_device_name: String,
    pub peer_fingerprint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceStatusEvent {
    pub peer_device_id: String,
    pub battery_percent: u32,
    pub is_charging: bool,
    pub network_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationEvent {
    pub peer_device_id: String,
    pub notification_id: String,
    pub app_package: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub can_reply: bool,
    pub timestamp_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardEvent {
    pub source_device_id: String,
    pub source_device_name: String,
    pub sha256: String,
    pub mime_type: String,
    pub text: String,
    pub direction: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferProgressEvent {
    pub transfer_id: String,
    pub file_name: String,
    pub total_size: u64,
    pub bytes_transferred: u64,
    pub chunk_size: usize,
    pub sha256: String,
    pub status: String,
    pub direction: String,
    pub saved_path: Option<String>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairingQrResponse {
    pub payload: TofuQrPayload,
    pub ttl_secs: u64,
    pub expires_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonSnapshot {
    pub local_device_id: String,
    pub local_device_name: String,
    pub local_fingerprint: String,
    pub local_addr: String,
    pub mdns_service: String,
    pub paused: bool,
    pub connected_peer: Option<PeerConnectionEvent>,
    pub debounce_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteInputPayload {
    pub kind: i32,
    pub x: f32,
    pub y: f32,
    pub scroll_dy: f32,
    pub pointer_id: i32,
    pub text: String,
}

struct DesktopSyncPlugin {
    app: AppHandle,
    paused: Arc<AtomicBool>,
    peer_names: Arc<RwLock<HashMap<String, String>>>,
    sessions: Arc<RwLock<HashMap<String, PeerSession>>>,
    media_service: Arc<MediaService>,
    mirror_channel: Arc<RwLock<Option<Channel<Vec<u8>>>>>,
    mirror_audio_channel: Arc<RwLock<Option<Channel<InvokeResponseBody>>>>,
}

#[async_trait]
impl SyncPlugin for DesktopSyncPlugin {
    fn name(&self) -> &'static str {
        "rustylink-desktop-ui"
    }

    async fn on_device_status(&self, peer_id: &str, status: DeviceStatus) -> Result<(), SyncError> {
        let _ = self.app.emit(
            EVT_DEVICE_STATUS,
            DeviceStatusEvent {
                peer_device_id: peer_id.to_string(),
                battery_percent: status.battery_percent,
                is_charging: status.is_charging,
                network_type: status.network_type,
            },
        );
        Ok(())
    }

    async fn on_notification(
        &self,
        peer_id: &str,
        notification: Notification,
    ) -> Result<(), SyncError> {
        let _ = self.app.emit(
            EVT_NOTIFICATION,
            NotificationEvent {
                peer_device_id: peer_id.to_string(),
                notification_id: notification.notification_id,
                app_package: notification.app_package,
                app_name: notification.app_name,
                title: notification.title,
                body: notification.body,
                can_reply: notification.can_reply,
                timestamp_ms: now_millis(),
            },
        );
        Ok(())
    }

    async fn on_clipboard(
        &self,
        peer_id: &str,
        clipboard: ClipboardPayload,
    ) -> Result<(), SyncError> {
        if self.paused.load(Ordering::Relaxed) {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&clipboard.data).into_owned();
        if let Err(err) = write_os_clipboard_text(&text) {
            warn!("failed to write remote clipboard to OS: {err}");
        }
        let peer_name = self
            .peer_names
            .read()
            .await
            .get(peer_id)
            .cloned()
            .unwrap_or_else(|| peer_id.to_string());

        let _ = self.app.emit(
            EVT_CLIPBOARD,
            ClipboardEvent {
                source_device_id: clipboard.source_device_id,
                source_device_name: peer_name,
                sha256: clipboard.sha256,
                mime_type: clipboard.mime_type,
                text,
                direction: "remote".to_string(),
                note: "Applied remote clipboard & armed 3s echo suppression.".to_string(),
            },
        );
        Ok(())
    }

    async fn on_file_received(
        &self,
        _peer_id: &str,
        transfer: CompletedFileTransfer,
    ) -> Result<(), SyncError> {
        let size = transfer.total_size;
        match finalize_received_to_downloads(&self.app, &transfer.file_name, &transfer.file_path)
            .await
        {
            Ok(saved_path) => {
                let saved_str = saved_path.to_string_lossy().into_owned();
                info!(
                    "saved received file '{}' to {saved_str}",
                    transfer.file_name
                );
                let _ = self.app.emit(
                    EVT_TRANSFER_PROGRESS,
                    TransferProgressEvent {
                        transfer_id: transfer.transfer_id,
                        file_name: transfer.file_name,
                        total_size: size,
                        bytes_transferred: size,
                        chunk_size: FILE_CHUNK_SIZE,
                        sha256: transfer.sha256,
                        status: "completed".to_string(),
                        direction: "receive".to_string(),
                        saved_path: Some(saved_str),
                        error_message: None,
                    },
                );
            }
            Err(err) => {
                warn!(
                    "failed to save received file '{}': {err}",
                    transfer.file_name
                );
                let _ = tokio::fs::remove_file(&transfer.file_path).await;
                let _ = self.app.emit(
                    EVT_TRANSFER_PROGRESS,
                    TransferProgressEvent {
                        transfer_id: transfer.transfer_id,
                        file_name: transfer.file_name,
                        total_size: size,
                        bytes_transferred: size,
                        chunk_size: FILE_CHUNK_SIZE,
                        sha256: transfer.sha256,
                        status: "failed".to_string(),
                        direction: "receive".to_string(),
                        saved_path: None,
                        error_message: Some(err),
                    },
                );
            }
        }
        Ok(())
    }

    async fn on_transfer_progress(
        &self,
        _peer_id: &str,
        progress: FileTransferProgress,
    ) -> Result<(), SyncError> {
        let _ = self.app.emit(
            EVT_TRANSFER_PROGRESS,
            TransferProgressEvent {
                transfer_id: progress.transfer_id,
                file_name: progress.file_name,
                total_size: progress.total_size,
                bytes_transferred: progress.bytes_transferred,
                chunk_size: FILE_CHUNK_SIZE,
                sha256: progress.sha256,
                status: match progress.status {
                    FileTransferStatus::Transferring => "transferring",
                    FileTransferStatus::Completed => "completed",
                    FileTransferStatus::Failed => "failed",
                }
                .to_string(),
                direction: match progress.direction {
                    FileTransferDirection::Send => "send",
                    FileTransferDirection::Receive => "receive",
                }
                .to_string(),
                saved_path: None,
                error_message: None,
            },
        );
        Ok(())
    }

    async fn on_media_state(&self, _peer_id: &str, state: MediaState) -> Result<(), SyncError> {
        let payload = media_state_to_payload(&state, false);
        let _ = self.app.emit(EVT_PHONE_MEDIA_STATE, payload);
        Ok(())
    }

    async fn on_media_control(
        &self,
        _peer_id: &str,
        control: MediaControl,
    ) -> Result<(), SyncError> {
        if let Err(err) = self.media_service.handle_media_control(control) {
            warn!("incoming MediaControl failed: {err}");
        }
        let snap = self.media_service.snapshot();
        let payload = media_state_to_payload(&snap, self.media_service.is_paused_by_call());
        let _ = self.app.emit(EVT_PC_MEDIA_STATE, payload);
        Ok(())
    }

    async fn on_quick_action_request(
        &self,
        peer_id: &str,
        request: QuickActionRequest,
    ) -> Result<(), SyncError> {
        let action_id = request.action_id.clone();
        let result = execute_quick_action(&request).await;
        let _ = self.app.emit(
            EVT_QUICK_ACTION_RESULT,
            QuickActionResultEvent {
                request_id: result.request_id.clone(),
                action_id,
                ok: result.ok,
                message: result.message.clone(),
            },
        );
        if let Some(session) = self.sessions.read().await.get(peer_id).cloned() {
            if let Err(err) = session.send_quick_action_result(result).await {
                warn!("failed to send QuickActionResult to {peer_id}: {err}");
            }
        }
        Ok(())
    }

    async fn on_video_frame(&self, _peer_id: &str, frame: VideoFrame) -> Result<(), SyncError> {
        let guard = self.mirror_channel.read().await;
        if let Some(channel) = guard.as_ref() {
            let packet = frame.encode_packet()?;
            if let Err(err) = channel.send(packet) {
                warn!("failed to forward video frame over mirror channel: {err}");
            }
        }
        Ok(())
    }

    async fn on_audio_frame(&self, _peer_id: &str, frame: AudioFrame) -> Result<(), SyncError> {
        let guard = self.mirror_audio_channel.read().await;
        if let Some(channel) = guard.as_ref() {
            let packet = frame.encode_packet()?;
            if let Err(err) = channel.send(InvokeResponseBody::Raw(packet)) {
                warn!("failed to forward audio frame over mirror channel: {err}");
            }
        }
        Ok(())
    }

    async fn on_open_url(&self, _peer_id: &str, request: OpenUrl) -> Result<(), SyncError> {
        let url = validate_open_url(&request.url)?.to_string();
        tokio::task::spawn_blocking(move || open_url_with_os_handler(&url))
            .await
            .map_err(|err| SyncError::Io(std::io::Error::other(err.to_string())))??;
        Ok(())
    }
}

fn open_url_with_os_handler(url: &str) -> Result<(), SyncError> {
    use std::process::Command;

    #[cfg(target_os = "windows")]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new("rundll32.exe");
        cmd.args(["url.dll,FileProtocolHandler", url]);
        // CREATE_NO_WINDOW: never flash a console window for the OS URL handler.
        cmd.creation_flags(0x0800_0000);
        cmd
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut cmd = Command::new("open");
        cmd.arg(url);
        cmd
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut cmd = Command::new("xdg-open");
        cmd.arg(url);
        cmd
    };

    command.spawn().map(|_| ()).map_err(|err| {
        SyncError::Io(std::io::Error::new(
            err.kind(),
            format!("open_url failed: {err}"),
        ))
    })
}

fn media_state_to_payload(state: &MediaState, paused_by_call: bool) -> MediaStatePayload {
    let capped = cap_artwork_jpeg(&state.artwork_jpeg);
    let artwork_base64 = if capped.is_empty() {
        None
    } else {
        Some(BASE64_STANDARD.encode(capped))
    };
    MediaStatePayload {
        source_app: state.source_app.clone(),
        title: state.title.clone(),
        artist: state.artist.clone(),
        album: state.album.clone(),
        position_ms: state.position_ms,
        duration_ms: state.duration_ms,
        is_playing: state.is_playing,
        artwork_base64,
        app_volumes: state
            .app_volumes
            .iter()
            .map(|v| AppVolumePayload {
                app_id: v.app_id.clone(),
                display_name: v.display_name.clone(),
                volume_0_to_100: v.volume_0_to_100,
                muted: v.muted,
            })
            .collect(),
        paused_by_call,
    }
}

/// Managed Tauri state owning the live `SyncNode`, mDNS advertiser, and OS clipboard watcher.
pub struct DaemonState {
    node: Arc<SyncNode>,
    mdns: Mutex<Option<MdnsDiscovery>>,
    sessions: Arc<RwLock<HashMap<String, PeerSession>>>,
    active_peer_id: Arc<RwLock<Option<String>>>,
    paused: Arc<AtomicBool>,
    active_transfers: Arc<RwLock<HashMap<String, AbortHandle>>>,
    clipboard_watcher: Mutex<Option<ClipboardWatcher>>,
    media_service: Arc<MediaService>,
    mirror_channel: Arc<RwLock<Option<Channel<Vec<u8>>>>>,
    mirror_audio_channel: Arc<RwLock<Option<Channel<InvokeResponseBody>>>>,
    incoming_staging_dir: PathBuf,
    transfer_seq: AtomicU64,
}

impl DaemonState {
    /// Initializes and starts `SyncNode`, mDNS `_rustylink._udp.local.` advertisement,
    /// incoming session acceptor, and `arboard` clipboard watcher.
    pub fn start(app: AppHandle) -> Result<Self, String> {
        let host_name = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "RustyLink-PC".to_string());
        let device_id = format!("pc-{}", sanitize_id(&host_name));
        let identity = DeviceIdentity::generate(device_id.clone(), host_name.clone())
            .map_err(|e| e.to_string())?;

        let paused = Arc::new(AtomicBool::new(false));
        let sessions = Arc::new(RwLock::new(HashMap::<String, PeerSession>::new()));
        let peer_names = Arc::new(RwLock::new(HashMap::new()));
        let active_peer_id = Arc::new(RwLock::new(None));
        let active_transfers = Arc::new(RwLock::new(HashMap::new()));
        let mirror_channel = Arc::new(RwLock::new(None));
        let mirror_audio_channel = Arc::new(RwLock::new(None));

        let media_sessions = Arc::clone(&sessions);
        let media_active = Arc::clone(&active_peer_id);
        let media_app = app.clone();
        let media_service = Arc::new(MediaService::start(move |state| {
            let payload = media_state_to_payload(&state, false);
            let _ = media_app.emit(EVT_PC_MEDIA_STATE, payload);
            let sessions_ref = Arc::clone(&media_sessions);
            let active_ref = Arc::clone(&media_active);
            tauri::async_runtime::spawn(async move {
                let target = active_ref.read().await.clone();
                if let Some(peer_id) = target {
                    if let Some(sess) = sessions_ref.read().await.get(&peer_id).cloned() {
                        if let Err(err) = sess.send_media_state(state).await {
                            warn!("failed to broadcast PC MediaState to {peer_id}: {err}");
                        }
                    }
                }
            });
        }));

        let plugins = PluginRegistry::new();
        let plugin = Arc::new(DesktopSyncPlugin {
            app: app.clone(),
            paused: Arc::clone(&paused),
            peer_names: Arc::clone(&peer_names),
            sessions: Arc::clone(&sessions),
            media_service: Arc::clone(&media_service),
            mirror_channel: Arc::clone(&mirror_channel),
            mirror_audio_channel: Arc::clone(&mirror_audio_channel),
        });

        let incoming_staging_dir = downloads_staging_dir(&app);
        if let Err(err) = std::fs::create_dir_all(&incoming_staging_dir) {
            warn!(
                "failed to create incoming staging directory {}: {err}",
                incoming_staging_dir.display()
            );
        }
        let bind_staging_dir = incoming_staging_dir.clone();
        let node = tauri::async_runtime::block_on(async {
            plugins.register(plugin).await;
            let primary_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 44330);
            match SyncNode::bind_with_staging_dir(
                primary_addr,
                identity.clone(),
                plugins.clone(),
                &bind_staging_dir,
            )
            .await
            {
                Ok(n) => Ok(Arc::new(n)),
                Err(_) => {
                    let fallback = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0);
                    SyncNode::bind_with_staging_dir(
                        fallback,
                        identity.clone(),
                        plugins,
                        &bind_staging_dir,
                    )
                    .await
                    .map(Arc::new)
                }
            }
        })
        .map_err(|e| format!("failed to bind QUIC node: {e}"))?;

        let bound_port = node
            .local_addr()
            .map(|a| a.port())
            .map_err(|e| e.to_string())?;
        info!(
            "QUIC SyncNode bound on port {bound_port} (fingerprint: {})",
            node.identity().fingerprint
        );
        info!(
            "QUIC SyncNode bound on port {bound_port} (fingerprint: {})",
            node.identity().fingerprint
        );

        // Start mDNS advertisement for _rustylink._udp.local.
        let mdns = match MdnsDiscovery::new() {
            Ok(mut disc) => {
                if let Err(err) =
                    disc.advertise(&device_id, &host_name, bound_port, &identity.fingerprint)
                {
                    warn!("mDNS advertise failed: {err}");
                } else {
                    info!("mDNS advertising {MDNS_SERVICE_TYPE} on port {bound_port}");
                }
                Some(disc)
            }
            Err(err) => {
                warn!("mDNS daemon unavailable: {err}");
                None
            }
        };

        // Spawn incoming QUIC session acceptor.
        let accept_node = Arc::clone(&node);
        let accept_sessions = Arc::clone(&sessions);
        let accept_names = Arc::clone(&peer_names);
        let accept_active = Arc::clone(&active_peer_id);
        let accept_media = Arc::clone(&media_service);
        let accept_app = app.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                match accept_node.accept_session().await {
                    Ok(session) => {
                        let peer_id = session.peer_device_id.clone();
                        let peer_name = session.peer_device_name.clone();
                        let peer_fp = session.peer_fingerprint.clone();
                        info!("TOFU handshake succeeded for peer '{peer_name}' ({peer_id}, {peer_fp})");
                        accept_node.close_pairing_window();

                        let session_for_init = session.clone();
                        {
                            let mut map = accept_sessions.write().await;
                            if let Some(prev) = map.insert(peer_id.clone(), session) {
                                prev.close();
                            }
                        }
                        {
                            accept_names
                                .write()
                                .await
                                .insert(peer_id.clone(), peer_name.clone());
                        }
                        {
                            *accept_active.write().await = Some(peer_id.clone());
                        }

                        // Advertise allowlisted quick actions and current PC media state on peer connect.
                        let init_media = accept_media.snapshot();
                        tauri::async_runtime::spawn(async move {
                            if let Err(err) = session_for_init
                                .send_quick_action_list(build_quick_action_list())
                                .await
                            {
                                warn!("failed to send initial QuickActionList: {err}");
                            }
                            if let Err(err) = session_for_init.send_media_state(init_media).await {
                                warn!("failed to send initial PC MediaState: {err}");
                            }
                        });

                        let evt = PeerConnectionEvent {
                            connected: true,
                            peer_device_id: peer_id,
                            peer_device_name: peer_name,
                            peer_fingerprint: peer_fp,
                        };
                        if let Err(err) = accept_app.emit(EVT_PEER_CONNECTION, &evt) {
                            warn!("failed to emit {EVT_PEER_CONNECTION}: {err}");
                        } else {
                            info!("emitted {EVT_PEER_CONNECTION} for {}", evt.peer_device_id);
                        }
                        if let Err(err) = accept_app.emit(EVT_PAIRING_COMPLETED, &evt) {
                            warn!("failed to emit {EVT_PAIRING_COMPLETED}: {err}");
                        } else {
                            info!("emitted {EVT_PAIRING_COMPLETED} for {}", evt.peer_device_id);
                        }
                    }
                    Err(SyncError::Closed) => break,
                    Err(err) => {
                        warn!("incoming QUIC/TOFU session rejected: {err}");
                    }
                }
            }
        });

        // Start OS clipboard watcher routed through sync-core ClipboardGuard.
        let cb_sessions = Arc::clone(&sessions);
        let cb_active = Arc::clone(&active_peer_id);
        let cb_app = app;
        let cb_host_name = host_name;
        let watcher = ClipboardWatcher::spawn(
            device_id,
            node.clipboard_guard(),
            Arc::clone(&paused),
            move |change| {
                let sessions = Arc::clone(&cb_sessions);
                let active = Arc::clone(&cb_active);
                let app = cb_app.clone();
                let local_name = cb_host_name.clone();
                tauri::async_runtime::spawn(async move {
                    let target = active.read().await.clone();
                    let session = if let Some(id) = target {
                        sessions.read().await.get(&id).cloned()
                    } else {
                        None
                    };
                    if let Some(sess) = session {
                        match sess
                            .send_clipboard(change.text.as_bytes().to_vec(), &change.mime_type)
                            .await
                        {
                            Ok(true) => {
                                let _ = app.emit(
                                    EVT_CLIPBOARD,
                                    ClipboardEvent {
                                        source_device_id: change.source_device_id,
                                        source_device_name: local_name,
                                        sha256: change.sha256,
                                        mime_type: change.mime_type,
                                        text: change.text,
                                        direction: "local".to_string(),
                                        note: "Broadcasted local OS clipboard with SHA-256 tag."
                                            .to_string(),
                                    },
                                );
                            }
                            Ok(false) => {}
                            Err(err) => warn!("clipboard broadcast failed: {err}"),
                        }
                    }
                });
            },
        );

        Ok(Self {
            node,
            mdns: Mutex::new(mdns),
            sessions,
            active_peer_id,
            paused,
            active_transfers,
            clipboard_watcher: Mutex::new(Some(watcher)),
            media_service,
            mirror_channel,
            mirror_audio_channel,
            incoming_staging_dir,
            transfer_seq: AtomicU64::new(1),
        })
    }

    /// Toggles `paused` state and returns the new value.
    pub fn toggle_paused(&self) -> bool {
        let prev = self.paused.fetch_xor(true, Ordering::SeqCst);
        !prev
    }

    /// Sets `paused` explicitly.
    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::SeqCst);
    }

    /// Returns current `paused` state.
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    /// Cleanly shuts down clipboard watcher, mDNS advertiser, sessions, and `SyncNode`.
    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.clipboard_watcher.lock() {
            if let Some(mut watcher) = guard.take() {
                watcher.stop();
            }
        }
        if let Ok(mut guard) = self.mdns.lock() {
            if let Some(mdns) = guard.take() {
                let _ = mdns.shutdown();
            }
        }
        tauri::async_runtime::block_on(async {
            *self.mirror_channel.write().await = None;
            *self.mirror_audio_channel.write().await = None;
            let mut map = self.sessions.write().await;
            for (_, session) in map.drain() {
                session.close();
            }
        });
        self.node.close();
    }

    async fn resolve_session(&self, peer_id: Option<String>) -> Result<PeerSession, String> {
        let target = match peer_id {
            Some(id) if !id.trim().is_empty() => id,
            _ => self
                .active_peer_id
                .read()
                .await
                .clone()
                .ok_or_else(|| "no peer connected".to_string())?,
        };
        self.sessions
            .read()
            .await
            .get(&target)
            .cloned()
            .ok_or_else(|| format!("peer '{target}' is not connected"))
    }
}

#[tauri::command]
pub async fn get_daemon_snapshot(state: State<'_, DaemonState>) -> Result<DaemonSnapshot, String> {
    let identity = state.node.identity();
    let local_addr = state
        .node
        .local_addr()
        .map(|a| a.to_string())
        .map_err(|e| e.to_string())?;

    let connected_peer = {
        let active = state.active_peer_id.read().await.clone();
        if let Some(peer_id) = active {
            state
                .sessions
                .read()
                .await
                .get(&peer_id)
                .map(|s| PeerConnectionEvent {
                    connected: true,
                    peer_device_id: s.peer_device_id.clone(),
                    peer_device_name: s.peer_device_name.clone(),
                    peer_fingerprint: s.peer_fingerprint.clone(),
                })
        } else {
            None
        }
    };

    Ok(DaemonSnapshot {
        local_device_id: identity.device_id.clone(),
        local_device_name: identity.device_name.clone(),
        local_fingerprint: identity.fingerprint.clone(),
        local_addr,
        mdns_service: MDNS_SERVICE_TYPE.to_string(),
        paused: state.is_paused(),
        connected_peer,
        debounce_seconds: DEFAULT_CLIPBOARD_DEBOUNCE.as_secs(),
    })
}

#[tauri::command]
pub async fn open_pairing_window(
    state: State<'_, DaemonState>,
    ttl_secs: Option<u64>,
) -> Result<PairingQrResponse, String> {
    let ttl = ttl_secs.unwrap_or(DEFAULT_PAIRING_TTL_SECS).clamp(15, 600);
    let pin = generate_csprng_pin()?;
    let lan_ip = detect_lan_ipv4();

    state
        .node
        .open_pairing_window(Duration::from_secs(ttl), &pin)
        .map_err(|e| e.to_string())?;
    let payload = state
        .node
        .generate_tofu_qr(&lan_ip, pin)
        .map_err(|e| e.to_string())?;
    info!(
        "opened TOFU pairing window (ttl={ttl}s, endpoint={}:{})",
        payload.lan_ip, payload.port
    );

    Ok(PairingQrResponse {
        payload,
        ttl_secs: ttl,
        expires_at_ms: now_millis().saturating_add(ttl * 1000),
    })
}

#[tauri::command]
pub async fn close_pairing_window(state: State<'_, DaemonState>) -> Result<(), String> {
    state.node.close_pairing_window();
    info!("closed TOFU pairing window");
    Ok(())
}

#[tauri::command]
pub async fn get_pairing_qr(state: State<'_, DaemonState>) -> Result<PairingQrResponse, String> {
    open_pairing_window(state, Some(DEFAULT_PAIRING_TTL_SECS)).await
}

#[tauri::command]
pub async fn send_notification_reply(
    state: State<'_, DaemonState>,
    peer_id: Option<String>,
    notification_id: String,
    reply_text: String,
) -> Result<(), String> {
    if notification_id.trim().is_empty() || reply_text.trim().is_empty() {
        return Err("notification_id and reply_text must not be empty".to_string());
    }
    let session = state.resolve_session(peer_id).await?;
    session
        .send_notification_reply(NotificationReply {
            notification_id,
            reply_text,
        })
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn send_clipboard_text(
    app: AppHandle,
    state: State<'_, DaemonState>,
    peer_id: Option<String>,
    text: String,
) -> Result<bool, String> {
    if text.is_empty() {
        return Err("clipboard text must not be empty".to_string());
    }
    if state.is_paused() {
        return Err("sync is currently paused".to_string());
    }
    let session = state.resolve_session(peer_id).await?;
    let sent = session
        .send_clipboard(text.as_bytes().to_vec(), "text/plain")
        .await
        .map_err(|e| e.to_string())?;

    if sent {
        let _ = write_os_clipboard_text(&text);
        let identity = state.node.identity();
        let _ = app.emit(
            EVT_CLIPBOARD,
            ClipboardEvent {
                source_device_id: identity.device_id.clone(),
                source_device_name: identity.device_name.clone(),
                sha256: sha256_hex(text.as_bytes()),
                mime_type: "text/plain".to_string(),
                text,
                direction: "local".to_string(),
                note: "Sent clipboard payload to peer with SHA-256 loop tag.".to_string(),
            },
        );
    }
    Ok(sent)
}

#[tauri::command]
pub async fn send_file(
    app: AppHandle,
    state: State<'_, DaemonState>,
    peer_id: Option<String>,
    file_path: String,
) -> Result<String, String> {
    let path = Path::new(&file_path);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("invalid file path '{file_path}'"))?;

    let meta = tokio::fs::metadata(path)
        .await
        .map_err(|e| format!("unable to read file metadata: {e}"))?;
    if !meta.is_file() {
        return Err(format!("'{file_path}' is not a regular file"));
    }
    let total_size = meta.len();

    let session = state.resolve_session(peer_id).await?;
    let seq = state.transfer_seq.fetch_add(1, Ordering::Relaxed);
    let transfer_id = format!("tx-{}-{seq}", now_millis());
    let transfer_id_ret = transfer_id.clone();

    let _ = app.emit(
        EVT_TRANSFER_PROGRESS,
        TransferProgressEvent {
            transfer_id: transfer_id.clone(),
            file_name: file_name.clone(),
            total_size,
            bytes_transferred: 0,
            chunk_size: FILE_CHUNK_SIZE,
            sha256: String::new(),
            status: "transferring".to_string(),
            direction: "send".to_string(),
            saved_path: None,
            error_message: None,
        },
    );

    let active_transfers = Arc::clone(&state.active_transfers);
    let path_owned = file_path;
    let join_handle = tauri::async_runtime::spawn(async move {
        let result: Result<(String, u64), String> = async {
            let sent = session
                .send_file_from_path(&transfer_id, &file_name, &path_owned)
                .await
                .map_err(|e| e.to_string())?;
            Ok((sent.sha256, sent.ack.next_offset))
        }
        .await;

        active_transfers.write().await.remove(&transfer_id);

        match result {
            Ok((digest, bytes_sent)) => {
                let _ = app.emit(
                    EVT_TRANSFER_PROGRESS,
                    TransferProgressEvent {
                        transfer_id,
                        file_name,
                        total_size,
                        bytes_transferred: bytes_sent,
                        chunk_size: FILE_CHUNK_SIZE,
                        sha256: digest,
                        status: "completed".to_string(),
                        direction: "send".to_string(),
                        saved_path: None,
                        error_message: None,
                    },
                );
            }
            Err(err) => {
                let _ = app.emit(
                    EVT_TRANSFER_PROGRESS,
                    TransferProgressEvent {
                        transfer_id,
                        file_name,
                        total_size,
                        bytes_transferred: 0,
                        chunk_size: FILE_CHUNK_SIZE,
                        sha256: String::new(),
                        status: "failed".to_string(),
                        direction: "send".to_string(),
                        saved_path: None,
                        error_message: Some(err),
                    },
                );
            }
        }
    });

    state
        .active_transfers
        .write()
        .await
        .insert(transfer_id_ret.clone(), join_handle.inner().abort_handle());

    Ok(transfer_id_ret)
}

#[tauri::command]
pub async fn cancel_file_transfer(
    app: AppHandle,
    state: State<'_, DaemonState>,
    transfer_id: String,
) -> Result<bool, String> {
    let safe_id = Path::new(&transfer_id)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty() && *name != "." && *name != "..");
    if let Some(safe_id) = safe_id {
        let staged = state.incoming_staging_dir.join(format!("{safe_id}.part"));
        let _ = tokio::fs::remove_file(staged).await;
    }
    let abort = state.active_transfers.write().await.remove(&transfer_id);
    if let Some(handle) = abort {
        handle.abort();
        let _ = app.emit(
            EVT_TRANSFER_PROGRESS,
            TransferProgressEvent {
                transfer_id,
                file_name: String::new(),
                total_size: 0,
                bytes_transferred: 0,
                chunk_size: FILE_CHUNK_SIZE,
                sha256: String::new(),
                status: "cancelled".to_string(),
                direction: "send".to_string(),
                saved_path: None,
                error_message: Some("Cancelled by user".to_string()),
            },
        );
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
pub async fn set_sync_paused(
    app: AppHandle,
    state: State<'_, DaemonState>,
    paused: bool,
) -> Result<bool, String> {
    state.set_paused(paused);
    let _ = app.emit(EVT_SYNC_PAUSED, paused);
    Ok(paused)
}

#[tauri::command]
pub async fn disconnect_peer(
    app: AppHandle,
    state: State<'_, DaemonState>,
    peer_id: Option<String>,
) -> Result<(), String> {
    let target = match peer_id {
        Some(id) if !id.trim().is_empty() => id,
        _ => state
            .active_peer_id
            .read()
            .await
            .clone()
            .ok_or_else(|| "no peer connected".to_string())?,
    };
    if let Some(session) = state.sessions.write().await.remove(&target) {
        session.close();
    }
    {
        let mut active = state.active_peer_id.write().await;
        if active.as_deref() == Some(target.as_str()) {
            *active = None;
        }
    }
    *state.mirror_channel.write().await = None;
    *state.mirror_audio_channel.write().await = None;
    let _ = app.emit(
        EVT_PEER_CONNECTION,
        PeerConnectionEvent {
            connected: false,
            peer_device_id: target,
            peer_device_name: String::new(),
            peer_fingerprint: String::new(),
        },
    );
    Ok(())
}

#[tauri::command]
pub async fn send_phone_media_control(
    state: State<'_, DaemonState>,
    peer_id: Option<String>,
    action: i32,
    seek_ms: Option<u64>,
    app_id: Option<String>,
    volume_0_to_100: Option<u32>,
    muted: Option<bool>,
) -> Result<(), String> {
    let session = state.resolve_session(peer_id).await?;
    session
        .send_media_control(MediaControl {
            action,
            seek_ms: seek_ms.unwrap_or(0),
            app_id: app_id.unwrap_or_default(),
            volume_0_to_100: volume_0_to_100.unwrap_or(100),
            muted: muted.unwrap_or(false),
        })
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn control_pc_media(
    app: AppHandle,
    state: State<'_, DaemonState>,
    action: i32,
    seek_ms: Option<u64>,
    app_id: Option<String>,
    volume_0_to_100: Option<u32>,
    muted: Option<bool>,
) -> Result<MediaStatePayload, String> {
    state.media_service.handle_media_control(MediaControl {
        action,
        seek_ms: seek_ms.unwrap_or(0),
        app_id: app_id.unwrap_or_default(),
        volume_0_to_100: volume_0_to_100.unwrap_or(100),
        muted: muted.unwrap_or(false),
    })?;
    let snap = state.media_service.snapshot();
    let payload = media_state_to_payload(&snap, state.media_service.is_paused_by_call());
    let _ = app.emit(EVT_PC_MEDIA_STATE, &payload);
    Ok(payload)
}

#[tauri::command]
pub async fn get_pc_media_state(
    state: State<'_, DaemonState>,
) -> Result<MediaStatePayload, String> {
    let snap = state.media_service.snapshot();
    Ok(media_state_to_payload(
        &snap,
        state.media_service.is_paused_by_call(),
    ))
}

#[tauri::command]
pub async fn get_quick_actions() -> Result<QuickActionsConfigSnapshot, String> {
    Ok(get_quick_actions_snapshot())
}

#[tauri::command]
pub async fn save_custom_actions(
    state: State<'_, DaemonState>,
    actions: Vec<CustomQuickAction>,
) -> Result<QuickActionsConfigSnapshot, String> {
    let _saved = save_custom_actions_to_disk(actions)?;
    let list = build_quick_action_list();
    let sessions: Vec<PeerSession> = state.sessions.read().await.values().cloned().collect();
    for session in sessions {
        let _ = session.send_quick_action_list(list.clone()).await;
    }
    Ok(get_quick_actions_snapshot())
}

#[tauri::command]
pub async fn run_quick_action_local(
    app: AppHandle,
    action_id: String,
    int_value: Option<u32>,
) -> Result<QuickActionResultEvent, String> {
    let req_id = format!("local-{}", now_millis());
    let res = execute_quick_action(&QuickActionRequest {
        request_id: req_id,
        action_id: action_id.clone(),
        int_value,
    })
    .await;
    let evt = QuickActionResultEvent {
        request_id: res.request_id,
        action_id,
        ok: res.ok,
        message: res.message,
    };
    let _ = app.emit(EVT_QUICK_ACTION_RESULT, &evt);
    Ok(evt)
}

#[tauri::command]
pub async fn start_mirror_stream(
    state: State<'_, DaemonState>,
    peer_id: Option<String>,
    on_frame: Channel<Vec<u8>>,
    max_width: Option<u32>,
    target_fps: Option<u32>,
    bitrate_bps: Option<u32>,
    include_audio: Option<bool>,
) -> Result<(), String> {
    let session = state.resolve_session(peer_id).await?;
    *state.mirror_channel.write().await = Some(on_frame);

    if let Err(err) = session
        .send_mirror_control(MirrorControl {
            action: MirrorAction::StartMirror as i32,
            max_width: max_width.unwrap_or(1080),
            target_fps: target_fps.unwrap_or(30),
            bitrate_bps: bitrate_bps.unwrap_or(4_000_000),
            include_audio: Some(include_audio.unwrap_or(true)),
        })
        .await
    {
        *state.mirror_channel.write().await = None;
        return Err(err.to_string());
    }
    Ok(())
}

#[tauri::command]
pub async fn start_mirror_audio(
    state: State<'_, DaemonState>,
    on_audio: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    *state.mirror_audio_channel.write().await = Some(on_audio);
    Ok(())
}

#[tauri::command]
pub async fn stop_mirror_audio(state: State<'_, DaemonState>) -> Result<(), String> {
    *state.mirror_audio_channel.write().await = None;
    Ok(())
}

#[tauri::command]
pub async fn stop_mirror_stream(
    state: State<'_, DaemonState>,
    peer_id: Option<String>,
) -> Result<(), String> {
    *state.mirror_channel.write().await = None;
    *state.mirror_audio_channel.write().await = None;
    if let Ok(session) = state.resolve_session(peer_id).await {
        session
            .send_mirror_control(MirrorControl {
                action: MirrorAction::StopMirror as i32,
                max_width: 0,
                target_fps: 0,
                bitrate_bps: 0,
                include_audio: None,
            })
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn request_mirror_keyframe(
    state: State<'_, DaemonState>,
    peer_id: Option<String>,
) -> Result<(), String> {
    let session = state.resolve_session(peer_id).await?;
    session
        .send_mirror_control(MirrorControl {
            action: MirrorAction::RequestKeyframe as i32,
            max_width: 0,
            target_fps: 0,
            bitrate_bps: 0,
            include_audio: None,
        })
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn send_find_my_phone(
    state: State<'_, DaemonState>,
    peer_id: Option<String>,
    action: String,
) -> Result<(), String> {
    let normalized = action.trim().to_ascii_uppercase();
    let stop = match normalized.as_str() {
        "START_RING" | "RING" | "START" => false,
        "STOP_RING" | "STOP" => true,
        other => return Err(format!("unsupported find_my_phone action '{other}'")),
    };
    let session = state.resolve_session(peer_id).await?;
    session
        .send_find_my_phone(FindMyPhone {
            request_id: format!("ring-{}", now_millis()),
            stop,
        })
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn send_open_url(
    state: State<'_, DaemonState>,
    peer_id: Option<String>,
    url: String,
) -> Result<(), String> {
    validate_open_url(&url).map_err(|e| e.to_string())?;
    let session = state.resolve_session(peer_id).await?;
    session
        .send_open_url(OpenUrl {
            request_id: format!("open-{}", now_millis()),
            url,
        })
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn send_remote_input(
    state: State<'_, DaemonState>,
    peer_id: Option<String>,
    input: RemoteInputPayload,
) -> Result<(), String> {
    let session = state.resolve_session(peer_id).await?;
    session
        .send_remote_input(RemoteInputEvent {
            kind: input.kind,
            x: input.x.clamp(0.0, 1.0),
            y: input.y.clamp(0.0, 1.0),
            scroll_dy: input.scroll_dy,
            pointer_id: input.pointer_id,
            text: input.text,
        })
        .await
        .map_err(|e| e.to_string())
}

fn generate_csprng_pin() -> Result<String, String> {
    let rng = SystemRandom::new();
    let mut buf = [0u8; 4];
    for _ in 0..8 {
        rng.fill(&mut buf)
            .map_err(|_| "failed to generate CSPRNG PIN".to_string())?;
        let num = (u32::from_be_bytes(buf) % 900_000) + 100_000;
        let pin = format!("{num:06}");
        let bytes = pin.as_bytes();
        if !bytes.iter().all(|&b| b == bytes[0]) {
            return Ok(pin);
        }
    }
    Err("failed to generate non-trivial PIN".to_string())
}

fn detect_lan_ipv4() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                if let IpAddr::V4(v4) = addr.ip() {
                    if !v4.is_loopback() {
                        return v4.to_string();
                    }
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

fn sanitize_id(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "desktop".to_string()
    } else {
        cleaned
    }
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn downloads_base_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .download_dir()
        .ok()
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(|home| PathBuf::from(home).join("Downloads"))
        })
        .ok_or_else(|| "unable to locate user Downloads folder".to_string())
}

fn downloads_staging_dir(app: &AppHandle) -> PathBuf {
    downloads_base_dir(app)
        .map(|base| base.join("RustyLink").join(".part"))
        .unwrap_or_else(|_| std::env::temp_dir().join("RustyLink").join(".part"))
}

async fn finalize_received_to_downloads(
    app: &AppHandle,
    raw_file_name: &str,
    staged_path: &Path,
) -> Result<PathBuf, String> {
    let base_downloads = downloads_base_dir(app)?;
    let target_dir = base_downloads.join("RustyLink");
    tokio::fs::create_dir_all(&target_dir)
        .await
        .map_err(|e| format!("failed to create {}: {e}", target_dir.display()))?;

    let safe_name = Path::new(raw_file_name)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty() && *n != "." && *n != "..")
        .unwrap_or("received_file.bin");

    let target_path = unique_target_path(&target_dir, safe_name);
    match tokio::fs::rename(staged_path, &target_path).await {
        Ok(()) => Ok(target_path),
        Err(rename_err) => {
            // Fallback for staging/target on different volumes.
            tokio::fs::copy(staged_path, &target_path)
                .await
                .map_err(|copy_err| {
                    format!(
                        "failed to finalize {} -> {}: rename failed ({rename_err}); copy failed ({copy_err})",
                        staged_path.display(),
                        target_path.display()
                    )
                })?;
            let _ = tokio::fs::remove_file(staged_path).await;
            Ok(target_path)
        }
    }
}

fn unique_target_path(dir: &Path, file_name: &str) -> std::path::PathBuf {
    let initial = dir.join(file_name);
    if !initial.exists() {
        return initial;
    }
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("file");
    let ext = path.extension().and_then(|e| e.to_str());

    for idx in 1u32..=9999 {
        let candidate_name = match ext {
            Some(ext) => format!("{stem} ({idx}).{ext}"),
            None => format!("{stem} ({idx})"),
        };
        let candidate = dir.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}-{}", now_millis()))
}
