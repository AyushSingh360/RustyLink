//! Clipboard loop guard preventing infinite echo storms across synced peers.

use crate::pairing::sha256_hex;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use sync_proto::v1::ClipboardPayload;

/// Default debounce window for ignoring duplicate or echoed clipboard hashes.
pub const DEFAULT_CLIPBOARD_DEBOUNCE: Duration = Duration::from_secs(3);

/// Maximum number of recent hashes retained to bound memory.
pub const MAX_RECENT_HASHES: usize = 256;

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

    fn lock_state(&self) -> std::sync::MutexGuard<'_, GuardState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn within_debounce(&self, now: Instant, seen_at: Instant) -> bool {
        !self.debounce.is_zero() && now.saturating_duration_since(seen_at) < self.debounce
    }

    /// Evaluates an incoming remote [`ClipboardPayload`].
    ///
    /// Returns `true` if the payload is new (not seen within the debounce window)
    /// and updates the stored `last_received_sha256`. Returns `false` if it is a
    /// duplicate/echoed hash or fails integrity matching.
    ///
    /// Enforces a non-empty `source_device_id`, requires a non-empty `sha256`, and
    /// verifies the computed SHA-256 of the payload matches `payload.sha256` before
    /// accepting or recording it.
    pub fn accept_incoming(&self, payload: &ClipboardPayload) -> bool {
        if payload.source_device_id.trim().is_empty() || payload.sha256.is_empty() {
            return false;
        }
        let computed = sha256_hex(&payload.data);
        if !computed.eq_ignore_ascii_case(&payload.sha256) {
            return false;
        }
        let digest = computed;

        let now = Instant::now();
        let mut guard = self.lock_state();
        prune_expired(&mut guard.recent_hashes, now, self.debounce);

        if let Some((last_hash, last_at)) = &guard.last_received_sha256 {
            if !self.within_debounce(now, *last_at) {
                guard.last_received_sha256 = None;
            } else if *last_hash == digest {
                return false;
            }
        }

        if let Some(seen_at) = guard.recent_hashes.get(&digest) {
            if self.within_debounce(now, *seen_at) {
                return false;
            }
        }

        insert_recent(&mut guard.recent_hashes, digest.clone(), now);
        guard.last_received_sha256 = Some((digest, now));
        true
    }

    /// Evaluates a local clipboard change before broadcasting to peers.
    ///
    /// Returns `Some(sha256_hex)` if the content should be broadcast, or `None`
    /// if it matches a recently received remote payload (preventing echo loops).
    ///
    /// Checks `recent_hashes` (not only `last_received_sha256`) and bounds the
    /// retained hash set by pruning expired entries and capping at
    /// [`MAX_RECENT_HASHES`].
    pub fn prepare_outgoing(&self, data: &[u8]) -> Option<String> {
        let digest = sha256_hex(data);
        let now = Instant::now();
        let mut guard = self.lock_state();
        prune_expired(&mut guard.recent_hashes, now, self.debounce);

        if let Some(seen_at) = guard.recent_hashes.get(&digest) {
            if self.within_debounce(now, *seen_at) {
                return None;
            }
        }

        if let Some((last_hash, last_at)) = &guard.last_received_sha256 {
            if !self.within_debounce(now, *last_at) {
                guard.last_received_sha256 = None;
            } else if *last_hash == digest {
                return None;
            }
        }

        insert_recent(&mut guard.recent_hashes, digest.clone(), now);
        guard.last_received_sha256 = Some((digest.clone(), now));
        Some(digest)
    }

    /// Returns the most recently accepted clipboard SHA-256 hex digest, if any.
    pub fn last_received_sha256(&self) -> Option<String> {
        let guard = self.lock_state();
        guard.last_received_sha256.as_ref().map(|(h, _)| h.clone())
    }

    /// Returns the number of hashes currently retained (for tests/introspection).
    pub fn recent_hash_count(&self) -> usize {
        self.lock_state().recent_hashes.len()
    }
}

fn prune_expired(map: &mut HashMap<String, Instant>, now: Instant, window: Duration) {
    if window.is_zero() {
        map.clear();
    } else {
        map.retain(|_, seen_at| now.saturating_duration_since(*seen_at) < window);
    }
}

/// Inserts `digest` while keeping the map at or below [`MAX_RECENT_HASHES`]
/// entries by evicting the oldest entry when necessary.
fn insert_recent(map: &mut HashMap<String, Instant>, digest: String, now: Instant) {
    if map.len() >= MAX_RECENT_HASHES && !map.contains_key(&digest) {
        if let Some(oldest_key) = map.iter().min_by_key(|(_, at)| *at).map(|(k, _)| k.clone()) {
            map.remove(&oldest_key);
        }
    }
    map.insert(digest, now);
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

    #[test]
    fn prepare_outgoing_checks_recent_hashes_not_only_last() {
        let guard = ClipboardGuard::new(Duration::from_secs(5));
        let a = b"payload a".to_vec();
        let b = b"payload b".to_vec();
        let pa = ClipboardPayload {
            source_device_id: "phone-1".to_string(),
            sha256: sha256_hex(&a),
            mime_type: "text/plain".to_string(),
            data: a.clone(),
        };
        let pb = ClipboardPayload {
            source_device_id: "phone-1".to_string(),
            sha256: sha256_hex(&b),
            mime_type: "text/plain".to_string(),
            data: b.clone(),
        };

        assert!(guard.accept_incoming(&pa));
        assert!(guard.accept_incoming(&pb));
        assert!(
            guard.prepare_outgoing(&a).is_none(),
            "a must be suppressed via recent_hashes"
        );
    }

    #[test]
    fn bounds_recent_hashes_to_max() {
        let guard = ClipboardGuard::new(Duration::from_secs(5));
        for i in 0..(MAX_RECENT_HASHES + 50) {
            let data = format!("payload {i}").into_bytes();
            let payload = ClipboardPayload {
                source_device_id: "phone-1".to_string(),
                sha256: sha256_hex(&data),
                mime_type: "text/plain".to_string(),
                data,
            };
            assert!(guard.accept_incoming(&payload));
        }
        assert!(
            guard.recent_hash_count() <= MAX_RECENT_HASHES,
            "recent_hashes must be capped at {MAX_RECENT_HASHES}"
        );
    }

    #[test]
    fn rejects_empty_source_device_id() {
        let guard = ClipboardGuard::new(Duration::from_secs(5));
        let payload = ClipboardPayload {
            source_device_id: String::new(),
            sha256: sha256_hex(b"data"),
            mime_type: "text/plain".to_string(),
            data: b"data".to_vec(),
        };
        assert!(!guard.accept_incoming(&payload));
    }

    #[test]
    fn rejects_empty_sha256() {
        let guard = ClipboardGuard::new(Duration::from_secs(5));
        let payload = ClipboardPayload {
            source_device_id: "phone-1".to_string(),
            sha256: String::new(),
            mime_type: "text/plain".to_string(),
            data: b"data".to_vec(),
        };
        assert!(!guard.accept_incoming(&payload));
    }

    #[test]
    fn rejects_sha256_mismatch() {
        let guard = ClipboardGuard::new(Duration::from_secs(5));
        let payload = ClipboardPayload {
            source_device_id: "phone-1".to_string(),
            sha256: "0000000000000000000000000000000000000000000000000000000000000000".to_string(),
            mime_type: "text/plain".to_string(),
            data: b"data".to_vec(),
        };
        assert!(!guard.accept_incoming(&payload));
    }

    #[test]
    fn uppercase_sha256_still_suppresses_lowercase_outgoing() {
        let guard = ClipboardGuard::new(Duration::from_secs(5));
        let data = b"case test".to_vec();
        let payload = ClipboardPayload {
            source_device_id: "phone-1".to_string(),
            sha256: sha256_hex(&data).to_ascii_uppercase(),
            mime_type: "text/plain".to_string(),
            data: data.clone(),
        };
        assert!(guard.accept_incoming(&payload));
        assert!(guard.prepare_outgoing(&data).is_none());
    }

    #[test]
    fn zero_debounce_does_not_suppress() {
        let guard = ClipboardGuard::new(Duration::ZERO);
        let data = b"zero debounce".to_vec();
        let payload = ClipboardPayload {
            source_device_id: "phone-1".to_string(),
            sha256: sha256_hex(&data),
            mime_type: "text/plain".to_string(),
            data: data.clone(),
        };
        assert!(guard.accept_incoming(&payload));
        assert!(guard.accept_incoming(&payload));
        assert!(guard.prepare_outgoing(&data).is_some());
    }
}
