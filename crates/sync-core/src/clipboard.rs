//! Clipboard loop guard preventing infinite echo storms across synced peers.

use crate::pairing::sha256_hex;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use sync_proto::v1::ClipboardPayload;

/// Default debounce window for ignoring duplicate or echoed clipboard hashes.
pub const DEFAULT_CLIPBOARD_DEBOUNCE: Duration = Duration::from_secs(3);

/// Tracks recently seen clipboard SHA-256 digests within a debounce window.
#[derive(Debug)]
pub struct ClipboardGuard {
    debounce: Duration,
    state: Mutex<GuardState>,
}

#[derive(Debug, Default)]
struct GuardState {
    last_received_sha256: Option<(String, Instant)>,
    recent_hashes: HashMap<String, Instant>,
}

impl Default for ClipboardGuard {
    fn default() -> Self {
        Self::new(DEFAULT_CLIPBOARD_DEBOUNCE)
    }
}

impl ClipboardGuard {
    /// Creates a new `ClipboardGuard` with the given debounce duration.
    pub fn new(debounce: Duration) -> Self {
        Self {
            debounce,
            state: Mutex::new(GuardState::default()),
        }
    }

    /// Evaluates an incoming remote [`ClipboardPayload`].
    ///
    /// Returns `true` if the payload is new (not seen within the debounce window)
    /// and updates the stored `last_received_sha256`. Returns `false` if it is a
    /// duplicate/echoed hash or fails integrity matching.
    pub fn accept_incoming(&self, payload: &ClipboardPayload) -> bool {
        let computed = sha256_hex(&payload.data);
        if !payload.sha256.is_empty() && !payload.sha256.eq_ignore_ascii_case(&computed) {
            return false;
        }
        let digest = computed;

        let now = Instant::now();
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        prune_expired(&mut guard.recent_hashes, now, self.debounce);

        if let Some((last_hash, last_at)) = &guard.last_received_sha256 {
            if *last_hash == digest && now.saturating_duration_since(*last_at) <= self.debounce {
                return false;
            }
        }

        if let Some(seen_at) = guard.recent_hashes.get(&digest) {
            if now.saturating_duration_since(*seen_at) <= self.debounce {
                return false;
            }
        }

        guard.last_received_sha256 = Some((digest.clone(), now));
        guard.recent_hashes.insert(digest, now);
        true
    }

    /// Evaluates a local clipboard change before broadcasting to peers.
    ///
    /// Returns `Some(sha256_hex)` if the content should be broadcast, or `None`
    /// if it matches a recently received remote payload (preventing echo loops).
    pub fn prepare_outgoing(&self, data: &[u8]) -> Option<String> {
        let digest = sha256_hex(data);
        let now = Instant::now();
        let mut guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        prune_expired(&mut guard.recent_hashes, now, self.debounce);

        if let Some((last_hash, last_at)) = &guard.last_received_sha256 {
            if *last_hash == digest && now.saturating_duration_since(*last_at) <= self.debounce {
                return None;
            }
        }

        guard.recent_hashes.insert(digest.clone(), now);
        Some(digest)
    }

    /// Returns the most recently accepted clipboard SHA-256 hex digest, if any.
    pub fn last_received_sha256(&self) -> Option<String> {
        let guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.last_received_sha256.as_ref().map(|(h, _)| h.clone())
    }
}

fn prune_expired(map: &mut HashMap<String, Instant>, now: Instant, window: Duration) {
    map.retain(|_, seen_at| now.saturating_duration_since(*seen_at) <= window);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_duplicate_incoming_and_local_echo_within_debounce() {
        let guard = ClipboardGuard::new(Duration::from_secs(5));
        let data = b"copied secret text".to_vec();
        let hash = sha256_hex(&data);
        let payload = ClipboardPayload {
            source_device_id: "phone-1".to_string(),
            sha256: hash,
            mime_type: "text/plain".to_string(),
            data: data.clone(),
        };

        assert!(guard.accept_incoming(&payload));
        assert!(!guard.accept_incoming(&payload));
        assert!(guard.prepare_outgoing(&data).is_none());
    }

    #[test]
    fn accepts_distinct_payload_after_first() {
        let guard = ClipboardGuard::new(Duration::from_secs(5));
        let first = ClipboardPayload {
            source_device_id: "phone-1".to_string(),
            sha256: sha256_hex(b"one"),
            mime_type: "text/plain".to_string(),
            data: b"one".to_vec(),
        };
        let second = ClipboardPayload {
            source_device_id: "phone-1".to_string(),
            sha256: sha256_hex(b"two"),
            mime_type: "text/plain".to_string(),
            data: b"two".to_vec(),
        };

        assert!(guard.accept_incoming(&first));
        assert!(guard.accept_incoming(&second));
    }
}
