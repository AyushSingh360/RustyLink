//! Pure-Rust networking, discovery, TOFU pairing, and Tier 1 sync plugins for RustyLink.

pub mod clipboard;
pub mod discovery;
pub mod error;
pub mod framing;
pub mod open_url;
pub mod pairing;
pub mod plugin;
pub mod stream_audio;
pub mod stream_video;
pub mod transfer;
pub mod transport;

pub use clipboard::{ClipboardGuard, DEFAULT_CLIPBOARD_DEBOUNCE};
pub use discovery::{DiscoveredPeer, MdnsDiscovery, MDNS_SERVICE_TYPE};
pub use error::SyncError;
pub use framing::StreamType;
pub use open_url::validate_open_url;
pub use pairing::{cert_fingerprint, sha256_hex, DeviceIdentity, TofuQrPayload, TrustedPeers};
pub use plugin::{
    CompletedFileTransfer, FileTransferDirection, FileTransferProgress, FileTransferStatus,
    PluginRegistry, SyncPlugin,
};
pub use stream_audio::{
    AudioFrame, AudioSendQueue, AUDIO_CODEC_OPUS, AUDIO_CODEC_PCM_I16_LE, AUDIO_FRAME_HEADER_BYTES,
    AUDIO_QUEUE_CAPACITY, DEFAULT_CHANNELS, DEFAULT_SAMPLE_RATE_HZ, MAX_AUDIO_FRAME_BYTES,
    PCM_20MS_STEREO_BYTES,
};
pub use stream_video::{
    VideoFrame, VideoSendQueue, MAX_VIDEO_FRAME_BYTES, VIDEO_CODEC_H264, VIDEO_FLAG_CONFIG,
    VIDEO_FLAG_KEYFRAME, VIDEO_FRAME_HEADER_BYTES, VIDEO_QUEUE_CAPACITY,
};
pub use sync_proto;
pub use transfer::{FileSendResult, FILE_CHUNK_SIZE};
pub use transport::{PeerSession, SyncNode};

/// RustyLink wire protocol version (`v1`).
pub const PROTOCOL_VERSION: u32 = 1;

/// Maximum permitted `MediaState.artwork_jpeg` payload size (128 KB).
pub const MAX_MEDIA_ARTWORK_BYTES: usize = 128 * 1024;
