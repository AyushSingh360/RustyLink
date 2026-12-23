//! Pure-Rust networking, discovery, TOFU pairing, and Tier 1 sync plugins for RustyLink.

pub mod clipboard;
pub mod discovery;
pub mod error;
pub mod framing;
pub mod pairing;
pub mod plugin;
pub mod transfer;
pub mod transport;

pub use clipboard::{ClipboardGuard, DEFAULT_CLIPBOARD_DEBOUNCE};
pub use discovery::{DiscoveredPeer, MdnsDiscovery, MDNS_SERVICE_TYPE};
pub use error::SyncError;
pub use framing::StreamType;
pub use pairing::{cert_fingerprint, sha256_hex, DeviceIdentity, TofuQrPayload, TrustedPeers};
pub use plugin::{CompletedFileTransfer, PluginRegistry, SyncPlugin};
pub use sync_proto;
pub use transfer::FILE_CHUNK_SIZE;
pub use transport::{PeerSession, SyncNode};

/// RustyLink wire protocol version (`v1`).
pub const PROTOCOL_VERSION: u32 = 1;

/// Maximum permitted `MediaState.artwork_jpeg` payload size (128 KB).
pub const MAX_MEDIA_ARTWORK_BYTES: usize = 128 * 1024;
