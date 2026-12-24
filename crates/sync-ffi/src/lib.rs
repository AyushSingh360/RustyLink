//! UniFFI bindings exposing `sync-core` to Android and iOS.

use async_trait::async_trait;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use sync_core::{
    AudioFrame, AudioSendQueue, CompletedFileTransfer, DeviceIdentity, FileTransferDirection,
    FileTransferProgress, FileTransferStatus, PeerSession, PluginRegistry, SyncError, SyncNode,
    SyncPlugin, TofuQrPayload, VideoFrame, VideoSendQueue, AUDIO_CODEC_OPUS,
    AUDIO_CODEC_PCM_I16_LE, MAX_AUDIO_FRAME_BYTES, VIDEO_CODEC_H264,
};
use sync_proto::v1::{
    AppVolume, ClipboardPayload, DeviceStatus, FileAck, FindMyPhone, MediaAction, MediaControl,
    MediaState, MirrorAction, MirrorControl, Notification, NotificationReply, OpenUrl,
    QuickActionItem, QuickActionList, QuickActionRequest, QuickActionResult, RemoteInputEvent,
    RemoteInputKind,
};
use tokio::runtime::{Builder as RuntimeBuilder, Handle, Runtime};
use tokio::sync::RwLock;
use tokio::task::JoinHandle as TokioJoinHandle;
use tracing::{error, warn};

uniffi::setup_scaffolding!();

/// Returns the RustyLink core crate version.
#[uniffi::export]
pub fn core_version() -> String {
    let _ = sync_core::PROTOCOL_VERSION;
    env!("CARGO_PKG_VERSION").to_string()
}

/// Typed error enum exported across UniFFI so Rust errors never panic across JNI.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum FfiSyncError {
    /// QUIC connection or endpoint setup failure.
    #[error("transport error: {reason}")]
    Transport { reason: String },

    /// TLS configuration or certificate pinning failure.
    #[error("tls error: {reason}")]
    Tls { reason: String },

    /// TOFU pairing, QR parsing, or PIN validation failure.
    #[error("pairing error: {reason}")]
    Pairing { reason: String },

    /// Protobuf framing or stream header failure.
    #[error("protocol framing error: {reason}")]
    Protocol { reason: String },

    /// mDNS service discovery error.
    #[error("discovery error: {reason}")]
    Discovery { reason: String },

    /// File transfer chunking or SHA-256 verification error.
    #[error("file transfer error: {reason}")]
    FileTransfer { reason: String },

    /// Underlying filesystem or socket I/O error.
    #[error("i/o error: {reason}")]
    Io { reason: String },

    /// JSON serialization or deserialization error.
    #[error("serialization error: {reason}")]
    Serialization { reason: String },

    /// Caller provided an invalid argument.
    #[error("invalid argument: {reason}")]
    InvalidArgument { reason: String },

    /// Operation attempted before `start_daemon` succeeded.
    #[error("daemon is not running")]
    NotStarted,

    /// `start_daemon` called while the daemon is already active.
    #[error("daemon is already running")]
    AlreadyRunning,

    /// Target peer has no active QUIC session.
    #[error("peer not connected: {peer_id}")]
    PeerNotConnected { peer_id: String },

    /// Daemon or session has been closed.
    #[error("session or daemon closed")]
    Closed,
}

impl From<SyncError> for FfiSyncError {
    fn from(err: SyncError) -> Self {
        match err {
            SyncError::Transport(reason) => Self::Transport { reason },
            SyncError::Tls(reason) => Self::Tls { reason },
            SyncError::Pairing(reason) => Self::Pairing { reason },
            SyncError::Protocol(reason) => Self::Protocol { reason },
            SyncError::Discovery(reason) => Self::Discovery { reason },
            SyncError::FileTransfer(reason) => Self::FileTransfer { reason },
            SyncError::Io(io_err) => Self::Io {
                reason: io_err.to_string(),
            },
            SyncError::Json(json_err) => Self::Serialization {
                reason: json_err.to_string(),
            },
            SyncError::Closed => Self::Closed,
        }
    }
}

impl From<std::io::Error> for FfiSyncError {
    fn from(err: std::io::Error) -> Self {
        Self::Io {
            reason: err.to_string(),
        }
    }
}

/// Authenticated remote peer summary returned on pairing or incoming connection.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiPeerInfo {
    pub device_id: String,
    pub device_name: String,
    pub fingerprint: String,
}

impl From<&PeerSession> for FfiPeerInfo {
    fn from(session: &PeerSession) -> Self {
        Self {
            device_id: session.peer_device_id.clone(),
            device_name: session.peer_device_name.clone(),
            fingerprint: session.peer_fingerprint.clone(),
        }
    }
}

/// Battery, charging, and network status snapshot (`DeviceStatus`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiDeviceStatus {
    pub battery_percent: u32,
    pub is_charging: bool,
    pub network_type: String,
}

impl From<DeviceStatus> for FfiDeviceStatus {
    fn from(status: DeviceStatus) -> Self {
        Self {
            battery_percent: status.battery_percent,
            is_charging: status.is_charging,
            network_type: status.network_type,
        }
    }
}

impl From<FfiDeviceStatus> for DeviceStatus {
    fn from(status: FfiDeviceStatus) -> Self {
        Self {
            battery_percent: status.battery_percent,
            is_charging: status.is_charging,
            network_type: status.network_type,
        }
    }
}

/// Notification payload forwarded between phone and desktop.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiNotification {
    pub notification_id: String,
    pub app_package: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub can_reply: bool,
    pub app_icon_png: Vec<u8>,
}

impl From<Notification> for FfiNotification {
    fn from(notif: Notification) -> Self {
        Self {
            notification_id: notif.notification_id,
            app_package: notif.app_package,
            app_name: notif.app_name,
            title: notif.title,
            body: notif.body,
            can_reply: notif.can_reply,
            app_icon_png: notif.app_icon_png,
        }
    }
}

impl From<FfiNotification> for Notification {
    fn from(notif: FfiNotification) -> Self {
        Self {
            notification_id: notif.notification_id,
            app_package: notif.app_package,
            app_name: notif.app_name,
            title: notif.title,
            body: notif.body,
            can_reply: notif.can_reply,
            app_icon_png: notif.app_icon_png,
        }
    }
}

/// Inline reply payload targeting an existing notification.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiNotificationReply {
    pub notification_id: String,
    pub reply_text: String,
}

impl From<NotificationReply> for FfiNotificationReply {
    fn from(reply: NotificationReply) -> Self {
        Self {
            notification_id: reply.notification_id,
            reply_text: reply.reply_text,
        }
    }
}

/// Clipboard item synced across devices with source ID and SHA-256 loop-guard hash.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiClipboardPayload {
    pub source_device_id: String,
    pub sha256: String,
    pub mime_type: String,
    pub data: Vec<u8>,
}

impl From<ClipboardPayload> for FfiClipboardPayload {
    fn from(clipboard: ClipboardPayload) -> Self {
        Self {
            source_device_id: clipboard.source_device_id,
            sha256: clipboard.sha256,
            mime_type: clipboard.mime_type,
            data: clipboard.data,
        }
    }
}

/// Completed and SHA-256-verified file received over a `0x02` QUIC stream.
///
/// The verified `.part` file is staged on disk in `SyncDaemon`'s staging
/// directory. The path is handed to the platform callback for final storage.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiReceivedFile {
    pub transfer_id: String,
    pub file_name: String,
    pub sha256: String,
    pub file_path: String,
    pub total_size: u64,
}

impl From<CompletedFileTransfer> for FfiReceivedFile {
    fn from(transfer: CompletedFileTransfer) -> Self {
        Self {
            transfer_id: transfer.transfer_id,
            file_name: transfer.file_name,
            sha256: transfer.sha256,
            file_path: transfer.file_path.to_string_lossy().into_owned(),
            total_size: transfer.total_size,
        }
    }
}

/// Direction of an FFI file transfer progress event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiTransferDirection {
    Send,
    Receive,
}

/// Lifecycle status of an FFI file transfer progress event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiTransferStatus {
    Transferring,
    Completed,
    Failed,
}

/// Throttled progress update for an outgoing or incoming file transfer.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiTransferProgress {
    pub transfer_id: String,
    pub file_name: String,
    pub total_size: u64,
    pub bytes_transferred: u64,
    pub sha256: String,
    pub direction: FfiTransferDirection,
    pub status: FfiTransferStatus,
}

impl From<FileTransferProgress> for FfiTransferProgress {
    fn from(progress: FileTransferProgress) -> Self {
        Self {
            transfer_id: progress.transfer_id,
            file_name: progress.file_name,
            total_size: progress.total_size,
            bytes_transferred: progress.bytes_transferred,
            sha256: progress.sha256,
            direction: match progress.direction {
                FileTransferDirection::Send => FfiTransferDirection::Send,
                FileTransferDirection::Receive => FfiTransferDirection::Receive,
            },
            status: match progress.status {
                FileTransferStatus::Transferring => FfiTransferStatus::Transferring,
                FileTransferStatus::Completed => FfiTransferStatus::Completed,
                FileTransferStatus::Failed => FfiTransferStatus::Failed,
            },
        }
    }
}

/// Acknowledgement returned after sending a file over a `0x02` QUIC stream.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiFileAck {
    pub transfer_id: String,
    pub accepted: bool,
    pub next_offset: u64,
    pub error_message: String,
}

impl From<FileAck> for FfiFileAck {
    fn from(ack: FileAck) -> Self {
        Self {
            transfer_id: ack.transfer_id,
            accepted: ack.accepted,
            next_offset: ack.next_offset,
            error_message: ack.error_message,
        }
    }
}

/// Per-application audio session volume on desktop (`AppVolume`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiAppVolume {
    pub app_id: String,
    pub display_name: String,
    pub volume_0_to_100: u32,
    pub muted: bool,
}

impl From<AppVolume> for FfiAppVolume {
    fn from(v: AppVolume) -> Self {
        Self {
            app_id: v.app_id,
            display_name: v.display_name,
            volume_0_to_100: v.volume_0_to_100,
            muted: v.muted,
        }
    }
}

impl From<FfiAppVolume> for AppVolume {
    fn from(v: FfiAppVolume) -> Self {
        Self {
            app_id: v.app_id,
            display_name: v.display_name,
            volume_0_to_100: v.volume_0_to_100,
            muted: v.muted,
        }
    }
}

/// Media playback state and optional album artwork (capped at 128 KB).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiMediaState {
    pub source_app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub is_playing: bool,
    pub artwork_jpeg: Vec<u8>,
    pub app_volumes: Vec<FfiAppVolume>,
}

impl From<MediaState> for FfiMediaState {
    fn from(m: MediaState) -> Self {
        Self {
            source_app: m.source_app,
            title: m.title,
            artist: m.artist,
            album: m.album,
            position_ms: m.position_ms,
            duration_ms: m.duration_ms,
            is_playing: m.is_playing,
            artwork_jpeg: m.artwork_jpeg,
            app_volumes: m.app_volumes.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<FfiMediaState> for MediaState {
    fn from(m: FfiMediaState) -> Self {
        Self {
            source_app: m.source_app,
            title: m.title,
            artist: m.artist,
            album: m.album,
            position_ms: m.position_ms,
            duration_ms: m.duration_ms,
            is_playing: m.is_playing,
            artwork_jpeg: m.artwork_jpeg,
            app_volumes: m.app_volumes.into_iter().map(Into::into).collect(),
        }
    }
}

/// Media control action (`MediaAction`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiMediaAction {
    Unspecified,
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Seek,
    SetAppVolume,
    AutoPauseCall,
    AutoResumeCall,
}

impl From<MediaAction> for FfiMediaAction {
    fn from(a: MediaAction) -> Self {
        match a {
            MediaAction::Unspecified => Self::Unspecified,
            MediaAction::Play => Self::Play,
            MediaAction::Pause => Self::Pause,
            MediaAction::Toggle => Self::Toggle,
            MediaAction::Next => Self::Next,
            MediaAction::Previous => Self::Previous,
            MediaAction::Seek => Self::Seek,
            MediaAction::SetAppVolume => Self::SetAppVolume,
            MediaAction::AutoPauseCall => Self::AutoPauseCall,
            MediaAction::AutoResumeCall => Self::AutoResumeCall,
        }
    }
}

impl From<FfiMediaAction> for MediaAction {
    fn from(a: FfiMediaAction) -> Self {
        match a {
            FfiMediaAction::Unspecified => Self::Unspecified,
            FfiMediaAction::Play => Self::Play,
            FfiMediaAction::Pause => Self::Pause,
            FfiMediaAction::Toggle => Self::Toggle,
            FfiMediaAction::Next => Self::Next,
            FfiMediaAction::Previous => Self::Previous,
            FfiMediaAction::Seek => Self::Seek,
            FfiMediaAction::SetAppVolume => Self::SetAppVolume,
            FfiMediaAction::AutoPauseCall => Self::AutoPauseCall,
            FfiMediaAction::AutoResumeCall => Self::AutoResumeCall,
        }
    }
}

/// Media control command (`MediaControl`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiMediaControl {
    pub action: FfiMediaAction,
    pub seek_ms: u64,
    pub app_id: String,
    pub volume_0_to_100: u32,
    pub muted: bool,
}

impl From<MediaControl> for FfiMediaControl {
    fn from(c: MediaControl) -> Self {
        let action = MediaAction::try_from(c.action).unwrap_or(MediaAction::Unspecified);
        Self {
            action: action.into(),
            seek_ms: c.seek_ms,
            app_id: c.app_id,
            volume_0_to_100: c.volume_0_to_100,
            muted: c.muted,
        }
    }
}

impl From<FfiMediaControl> for MediaControl {
    fn from(c: FfiMediaControl) -> Self {
        let action: MediaAction = c.action.into();
        Self {
            action: action as i32,
            seek_ms: c.seek_ms,
            app_id: c.app_id,
            volume_0_to_100: c.volume_0_to_100,
            muted: c.muted,
        }
    }
}

/// Allowlisted desktop quick-action tile descriptor (`QuickActionItem`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiQuickActionItem {
    pub action_id: String,
    pub label: String,
    pub icon: String,
    pub requires_confirm: bool,
}

impl From<QuickActionItem> for FfiQuickActionItem {
    fn from(item: QuickActionItem) -> Self {
        Self {
            action_id: item.action_id,
            label: item.label,
            icon: item.icon,
            requires_confirm: item.requires_confirm,
        }
    }
}

/// Quick-action execution request (`QuickActionRequest`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiQuickActionRequest {
    pub request_id: String,
    pub action_id: String,
    pub int_value: Option<u32>,
}

impl From<FfiQuickActionRequest> for QuickActionRequest {
    fn from(req: FfiQuickActionRequest) -> Self {
        Self {
            request_id: req.request_id,
            action_id: req.action_id,
            int_value: req.int_value,
        }
    }
}

/// Quick-action execution result (`QuickActionResult`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiQuickActionResult {
    pub request_id: String,
    pub ok: bool,
    pub message: String,
}

impl From<QuickActionResult> for FfiQuickActionResult {
    fn from(res: QuickActionResult) -> Self {
        Self {
            request_id: res.request_id,
            ok: res.ok,
            message: res.message,
        }
    }
}

/// Screen mirroring lifecycle action (`MirrorAction`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiMirrorAction {
    Unspecified,
    StartMirror,
    StopMirror,
    RequestKeyframe,
}

impl From<MirrorAction> for FfiMirrorAction {
    fn from(a: MirrorAction) -> Self {
        match a {
            MirrorAction::Unspecified => Self::Unspecified,
            MirrorAction::StartMirror => Self::StartMirror,
            MirrorAction::StopMirror => Self::StopMirror,
            MirrorAction::RequestKeyframe => Self::RequestKeyframe,
        }
    }
}

impl From<FfiMirrorAction> for MirrorAction {
    fn from(a: FfiMirrorAction) -> Self {
        match a {
            FfiMirrorAction::Unspecified => Self::Unspecified,
            FfiMirrorAction::StartMirror => Self::StartMirror,
            FfiMirrorAction::StopMirror => Self::StopMirror,
            FfiMirrorAction::RequestKeyframe => Self::RequestKeyframe,
        }
    }
}

/// Screen mirroring control message (`MirrorControl`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiMirrorControl {
    pub action: FfiMirrorAction,
    pub max_width: u32,
    pub target_fps: u32,
    pub bitrate_bps: u32,
    pub include_audio: bool,
}

impl From<MirrorControl> for FfiMirrorControl {
    fn from(c: MirrorControl) -> Self {
        let action = MirrorAction::try_from(c.action).unwrap_or(MirrorAction::Unspecified);
        Self {
            action: action.into(),
            max_width: c.max_width,
            target_fps: c.target_fps,
            bitrate_bps: c.bitrate_bps,
            include_audio: c.include_audio.unwrap_or(true),
        }
    }
}

impl From<FfiMirrorControl> for MirrorControl {
    fn from(c: FfiMirrorControl) -> Self {
        let action: MirrorAction = c.action.into();
        Self {
            action: action as i32,
            max_width: c.max_width,
            target_fps: c.target_fps,
            bitrate_bps: c.bitrate_bps,
            include_audio: Some(c.include_audio),
        }
    }
}

/// Audio frame codec identifier (`0x04` stream).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiAudioCodec {
    PcmI16Le,
    Opus,
}

impl FfiAudioCodec {
    fn from_codec_id(codec: u8) -> Self {
        match codec {
            AUDIO_CODEC_OPUS => Self::Opus,
            _ => Self::PcmI16Le,
        }
    }

    fn codec_id(self) -> u8 {
        match self {
            Self::Opus => AUDIO_CODEC_OPUS,
            Self::PcmI16Le => AUDIO_CODEC_PCM_I16_LE,
        }
    }
}

/// Decoded audio frame received over stream `0x04`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiAudioFrame {
    pub codec: FfiAudioCodec,
    pub channels: u8,
    pub sample_rate: u32,
    pub pts_us: u64,
    pub payload: Vec<u8>,
}

impl From<AudioFrame> for FfiAudioFrame {
    fn from(frame: AudioFrame) -> Self {
        Self {
            codec: FfiAudioCodec::from_codec_id(frame.codec),
            channels: frame.channels,
            sample_rate: frame.sample_rate,
            pts_us: frame.pts_us,
            payload: frame.payload,
        }
    }
}

/// Phone-to-desktop request to open an http(s) URL.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiOpenUrl {
    pub request_id: String,
    pub url: String,
}

impl From<OpenUrl> for FfiOpenUrl {
    fn from(request: OpenUrl) -> Self {
        Self {
            request_id: request.request_id,
            url: request.url,
        }
    }
}

/// Desktop-to-phone Find My Phone start/stop request.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiFindMyPhone {
    pub request_id: String,
    pub stop: bool,
}

impl From<FindMyPhone> for FfiFindMyPhone {
    fn from(request: FindMyPhone) -> Self {
        Self {
            request_id: request.request_id,
            stop: request.stop,
        }
    }
}

/// Remote input event kind (`RemoteInputKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiRemoteInputKind {
    Unspecified,
    TouchDown,
    TouchMove,
    TouchUp,
    Scroll,
    KeyBack,
    KeyHome,
    KeyRecents,
    TextCommit,
}

impl From<RemoteInputKind> for FfiRemoteInputKind {
    fn from(k: RemoteInputKind) -> Self {
        match k {
            RemoteInputKind::Unspecified => Self::Unspecified,
            RemoteInputKind::TouchDown => Self::TouchDown,
            RemoteInputKind::TouchMove => Self::TouchMove,
            RemoteInputKind::TouchUp => Self::TouchUp,
            RemoteInputKind::Scroll => Self::Scroll,
            RemoteInputKind::KeyBack => Self::KeyBack,
            RemoteInputKind::KeyHome => Self::KeyHome,
            RemoteInputKind::KeyRecents => Self::KeyRecents,
            RemoteInputKind::TextCommit => Self::TextCommit,
        }
    }
}

impl From<FfiRemoteInputKind> for RemoteInputKind {
    fn from(k: FfiRemoteInputKind) -> Self {
        match k {
            FfiRemoteInputKind::Unspecified => Self::Unspecified,
            FfiRemoteInputKind::TouchDown => Self::TouchDown,
            FfiRemoteInputKind::TouchMove => Self::TouchMove,
            FfiRemoteInputKind::TouchUp => Self::TouchUp,
            FfiRemoteInputKind::Scroll => Self::Scroll,
            FfiRemoteInputKind::KeyBack => Self::KeyBack,
            FfiRemoteInputKind::KeyHome => Self::KeyHome,
            FfiRemoteInputKind::KeyRecents => Self::KeyRecents,
            FfiRemoteInputKind::TextCommit => Self::TextCommit,
        }
    }
}

/// Remote input event sent from desktop viewer to Android (`RemoteInputEvent`).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiRemoteInputEvent {
    pub kind: FfiRemoteInputKind,
    pub x: f32,
    pub y: f32,
    pub scroll_dy: f32,
    pub pointer_id: i32,
    pub text: String,
}

impl From<RemoteInputEvent> for FfiRemoteInputEvent {
    fn from(e: RemoteInputEvent) -> Self {
        let kind = RemoteInputKind::try_from(e.kind).unwrap_or(RemoteInputKind::Unspecified);
        Self {
            kind: kind.into(),
            x: e.x,
            y: e.y,
            scroll_dy: e.scroll_dy,
            pointer_id: e.pointer_id,
            text: e.text,
        }
    }
}

impl From<FfiRemoteInputEvent> for RemoteInputEvent {
    fn from(e: FfiRemoteInputEvent) -> Self {
        let kind: RemoteInputKind = e.kind.into();
        Self {
            kind: kind as i32,
            x: e.x,
            y: e.y,
            scroll_dy: e.scroll_dy,
            pointer_id: e.pointer_id,
            text: e.text,
        }
    }
}

/// Foreign callback listener invoked in FIFO order on incoming RustyLink events.
#[uniffi::export(callback_interface)]
pub trait SyncEventCallback: Send + Sync {
    /// Invoked when an incoming or newly paired peer session becomes active.
    fn on_peer_connected(&self, peer: FfiPeerInfo);

    /// Invoked when a remote peer forwards a notification.
    fn on_notification(&self, peer_id: String, notification: FfiNotification);

    /// Invoked when a remote peer sends an inline notification reply.
    fn on_notification_reply(&self, peer_id: String, reply: FfiNotificationReply);

    /// Invoked when a non-duplicate clipboard payload passes the loop guard.
    fn on_clipboard(&self, peer_id: String, clipboard: FfiClipboardPayload);

    /// Invoked when a peer reports battery, charging, or network status.
    fn on_device_status(&self, peer_id: String, status: FfiDeviceStatus);

    /// Invoked when an incoming file transfer completes and passes SHA-256 verification.
    fn on_file_received(&self, peer_id: String, file: FfiReceivedFile);

    /// Invoked with throttled progress updates for outgoing and incoming file transfers.
    fn on_transfer_progress(&self, peer_id: String, progress: FfiTransferProgress);

    /// Invoked when a remote peer publishes its current media playback state.
    fn on_media_state(&self, peer_id: String, state: FfiMediaState);

    /// Invoked when a remote peer sends a media control command.
    fn on_media_control(&self, peer_id: String, control: FfiMediaControl);

    /// Invoked when the desktop advertises its allowlisted quick-action tiles.
    fn on_quick_action_list(&self, peer_id: String, actions: Vec<FfiQuickActionItem>);

    /// Invoked when the desktop reports the result of a quick-action request.
    fn on_quick_action_result(&self, peer_id: String, result: FfiQuickActionResult);

    /// Invoked when a remote peer sends a screen-mirroring control message.
    fn on_mirror_control(&self, peer_id: String, control: FfiMirrorControl);

    /// Invoked when a remote peer sends a screen-mirroring remote input event.
    fn on_remote_input(&self, peer_id: String, event: FfiRemoteInputEvent);

    /// Invoked when an incoming `0x04` audio stream delivers a frame.
    fn on_audio_frame(&self, peer_id: String, frame: FfiAudioFrame);

    /// Invoked when a peer asks the desktop to open an http(s) URL.
    fn on_open_url(&self, peer_id: String, request: FfiOpenUrl);

    /// Invoked when a peer starts or stops the Find My Phone ringer.
    fn on_find_my_phone(&self, peer_id: String, request: FfiFindMyPhone);

    /// Invoked when a background daemon task encounters a non-fatal transport/accept error.
    fn on_error(&self, reason: String);
}

enum CallbackEvent {
    PeerConnected(FfiPeerInfo),
    Notification {
        peer_id: String,
        notification: FfiNotification,
    },
    NotificationReply {
        peer_id: String,
        reply: FfiNotificationReply,
    },
    Clipboard {
        peer_id: String,
        clipboard: FfiClipboardPayload,
    },
    DeviceStatus {
        peer_id: String,
        status: FfiDeviceStatus,
    },
    FileReceived {
        peer_id: String,
        file: FfiReceivedFile,
    },
    TransferProgress {
        peer_id: String,
        progress: FfiTransferProgress,
    },
    MediaState {
        peer_id: String,
        state: FfiMediaState,
    },
    MediaControl {
        peer_id: String,
        control: FfiMediaControl,
    },
    QuickActionList {
        peer_id: String,
        actions: Vec<FfiQuickActionItem>,
    },
    QuickActionResult {
        peer_id: String,
        result: FfiQuickActionResult,
    },
    MirrorControl {
        peer_id: String,
        control: FfiMirrorControl,
    },
    RemoteInput {
        peer_id: String,
        event: FfiRemoteInputEvent,
    },
    AudioFrame {
        peer_id: String,
        frame: FfiAudioFrame,
    },
    OpenUrl {
        peer_id: String,
        request: FfiOpenUrl,
    },
    FindMyPhone {
        peer_id: String,
        request: FfiFindMyPhone,
    },
    Error(String),
    Shutdown,
}

struct FfiBridgePlugin {
    cb_tx: mpsc::Sender<CallbackEvent>,
}

#[async_trait]
impl SyncPlugin for FfiBridgePlugin {
    fn name(&self) -> &'static str {
        "sync-ffi-bridge"
    }

    async fn on_device_status(&self, peer_id: &str, status: DeviceStatus) -> Result<(), SyncError> {
        let _ = self.cb_tx.send(CallbackEvent::DeviceStatus {
            peer_id: peer_id.to_string(),
            status: status.into(),
        });
        Ok(())
    }

    async fn on_notification(
        &self,
        peer_id: &str,
        notification: Notification,
    ) -> Result<(), SyncError> {
        let _ = self.cb_tx.send(CallbackEvent::Notification {
            peer_id: peer_id.to_string(),
            notification: notification.into(),
        });
        Ok(())
    }

    async fn on_notification_reply(
        &self,
        peer_id: &str,
        reply: NotificationReply,
    ) -> Result<(), SyncError> {
        let _ = self.cb_tx.send(CallbackEvent::NotificationReply {
            peer_id: peer_id.to_string(),
            reply: reply.into(),
        });
        Ok(())
    }

    async fn on_clipboard(
        &self,
        peer_id: &str,
        clipboard: ClipboardPayload,
    ) -> Result<(), SyncError> {
        let _ = self.cb_tx.send(CallbackEvent::Clipboard {
            peer_id: peer_id.to_string(),
            clipboard: clipboard.into(),
        });
        Ok(())
    }

    async fn on_file_received(
        &self,
        peer_id: &str,
        transfer: CompletedFileTransfer,
    ) -> Result<(), SyncError> {
        let _ = self.cb_tx.send(CallbackEvent::FileReceived {
            peer_id: peer_id.to_string(),
            file: transfer.into(),
        });
        Ok(())
    }

    async fn on_transfer_progress(
        &self,
        peer_id: &str,
        progress: FileTransferProgress,
    ) -> Result<(), SyncError> {
        let _ = self.cb_tx.send(CallbackEvent::TransferProgress {
            peer_id: peer_id.to_string(),
            progress: progress.into(),
        });
        Ok(())
    }

    async fn on_media_state(&self, peer_id: &str, state: MediaState) -> Result<(), SyncError> {
        let _ = self.cb_tx.send(CallbackEvent::MediaState {
            peer_id: peer_id.to_string(),
            state: state.into(),
        });
        Ok(())
    }

    async fn on_media_control(
        &self,
        peer_id: &str,
        control: MediaControl,
    ) -> Result<(), SyncError> {
        let _ = self.cb_tx.send(CallbackEvent::MediaControl {
            peer_id: peer_id.to_string(),
            control: control.into(),
        });
        Ok(())
    }

    async fn on_quick_action_list(
        &self,
        peer_id: &str,
        list: QuickActionList,
    ) -> Result<(), SyncError> {
        let _ = self.cb_tx.send(CallbackEvent::QuickActionList {
            peer_id: peer_id.to_string(),
            actions: list.actions.into_iter().map(Into::into).collect(),
        });
        Ok(())
    }

    async fn on_quick_action_result(
        &self,
        peer_id: &str,
        result: QuickActionResult,
    ) -> Result<(), SyncError> {
        let _ = self.cb_tx.send(CallbackEvent::QuickActionResult {
            peer_id: peer_id.to_string(),
            result: result.into(),
        });
        Ok(())
    }

    async fn on_mirror_control(
        &self,
        peer_id: &str,
        control: MirrorControl,
    ) -> Result<(), SyncError> {
        let _ = self.cb_tx.send(CallbackEvent::MirrorControl {
            peer_id: peer_id.to_string(),
            control: control.into(),
        });
        Ok(())
    }

    async fn on_remote_input(
        &self,
        peer_id: &str,
        event: RemoteInputEvent,
    ) -> Result<(), SyncError> {
        let _ = self.cb_tx.send(CallbackEvent::RemoteInput {
            peer_id: peer_id.to_string(),
            event: event.into(),
        });
        Ok(())
    }

    async fn on_audio_frame(&self, peer_id: &str, frame: AudioFrame) -> Result<(), SyncError> {
        let _ = self.cb_tx.send(CallbackEvent::AudioFrame {
            peer_id: peer_id.to_string(),
            frame: frame.into(),
        });
        Ok(())
    }

    async fn on_open_url(&self, peer_id: &str, request: OpenUrl) -> Result<(), SyncError> {
        let _ = self.cb_tx.send(CallbackEvent::OpenUrl {
            peer_id: peer_id.to_string(),
            request: request.into(),
        });
        Ok(())
    }

    async fn on_find_my_phone(&self, peer_id: &str, request: FindMyPhone) -> Result<(), SyncError> {
        let _ = self.cb_tx.send(CallbackEvent::FindMyPhone {
            peer_id: peer_id.to_string(),
            request: request.into(),
        });
        Ok(())
    }
}

enum LifecycleState {
    Stopped,
    Starting,
    Running(Arc<DaemonState>),
}

struct DaemonState {
    handle: Handle,
    runtime: Mutex<Option<Runtime>>,
    node: Arc<SyncNode>,
    sessions: Arc<RwLock<HashMap<String, PeerSession>>>,
    video_queues: Mutex<HashMap<String, VideoSendQueue>>,
    audio_queues: Mutex<HashMap<String, AudioSendQueue>>,
    cb_tx: Mutex<Option<mpsc::Sender<CallbackEvent>>>,
    cb_thread: Mutex<Option<JoinHandle<()>>>,
    accept_task: Mutex<Option<TokioJoinHandle<()>>>,
}

impl DaemonState {
    fn shutdown(&self) {
        if let Ok(mut queues) = self.video_queues.lock() {
            for (_, q) in queues.drain() {
                q.close();
            }
        }
        if let Ok(mut queues) = self.audio_queues.lock() {
            for (_, q) in queues.drain() {
                q.close();
            }
        }
        if let Ok(mut task_guard) = self.accept_task.lock() {
            if let Some(task) = task_guard.take() {
                task.abort();
            }
        }

        let runtime = self
            .runtime
            .lock()
            .ok()
            .and_then(|mut rt_guard| rt_guard.take());

        if let Some(rt) = runtime {
            let sessions_to_close = run_on_handle(&self.handle, {
                let sessions = Arc::clone(&self.sessions);
                async move {
                    let mut guard = sessions.write().await;
                    Ok(guard.drain().map(|(_, s)| s).collect::<Vec<_>>())
                }
            });
            if let Ok(sessions) = sessions_to_close {
                for session in sessions {
                    session.close();
                }
            }

            self.node.close();
            shutdown_tokio_runtime(rt);
        } else {
            self.node.close();
        }

        if let Ok(mut tx_guard) = self.cb_tx.lock() {
            if let Some(tx) = tx_guard.take() {
                let _ = tx.send(CallbackEvent::Shutdown);
            }
        }
        if let Ok(mut thread_guard) = self.cb_thread.lock() {
            if let Some(handle) = thread_guard.take() {
                if std::thread::current().id() != handle.thread().id() {
                    let _ = handle.join();
                }
            }
        }
    }
}

impl Drop for DaemonState {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// UniFFI-exported RustyLink sync daemon managing the Tokio runtime, QUIC endpoint,
/// TOFU pairing, peer sessions, and callback dispatching.
#[derive(uniffi::Object)]
pub struct SyncDaemon {
    state: Mutex<LifecycleState>,
    staging_dir: Mutex<Option<PathBuf>>,
}

impl Default for SyncDaemon {
    fn default() -> Self {
        Self::new()
    }
}

#[uniffi::export]
impl SyncDaemon {
    /// Creates an idle `SyncDaemon` instance ready to be started via `start_daemon`.
    #[uniffi::constructor]
    pub fn new() -> Self {
        Self {
            state: Mutex::new(LifecycleState::Stopped),
            staging_dir: Mutex::new(None),
        }
    }

    /// Creates an idle daemon whose incoming transfers stage `.part` files in `staging_dir`.
    #[uniffi::constructor]
    pub fn with_staging_dir(staging_dir: String) -> Self {
        let path = staging_dir.trim();
        let staging_dir = if path.is_empty() {
            None
        } else {
            Some(PathBuf::from(path))
        };
        Self {
            state: Mutex::new(LifecycleState::Stopped),
            staging_dir: Mutex::new(staging_dir),
        }
    }

    /// Starts the QUIC node on `bind_addr`, registers `callback`, and begins accepting
    /// incoming authenticated peer sessions. Returns the bound socket address string.
    pub fn start_daemon(
        &self,
        device_id: String,
        device_name: String,
        bind_addr: String,
        callback: Box<dyn SyncEventCallback>,
    ) -> Result<String, FfiSyncError> {
        validate_non_empty("device_id", &device_id)?;
        validate_non_empty("device_name", &device_name)?;
        let addr: SocketAddr = bind_addr
            .parse()
            .map_err(|err| FfiSyncError::InvalidArgument {
                reason: format!("invalid bind_addr '{bind_addr}': {err}"),
            })?;

        {
            let mut guard = self.state.lock().map_err(|_| FfiSyncError::Closed)?;
            match *guard {
                LifecycleState::Stopped => {
                    *guard = LifecycleState::Starting;
                }
                LifecycleState::Starting | LifecycleState::Running(_) => {
                    return Err(FfiSyncError::AlreadyRunning);
                }
            }
        }

        let staging_dir = self.staging_dir.lock().ok().and_then(|guard| guard.clone());
        let start_result = self.start_inner(device_id, device_name, addr, callback, staging_dir);
        match start_result {
            Ok((daemon_state, bound_addr)) => {
                let mut guard = self.state.lock().map_err(|_| FfiSyncError::Closed)?;
                match *guard {
                    LifecycleState::Starting => {
                        *guard = LifecycleState::Running(daemon_state);
                        Ok(bound_addr)
                    }
                    LifecycleState::Stopped | LifecycleState::Running(_) => {
                        drop(guard);
                        daemon_state.shutdown();
                        Err(FfiSyncError::Closed)
                    }
                }
            }
            Err(err) => {
                if let Ok(mut guard) = self.state.lock() {
                    if matches!(*guard, LifecycleState::Starting) {
                        *guard = LifecycleState::Stopped;
                    }
                }
                Err(err)
            }
        }
    }

    /// Gracefully stops the daemon, closes peer connections, and shuts down background tasks.
    pub fn stop_daemon(&self) -> Result<(), FfiSyncError> {
        let state = {
            let mut guard = self.state.lock().map_err(|_| FfiSyncError::Closed)?;
            match std::mem::replace(&mut *guard, LifecycleState::Stopped) {
                LifecycleState::Running(state) => Some(state),
                LifecycleState::Starting | LifecycleState::Stopped => None,
            }
        };

        if let Some(state) = state {
            state.shutdown();
        }
        Ok(())
    }

    /// Returns `true` if the daemon is currently running.
    pub fn is_running(&self) -> bool {
        self.state
            .lock()
            .map(|guard| matches!(*guard, LifecycleState::Running(_)))
            .unwrap_or(false)
    }

    /// Returns the bound local socket address string (e.g. `"127.0.0.1:44330"`).
    pub fn local_addr(&self) -> Result<String, FfiSyncError> {
        let state = self.active_state()?;
        Ok(state.node.local_addr()?.to_string())
    }

    /// Returns this node's SHA-256 certificate fingerprint (`"sha256:<hex>"`).
    pub fn local_fingerprint(&self) -> Result<String, FfiSyncError> {
        let state = self.active_state()?;
        Ok(state.node.identity().fingerprint.clone())
    }

    /// Generates a TOFU QR pairing JSON payload. Call [`SyncDaemon::open_pairing_window`]
    /// explicitly before expecting an incoming TOFU connection.
    pub fn generate_tofu_qr(
        &self,
        lan_ip: String,
        one_time_pin: String,
    ) -> Result<String, FfiSyncError> {
        validate_non_empty("lan_ip", &lan_ip)?;
        validate_non_empty("one_time_pin", &one_time_pin)?;
        let state = self.active_state()?;
        let qr = state.node.generate_tofu_qr(lan_ip, one_time_pin)?;
        Ok(qr.to_qr_json()?)
    }

    /// Opens a time-boxed TOFU pairing window for `ttl_secs` seconds accepting `one_time_pin`.
    pub fn open_pairing_window(
        &self,
        ttl_secs: u64,
        one_time_pin: String,
    ) -> Result<(), FfiSyncError> {
        validate_non_empty("one_time_pin", &one_time_pin)?;
        let state = self.active_state()?;
        state
            .node
            .open_pairing_window(Duration::from_secs(ttl_secs), one_time_pin)?;
        Ok(())
    }

    /// Closes any active TOFU pairing window.
    pub fn close_pairing_window(&self) -> Result<(), FfiSyncError> {
        let state = self.active_state()?;
        state.node.close_pairing_window();
        Ok(())
    }

    /// Parses a TOFU QR JSON payload, pairs over mutual TLS, and registers the peer session.
    pub fn pair_with_qr(&self, qr_json: String) -> Result<FfiPeerInfo, FfiSyncError> {
        validate_non_empty("qr_json", &qr_json)?;
        let qr = TofuQrPayload::from_qr_json(&qr_json)?;

        self.run_with_state(|state| async move {
            let session = state.node.pair_and_connect(&qr).await?;
            let info = FfiPeerInfo::from(&session);
            register_session(&state.sessions, session).await;
            emit_callback(&state.cb_tx, CallbackEvent::PeerConnected(info.clone()));
            Ok(info)
        })
    }

    /// Returns metadata for all currently registered peer sessions.
    pub fn connected_peers(&self) -> Result<Vec<FfiPeerInfo>, FfiSyncError> {
        self.run_with_state(|state| async move {
            let guard = state.sessions.read().await;
            Ok(guard.values().map(FfiPeerInfo::from).collect())
        })
    }

    /// Sends a local file at `file_path` by streaming from disk in 64 KB chunks.
    pub fn send_file(
        &self,
        peer_device_id: String,
        transfer_id: String,
        file_path: String,
    ) -> Result<FfiFileAck, FfiSyncError> {
        validate_non_empty("transfer_id", &transfer_id)?;
        validate_non_empty("file_path", &file_path)?;

        let file_name = Path::new(&file_path)
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .ok_or_else(|| FfiSyncError::InvalidArgument {
                reason: format!("file_path '{file_path}' does not have a valid file name"),
            })?;

        self.run_with_session(&peer_device_id, |session| async move {
            let sent = session
                .send_file_from_path(&transfer_id, &file_name, &file_path)
                .await?;
            Ok(sent.ack.into())
        })
    }

    /// Streams a file from `file_path` over a `0x02` QUIC stream using disk I/O.
    pub fn send_file_from_path(
        &self,
        peer_device_id: String,
        transfer_id: String,
        file_path: String,
        file_name: String,
        mime_type: String,
    ) -> Result<FfiFileAck, FfiSyncError> {
        validate_non_empty("transfer_id", &transfer_id)?;
        validate_non_empty("file_path", &file_path)?;
        validate_non_empty("file_name", &file_name)?;
        let _ = mime_type;

        self.run_with_session(&peer_device_id, |session| async move {
            let sent = session
                .send_file_from_path(&transfer_id, &file_name, &file_path)
                .await?;
            Ok(sent.ack.into())
        })
    }

    /// Sends an in-memory byte buffer in 64 KB chunks over a `0x02` QUIC stream.
    pub fn send_file_bytes(
        &self,
        peer_device_id: String,
        transfer_id: String,
        file_name: String,
        data: Vec<u8>,
    ) -> Result<FfiFileAck, FfiSyncError> {
        validate_non_empty("transfer_id", &transfer_id)?;
        validate_non_empty("file_name", &file_name)?;

        self.run_with_session(&peer_device_id, |session| async move {
            let ack = session
                .send_file_bytes(&transfer_id, &file_name, &data)
                .await?;
            Ok(ack.into())
        })
    }

    /// Forwards a notification over the peer's control stream.
    pub fn send_notification(
        &self,
        peer_device_id: String,
        notification: FfiNotification,
    ) -> Result<(), FfiSyncError> {
        validate_non_empty(
            "notification.notification_id",
            &notification.notification_id,
        )?;

        self.run_with_session(&peer_device_id, |session| async move {
            session.send_notification(notification.into()).await?;
            Ok(())
        })
    }

    /// Sends an inline reply for `notification_id` over the peer's control stream.
    pub fn send_notification_reply(
        &self,
        peer_device_id: String,
        notification_id: String,
        reply_text: String,
    ) -> Result<(), FfiSyncError> {
        validate_non_empty("notification_id", &notification_id)?;

        self.run_with_session(&peer_device_id, |session| async move {
            session
                .send_notification_reply(NotificationReply {
                    notification_id,
                    reply_text,
                })
                .await?;
            Ok(())
        })
    }

    /// Sends a clipboard payload if it passes the SHA-256 loop guard.
    /// Returns `true` if transmitted or `false` if suppressed as a recent echo.
    pub fn send_clipboard(
        &self,
        peer_device_id: String,
        data: Vec<u8>,
        mime_type: String,
    ) -> Result<bool, FfiSyncError> {
        validate_non_empty("mime_type", &mime_type)?;

        self.run_with_session(&peer_device_id, |session| async move {
            Ok(session.send_clipboard(data, mime_type).await?)
        })
    }

    /// Sends a battery, charging, and network status snapshot to the peer.
    pub fn send_device_status(
        &self,
        peer_device_id: String,
        status: FfiDeviceStatus,
    ) -> Result<(), FfiSyncError> {
        self.run_with_session(&peer_device_id, |session| async move {
            session.send_device_status(status.into()).await?;
            Ok(())
        })
    }

    /// Publishes the phone's current media playback metadata to the peer.
    pub fn send_media_state(
        &self,
        peer_device_id: String,
        state: FfiMediaState,
    ) -> Result<(), FfiSyncError> {
        self.run_with_session(&peer_device_id, |session| async move {
            session.send_media_state(state.into()).await?;
            Ok(())
        })
    }

    /// Sends a media control command (including `AutoPauseCall` / `AutoResumeCall`) to the peer.
    pub fn send_media_control(
        &self,
        peer_device_id: String,
        control: FfiMediaControl,
    ) -> Result<(), FfiSyncError> {
        self.run_with_session(&peer_device_id, |session| async move {
            session.send_media_control(control.into()).await?;
            Ok(())
        })
    }

    /// Requests execution of an allowlisted desktop quick-action tile.
    pub fn send_quick_action_request(
        &self,
        peer_device_id: String,
        request: FfiQuickActionRequest,
    ) -> Result<(), FfiSyncError> {
        validate_non_empty("request.request_id", &request.request_id)?;
        validate_non_empty("request.action_id", &request.action_id)?;

        self.run_with_session(&peer_device_id, |session| async move {
            session.send_quick_action_request(request.into()).await?;
            Ok(())
        })
    }

    /// Sends a screen-mirroring control message (`StartMirror`, `StopMirror`, `RequestKeyframe`).
    pub fn send_mirror_control(
        &self,
        peer_device_id: String,
        control: FfiMirrorControl,
    ) -> Result<(), FfiSyncError> {
        self.run_with_session(&peer_device_id, |session| async move {
            session.send_mirror_control(control.into()).await?;
            Ok(())
        })
    }

    /// Validates and sends an `OpenUrl` request to the desktop peer.
    pub fn send_open_url(
        &self,
        peer_device_id: String,
        request: FfiOpenUrl,
    ) -> Result<(), FfiSyncError> {
        validate_non_empty("request.request_id", &request.request_id)?;
        self.run_with_session(&peer_device_id, |session| async move {
            session
                .send_open_url(OpenUrl {
                    request_id: request.request_id,
                    url: request.url,
                })
                .await?;
            Ok(())
        })
    }

    /// Sends a `FindMyPhone` start/stop request to the phone peer.
    pub fn send_find_my_phone(
        &self,
        peer_device_id: String,
        request: FfiFindMyPhone,
    ) -> Result<(), FfiSyncError> {
        validate_non_empty("request.request_id", &request.request_id)?;
        self.run_with_session(&peer_device_id, move |session| async move {
            session
                .send_find_my_phone(FindMyPhone {
                    request_id: request.request_id,
                    stop: request.stop,
                })
                .await?;
            Ok(())
        })
    }

    /// Opens an outgoing `0x03` QUIC video stream and bounded send queue for `peer_device_id`.
    pub fn start_video_stream(&self, peer_device_id: String) -> Result<(), FfiSyncError> {
        validate_non_empty("peer_device_id", &peer_device_id)?;
        let peer_key = peer_device_id.clone();
        let queue = self.run_with_session(&peer_device_id, |session| async move {
            session
                .start_video_stream()
                .await
                .map_err(FfiSyncError::from)
        })?;
        let state = self.active_state()?;
        let mut guard = state
            .video_queues
            .lock()
            .map_err(|_| FfiSyncError::Closed)?;
        if let Some(old) = guard.insert(peer_key, queue) {
            old.close();
        }
        Ok(())
    }

    /// Enqueues a single H.264 Annex-B video frame onto the active `0x03` stream for `peer_device_id`.
    #[allow(clippy::too_many_arguments)]
    pub fn push_video_frame(
        &self,
        peer_device_id: String,
        flags: u8,
        width: u16,
        height: u16,
        rotation_deg: u16,
        pts_us: u64,
        payload: Vec<u8>,
    ) -> Result<(), FfiSyncError> {
        validate_non_empty("peer_device_id", &peer_device_id)?;
        if payload.is_empty() {
            return Err(FfiSyncError::InvalidArgument {
                reason: "video frame payload must not be empty".to_string(),
            });
        }
        let state = self.active_state()?;
        let queue = {
            let guard = state
                .video_queues
                .lock()
                .map_err(|_| FfiSyncError::Closed)?;
            guard
                .get(&peer_device_id)
                .cloned()
                .ok_or_else(|| FfiSyncError::Protocol {
                    reason: format!("video stream not started for peer '{peer_device_id}'"),
                })?
        };
        queue.push(VideoFrame {
            codec: VIDEO_CODEC_H264,
            flags,
            rotation_deg,
            width,
            height,
            pts_us,
            payload,
        })?;
        Ok(())
    }

    /// Closes the active outgoing `0x03` video stream for `peer_device_id`.
    pub fn stop_video_stream(&self, peer_device_id: String) -> Result<(), FfiSyncError> {
        validate_non_empty("peer_device_id", &peer_device_id)?;
        let state = self.active_state()?;
        let mut guard = state
            .video_queues
            .lock()
            .map_err(|_| FfiSyncError::Closed)?;
        if let Some(queue) = guard.remove(&peer_device_id) {
            queue.close();
        }
        Ok(())
    }

    /// Opens an outgoing `0x04` QUIC audio stream backed by a bounded queue for `peer_device_id`.
    pub fn start_audio_stream(&self, peer_device_id: String) -> Result<(), FfiSyncError> {
        validate_non_empty("peer_device_id", &peer_device_id)?;
        let peer_key = peer_device_id.clone();
        let sender = self.run_with_session(&peer_device_id, |session| async move {
            session
                .start_audio_stream()
                .await
                .map_err(FfiSyncError::from)
        })?;
        let state = self.active_state()?;
        let mut guard = state
            .audio_queues
            .lock()
            .map_err(|_| FfiSyncError::Closed)?;
        if let Some(old) = guard.insert(peer_key, sender) {
            old.close();
        }
        Ok(())
    }

    /// Enqueues a 20 ms PCM or raw Opus frame onto the active `0x04` stream.
    #[allow(clippy::too_many_arguments)]
    pub fn push_audio_frame(
        &self,
        peer_device_id: String,
        codec: FfiAudioCodec,
        channels: u8,
        sample_rate: u32,
        pts_us: u64,
        payload: Vec<u8>,
    ) -> Result<(), FfiSyncError> {
        validate_non_empty("peer_device_id", &peer_device_id)?;
        if payload.is_empty() || payload.len() > MAX_AUDIO_FRAME_BYTES {
            return Err(FfiSyncError::InvalidArgument {
                reason: format!("audio payload must be 1..={MAX_AUDIO_FRAME_BYTES} bytes"),
            });
        }
        let frame = AudioFrame {
            codec: codec.codec_id(),
            channels,
            sample_rate,
            pts_us,
            payload,
        };
        frame.encode_packet()?;
        let state = self.active_state()?;
        let sender = {
            let guard = state
                .audio_queues
                .lock()
                .map_err(|_| FfiSyncError::Closed)?;
            guard
                .get(&peer_device_id)
                .cloned()
                .ok_or_else(|| FfiSyncError::Protocol {
                    reason: format!("audio stream not started for peer '{peer_device_id}'"),
                })?
        };
        sender.push(frame)?;
        Ok(())
    }

    /// Closes the active outgoing `0x04` audio stream for `peer_device_id`.
    pub fn stop_audio_stream(&self, peer_device_id: String) -> Result<(), FfiSyncError> {
        validate_non_empty("peer_device_id", &peer_device_id)?;
        let state = self.active_state()?;
        let mut guard = state
            .audio_queues
            .lock()
            .map_err(|_| FfiSyncError::Closed)?;
        if let Some(sender) = guard.remove(&peer_device_id) {
            sender.close();
        }
        Ok(())
    }

    /// Closes and removes a single connected peer session.
    pub fn disconnect_peer(&self, peer_device_id: String) -> Result<(), FfiSyncError> {
        validate_non_empty("peer_device_id", &peer_device_id)?;
        let _ = self.stop_video_stream(peer_device_id.clone());
        let _ = self.stop_audio_stream(peer_device_id.clone());
        self.run_with_state(|state| async move {
            let mut guard = state.sessions.write().await;
            let session = guard
                .remove(&peer_device_id)
                .ok_or(FfiSyncError::PeerNotConnected {
                    peer_id: peer_device_id,
                })?;
            session.close();
            Ok(())
        })
    }
}

impl SyncDaemon {
    fn active_state(&self) -> Result<Arc<DaemonState>, FfiSyncError> {
        let guard = self.state.lock().map_err(|_| FfiSyncError::Closed)?;
        match &*guard {
            LifecycleState::Running(state) => Ok(Arc::clone(state)),
            LifecycleState::Starting | LifecycleState::Stopped => Err(FfiSyncError::NotStarted),
        }
    }

    fn run_with_state<F, Fut, T>(&self, build: F) -> Result<T, FfiSyncError>
    where
        F: FnOnce(Arc<DaemonState>) -> Fut,
        Fut: std::future::Future<Output = Result<T, FfiSyncError>> + Send + 'static,
        T: Send + 'static,
    {
        let state = self.active_state()?;
        let handle = state.handle.clone();
        run_on_handle(&handle, build(state))
    }

    fn run_with_session<F, Fut, T>(&self, peer_device_id: &str, build: F) -> Result<T, FfiSyncError>
    where
        F: FnOnce(PeerSession) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<T, FfiSyncError>> + Send + 'static,
        T: Send + 'static,
    {
        validate_non_empty("peer_device_id", peer_device_id)?;
        let peer_id = peer_device_id.to_string();
        self.run_with_state(move |state| async move {
            let session = lookup_session(&state.sessions, &peer_id).await?;
            build(session).await
        })
    }

    fn start_inner(
        &self,
        device_id: String,
        device_name: String,
        bind_addr: SocketAddr,
        callback: Box<dyn SyncEventCallback>,
        staging_dir: Option<PathBuf>,
    ) -> Result<(Arc<DaemonState>, String), FfiSyncError> {
        let runtime = RuntimeBuilder::new_multi_thread()
            .worker_threads(2)
            .thread_name("rustylink-ffi")
            .enable_all()
            .build()?;
        let handle = runtime.handle().clone();

        let (cb_tx, cb_rx) = mpsc::channel::<CallbackEvent>();
        let cb_thread = spawn_callback_dispatcher(cb_rx, callback)?;

        let bind_res = run_on_handle(&handle, {
            let cb_tx = cb_tx.clone();
            async move {
                let identity = DeviceIdentity::generate(device_id, device_name)?;
                let plugins = PluginRegistry::new();
                plugins.register(Arc::new(FfiBridgePlugin { cb_tx })).await;
                let node = match staging_dir {
                    Some(dir) => {
                        SyncNode::bind_with_staging_dir(bind_addr, identity, plugins, dir).await?
                    }
                    None => SyncNode::bind(bind_addr, identity, plugins).await?,
                };
                let local_addr = node.local_addr()?.to_string();
                Ok((Arc::new(node), local_addr))
            }
        });

        let (node, bound_addr) = match bind_res {
            Ok(pair) => pair,
            Err(err) => {
                drop(cb_tx);
                let _ = cb_thread.join();
                shutdown_tokio_runtime(runtime);
                return Err(err);
            }
        };

        let sessions = Arc::new(RwLock::new(HashMap::new()));
        let accept_task = handle.spawn(run_accept_loop(
            Arc::clone(&node),
            Arc::clone(&sessions),
            cb_tx.clone(),
        ));

        let daemon_state = Arc::new(DaemonState {
            handle,
            runtime: Mutex::new(Some(runtime)),
            node,
            sessions,
            video_queues: Mutex::new(HashMap::new()),
            audio_queues: Mutex::new(HashMap::new()),
            cb_tx: Mutex::new(Some(cb_tx)),
            cb_thread: Mutex::new(Some(cb_thread)),
            accept_task: Mutex::new(Some(accept_task)),
        });

        Ok((daemon_state, bound_addr))
    }
}

#[cfg(unix)]
#[uniffi::export]
impl SyncDaemon {
    /// Streams a file from an owned Unix file descriptor (`fd`) over a `0x02` stream.
    ///
    /// The caller must detach the descriptor (for example Android
    /// `ParcelFileDescriptor.detachFd()`). Rust takes ownership and closes it on
    /// all success and error paths.
    pub fn send_file_from_fd(
        &self,
        peer_device_id: String,
        transfer_id: String,
        fd: i32,
        file_name: String,
        mime_type: String,
        total_bytes: u64,
    ) -> Result<FfiFileAck, FfiSyncError> {
        use std::os::fd::FromRawFd;

        validate_non_empty("transfer_id", &transfer_id)?;
        validate_non_empty("file_name", &file_name)?;
        let _ = mime_type;

        let file = unsafe { std::fs::File::from_raw_fd(fd) };
        self.run_with_session(&peer_device_id, move |session| async move {
            let sent = session
                .send_file_from_std_file(&transfer_id, &file_name, file, Some(total_bytes))
                .await?;
            Ok(sent.ack.into())
        })
    }
}

async fn run_accept_loop(
    node: Arc<SyncNode>,
    sessions: Arc<RwLock<HashMap<String, PeerSession>>>,
    cb_tx: mpsc::Sender<CallbackEvent>,
) {
    loop {
        match node.accept_session().await {
            Ok(session) => {
                let info = FfiPeerInfo::from(&session);
                register_session(&sessions, session).await;
                let _ = cb_tx.send(CallbackEvent::PeerConnected(info));
            }
            Err(SyncError::Closed) => break,
            Err(err) => {
                warn!("incoming session accept error: {err}");
                let _ = cb_tx.send(CallbackEvent::Error(err.to_string()));
            }
        }
    }
}

async fn register_session(
    sessions: &Arc<RwLock<HashMap<String, PeerSession>>>,
    session: PeerSession,
) {
    let peer_id = session.peer_device_id.clone();
    let previous = {
        let mut guard = sessions.write().await;
        guard.insert(peer_id, session)
    };
    if let Some(old) = previous {
        old.close();
    }
}

async fn lookup_session(
    sessions: &Arc<RwLock<HashMap<String, PeerSession>>>,
    peer_id: &str,
) -> Result<PeerSession, FfiSyncError> {
    let guard = sessions.read().await;
    guard
        .get(peer_id)
        .cloned()
        .ok_or_else(|| FfiSyncError::PeerNotConnected {
            peer_id: peer_id.to_string(),
        })
}

fn emit_callback(tx: &Mutex<Option<mpsc::Sender<CallbackEvent>>>, event: CallbackEvent) {
    if let Ok(guard) = tx.lock() {
        if let Some(sender) = guard.as_ref() {
            let _ = sender.send(event);
        }
    }
}

fn spawn_callback_dispatcher(
    rx: mpsc::Receiver<CallbackEvent>,
    callback: Box<dyn SyncEventCallback>,
) -> Result<JoinHandle<()>, FfiSyncError> {
    std::thread::Builder::new()
        .name("rustylink-cb".to_string())
        .spawn(move || {
            while let Ok(event) = rx.recv() {
                if matches!(event, CallbackEvent::Shutdown) {
                    break;
                }
                let result = catch_unwind(AssertUnwindSafe(|| match event {
                    CallbackEvent::PeerConnected(peer) => callback.on_peer_connected(peer),
                    CallbackEvent::Notification {
                        peer_id,
                        notification,
                    } => callback.on_notification(peer_id, notification),
                    CallbackEvent::NotificationReply { peer_id, reply } => {
                        callback.on_notification_reply(peer_id, reply);
                    }
                    CallbackEvent::Clipboard { peer_id, clipboard } => {
                        callback.on_clipboard(peer_id, clipboard);
                    }
                    CallbackEvent::DeviceStatus { peer_id, status } => {
                        callback.on_device_status(peer_id, status);
                    }
                    CallbackEvent::FileReceived { peer_id, file } => {
                        callback.on_file_received(peer_id, file);
                    }
                    CallbackEvent::TransferProgress { peer_id, progress } => {
                        callback.on_transfer_progress(peer_id, progress);
                    }
                    CallbackEvent::MediaState { peer_id, state } => {
                        callback.on_media_state(peer_id, state);
                    }
                    CallbackEvent::MediaControl { peer_id, control } => {
                        callback.on_media_control(peer_id, control);
                    }
                    CallbackEvent::QuickActionList { peer_id, actions } => {
                        callback.on_quick_action_list(peer_id, actions);
                    }
                    CallbackEvent::QuickActionResult { peer_id, result } => {
                        callback.on_quick_action_result(peer_id, result);
                    }
                    CallbackEvent::MirrorControl { peer_id, control } => {
                        callback.on_mirror_control(peer_id, control);
                    }
                    CallbackEvent::RemoteInput { peer_id, event } => {
                        callback.on_remote_input(peer_id, event);
                    }
                    CallbackEvent::AudioFrame { peer_id, frame } => {
                        callback.on_audio_frame(peer_id, frame);
                    }
                    CallbackEvent::OpenUrl { peer_id, request } => {
                        callback.on_open_url(peer_id, request);
                    }
                    CallbackEvent::FindMyPhone { peer_id, request } => {
                        callback.on_find_my_phone(peer_id, request);
                    }
                    CallbackEvent::Error(reason) => callback.on_error(reason),
                    CallbackEvent::Shutdown => {}
                }));
                if result.is_err() {
                    error!("foreign SyncEventCallback panicked; event dropped");
                }
            }
        })
        .map_err(FfiSyncError::from)
}

fn run_on_handle<F, T>(handle: &Handle, fut: F) -> Result<T, FfiSyncError>
where
    F: std::future::Future<Output = Result<T, FfiSyncError>> + Send + 'static,
    T: Send + 'static,
{
    if Handle::try_current().is_ok() {
        let (tx, rx) = mpsc::sync_channel(1);
        handle.spawn(async move {
            let _ = tx.send(fut.await);
        });
        rx.recv().map_err(|_| FfiSyncError::Closed)?
    } else {
        handle.block_on(fut)
    }
}

fn shutdown_tokio_runtime(runtime: Runtime) {
    if Handle::try_current().is_ok() {
        runtime.shutdown_background();
    } else {
        runtime.shutdown_timeout(Duration::from_secs(2));
    }
}

fn validate_non_empty(field: &str, value: &str) -> Result<(), FfiSyncError> {
    if value.trim().is_empty() {
        return Err(FfiSyncError::InvalidArgument {
            reason: format!("{field} must not be empty"),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[derive(Default)]
    struct TestEvents {
        peers: Mutex<Vec<FfiPeerInfo>>,
        notifications: Mutex<Vec<(String, FfiNotification)>>,
        replies: Mutex<Vec<(String, FfiNotificationReply)>>,
        clipboards: Mutex<Vec<(String, FfiClipboardPayload)>>,
        statuses: Mutex<Vec<(String, FfiDeviceStatus)>>,
        files: Mutex<Vec<(String, FfiReceivedFile)>>,
        progress: Mutex<Vec<(String, FfiTransferProgress)>>,
        media_states: Mutex<Vec<(String, FfiMediaState)>>,
        media_controls: Mutex<Vec<(String, FfiMediaControl)>>,
        quick_action_lists: Mutex<Vec<(String, Vec<FfiQuickActionItem>)>>,
        quick_action_results: Mutex<Vec<(String, FfiQuickActionResult)>>,
        mirror_controls: Mutex<Vec<(String, FfiMirrorControl)>>,
        remote_inputs: Mutex<Vec<(String, FfiRemoteInputEvent)>>,
        audio_frames: Mutex<Vec<(String, FfiAudioFrame)>>,
        open_urls: Mutex<Vec<(String, FfiOpenUrl)>>,
        find_my_phones: Mutex<Vec<(String, FfiFindMyPhone)>>,
        errors: Mutex<Vec<String>>,
        notify_count: AtomicUsize,
    }

    struct RecordingCallback {
        events: Arc<TestEvents>,
    }

    impl SyncEventCallback for RecordingCallback {
        fn on_peer_connected(&self, peer: FfiPeerInfo) {
            if let Ok(mut guard) = self.events.peers.lock() {
                guard.push(peer);
            }
        }

        fn on_notification(&self, peer_id: String, notification: FfiNotification) {
            if let Ok(mut guard) = self.events.notifications.lock() {
                guard.push((peer_id, notification));
            }
            self.events.notify_count.fetch_add(1, Ordering::SeqCst);
        }

        fn on_notification_reply(&self, peer_id: String, reply: FfiNotificationReply) {
            if let Ok(mut guard) = self.events.replies.lock() {
                guard.push((peer_id, reply));
            }
        }

        fn on_clipboard(&self, peer_id: String, clipboard: FfiClipboardPayload) {
            if let Ok(mut guard) = self.events.clipboards.lock() {
                guard.push((peer_id, clipboard));
            }
        }

        fn on_device_status(&self, peer_id: String, status: FfiDeviceStatus) {
            if let Ok(mut guard) = self.events.statuses.lock() {
                guard.push((peer_id, status));
            }
        }

        fn on_file_received(&self, peer_id: String, file: FfiReceivedFile) {
            if let Ok(mut guard) = self.events.files.lock() {
                guard.push((peer_id, file));
            }
        }

        fn on_transfer_progress(&self, peer_id: String, progress: FfiTransferProgress) {
            if let Ok(mut guard) = self.events.progress.lock() {
                guard.push((peer_id, progress));
            }
        }

        fn on_media_state(&self, peer_id: String, state: FfiMediaState) {
            if let Ok(mut guard) = self.events.media_states.lock() {
                guard.push((peer_id, state));
            }
        }

        fn on_media_control(&self, peer_id: String, control: FfiMediaControl) {
            if let Ok(mut guard) = self.events.media_controls.lock() {
                guard.push((peer_id, control));
            }
        }

        fn on_quick_action_list(&self, peer_id: String, actions: Vec<FfiQuickActionItem>) {
            if let Ok(mut guard) = self.events.quick_action_lists.lock() {
                guard.push((peer_id, actions));
            }
        }

        fn on_quick_action_result(&self, peer_id: String, result: FfiQuickActionResult) {
            if let Ok(mut guard) = self.events.quick_action_results.lock() {
                guard.push((peer_id, result));
            }
        }

        fn on_mirror_control(&self, peer_id: String, control: FfiMirrorControl) {
            if let Ok(mut guard) = self.events.mirror_controls.lock() {
                guard.push((peer_id, control));
            }
        }

        fn on_remote_input(&self, peer_id: String, event: FfiRemoteInputEvent) {
            if let Ok(mut guard) = self.events.remote_inputs.lock() {
                guard.push((peer_id, event));
            }
        }

        fn on_audio_frame(&self, peer_id: String, frame: FfiAudioFrame) {
            if let Ok(mut guard) = self.events.audio_frames.lock() {
                guard.push((peer_id, frame));
            }
        }

        fn on_open_url(&self, peer_id: String, request: FfiOpenUrl) {
            if let Ok(mut guard) = self.events.open_urls.lock() {
                guard.push((peer_id, request));
            }
        }

        fn on_find_my_phone(&self, peer_id: String, request: FfiFindMyPhone) {
            if let Ok(mut guard) = self.events.find_my_phones.lock() {
                guard.push((peer_id, request));
            }
        }

        fn on_error(&self, reason: String) {
            if let Ok(mut guard) = self.events.errors.lock() {
                guard.push(reason);
            }
        }
    }

    fn wait_until(timeout: Duration, predicate: impl Fn() -> bool) -> bool {
        let start = std::time::Instant::now();
        while start.elapsed() < timeout {
            if predicate() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        predicate()
    }

    #[test]
    fn core_version_is_non_empty() {
        assert_eq!(core_version(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn returns_typed_errors_without_panicking() {
        let daemon = SyncDaemon::new();
        assert!(!daemon.is_running());

        assert!(matches!(
            daemon.pair_with_qr("{}".to_string()),
            Err(FfiSyncError::Serialization { .. })
        ));
        assert!(matches!(
            daemon.pair_with_qr(
                r#"{"v":2,"device_id":"d1","device_name":"PC","lan_ip":"127.0.0.1","port":4433,"cert_fingerprint":"sha256:00","one_time_pin":"123456"}"#.to_string()
            ),
            Err(FfiSyncError::Pairing { .. })
        ));
        assert!(matches!(daemon.local_addr(), Err(FfiSyncError::NotStarted)));
        assert!(matches!(
            daemon.send_notification_reply(
                "peer-1".to_string(),
                "n-1".to_string(),
                "hi".to_string()
            ),
            Err(FfiSyncError::NotStarted)
        ));
        assert!(matches!(
            daemon.start_daemon(
                "".to_string(),
                "Phone".to_string(),
                "127.0.0.1:0".to_string(),
                Box::new(RecordingCallback {
                    events: Arc::new(TestEvents::default()),
                }),
            ),
            Err(FfiSyncError::InvalidArgument { .. })
        ));
        assert!(matches!(
            daemon.start_daemon(
                "phone-1".to_string(),
                "Phone".to_string(),
                "not-a-socket-addr".to_string(),
                Box::new(RecordingCallback {
                    events: Arc::new(TestEvents::default()),
                }),
            ),
            Err(FfiSyncError::InvalidArgument { .. })
        ));
        // Idempotent stop when already stopped
        daemon.stop_daemon().expect("stop_daemon is idempotent");
    }

    #[test]
    fn loopback_daemon_pairing_callbacks_file_and_reply_round_trip() {
        let pc_events = Arc::new(TestEvents::default());
        let phone_events = Arc::new(TestEvents::default());

        let staging_seq = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let staging_dir = std::env::temp_dir().join(format!(
            "rustylink-ffi-staging-{}-{staging_seq}",
            std::process::id()
        ));
        let pc = SyncDaemon::with_staging_dir(staging_dir.to_string_lossy().into_owned());
        let phone = SyncDaemon::new();

        let pc_addr = pc
            .start_daemon(
                "pc-host".to_string(),
                "Workstation".to_string(),
                "127.0.0.1:0".to_string(),
                Box::new(RecordingCallback {
                    events: Arc::clone(&pc_events),
                }),
            )
            .expect("pc start_daemon");
        assert!(!pc_addr.is_empty());
        assert!(pc.is_running());

        let phone_addr = phone
            .start_daemon(
                "android-phone".to_string(),
                "Pixel".to_string(),
                "127.0.0.1:0".to_string(),
                Box::new(RecordingCallback {
                    events: Arc::clone(&phone_events),
                }),
            )
            .expect("phone start_daemon");
        assert!(!phone_addr.is_empty());

        // Reject double start cleanly
        assert!(matches!(
            phone.start_daemon(
                "android-phone".to_string(),
                "Pixel".to_string(),
                "127.0.0.1:0".to_string(),
                Box::new(RecordingCallback {
                    events: Arc::clone(&phone_events),
                }),
            ),
            Err(FfiSyncError::AlreadyRunning)
        ));

        let qr_json = pc
            .generate_tofu_qr("127.0.0.1".to_string(), "654321".to_string())
            .expect("generate_tofu_qr");
        pc.open_pairing_window(120, "654321".to_string())
            .expect("open_pairing_window");
        let paired_pc = phone.pair_with_qr(qr_json).expect("pair_with_qr");
        assert_eq!(paired_pc.device_id, "pc-host");
        assert_eq!(paired_pc.device_name, "Workstation");

        assert!(
            wait_until(Duration::from_secs(5), || {
                pc_events
                    .peers
                    .lock()
                    .map(|p| p.iter().any(|info| info.device_id == "android-phone"))
                    .unwrap_or(false)
            }),
            "pc callback should observe connected phone"
        );

        // Phone forwards notification + device status + clipboard to PC
        phone
            .send_notification(
                "pc-host".to_string(),
                FfiNotification {
                    notification_id: "notif-1".to_string(),
                    app_package: "org.rustylink.chat".to_string(),
                    app_name: "Chat".to_string(),
                    title: "Alice".to_string(),
                    body: "Ping".to_string(),
                    can_reply: true,
                    app_icon_png: vec![1, 2, 3],
                },
            )
            .expect("send_notification");

        phone
            .send_device_status(
                "pc-host".to_string(),
                FfiDeviceStatus {
                    battery_percent: 91,
                    is_charging: true,
                    network_type: "wifi".to_string(),
                },
            )
            .expect("send_device_status");

        let sent_clip = phone
            .send_clipboard(
                "pc-host".to_string(),
                b"hello from ffi".to_vec(),
                "text/plain".to_string(),
            )
            .expect("send_clipboard");
        assert!(sent_clip);

        // PC sends notification reply back to phone
        pc.send_notification_reply(
            "android-phone".to_string(),
            "notif-1".to_string(),
            "Got it!".to_string(),
        )
        .expect("send_notification_reply");

        // Send a temporary file from phone to PC via send_file
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_path = std::env::temp_dir().join(format!("rustylink_ffi_test_{unique}.bin"));
        let file_payload = vec![42u8; 130_000];
        std::fs::write(&temp_path, &file_payload).expect("write temp file");

        let ack = phone
            .send_file(
                "pc-host".to_string(),
                "xfer-1".to_string(),
                temp_path.to_string_lossy().into_owned(),
            )
            .expect("send_file");
        let _ = std::fs::remove_file(&temp_path);

        assert!(ack.accepted);
        assert_eq!(ack.next_offset, file_payload.len() as u64);

        assert!(
            wait_until(Duration::from_secs(5), || {
                let has_notif = pc_events.notifications.lock().is_ok_and(|v| v.len() == 1);
                let has_status = pc_events.statuses.lock().is_ok_and(|v| v.len() == 1);
                let has_clip = pc_events.clipboards.lock().is_ok_and(|v| v.len() == 1);
                let has_file = pc_events.files.lock().is_ok_and(|v| v.len() == 1);
                let has_reply = phone_events.replies.lock().is_ok_and(|v| v.len() == 1);
                has_notif && has_status && has_clip && has_file && has_reply
            }),
            "expected all Tier 1 callback events to arrive"
        );

        let pc_clips = pc_events.clipboards.lock().expect("lock clips");
        assert_eq!(pc_clips[0].1.data, b"hello from ffi");
        drop(pc_clips);

        // Echo loop check on PC side: re-sending received clipboard is suppressed
        let echoed = pc
            .send_clipboard(
                "android-phone".to_string(),
                b"hello from ffi".to_vec(),
                "text/plain".to_string(),
            )
            .expect("echo check");
        assert!(!echoed);

        let pc_files = pc_events.files.lock().expect("lock files");
        assert_eq!(pc_files[0].1.transfer_id, "xfer-1");
        assert_eq!(pc_files[0].1.total_size, file_payload.len() as u64);
        assert_eq!(
            pc_files[0].1.file_path,
            staging_dir
                .join("xfer-1.part")
                .to_string_lossy()
                .into_owned()
        );
        assert_eq!(
            std::fs::read(&pc_files[0].1.file_path).expect("read staged file"),
            file_payload
        );
        let _ = std::fs::remove_file(&pc_files[0].1.file_path);
        drop(pc_files);
        assert!(
            wait_until(Duration::from_secs(5), || {
                phone_events.progress.lock().is_ok_and(|events| {
                    events.iter().any(|(_, p)| {
                        p.transfer_id == "xfer-1"
                            && p.direction == FfiTransferDirection::Send
                            && p.status == FfiTransferStatus::Completed
                            && p.bytes_transferred == file_payload.len() as u64
                    })
                })
            }),
            "expected throttled outgoing progress completion"
        );

        let phone_replies = phone_events.replies.lock().expect("lock replies");
        assert_eq!(phone_replies[0].1.notification_id, "notif-1");
        assert_eq!(phone_replies[0].1.reply_text, "Got it!");
        drop(phone_replies);

        // Missing peer produces typed PeerNotConnected error
        assert!(matches!(
            phone.send_notification_reply(
                "missing-peer".to_string(),
                "n-1".to_string(),
                "test".to_string()
            ),
            Err(FfiSyncError::PeerNotConnected { .. })
        ));

        // Verify connected_peers, local_fingerprint, send_file_bytes, and disconnect_peer
        assert!(pc
            .local_fingerprint()
            .expect("pc fingerprint")
            .starts_with("sha256:"));
        let peers = phone.connected_peers().expect("connected_peers");
        assert_eq!(peers.len(), 1);
        assert_eq!(peers[0].device_id, "pc-host");

        let bytes_ack = phone
            .send_file_bytes(
                "pc-host".to_string(),
                "xfer-bytes-2".to_string(),
                "note.txt".to_string(),
                b"in-memory transfer".to_vec(),
            )
            .expect("send_file_bytes");
        assert!(bytes_ack.accepted);
        assert!(
            wait_until(Duration::from_secs(5), || {
                pc_events.files.lock().is_ok_and(|v| v.len() == 2)
            }),
            "expected second file callback"
        );
        {
            let files = pc_events.files.lock().expect("lock files");
            assert_eq!(
                std::fs::read(&files[1].1.file_path).expect("read second staged file"),
                b"in-memory transfer"
            );
            let _ = std::fs::remove_file(&files[1].1.file_path);
        }
        let _ = std::fs::remove_dir_all(&staging_dir);

        phone
            .disconnect_peer("pc-host".to_string())
            .expect("disconnect_peer");
        assert!(phone.connected_peers().expect("empty peers").is_empty());

        phone.stop_daemon().expect("stop phone");
        pc.stop_daemon().expect("stop pc");
        assert!(!phone.is_running());
        assert!(!pc.is_running());
    }

    #[tokio::test]
    async fn safe_when_invoked_and_dropped_inside_tokio_runtime() {
        let daemon = SyncDaemon::new();
        let bound = daemon
            .start_daemon(
                "tokio-ctx".to_string(),
                "TokioCtx".to_string(),
                "127.0.0.1:0".to_string(),
                Box::new(RecordingCallback {
                    events: Arc::new(TestEvents::default()),
                }),
            )
            .expect("start inside tokio runtime");
        assert!(!bound.is_empty());
        assert!(daemon
            .connected_peers()
            .expect("connected_peers inside tokio")
            .is_empty());
        drop(daemon);
    }

    #[test]
    fn mirror_control_and_video_stream_ffi_round_trip() {
        let pc = SyncDaemon::new();
        let pc_events = Arc::new(TestEvents::default());
        let pc_addr = pc
            .start_daemon(
                "pc-mirror-ffi".to_string(),
                "PCMirror".to_string(),
                "127.0.0.1:0".to_string(),
                Box::new(RecordingCallback {
                    events: Arc::clone(&pc_events),
                }),
            )
            .expect("start pc");

        let phone = SyncDaemon::new();
        let phone_events = Arc::new(TestEvents::default());
        phone
            .start_daemon(
                "phone-mirror-ffi".to_string(),
                "PhoneMirror".to_string(),
                "127.0.0.1:0".to_string(),
                Box::new(RecordingCallback {
                    events: Arc::clone(&phone_events),
                }),
            )
            .expect("start phone");

        let _ = pc_addr;
        let qr_json = pc
            .generate_tofu_qr("127.0.0.1".to_string(), "842159".to_string())
            .expect("generate_tofu_qr");
        pc.open_pairing_window(30, "842159".to_string())
            .expect("open pairing");
        phone.pair_with_qr(qr_json).expect("pair");

        assert!(wait_until(Duration::from_secs(5), || {
            pc_events
                .peers
                .lock()
                .map(|p| p.iter().any(|info| info.device_id == "phone-mirror-ffi"))
                .unwrap_or(false)
        }));

        pc.send_mirror_control(
            "phone-mirror-ffi".to_string(),
            FfiMirrorControl {
                action: FfiMirrorAction::StartMirror,
                max_width: 720,
                target_fps: 60,
                bitrate_bps: 6_000_000,
                include_audio: true,
            },
        )
        .expect("send_mirror_control");

        assert!(wait_until(Duration::from_secs(5), || {
            phone_events.mirror_controls.lock().is_ok_and(|v| {
                v.len() == 1
                    && v[0].1.action == FfiMirrorAction::StartMirror
                    && v[0].1.include_audio
            })
        }));

        pc.send_find_my_phone(
            "phone-mirror-ffi".to_string(),
            FfiFindMyPhone {
                request_id: "ring-1".to_string(),
                stop: false,
            },
        )
        .expect("send_find_my_phone");
        assert!(wait_until(Duration::from_secs(5), || {
            phone_events
                .find_my_phones
                .lock()
                .is_ok_and(|v| v.len() == 1 && !v[0].1.stop)
        }));

        assert!(matches!(
            phone.send_open_url(
                "pc-mirror-ffi".to_string(),
                FfiOpenUrl {
                    request_id: "bad-url".to_string(),
                    url: "https://example.com/\"".to_string(),
                },
            ),
            Err(FfiSyncError::Protocol { .. })
        ));
        phone
            .send_open_url(
                "pc-mirror-ffi".to_string(),
                FfiOpenUrl {
                    request_id: "url-1".to_string(),
                    url: "https://example.com/rustylink".to_string(),
                },
            )
            .expect("send_open_url");
        assert!(wait_until(Duration::from_secs(5), || {
            pc_events
                .open_urls
                .lock()
                .is_ok_and(|v| v.len() == 1 && v[0].1.request_id == "url-1")
        }));

        phone
            .start_audio_stream("pc-mirror-ffi".to_string())
            .expect("start_audio_stream");
        phone
            .push_audio_frame(
                "pc-mirror-ffi".to_string(),
                FfiAudioCodec::PcmI16Le,
                2,
                48_000,
                20_000,
                vec![7u8; sync_core::PCM_20MS_STEREO_BYTES],
            )
            .expect("push_audio_frame");

        assert!(wait_until(Duration::from_secs(5), || {
            pc_events.audio_frames.lock().is_ok_and(|v| {
                v.len() == 1 && v[0].1.payload.len() == sync_core::PCM_20MS_STEREO_BYTES
            })
        }));
        phone
            .stop_audio_stream("pc-mirror-ffi".to_string())
            .expect("stop_audio_stream");

        phone
            .start_video_stream("pc-mirror-ffi".to_string())
            .expect("start_video_stream");
        phone
            .push_video_frame(
                "pc-mirror-ffi".to_string(),
                sync_core::VIDEO_FLAG_CONFIG,
                720,
                1600,
                0,
                0,
                vec![0, 0, 0, 1, 0x67, 0x42],
            )
            .expect("push_video_frame");
        phone
            .stop_video_stream("pc-mirror-ffi".to_string())
            .expect("stop_video_stream");

        phone.stop_daemon().expect("stop phone");
        pc.stop_daemon().expect("stop pc");
    }
}
