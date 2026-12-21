//! Pure-Rust networking, discovery, and E2EE pairing core for RustyLink.

pub use sync_proto;

/// Placeholder handle for the RustyLink sync daemon.
#[derive(Debug, Default)]
pub struct SyncCore;

impl SyncCore {
    /// Creates a new `SyncCore` instance.
    pub fn new() -> Self {
        Self
    }
}
