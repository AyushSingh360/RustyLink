//! Modular `SyncPlugin` trait and plugin registry covering Tier 1 features.

use crate::error::SyncError;
use crate::stream_audio::AudioFrame;
use crate::stream_video::VideoFrame;
use async_trait::async_trait;
use std::sync::Arc;
use sync_proto::v1::{
    ClipboardPayload, DeviceStatus, FindMyPhone, MediaControl, MediaState, MirrorControl,
    Notification, NotificationReply, OpenUrl, QuickActionList, QuickActionRequest,
    QuickActionResult, RemoteInputEvent,
};
use tokio::sync::RwLock;

/// Completed and SHA-256-verified file staged on disk from a `0x02` file transfer stream.
///
/// The receiver leaves the verified `.part` file in place and hands its path to
/// the platform callback, which owns moving or copying it into final storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletedFileTransfer {
    pub transfer_id: String,
    pub file_name: String,
    pub sha256: String,
    pub file_path: std::path::PathBuf,
    pub total_size: u64,
}

/// Direction of a file transfer progress event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileTransferDirection {
    Send,
    Receive,
}

/// Lifecycle status carried by a file transfer progress event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileTransferStatus {
    Transferring,
    Completed,
    Failed,
}

/// Progress update for an active outgoing or incoming file transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileTransferProgress {
    pub transfer_id: String,
    pub file_name: String,
    pub total_size: u64,
    pub bytes_transferred: u64,
    pub sha256: String,
    pub direction: FileTransferDirection,
    pub status: FileTransferStatus,
}

/// Modular feature plugin interface for Tier 1 sync domains.
///
/// Each feature (Clipboard, Notifications, Files, DeviceStatus) can implement
/// this trait and register with a [`SyncNode`](crate::transport::SyncNode).
#[async_trait]
pub trait SyncPlugin: Send + Sync {
    /// Human-readable unique plugin name.
    fn name(&self) -> &'static str;

    /// Invoked when a peer reports battery, charging, or network status.
    async fn on_device_status(
        &self,
        _peer_id: &str,
        _status: DeviceStatus,
    ) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked when a peer forwards a notification.
    async fn on_notification(
        &self,
        _peer_id: &str,
        _notification: Notification,
    ) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked when a peer sends an inline notification reply.
    async fn on_notification_reply(
        &self,
        _peer_id: &str,
        _reply: NotificationReply,
    ) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked when a non-duplicate clipboard payload passes the loop guard.
    async fn on_clipboard(
        &self,
        _peer_id: &str,
        _clipboard: ClipboardPayload,
    ) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked when a resumable file transfer completes and passes SHA-256 verification.
    async fn on_file_received(
        &self,
        _peer_id: &str,
        _transfer: CompletedFileTransfer,
    ) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked with throttled progress updates for outgoing and incoming file transfers.
    async fn on_transfer_progress(
        &self,
        _peer_id: &str,
        _progress: FileTransferProgress,
    ) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked when a peer publishes its current media playback metadata and app volumes.
    async fn on_media_state(&self, _peer_id: &str, _state: MediaState) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked when a peer sends a media control or auto-pause/resume command.
    async fn on_media_control(
        &self,
        _peer_id: &str,
        _control: MediaControl,
    ) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked when a peer advertises its allowlisted quick-action tiles.
    async fn on_quick_action_list(
        &self,
        _peer_id: &str,
        _list: QuickActionList,
    ) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked when a peer requests execution of an allowlisted quick action.
    async fn on_quick_action_request(
        &self,
        _peer_id: &str,
        _request: QuickActionRequest,
    ) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked when a peer reports the outcome of a quick-action request.
    async fn on_quick_action_result(
        &self,
        _peer_id: &str,
        _result: QuickActionResult,
    ) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked when a peer sends a `MirrorControl` command (`START_MIRROR`/`STOP_MIRROR`/`REQUEST_KEYFRAME`).
    async fn on_mirror_control(
        &self,
        _peer_id: &str,
        _control: MirrorControl,
    ) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked when an incoming `0x03` video stream delivers a decoded `VideoFrame`.
    async fn on_video_frame(&self, _peer_id: &str, _frame: VideoFrame) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked when an incoming `0x04` audio stream delivers a decoded `AudioFrame`.
    async fn on_audio_frame(&self, _peer_id: &str, _frame: AudioFrame) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked when a peer requests opening a validated http(s) URL in the browser.
    async fn on_open_url(&self, _peer_id: &str, _request: OpenUrl) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked when a peer starts or stops the Find My Phone ringer.
    async fn on_find_my_phone(
        &self,
        _peer_id: &str,
        _request: FindMyPhone,
    ) -> Result<(), SyncError> {
        Ok(())
    }

    /// Invoked when a peer sends a `RemoteInputEvent` (via datagram or control stream).
    async fn on_remote_input(
        &self,
        _peer_id: &str,
        _event: RemoteInputEvent,
    ) -> Result<(), SyncError> {
        Ok(())
    }
}

/// Thread-safe registry dispatching incoming Tier 1 events to registered plugins.
#[derive(Default, Clone)]
pub struct PluginRegistry {
    plugins: Arc<RwLock<Vec<Arc<dyn SyncPlugin>>>>,
}

impl PluginRegistry {
    /// Creates an empty plugin registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a [`SyncPlugin`].
    pub async fn register(&self, plugin: Arc<dyn SyncPlugin>) {
        let mut guard = self.plugins.write().await;
        guard.push(plugin);
    }

    /// Dispatches a `DeviceStatus` update to all registered plugins.
    pub async fn dispatch_device_status(
        &self,
        peer_id: &str,
        status: DeviceStatus,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin.on_device_status(peer_id, status.clone()).await?;
        }
        Ok(())
    }

    /// Dispatches a `Notification` to all registered plugins.
    pub async fn dispatch_notification(
        &self,
        peer_id: &str,
        notification: Notification,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin
                .on_notification(peer_id, notification.clone())
                .await?;
        }
        Ok(())
    }

    /// Dispatches a `NotificationReply` to all registered plugins.
    pub async fn dispatch_notification_reply(
        &self,
        peer_id: &str,
        reply: NotificationReply,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin.on_notification_reply(peer_id, reply.clone()).await?;
        }
        Ok(())
    }

    /// Dispatches a validated `ClipboardPayload` to all registered plugins.
    pub async fn dispatch_clipboard(
        &self,
        peer_id: &str,
        clipboard: ClipboardPayload,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin.on_clipboard(peer_id, clipboard.clone()).await?;
        }
        Ok(())
    }

    /// Dispatches a verified `CompletedFileTransfer` to all registered plugins.
    pub async fn dispatch_file_received(
        &self,
        peer_id: &str,
        transfer: CompletedFileTransfer,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin.on_file_received(peer_id, transfer.clone()).await?;
        }
        Ok(())
    }

    /// Dispatches a throttled file transfer progress update to all registered plugins.
    pub async fn dispatch_transfer_progress(
        &self,
        peer_id: &str,
        progress: FileTransferProgress,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin
                .on_transfer_progress(peer_id, progress.clone())
                .await?;
        }
        Ok(())
    }

    /// Dispatches a `MediaState` update to all registered plugins.
    pub async fn dispatch_media_state(
        &self,
        peer_id: &str,
        state: MediaState,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin.on_media_state(peer_id, state.clone()).await?;
        }
        Ok(())
    }

    /// Dispatches a `MediaControl` command to all registered plugins.
    pub async fn dispatch_media_control(
        &self,
        peer_id: &str,
        control: MediaControl,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin.on_media_control(peer_id, control.clone()).await?;
        }
        Ok(())
    }

    /// Dispatches a `QuickActionList` to all registered plugins.
    pub async fn dispatch_quick_action_list(
        &self,
        peer_id: &str,
        list: QuickActionList,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin.on_quick_action_list(peer_id, list.clone()).await?;
        }
        Ok(())
    }

    /// Dispatches a `QuickActionRequest` to all registered plugins.
    pub async fn dispatch_quick_action_request(
        &self,
        peer_id: &str,
        request: QuickActionRequest,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin
                .on_quick_action_request(peer_id, request.clone())
                .await?;
        }
        Ok(())
    }

    /// Dispatches a `QuickActionResult` to all registered plugins.
    pub async fn dispatch_quick_action_result(
        &self,
        peer_id: &str,
        result: QuickActionResult,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin
                .on_quick_action_result(peer_id, result.clone())
                .await?;
        }
        Ok(())
    }

    /// Dispatches a `MirrorControl` command to all registered plugins.
    pub async fn dispatch_mirror_control(
        &self,
        peer_id: &str,
        control: MirrorControl,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin.on_mirror_control(peer_id, control).await?;
        }
        Ok(())
    }

    /// Dispatches a `VideoFrame` received over stream `0x03` to all registered plugins.
    pub async fn dispatch_video_frame(
        &self,
        peer_id: &str,
        frame: VideoFrame,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin.on_video_frame(peer_id, frame.clone()).await?;
        }
        Ok(())
    }

    /// Dispatches an `AudioFrame` received over stream `0x04` to all registered plugins.
    pub async fn dispatch_audio_frame(
        &self,
        peer_id: &str,
        frame: AudioFrame,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin.on_audio_frame(peer_id, frame.clone()).await?;
        }
        Ok(())
    }

    /// Dispatches a validated `OpenUrl` request to all registered plugins.
    pub async fn dispatch_open_url(
        &self,
        peer_id: &str,
        request: OpenUrl,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin.on_open_url(peer_id, request.clone()).await?;
        }
        Ok(())
    }

    /// Dispatches a `FindMyPhone` request to all registered plugins.
    pub async fn dispatch_find_my_phone(
        &self,
        peer_id: &str,
        request: FindMyPhone,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin.on_find_my_phone(peer_id, request.clone()).await?;
        }
        Ok(())
    }

    /// Dispatches a `RemoteInputEvent` to all registered plugins.
    pub async fn dispatch_remote_input(
        &self,
        peer_id: &str,
        event: RemoteInputEvent,
    ) -> Result<(), SyncError> {
        let plugins = self.plugins.read().await.clone();
        for plugin in plugins {
            plugin.on_remote_input(peer_id, event.clone()).await?;
        }
        Ok(())
    }
}
