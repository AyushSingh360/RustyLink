//! Integration tests spinning up two mock RustyLink peers over `127.0.0.1`.

use async_trait::async_trait;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use sync_core::{
    sha256_hex, CompletedFileTransfer, DeviceIdentity, PluginRegistry, SyncError, SyncNode,
    SyncPlugin, TofuQrPayload,
};
use sync_proto::v1::{ClipboardPayload, DeviceStatus, Notification, NotificationReply};
use tokio::sync::{mpsc, Mutex};
use tokio::task::JoinSet;

struct RecordingPlugin {
    notifications_tx: mpsc::UnboundedSender<Notification>,
    replies_tx: mpsc::UnboundedSender<NotificationReply>,
    clipboards: Arc<Mutex<Vec<ClipboardPayload>>>,
    files_tx: mpsc::UnboundedSender<CompletedFileTransfer>,
    statuses_tx: mpsc::UnboundedSender<DeviceStatus>,
}

#[async_trait]
impl SyncPlugin for RecordingPlugin {
    fn name(&self) -> &'static str {
        "recording-test-plugin"
    }

    async fn on_device_status(
        &self,
        _peer_id: &str,
        status: DeviceStatus,
    ) -> Result<(), SyncError> {
        let _ = self.statuses_tx.send(status);
        Ok(())
    }

    async fn on_notification(
        &self,
        _peer_id: &str,
        notification: Notification,
    ) -> Result<(), SyncError> {
        let _ = self.notifications_tx.send(notification);
        Ok(())
    }

    async fn on_notification_reply(
        &self,
        _peer_id: &str,
        reply: NotificationReply,
    ) -> Result<(), SyncError> {
        let _ = self.replies_tx.send(reply);
        Ok(())
    }

    async fn on_clipboard(
        &self,
        _peer_id: &str,
        clipboard: ClipboardPayload,
    ) -> Result<(), SyncError> {
        self.clipboards.lock().await.push(clipboard);
        Ok(())
    }

    async fn on_file_received(
        &self,
        _peer_id: &str,
        transfer: CompletedFileTransfer,
    ) -> Result<(), SyncError> {
        let _ = self.files_tx.send(transfer);
        Ok(())
    }
}

fn loopback_addr() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

#[tokio::test]
async fn loopback_tofu_50mb_file_100_notifications_and_clipboard_dedup() {
    let (notif_tx, mut notif_rx) = mpsc::unbounded_channel();
    let (reply_tx, mut reply_rx) = mpsc::unbounded_channel();
    let (file_tx, mut file_rx) = mpsc::unbounded_channel();
    let (status_tx, mut status_rx) = mpsc::unbounded_channel();
    let desktop_clipboards = Arc::new(Mutex::new(Vec::new()));

    let desktop_plugins = PluginRegistry::new();
    desktop_plugins
        .register(Arc::new(RecordingPlugin {
            notifications_tx: notif_tx,
            replies_tx: reply_tx,
            clipboards: Arc::clone(&desktop_clipboards),
            files_tx: file_tx,
            statuses_tx: status_tx,
        }))
        .await;

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let staging_dir = std::env::temp_dir().join(format!(
        "rustylink-loopback-staging-{}-{unique}",
        std::process::id()
    ));
    let desktop_id =
        DeviceIdentity::generate("desktop-pc", "Desktop PC").expect("desktop identity");
    let desktop =
        SyncNode::bind_with_staging_dir(loopback_addr(), desktop_id, desktop_plugins, &staging_dir)
            .await
            .expect("bind desktop");

    let phone_plugins = PluginRegistry::new();
    let phone_id = DeviceIdentity::generate("pixel-phone", "Pixel Phone").expect("phone identity");
    let phone = SyncNode::bind(loopback_addr(), phone_id, phone_plugins)
        .await
        .expect("bind phone");

    // 1. TOFU QR payload generation, JSON round-trip, and mutual TLS pairing
    let qr_generated = desktop
        .generate_tofu_qr("127.0.0.1", "849201")
        .expect("generate QR");
    let qr_json = qr_generated.to_qr_json().expect("serialize QR");
    let qr_parsed = TofuQrPayload::from_qr_json(&qr_json).expect("parse QR");

    // Explicitly open the time-boxed pairing window before pairing.
    desktop
        .open_pairing_window(Duration::from_secs(300), "849201")
        .expect("open pairing window");

    let (accept_res, connect_res) =
        tokio::join!(desktop.accept_session(), phone.pair_and_connect(&qr_parsed));
    let desktop_session = accept_res.expect("desktop accept");
    let phone_session = connect_res.expect("phone connect");

    assert!(desktop
        .trusted_peers()
        .verify_device_pin("pixel-phone", &desktop_session.peer_fingerprint));
    assert!(phone
        .trusted_peers()
        .verify_device_pin("desktop-pc", &phone_session.peer_fingerprint));

    // DeviceStatus & NotificationReply sanity check
    phone_session
        .send_device_status(DeviceStatus {
            battery_percent: 87,
            is_charging: true,
            network_type: "wifi".to_string(),
        })
        .await
        .expect("send status");
    let recv_status = tokio::time::timeout(Duration::from_secs(5), status_rx.recv())
        .await
        .expect("status timeout")
        .expect("status channel");
    assert_eq!(recv_status.battery_percent, 87);
    assert!(recv_status.is_charging);

    phone_session
        .send_notification_reply(NotificationReply {
            notification_id: "notif-0".to_string(),
            reply_text: "On my way!".to_string(),
        })
        .await
        .expect("send reply");
    let recv_reply = tokio::time::timeout(Duration::from_secs(5), reply_rx.recv())
        .await
        .expect("reply timeout")
        .expect("reply channel");
    assert_eq!(recv_reply.reply_text, "On my way!");

    // 2. 100 concurrent notifications
    let mut join_set = JoinSet::new();
    for i in 0..100u32 {
        let sess = phone_session.clone();
        join_set.spawn(async move {
            sess.send_notification(Notification {
                notification_id: format!("n-{i}"),
                app_package: "com.example.chat".to_string(),
                app_name: "Chat".to_string(),
                title: format!("Message {i}"),
                body: format!("Payload body {i}"),
                can_reply: true,
                app_icon_png: Vec::new(),
            })
            .await
        });
    }
    while let Some(res) = join_set.join_next().await {
        res.expect("task join").expect("send notification");
    }

    let mut received_notifs = Vec::with_capacity(100);
    for _ in 0..100 {
        let n = tokio::time::timeout(Duration::from_secs(10), notif_rx.recv())
            .await
            .expect("notification timeout")
            .expect("notification channel");
        received_notifs.push(n);
    }
    assert_eq!(received_notifs.len(), 100);

    // 3. Duplicate clipboard SHA-256 dropped by receiver loop guard + echo suppressed on sender
    let clip_bytes = b"rustylink clipboard sync payload".to_vec();
    let clip_hash = sha256_hex(&clip_bytes);
    let raw_clip = ClipboardPayload {
        source_device_id: "pixel-phone".to_string(),
        sha256: clip_hash.clone(),
        mime_type: "text/plain".to_string(),
        data: clip_bytes.clone(),
    };
    phone_session
        .send_raw_clipboard(raw_clip.clone())
        .await
        .expect("first raw clipboard");
    phone_session
        .send_raw_clipboard(raw_clip)
        .await
        .expect("duplicate raw clipboard");

    // Send a distinct clipboard afterwards as a fence to ensure ordering has flushed.
    let second_bytes = b"second distinct clipboard entry".to_vec();
    let sent_second = phone_session
        .send_clipboard(second_bytes.clone(), "text/plain")
        .await
        .expect("second clipboard");
    assert!(sent_second);

    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if desktop_clipboards.lock().await.len() >= 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("clipboard wait timeout");

    let clips = desktop_clipboards.lock().await;
    assert_eq!(clips.len(), 2, "duplicate clipboard hash should be dropped");
    assert_eq!(clips[0].sha256, clip_hash);
    assert_eq!(clips[1].data, second_bytes);
    drop(clips);

    // Verify desktop's outgoing guard suppresses echoing back the last received clipboard
    let echoed = desktop_session
        .send_clipboard(second_bytes, "text/plain")
        .await
        .expect("echo check");
    assert!(!echoed, "echoed clipboard payload must be suppressed");

    // 4. 50 MB disk-backed transfer over dedicated 0x02 QUIC stream with SHA-256 verification
    let size = 50 * 1024 * 1024;
    let mut payload_50mb = vec![0u8; size];
    for (idx, byte) in payload_50mb.iter_mut().enumerate() {
        *byte = (idx % 251) as u8;
    }
    let expected_sha = sha256_hex(&payload_50mb);
    let source_path = std::env::temp_dir().join(format!(
        "rustylink-loopback-source-{}-{unique}.bin",
        std::process::id()
    ));
    std::fs::write(&source_path, &payload_50mb).expect("write source payload");
    drop(payload_50mb);

    let sent = phone_session
        .send_file_from_path("transfer-50mb", "big_test.bin", &source_path)
        .await
        .expect("50 MB disk-backed file transfer");
    assert!(sent.ack.accepted);
    assert_eq!(sent.ack.next_offset, size as u64);
    assert_eq!(sent.sha256, expected_sha);

    let received_file = tokio::time::timeout(Duration::from_secs(30), file_rx.recv())
        .await
        .expect("50 MB file receive timeout")
        .expect("file channel");
    assert_eq!(received_file.transfer_id, "transfer-50mb");
    assert_eq!(received_file.file_name, "big_test.bin");
    assert_eq!(received_file.sha256, expected_sha);
    assert_eq!(received_file.total_size, size as u64);
    assert_eq!(
        received_file.file_path,
        staging_dir.join("transfer-50mb.part")
    );
    assert!(received_file.file_path.exists());
    assert_eq!(
        tokio::fs::metadata(&received_file.file_path)
            .await
            .expect("received metadata")
            .len(),
        size as u64
    );

    let _ = std::fs::remove_file(&received_file.file_path);
    let _ = std::fs::remove_file(&source_path);
    let _ = std::fs::remove_dir_all(&staging_dir);

    phone_session.close();
    desktop_session.close();
    phone.close();
    desktop.close();
}

#[tokio::test]
async fn rejected_on_wrong_tofu_fingerprint() {
    let desktop_plugins = PluginRegistry::new();
    let desktop_id = DeviceIdentity::generate("desktop-pc", "Desktop PC").expect("desktop id");
    let desktop = SyncNode::bind(loopback_addr(), desktop_id, desktop_plugins)
        .await
        .expect("bind desktop");

    let phone_plugins = PluginRegistry::new();
    let phone_id = DeviceIdentity::generate("pixel-phone", "Pixel Phone").expect("phone id");
    let phone = SyncNode::bind(loopback_addr(), phone_id, phone_plugins)
        .await
        .expect("bind phone");

    let mut qr = desktop.generate_tofu_qr("127.0.0.1", "111222").expect("qr");
    qr.cert_fingerprint =
        "sha256:0000000000000000000000000000000000000000000000000000000000000000".to_string();

    let res = phone.pair_and_connect(&qr).await;
    assert!(res.is_err(), "mismatched TOFU fingerprint must be rejected");

    phone.close();
    desktop.close();
}

#[tokio::test]
async fn rejects_device_id_mismatch_during_handshake() {
    let desktop_plugins = PluginRegistry::new();
    let desktop = SyncNode::bind(
        loopback_addr(),
        DeviceIdentity::generate("desktop-pc", "Desktop PC").expect("desktop"),
        desktop_plugins,
    )
    .await
    .expect("bind desktop");

    let phone_plugins = PluginRegistry::new();
    let phone_id = DeviceIdentity::generate("pixel-phone", "Pixel Phone").expect("phone id");
    let phone = SyncNode::bind(loopback_addr(), phone_id, phone_plugins)
        .await
        .expect("bind phone");

    // QR claims to be "wrong-device-id" but points at the phone's port/fingerprint.
    let mut qr = phone.generate_tofu_qr("127.0.0.1", "111222").expect("qr");
    qr.device_id = "wrong-device-id".to_string();
    phone
        .open_pairing_window(Duration::from_secs(300), "111222")
        .expect("open window on target");

    let res = desktop.pair_and_connect(&qr).await;
    assert!(
        matches!(res, Err(SyncError::Pairing(ref msg)) if msg.contains("device_id")),
        "paired device_id mismatch must be rejected"
    );

    phone.close();
    desktop.close();
}

#[tokio::test]
async fn unpinned_client_rejected_when_pairing_window_closed() {
    let desktop_plugins = PluginRegistry::new();
    let desktop = SyncNode::bind(
        loopback_addr(),
        DeviceIdentity::generate("desktop-pc", "Desktop PC").expect("desktop"),
        desktop_plugins,
    )
    .await
    .expect("bind desktop");

    let laptop_plugins = PluginRegistry::new();
    let laptop = SyncNode::bind(
        loopback_addr(),
        DeviceIdentity::generate("laptop", "Laptop").expect("laptop"),
        laptop_plugins,
    )
    .await
    .expect("bind laptop");

    // No pairing window is opened on the desktop, so its TOFU window is closed.
    let qr = desktop.generate_tofu_qr("127.0.0.1", "999999").expect("qr");

    let res = laptop.pair_and_connect(&qr).await;
    assert!(
        res.is_err(),
        "unpinned client cert must be rejected when window is closed"
    );

    laptop.close();
    desktop.close();
}

#[tokio::test]
async fn wrong_pin_rejected_via_pair_and_connect() {
    let desktop_plugins = PluginRegistry::new();
    let desktop = SyncNode::bind(
        loopback_addr(),
        DeviceIdentity::generate("desktop-pc", "Desktop PC").expect("desktop"),
        desktop_plugins,
    )
    .await
    .expect("bind desktop");

    let phone_plugins = PluginRegistry::new();
    let phone = SyncNode::bind(
        loopback_addr(),
        DeviceIdentity::generate("pixel-phone", "Pixel Phone").expect("phone"),
        phone_plugins,
    )
    .await
    .expect("bind phone");

    // Window is open for "correctpin", but the QR carries "wrongpin".
    let qr = desktop
        .generate_tofu_qr("127.0.0.1", "wrongpin")
        .expect("qr");
    desktop
        .open_pairing_window(Duration::from_secs(300), "correctpin")
        .expect("open window");

    let res = phone.pair_and_connect(&qr).await;
    assert!(res.is_err(), "wrong one-time PIN must be rejected");

    phone.close();
    desktop.close();
}

#[tokio::test]
async fn repeated_wrong_pins_lock_out_pairing_window_end_to_end() {
    let desktop_plugins = PluginRegistry::new();
    let desktop = SyncNode::bind(
        loopback_addr(),
        DeviceIdentity::generate("desktop-pc", "Desktop PC").expect("desktop"),
        desktop_plugins,
    )
    .await
    .expect("bind desktop");

    let phone_plugins = PluginRegistry::new();
    let phone = SyncNode::bind(
        loopback_addr(),
        DeviceIdentity::generate("pixel-phone", "Pixel Phone").expect("phone"),
        phone_plugins,
    )
    .await
    .expect("bind phone");

    desktop
        .open_pairing_window(Duration::from_secs(300), "correctpin")
        .expect("open window");
    let bad_qr = desktop
        .generate_tofu_qr("127.0.0.1", "wrongpin")
        .expect("bad qr");

    for _ in 0..sync_core::pairing::MAX_FAILED_PAIRING_ATTEMPTS {
        let res = phone.pair_and_connect(&bad_qr).await;
        assert!(res.is_err(), "wrong PIN attempt must fail");
    }

    // Subsequent attempt with the right PIN must fail because the window locked out.
    let good_qr = desktop
        .generate_tofu_qr("127.0.0.1", "correctpin")
        .expect("good qr");
    let locked = phone.pair_and_connect(&good_qr).await;
    assert!(
        locked.is_err(),
        "pairing window must stay locked after repeated wrong PINs"
    );

    phone.close();
    desktop.close();
}

#[tokio::test]
async fn forged_large_frame_length_eof_errors_without_preallocating() {
    use quinn::Endpoint;
    use sync_core::framing::{read_envelope, MAX_FRAME_BYTES};

    let server_id = DeviceIdentity::generate("frame-server", "Frame Server").expect("server id");
    let server_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let server_endpoint = Endpoint::server(
        build_framing_test_server_config(&server_id).expect("server config"),
        server_addr,
    )
    .expect("server endpoint");
    let server_port = server_endpoint.local_addr().expect("server port").port();

    let client_id = DeviceIdentity::generate("frame-client", "Frame Client").expect("client id");
    let client_endpoint =
        Endpoint::client("0.0.0.0:0".parse().expect("client bind")).expect("client endpoint");

    let peer_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), server_port);
    let server_name = "frame-server.rustylink.local";
    let client_config = build_framing_test_client_config(&client_id, &server_id.fingerprint)
        .expect("client config");

    let (client_res, server_res) = tokio::join!(
        async {
            client_endpoint
                .connect_with(client_config, peer_addr, server_name)
                .expect("connect")
                .await
        },
        async {
            let incoming = server_endpoint.accept().await.expect("accept");
            incoming.await
        }
    );
    let conn = client_res.expect("client connect");
    let sconn = server_res.expect("server accept");

    let (mut send, _recv) = conn.open_bi().await.expect("open bi");

    // Advertise a forged MAX_FRAME_BYTES length, then close without sending payload.
    send.write_all(&(MAX_FRAME_BYTES as u32).to_be_bytes())
        .await
        .expect("write length");
    let _ = send.finish();

    let (_ssend, mut srecv) = sconn.accept_bi().await.expect("accept bi");

    let result = tokio::time::timeout(Duration::from_secs(5), read_envelope(&mut srecv))
        .await
        .expect("read_envelope must not hang on forged length + EOF");
    assert!(
        matches!(result, Err(SyncError::Protocol(_))),
        "forged length + EOF must return SyncError::Protocol, got {result:?}"
    );

    conn.close(0u32.into(), b"done");
    server_endpoint.close(0u32.into(), b"done");
    client_endpoint.close(0u32.into(), b"done");
}

fn build_framing_test_server_config(
    identity: &DeviceIdentity,
) -> Result<quinn::ServerConfig, SyncError> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let tls = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|err| SyncError::Tls(err.to_string()))?
        .with_no_client_auth()
        .with_single_cert(
            vec![identity.cert_der.clone()],
            identity.key_der.clone_key(),
        )
        .map_err(|err| SyncError::Tls(err.to_string()))?;
    let quic_tls = quinn::crypto::rustls::QuicServerConfig::try_from(tls)
        .map_err(|err| SyncError::Tls(err.to_string()))?;
    let mut sc = quinn::ServerConfig::with_crypto(Arc::new(quic_tls));
    let mut tc = quinn::TransportConfig::default();
    tc.max_concurrent_bidi_streams(256u32.into());
    sc.transport_config(Arc::new(tc));
    Ok(sc)
}

fn build_framing_test_client_config(
    identity: &DeviceIdentity,
    expected_server_fp: &str,
) -> Result<quinn::ClientConfig, SyncError> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let server_verifier = Arc::new(sync_core::pairing::PinnedServerCertVerifier::new(
        expected_server_fp,
    ));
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
    Ok(quinn::ClientConfig::new(Arc::new(quic_tls)))
}

#[tokio::test]
async fn media_and_quick_actions_round_trip_and_artwork_limit() {
    use sync_core::MAX_MEDIA_ARTWORK_BYTES;
    use sync_proto::v1::{
        AppVolume, MediaAction, MediaControl, MediaState, QuickActionItem, QuickActionList,
        QuickActionRequest, QuickActionResult,
    };

    struct MediaQuickPlugin {
        media_tx: mpsc::UnboundedSender<MediaState>,
        ctrl_tx: mpsc::UnboundedSender<MediaControl>,
        qa_list_tx: mpsc::UnboundedSender<QuickActionList>,
        qa_req_tx: mpsc::UnboundedSender<QuickActionRequest>,
        qa_res_tx: mpsc::UnboundedSender<QuickActionResult>,
    }

    #[async_trait]
    impl SyncPlugin for MediaQuickPlugin {
        fn name(&self) -> &'static str {
            "media-quick-test"
        }

        async fn on_media_state(&self, _peer_id: &str, state: MediaState) -> Result<(), SyncError> {
            let _ = self.media_tx.send(state);
            Ok(())
        }

        async fn on_media_control(
            &self,
            _peer_id: &str,
            control: MediaControl,
        ) -> Result<(), SyncError> {
            let _ = self.ctrl_tx.send(control);
            Ok(())
        }

        async fn on_quick_action_list(
            &self,
            _peer_id: &str,
            list: QuickActionList,
        ) -> Result<(), SyncError> {
            let _ = self.qa_list_tx.send(list);
            Ok(())
        }

        async fn on_quick_action_request(
            &self,
            _peer_id: &str,
            request: QuickActionRequest,
        ) -> Result<(), SyncError> {
            let _ = self.qa_req_tx.send(request);
            Ok(())
        }

        async fn on_quick_action_result(
            &self,
            _peer_id: &str,
            result: QuickActionResult,
        ) -> Result<(), SyncError> {
            let _ = self.qa_res_tx.send(result);
            Ok(())
        }
    }

    let (d_media_tx, mut d_media_rx) = mpsc::unbounded_channel();
    let (d_ctrl_tx, mut d_ctrl_rx) = mpsc::unbounded_channel();
    let (d_list_tx, _) = mpsc::unbounded_channel();
    let (d_req_tx, mut d_req_rx) = mpsc::unbounded_channel();
    let (d_res_tx, _) = mpsc::unbounded_channel();

    let desktop_plugins = PluginRegistry::new();
    desktop_plugins
        .register(Arc::new(MediaQuickPlugin {
            media_tx: d_media_tx,
            ctrl_tx: d_ctrl_tx,
            qa_list_tx: d_list_tx,
            qa_req_tx: d_req_tx,
            qa_res_tx: d_res_tx,
        }))
        .await;

    let (p_media_tx, mut p_media_rx) = mpsc::unbounded_channel();
    let (p_ctrl_tx, _) = mpsc::unbounded_channel();
    let (p_list_tx, mut p_list_rx) = mpsc::unbounded_channel();
    let (p_req_tx, _) = mpsc::unbounded_channel();
    let (p_res_tx, mut p_res_rx) = mpsc::unbounded_channel();

    let phone_plugins = PluginRegistry::new();
    phone_plugins
        .register(Arc::new(MediaQuickPlugin {
            media_tx: p_media_tx,
            ctrl_tx: p_ctrl_tx,
            qa_list_tx: p_list_tx,
            qa_req_tx: p_req_tx,
            qa_res_tx: p_res_tx,
        }))
        .await;

    let desktop = SyncNode::bind(
        loopback_addr(),
        DeviceIdentity::generate("desktop-pc", "Desktop PC").expect("desktop"),
        desktop_plugins,
    )
    .await
    .expect("bind desktop");
    let phone = SyncNode::bind(
        loopback_addr(),
        DeviceIdentity::generate("pixel-phone", "Pixel Phone").expect("phone"),
        phone_plugins,
    )
    .await
    .expect("bind phone");

    let qr = desktop.generate_tofu_qr("127.0.0.1", "849201").expect("qr");
    desktop
        .open_pairing_window(Duration::from_secs(60), "849201")
        .expect("open window");
    let (accept_res, connect_res) =
        tokio::join!(desktop.accept_session(), phone.pair_and_connect(&qr));
    let desktop_sess = accept_res.expect("accept");
    let phone_sess = connect_res.expect("connect");

    // Oversized artwork (> 128 KB) must be rejected before sending.
    let oversized = MediaState {
        source_app: "Spotify".to_string(),
        title: "Too Big".to_string(),
        artist: "A".to_string(),
        album: "B".to_string(),
        position_ms: 0,
        duration_ms: 1000,
        is_playing: true,
        artwork_jpeg: vec![0xFF; MAX_MEDIA_ARTWORK_BYTES + 1],
        app_volumes: Vec::new(),
    };
    assert!(matches!(
        desktop_sess.send_media_state(oversized).await,
        Err(SyncError::Protocol(_))
    ));

    // Valid MediaState from desktop -> phone
    let valid_media = MediaState {
        source_app: "Spotify".to_string(),
        title: "Midnight City".to_string(),
        artist: "M83".to_string(),
        album: "Hurry Up".to_string(),
        position_ms: 42_000,
        duration_ms: 243_000,
        is_playing: true,
        artwork_jpeg: vec![0xFF, 0xD8, 0xFF, 0xD9],
        app_volumes: vec![AppVolume {
            app_id: "spotify.exe".to_string(),
            display_name: "Spotify".to_string(),
            volume_0_to_100: 80,
            muted: false,
        }],
    };
    desktop_sess
        .send_media_state(valid_media.clone())
        .await
        .expect("send media");
    let got_media = tokio::time::timeout(Duration::from_secs(5), p_media_rx.recv())
        .await
        .expect("media timeout")
        .expect("media recv");
    assert_eq!(got_media, valid_media);

    // MediaState + AutoPauseCall from phone -> desktop
    phone_sess
        .send_media_state(valid_media.clone())
        .await
        .expect("phone send media");
    let got_d_media = tokio::time::timeout(Duration::from_secs(5), d_media_rx.recv())
        .await
        .expect("d media timeout")
        .expect("d media recv");
    assert_eq!(got_d_media.title, "Midnight City");

    phone_sess
        .send_media_control(MediaControl {
            action: MediaAction::AutoPauseCall as i32,
            seek_ms: 0,
            app_id: String::new(),
            volume_0_to_100: 0,
            muted: false,
        })
        .await
        .expect("send auto pause");
    let got_ctrl = tokio::time::timeout(Duration::from_secs(5), d_ctrl_rx.recv())
        .await
        .expect("ctrl timeout")
        .expect("ctrl recv");
    assert_eq!(got_ctrl.action, MediaAction::AutoPauseCall as i32);

    // QuickActionList -> QuickActionRequest -> QuickActionResult
    desktop_sess
        .send_quick_action_list(QuickActionList {
            actions: vec![QuickActionItem {
                action_id: "lock_pc".to_string(),
                label: "Lock PC".to_string(),
                icon: "lock".to_string(),
                requires_confirm: false,
            }],
        })
        .await
        .expect("send qa list");
    let got_list = tokio::time::timeout(Duration::from_secs(5), p_list_rx.recv())
        .await
        .expect("list timeout")
        .expect("list recv");
    assert_eq!(got_list.actions.len(), 1);

    phone_sess
        .send_quick_action_request(QuickActionRequest {
            request_id: "req-42".to_string(),
            action_id: "lock_pc".to_string(),
            int_value: None,
        })
        .await
        .expect("send qa req");
    let got_req = tokio::time::timeout(Duration::from_secs(5), d_req_rx.recv())
        .await
        .expect("req timeout")
        .expect("req recv");
    assert_eq!(got_req.action_id, "lock_pc");

    desktop_sess
        .send_quick_action_result(QuickActionResult {
            request_id: got_req.request_id,
            ok: true,
            message: "Locked".to_string(),
        })
        .await
        .expect("send qa res");
    let got_res = tokio::time::timeout(Duration::from_secs(5), p_res_rx.recv())
        .await
        .expect("res timeout")
        .expect("res recv");
    assert!(got_res.ok);
    assert_eq!(got_res.request_id, "req-42");

    phone_sess.close();
    desktop_sess.close();
    phone.close();
    desktop.close();
}

#[tokio::test]
async fn mirror_video_stream_and_remote_input_datagram_round_trip() {
    use sync_core::{
        AudioFrame, VideoFrame, PCM_20MS_STEREO_BYTES, VIDEO_CODEC_H264, VIDEO_FLAG_CONFIG,
        VIDEO_FLAG_KEYFRAME,
    };
    use sync_proto::v1::{
        FindMyPhone, MirrorAction, MirrorControl, OpenUrl, RemoteInputEvent, RemoteInputKind,
    };

    struct MirrorTestPlugin {
        ctrl_tx: mpsc::UnboundedSender<MirrorControl>,
        video_tx: mpsc::UnboundedSender<VideoFrame>,
        input_tx: mpsc::UnboundedSender<RemoteInputEvent>,
        audio_tx: mpsc::UnboundedSender<AudioFrame>,
        open_url_tx: mpsc::UnboundedSender<OpenUrl>,
        find_phone_tx: mpsc::UnboundedSender<FindMyPhone>,
    }

    #[async_trait]
    impl SyncPlugin for MirrorTestPlugin {
        fn name(&self) -> &'static str {
            "mirror-test"
        }

        async fn on_mirror_control(
            &self,
            _peer_id: &str,
            control: MirrorControl,
        ) -> Result<(), SyncError> {
            let _ = self.ctrl_tx.send(control);
            Ok(())
        }

        async fn on_video_frame(&self, _peer_id: &str, frame: VideoFrame) -> Result<(), SyncError> {
            let _ = self.video_tx.send(frame);
            Ok(())
        }

        async fn on_remote_input(
            &self,
            _peer_id: &str,
            event: RemoteInputEvent,
        ) -> Result<(), SyncError> {
            let _ = self.input_tx.send(event);
            Ok(())
        }

        async fn on_audio_frame(&self, _peer_id: &str, frame: AudioFrame) -> Result<(), SyncError> {
            let _ = self.audio_tx.send(frame);
            Ok(())
        }

        async fn on_open_url(&self, _peer_id: &str, request: OpenUrl) -> Result<(), SyncError> {
            let _ = self.open_url_tx.send(request);
            Ok(())
        }

        async fn on_find_my_phone(
            &self,
            _peer_id: &str,
            request: FindMyPhone,
        ) -> Result<(), SyncError> {
            let _ = self.find_phone_tx.send(request);
            Ok(())
        }
    }

    let (d_ctrl_tx, _) = mpsc::unbounded_channel();
    let (d_video_tx, mut d_video_rx) = mpsc::unbounded_channel();
    let (d_input_tx, _) = mpsc::unbounded_channel();
    let (d_audio_tx, mut d_audio_rx) = mpsc::unbounded_channel();
    let (d_open_url_tx, mut d_open_url_rx) = mpsc::unbounded_channel();
    let (d_find_phone_tx, _) = mpsc::unbounded_channel();
    let d_plugins = PluginRegistry::new();
    d_plugins
        .register(Arc::new(MirrorTestPlugin {
            ctrl_tx: d_ctrl_tx,
            video_tx: d_video_tx,
            input_tx: d_input_tx,
            audio_tx: d_audio_tx,
            open_url_tx: d_open_url_tx,
            find_phone_tx: d_find_phone_tx,
        }))
        .await;

    let (p_ctrl_tx, mut p_ctrl_rx) = mpsc::unbounded_channel();
    let (p_video_tx, _) = mpsc::unbounded_channel();
    let (p_input_tx, mut p_input_rx) = mpsc::unbounded_channel();
    let (p_audio_tx, _) = mpsc::unbounded_channel();
    let (p_open_url_tx, _) = mpsc::unbounded_channel();
    let (p_find_phone_tx, mut p_find_phone_rx) = mpsc::unbounded_channel();
    let p_plugins = PluginRegistry::new();
    p_plugins
        .register(Arc::new(MirrorTestPlugin {
            ctrl_tx: p_ctrl_tx,
            video_tx: p_video_tx,
            input_tx: p_input_tx,
            audio_tx: p_audio_tx,
            open_url_tx: p_open_url_tx,
            find_phone_tx: p_find_phone_tx,
        }))
        .await;

    let desktop_id = DeviceIdentity::generate("desktop-mirror", "DesktopMirror").expect("id");
    let phone_id = DeviceIdentity::generate("phone-mirror", "PhoneMirror").expect("id");
    let desktop = SyncNode::bind(
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        desktop_id,
        d_plugins,
    )
    .await
    .expect("bind desktop");
    let phone = SyncNode::bind(
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        phone_id,
        p_plugins,
    )
    .await
    .expect("bind phone");

    let pin = "739142";
    let qr = desktop.generate_tofu_qr("127.0.0.1", pin).expect("qr");
    desktop
        .open_pairing_window(Duration::from_secs(30), pin)
        .expect("open pairing");

    let accept_fut = desktop.accept_session();
    let connect_fut = phone.pair_and_connect(&qr);
    let (desktop_sess, phone_sess) = tokio::join!(accept_fut, connect_fut);
    let desktop_sess = desktop_sess.expect("desktop accept");
    let phone_sess = phone_sess.expect("phone connect");

    // 1. Desktop requests mirror start
    desktop_sess
        .send_mirror_control(MirrorControl {
            action: MirrorAction::StartMirror as i32,
            max_width: 720,
            target_fps: 60,
            bitrate_bps: 6_000_000,
            include_audio: Some(true),
        })
        .await
        .expect("send mirror control");

    let got_ctrl = tokio::time::timeout(Duration::from_secs(5), p_ctrl_rx.recv())
        .await
        .expect("ctrl timeout")
        .expect("ctrl recv");
    assert_eq!(got_ctrl.action, MirrorAction::StartMirror as i32);
    assert_eq!(got_ctrl.max_width, 720);
    assert_eq!(got_ctrl.include_audio, Some(true));

    // Audio stream 0x04 delivers 20 ms PCM frames; OpenUrl/FindMyPhone use control stream.
    let audio_sender = phone_sess
        .start_audio_stream()
        .await
        .expect("start audio stream");
    audio_sender
        .push(AudioFrame::pcm_20ms(20_000, vec![0x22; PCM_20MS_STEREO_BYTES]).expect("pcm frame"))
        .expect("push audio frame");
    let got_audio = tokio::time::timeout(Duration::from_secs(5), d_audio_rx.recv())
        .await
        .expect("audio timeout")
        .expect("audio recv");
    assert_eq!(got_audio.pts_us, 20_000);
    assert_eq!(got_audio.payload.len(), PCM_20MS_STEREO_BYTES);
    audio_sender.close();

    phone_sess
        .send_open_url(OpenUrl {
            request_id: "open-1".to_string(),
            url: "https://example.com/path".to_string(),
        })
        .await
        .expect("send valid open_url");
    assert!(phone_sess
        .send_open_url(OpenUrl {
            request_id: "open-bad".to_string(),
            url: "https://example.com/\\".to_string(),
        })
        .await
        .is_err());
    let got_open = tokio::time::timeout(Duration::from_secs(5), d_open_url_rx.recv())
        .await
        .expect("open_url timeout")
        .expect("open_url recv");
    assert_eq!(got_open.request_id, "open-1");
    assert!(d_open_url_rx.try_recv().is_err());

    desktop_sess
        .send_find_my_phone(FindMyPhone {
            request_id: "find-1".to_string(),
            stop: false,
        })
        .await
        .expect("send find_my_phone");
    let got_find = tokio::time::timeout(Duration::from_secs(5), p_find_phone_rx.recv())
        .await
        .expect("find_my_phone timeout")
        .expect("find_my_phone recv");
    assert_eq!(got_find.request_id, "find-1");
    assert!(!got_find.stop);

    // 2. Phone starts video stream and pushes SPS/PPS config + keyframe
    let video_q = phone_sess
        .start_video_stream()
        .await
        .expect("start video stream");
    video_q
        .push(VideoFrame {
            codec: VIDEO_CODEC_H264,
            flags: VIDEO_FLAG_CONFIG,
            rotation_deg: 0,
            width: 720,
            height: 1600,
            pts_us: 0,
            payload: vec![0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1E],
        })
        .expect("push config");
    video_q
        .push(VideoFrame {
            codec: VIDEO_CODEC_H264,
            flags: VIDEO_FLAG_KEYFRAME,
            rotation_deg: 90,
            width: 1600,
            height: 720,
            pts_us: 16_666,
            payload: vec![0, 0, 0, 1, 0x65, 0x88, 0x84, 0x21],
        })
        .expect("push keyframe");

    let f1 = tokio::time::timeout(Duration::from_secs(5), d_video_rx.recv())
        .await
        .expect("f1 timeout")
        .expect("f1 recv");
    assert_eq!(f1.flags, VIDEO_FLAG_CONFIG);
    assert_eq!(f1.width, 720);

    let f2 = tokio::time::timeout(Duration::from_secs(5), d_video_rx.recv())
        .await
        .expect("f2 timeout")
        .expect("f2 recv");
    assert_eq!(f2.flags, VIDEO_FLAG_KEYFRAME);
    assert_eq!(f2.rotation_deg, 90);

    // 3. Desktop sends reliable TouchDown, unreliable datagram TouchMove, and reliable TextCommit
    desktop_sess
        .send_remote_input(RemoteInputEvent {
            kind: RemoteInputKind::TouchDown as i32,
            x: 0.25,
            y: 0.5,
            scroll_dy: 0.0,
            pointer_id: 0,
            text: String::new(),
        })
        .await
        .expect("send touch down");
    desktop_sess
        .send_remote_input(RemoteInputEvent {
            kind: RemoteInputKind::TouchMove as i32,
            x: 0.5,
            y: 0.5,
            scroll_dy: 0.0,
            pointer_id: 0,
            text: String::new(),
        })
        .await
        .expect("send touch move");
    desktop_sess
        .send_remote_input(RemoteInputEvent {
            kind: RemoteInputKind::TextCommit as i32,
            x: 0.0,
            y: 0.0,
            scroll_dy: 0.0,
            pointer_id: 0,
            text: "hi".to_string(),
        })
        .await
        .expect("send text commit");

    let mut got_kinds = Vec::new();
    for _ in 0..3 {
        let ev = tokio::time::timeout(Duration::from_secs(5), p_input_rx.recv())
            .await
            .expect("input timeout")
            .expect("input recv");
        got_kinds.push(ev.kind);
    }
    assert!(got_kinds.contains(&(RemoteInputKind::TouchDown as i32)));
    assert!(got_kinds.contains(&(RemoteInputKind::TouchMove as i32)));
    assert!(got_kinds.contains(&(RemoteInputKind::TextCommit as i32)));

    video_q.close();
    phone_sess.close();
    desktop_sess.close();
    phone.close();
    desktop.close();
}
