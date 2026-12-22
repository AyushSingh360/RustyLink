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

    let desktop_id =
        DeviceIdentity::generate("desktop-pc", "Desktop PC").expect("desktop identity");
    let desktop = SyncNode::bind(loopback_addr(), desktop_id, desktop_plugins)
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

    // 4. 50 MB buffer transfer over dedicated 0x02 QUIC stream with SHA-256 verification
    let size = 50 * 1024 * 1024;
    let mut payload_50mb = vec![0u8; size];
    for (idx, byte) in payload_50mb.iter_mut().enumerate() {
        *byte = (idx % 251) as u8;
    }
    let expected_sha = sha256_hex(&payload_50mb);

    let ack = phone_session
        .send_file_bytes("transfer-50mb", "big_test.bin", &payload_50mb)
        .await
        .expect("50 MB file transfer");
    assert!(ack.accepted);
    assert_eq!(ack.next_offset, size as u64);

    let received_file = tokio::time::timeout(Duration::from_secs(30), file_rx.recv())
        .await
        .expect("50 MB file receive timeout")
        .expect("file channel");
    assert_eq!(received_file.transfer_id, "transfer-50mb");
    assert_eq!(received_file.file_name, "big_test.bin");
    assert_eq!(received_file.sha256, expected_sha);
    assert_eq!(received_file.data.len(), size);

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
