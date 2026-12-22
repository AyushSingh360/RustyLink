//! Resumable 64 KB chunked file transfer over dedicated `0x02` QUIC streams.
//!
//! Incoming offers and chunks come from untrusted peers, so all state is
//! explicitly size-bounded and keyed by `(peer_device_id, transfer_id)` to
//! prevent cross-peer collisions and memory exhaustion.
//!
//! Note: Because [`CompletedFileTransfer`] carries an in-memory `Vec<u8>` buffer in
//! Tier 1 (`sync-core` / `sync-ffi` contract), `FileResumeStore` enforces strict
//! memory bounds (`TransferLimits`). Streaming multi-hundred-MB transfers directly
//! to disk `.part` temp files via `tokio::fs` is deferred to Wave 3/4 when
//! `CompletedFileTransfer` is extended to carry a file path.

use crate::error::SyncError;
use crate::framing::{now_millis, read_envelope, write_envelope, write_stream_type, StreamType};
use crate::pairing::sha256_hex;
use crate::plugin::CompletedFileTransfer;
use quinn::{RecvStream, SendStream};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use sync_proto::v1::{envelope, Envelope, FileAck, FileChunk, FileOffer};

/// Fixed 64 KB chunk size per `docs/PROTOCOL.md` and `PLAN.md`.
pub const FILE_CHUNK_SIZE: usize = 64 * 1024;

static NEXT_TRANSFER_MSG_ID: AtomicU64 = AtomicU64::new(1);

fn next_envelope(payload: envelope::Payload) -> Envelope {
    Envelope {
        message_id: NEXT_TRANSFER_MSG_ID.fetch_add(1, Ordering::Relaxed),
        timestamp_ms: now_millis(),
        payload: Some(payload),
    }
}

/// Safety bounds applied to inbound file transfers to bound memory from
/// untrusted peers. Defaults still comfortably allow the 50 MB loopback test.
#[derive(Debug, Clone, Copy)]
pub struct TransferLimits {
    /// Maximum declared `total_size` for a single file offer.
    pub max_file_size: u64,
    /// Maximum total bytes buffered across all active partial transfers.
    pub max_total_buffered_bytes: u64,
    /// Maximum number of concurrently active partial transfers.
    pub max_active_transfers: usize,
}

impl Default for TransferLimits {
    fn default() -> Self {
        Self {
            max_file_size: 100 * 1024 * 1024,            // 100 MB per file
            max_total_buffered_bytes: 200 * 1024 * 1024, // 200 MB aggregate
            max_active_transfers: 8,
        }
    }
}

/// Transfer key scoped by peer to prevent `transfer_id` collisions across peers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct TransferKey {
    peer_device_id: String,
    transfer_id: String,
}

/// Partial file state tracked across resumed `0x02` streams.
#[derive(Debug)]
struct PartialTransfer {
    file_name: String,
    transfer_id: String,
    total_size: u64,
    expected_sha256: String,
    buffer: Vec<u8>,
    in_flight: bool,
}

/// In-memory state guarded by a single synchronous lock so RAII drop guards
/// can clean up immediately without spawning detached tasks.
#[derive(Debug, Default)]
struct StoreState {
    limits: TransferLimits,
    partials: HashMap<TransferKey, PartialTransfer>,
}

/// Resumable receive tracker. All buffers are grown incrementally; no buffer is
/// ever pre-allocated from an untrusted peer's declared `total_size`.
#[derive(Debug, Default)]
pub struct FileResumeStore {
    state: Mutex<StoreState>,
}

impl FileResumeStore {
    /// Creates an empty resume tracker with safe default limits.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a resume tracker with custom limits.
    pub fn with_limits(limits: TransferLimits) -> Self {
        Self {
            state: Mutex::new(StoreState {
                limits,
                ..Default::default()
            }),
        }
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, StoreState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Returns the configured limits (for tests/introspection).
    pub async fn limits(&self) -> TransferLimits {
        self.lock_state().limits
    }

    /// Returns the number of active partial transfers (for tests/introspection).
    pub async fn active_transfer_count(&self) -> usize {
        self.lock_state().partials.len()
    }

    /// Returns total buffered bytes across active partial transfers (for tests/introspection).
    pub async fn total_buffered_bytes(&self) -> u64 {
        self.lock_state()
            .partials
            .values()
            .map(|p| p.buffer.len() as u64)
            .sum()
    }

    /// Initializes or retrieves an existing transfer buffer and returns the resume offset.
    ///
    /// No allocation is derived from `offer.total_size`; buffers start empty and
    /// grow only as chunks arrive, bounded by [`TransferLimits`].
    async fn prepare_receive(
        &self,
        peer_device_id: &str,
        offer: &FileOffer,
    ) -> Result<u64, SyncError> {
        validate_offer_metadata(offer)?;

        let mut guard = self.lock_state();
        let limits = guard.limits;
        if offer.total_size > limits.max_file_size {
            return Err(SyncError::FileTransfer(format!(
                "declared total_size {} exceeds max_file_size {}",
                offer.total_size, limits.max_file_size
            )));
        }

        let key = TransferKey {
            peer_device_id: peer_device_id.to_string(),
            transfer_id: offer.transfer_id.clone(),
        };

        if let Some(existing) = guard.partials.get_mut(&key) {
            if existing.in_flight {
                return Err(SyncError::FileTransfer(format!(
                    "transfer {} already has an active stream",
                    offer.transfer_id
                )));
            }
            if existing.total_size != offer.total_size
                || !existing.expected_sha256.eq_ignore_ascii_case(&offer.sha256)
                || existing.file_name != offer.file_name
            {
                return Err(SyncError::FileTransfer(format!(
                    "resume metadata mismatch for transfer {}",
                    offer.transfer_id
                )));
            }
            existing.in_flight = true;
            return Ok(existing.buffer.len() as u64);
        }

        if guard.partials.len() >= limits.max_active_transfers {
            return Err(SyncError::FileTransfer(
                "too many active file transfers".to_string(),
            ));
        }

        // Do NOT pre-allocate from offer.total_size; start empty and grow incrementally.
        guard.partials.insert(
            key,
            PartialTransfer {
                file_name: offer.file_name.clone(),
                transfer_id: offer.transfer_id.clone(),
                total_size: offer.total_size,
                expected_sha256: offer.sha256.clone(),
                buffer: Vec::new(),
                in_flight: true,
            },
        );
        Ok(0)
    }

    /// Appends a received chunk at the expected offset, validating ownership and bounds.
    async fn append_chunk(
        &self,
        peer_device_id: &str,
        chunk: &FileChunk,
    ) -> Result<u64, SyncError> {
        if chunk.data.is_empty() && !chunk.is_last {
            return Err(SyncError::FileTransfer(
                "empty non-final FileChunk is not permitted".to_string(),
            ));
        }

        let key = TransferKey {
            peer_device_id: peer_device_id.to_string(),
            transfer_id: chunk.transfer_id.clone(),
        };

        let mut guard = self.lock_state();
        let limits = guard.limits;

        let total_buffered: u64 = guard.partials.values().map(|p| p.buffer.len() as u64).sum();

        let partial = guard.partials.get_mut(&key).ok_or_else(|| {
            SyncError::FileTransfer(format!("unknown transfer_id {}", chunk.transfer_id))
        })?;

        if chunk.transfer_id != partial.transfer_id {
            return Err(SyncError::FileTransfer(format!(
                "chunk transfer_id {} does not match offer {}",
                chunk.transfer_id, partial.transfer_id
            )));
        }

        let current_len = partial.buffer.len() as u64;
        if chunk.offset != current_len {
            return Err(SyncError::FileTransfer(format!(
                "out-of-order chunk offset {} (expected {current_len})",
                chunk.offset
            )));
        }

        let chunk_end = chunk
            .offset
            .checked_add(chunk.data.len() as u64)
            .ok_or_else(|| SyncError::FileTransfer("chunk offset overflows u64".to_string()))?;
        if chunk_end > partial.total_size {
            return Err(SyncError::FileTransfer(format!(
                "chunk exceeds declared total_size {} ({chunk_end})",
                partial.total_size
            )));
        }

        let new_total = total_buffered
            .saturating_sub(current_len)
            .checked_add(chunk_end)
            .ok_or_else(|| SyncError::FileTransfer("buffered size overflow".to_string()))?;
        if new_total > limits.max_total_buffered_bytes {
            return Err(SyncError::FileTransfer(format!(
                "transfer would exceed max_total_buffered_bytes {}",
                limits.max_total_buffered_bytes
            )));
        }

        partial.buffer.extend_from_slice(&chunk.data);
        Ok(partial.buffer.len() as u64)
    }

    /// Removes and validates a completed transfer against its expected SHA-256.
    async fn finalize(
        &self,
        peer_device_id: &str,
        transfer_id: &str,
    ) -> Result<CompletedFileTransfer, SyncError> {
        let mut guard = self.lock_state();
        let key = TransferKey {
            peer_device_id: peer_device_id.to_string(),
            transfer_id: transfer_id.to_string(),
        };
        let partial = guard.partials.remove(&key).ok_or_else(|| {
            SyncError::FileTransfer(format!("missing transfer {transfer_id} on finalize"))
        })?;

        if partial.buffer.len() as u64 != partial.total_size {
            return Err(SyncError::FileTransfer(format!(
                "incomplete transfer {}: got {} of {} bytes",
                transfer_id,
                partial.buffer.len(),
                partial.total_size
            )));
        }

        let actual_sha256 = sha256_hex(&partial.buffer);
        if !actual_sha256.eq_ignore_ascii_case(&partial.expected_sha256) {
            return Err(SyncError::FileTransfer(format!(
                "SHA-256 mismatch for {}: expected {}, got {actual_sha256}",
                partial.file_name, partial.expected_sha256
            )));
        }

        Ok(CompletedFileTransfer {
            transfer_id: transfer_id.to_string(),
            file_name: partial.file_name,
            sha256: actual_sha256,
            data: partial.buffer,
        })
    }

    /// Aborts a partial transfer and releases its buffered memory immediately.
    pub async fn abort_receive(
        &self,
        peer_device_id: &str,
        transfer_id: &str,
    ) -> Result<(), SyncError> {
        if self.remove_partial_sync(peer_device_id, transfer_id) {
            Ok(())
        } else {
            Err(SyncError::FileTransfer(format!(
                "missing transfer {transfer_id} on abort"
            )))
        }
    }

    fn remove_partial_sync(&self, peer_device_id: &str, transfer_id: &str) -> bool {
        let mut guard = self.lock_state();
        let key = TransferKey {
            peer_device_id: peer_device_id.to_string(),
            transfer_id: transfer_id.to_string(),
        };
        guard.partials.remove(&key).is_some()
    }
}

/// RAII cleanup guard ensuring any errored, cancelled, or dropped receive stream
/// releases its partial buffer instead of leaking memory in `FileResumeStore`.
struct ReceiveGuard {
    store: Arc<FileResumeStore>,
    peer_device_id: String,
    transfer_id: String,
    committed: bool,
}

impl ReceiveGuard {
    fn new(store: Arc<FileResumeStore>, peer_device_id: &str, transfer_id: &str) -> Self {
        Self {
            store,
            peer_device_id: peer_device_id.to_string(),
            transfer_id: transfer_id.to_string(),
            committed: false,
        }
    }

    fn mark_committed(&mut self) {
        self.committed = true;
    }
}

impl Drop for ReceiveGuard {
    fn drop(&mut self) {
        if !self.committed {
            self.store
                .remove_partial_sync(&self.peer_device_id, &self.transfer_id);
        }
    }
}

fn validate_offer_metadata(offer: &FileOffer) -> Result<(), SyncError> {
    if offer.transfer_id.is_empty() || offer.file_name.is_empty() {
        return Err(SyncError::FileTransfer(
            "file offer missing transfer_id or file_name".to_string(),
        ));
    }
    if offer.file_name == "."
        || offer.file_name == ".."
        || offer
            .file_name
            .chars()
            .any(|c| c == '/' || c == '\\' || c == '\0')
    {
        return Err(SyncError::FileTransfer(format!(
            "invalid unsafe file_name '{}'",
            offer.file_name
        )));
    }
    if offer.sha256.len() != 64 || !offer.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(SyncError::FileTransfer(
            "file offer sha256 must be 64 hex characters".to_string(),
        ));
    }
    Ok(())
}

/// Sends a byte buffer over a dedicated `0x02` QUIC file transfer stream in 64 KB chunks,
/// honoring any resume offset returned by the peer's initial `FileAck`.
pub async fn send_file_stream(
    mut send: SendStream,
    mut recv: RecvStream,
    transfer_id: &str,
    file_name: &str,
    data: &[u8],
    requested_resume_offset: u64,
) -> Result<FileAck, SyncError> {
    write_stream_type(&mut send, StreamType::FileTransfer).await?;

    let sha256 = sha256_hex(data);
    let offer = FileOffer {
        transfer_id: transfer_id.to_string(),
        file_name: file_name.to_string(),
        total_size: data.len() as u64,
        sha256,
        resume_offset: requested_resume_offset,
    };
    write_envelope(
        &mut send,
        &next_envelope(envelope::Payload::FileOffer(offer)),
    )
    .await?;

    let ack_env = read_envelope(&mut recv).await?.ok_or_else(|| {
        SyncError::FileTransfer("peer closed stream before initial FileAck".into())
    })?;
    let initial_ack = match ack_env.payload {
        Some(envelope::Payload::FileAck(ack)) => ack,
        _ => {
            return Err(SyncError::FileTransfer(
                "expected FileAck in response to FileOffer".to_string(),
            ))
        }
    };

    if !initial_ack.accepted {
        return Err(SyncError::FileTransfer(format!(
            "file offer rejected: {}",
            initial_ack.error_message
        )));
    }

    let start_offset = usize::try_from(initial_ack.next_offset)
        .map_err(|_| SyncError::FileTransfer("resume offset overflows usize".to_string()))?;
    if start_offset > data.len() {
        return Err(SyncError::FileTransfer(format!(
            "peer requested invalid resume offset {start_offset} > {}",
            data.len()
        )));
    }

    let mut offset = start_offset;
    if offset == data.len() && data.is_empty() {
        let chunk = FileChunk {
            transfer_id: transfer_id.to_string(),
            offset: 0,
            data: Vec::new(),
            is_last: true,
        };
        write_envelope(
            &mut send,
            &next_envelope(envelope::Payload::FileChunk(chunk)),
        )
        .await?;
    } else {
        while offset < data.len() {
            let end = (offset + FILE_CHUNK_SIZE).min(data.len());
            let is_last = end == data.len();
            let chunk = FileChunk {
                transfer_id: transfer_id.to_string(),
                offset: offset as u64,
                data: data[offset..end].to_vec(),
                is_last,
            };
            write_envelope(
                &mut send,
                &next_envelope(envelope::Payload::FileChunk(chunk)),
            )
            .await?;
            offset = end;
        }
    }

    let _ = send.finish();

    let final_env = read_envelope(&mut recv)
        .await?
        .ok_or_else(|| SyncError::FileTransfer("peer closed stream before final FileAck".into()))?;
    let final_ack = match final_env.payload {
        Some(envelope::Payload::FileAck(ack)) => ack,
        _ => {
            return Err(SyncError::FileTransfer(
                "expected final FileAck after chunks".to_string(),
            ))
        }
    };

    if !final_ack.accepted {
        return Err(SyncError::FileTransfer(format!(
            "file verification failed on peer: {}",
            final_ack.error_message
        )));
    }

    Ok(final_ack)
}

/// Handles an incoming `0x02` file transfer stream after the stream type byte has been read.
pub async fn receive_file_stream(
    peer_device_id: &str,
    mut send: SendStream,
    mut recv: RecvStream,
    resume_store: Arc<FileResumeStore>,
) -> Result<CompletedFileTransfer, SyncError> {
    let offer_env = read_envelope(&mut recv)
        .await?
        .ok_or_else(|| SyncError::FileTransfer("stream closed before FileOffer".into()))?;
    let offer = match offer_env.payload {
        Some(envelope::Payload::FileOffer(o)) => o,
        _ => {
            return Err(SyncError::FileTransfer(
                "expected FileOffer as first message on file stream".to_string(),
            ))
        }
    };

    let resume_offset = match resume_store.prepare_receive(peer_device_id, &offer).await {
        Ok(off) => off,
        Err(err) => {
            let nack = FileAck {
                transfer_id: offer.transfer_id.clone(),
                accepted: false,
                next_offset: 0,
                error_message: err.to_string(),
            };
            let _ =
                write_envelope(&mut send, &next_envelope(envelope::Payload::FileAck(nack))).await;
            return Err(err);
        }
    };

    // RAII guard ensures any early return, stream error, or cancelled task
    // cleans up the partial buffer automatically.
    let mut guard = ReceiveGuard::new(
        Arc::clone(&resume_store),
        peer_device_id,
        &offer.transfer_id,
    );

    let initial_ack = FileAck {
        transfer_id: offer.transfer_id.clone(),
        accepted: true,
        next_offset: resume_offset,
        error_message: String::new(),
    };
    write_envelope(
        &mut send,
        &next_envelope(envelope::Payload::FileAck(initial_ack)),
    )
    .await?;

    while let Some(env) = read_envelope(&mut recv).await? {
        let chunk = match env.payload {
            Some(envelope::Payload::FileChunk(c)) => c,
            _ => {
                return Err(SyncError::FileTransfer(
                    "unexpected message on file transfer stream".to_string(),
                ));
            }
        };

        if chunk.transfer_id != offer.transfer_id {
            let nack = FileAck {
                transfer_id: offer.transfer_id.clone(),
                accepted: false,
                next_offset: 0,
                error_message: format!(
                    "chunk transfer_id {} does not match offer {}",
                    chunk.transfer_id, offer.transfer_id
                ),
            };
            let _ =
                write_envelope(&mut send, &next_envelope(envelope::Payload::FileAck(nack))).await;
            return Err(SyncError::FileTransfer(
                "chunk transfer_id mismatch".to_string(),
            ));
        }

        let next_offset = match resume_store.append_chunk(peer_device_id, &chunk).await {
            Ok(off) => off,
            Err(err) => {
                let nack = FileAck {
                    transfer_id: offer.transfer_id.clone(),
                    accepted: false,
                    next_offset: 0,
                    error_message: err.to_string(),
                };
                let _ = write_envelope(&mut send, &next_envelope(envelope::Payload::FileAck(nack)))
                    .await;
                return Err(err);
            }
        };

        if chunk.is_last || next_offset == offer.total_size {
            match resume_store
                .finalize(peer_device_id, &offer.transfer_id)
                .await
            {
                Ok(completed) => {
                    guard.mark_committed();
                    let final_ack = FileAck {
                        transfer_id: offer.transfer_id.clone(),
                        accepted: true,
                        next_offset,
                        error_message: String::new(),
                    };
                    write_envelope(
                        &mut send,
                        &next_envelope(envelope::Payload::FileAck(final_ack)),
                    )
                    .await?;
                    let _ = send.finish();
                    return Ok(completed);
                }
                Err(err) => {
                    let nack = FileAck {
                        transfer_id: offer.transfer_id.clone(),
                        accepted: false,
                        next_offset,
                        error_message: err.to_string(),
                    };
                    let _ =
                        write_envelope(&mut send, &next_envelope(envelope::Payload::FileAck(nack)))
                            .await;
                    return Err(err);
                }
            }
        }
    }

    Err(SyncError::FileTransfer(format!(
        "transfer {} ended before completion",
        offer.transfer_id
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_offer(transfer_id: &str, total_size: u64) -> FileOffer {
        FileOffer {
            transfer_id: transfer_id.to_string(),
            file_name: "x.bin".to_string(),
            total_size,
            sha256: sha256_hex(b"content"),
            resume_offset: 0,
        }
    }

    fn test_chunk(transfer_id: &str, offset: u64, data: Vec<u8>) -> FileChunk {
        FileChunk {
            transfer_id: transfer_id.to_string(),
            offset,
            data,
            is_last: false,
        }
    }

    #[tokio::test]
    async fn rejects_huge_total_size_without_allocating() {
        let store = FileResumeStore::new();
        let res = store
            .prepare_receive("peer-1", &test_offer("t1", u64::MAX))
            .await;
        assert!(res.is_err());
        assert_eq!(store.active_transfer_count().await, 0);
        assert_eq!(store.total_buffered_bytes().await, 0);
    }

    #[tokio::test]
    async fn rejects_unsafe_file_names_and_bad_sha256() {
        let store = FileResumeStore::new();
        let mut traversal = test_offer("t1", 10);
        traversal.file_name = "../evil.exe".to_string();
        assert!(store.prepare_receive("peer-1", &traversal).await.is_err());

        let mut bad_hash = test_offer("t2", 10);
        bad_hash.sha256 = "not-hex".to_string();
        assert!(store.prepare_receive("peer-1", &bad_hash).await.is_err());
    }

    #[tokio::test]
    async fn keys_by_peer_and_transfer_id_and_blocks_concurrent_streams() {
        let store = FileResumeStore::new();
        let offer = test_offer("t1", 100);
        assert!(store.prepare_receive("peer-1", &offer).await.is_ok());
        assert!(store.prepare_receive("peer-2", &offer).await.is_ok());
        assert_eq!(store.active_transfer_count().await, 2);

        // Concurrent second stream on same (peer-1, t1) while in_flight is rejected.
        assert!(store.prepare_receive("peer-1", &offer).await.is_err());
    }

    #[tokio::test]
    async fn rejects_chunk_transfer_id_mismatch_and_aborts() {
        let store = FileResumeStore::new();
        let offer = test_offer("t1", 100);
        assert!(store.prepare_receive("peer-1", &offer).await.is_ok());

        let bad = test_chunk("t2", 0, vec![0u8; 16]);
        assert!(store.append_chunk("peer-1", &bad).await.is_err());
        assert_eq!(store.active_transfer_count().await, 1);

        assert!(store.abort_receive("peer-1", "t1").await.is_ok());
        assert_eq!(store.active_transfer_count().await, 0);
        assert_eq!(store.total_buffered_bytes().await, 0);
    }

    #[tokio::test]
    async fn raii_receive_guard_cleans_up_on_drop() {
        let store = Arc::new(FileResumeStore::new());
        let offer = test_offer("t1", 1000);
        assert!(store.prepare_receive("peer-1", &offer).await.is_ok());
        assert!(store
            .append_chunk("peer-1", &test_chunk("t1", 0, vec![7u8; 64]))
            .await
            .is_ok());
        assert_eq!(store.active_transfer_count().await, 1);
        assert_eq!(store.total_buffered_bytes().await, 64);

        {
            let _guard = ReceiveGuard::new(Arc::clone(&store), "peer-1", "t1");
        }

        assert_eq!(store.active_transfer_count().await, 0);
        assert_eq!(store.total_buffered_bytes().await, 0);
    }

    #[tokio::test]
    async fn rejects_out_of_bounds_chunk_offsets_and_empty_chunks() {
        let store = FileResumeStore::new();
        let offer = test_offer("t1", 10);
        assert!(store.prepare_receive("peer-1", &offer).await.is_ok());

        assert!(store
            .append_chunk("peer-1", &test_chunk("t1", 0, Vec::new()))
            .await
            .is_err());
        assert!(store
            .append_chunk("peer-1", &test_chunk("t1", 10, vec![0u8; 1]))
            .await
            .is_err());
        assert!(store
            .append_chunk("peer-1", &test_chunk("t1", 5, vec![0u8; 10]))
            .await
            .is_err());
        assert_eq!(store.total_buffered_bytes().await, 0);
    }

    #[tokio::test]
    async fn respects_total_buffered_cap() {
        let limits = TransferLimits {
            max_file_size: 100 * 1024 * 1024,
            max_total_buffered_bytes: 100,
            max_active_transfers: 8,
        };
        let store = FileResumeStore::with_limits(limits);
        let offer = test_offer("t1", 1000);
        assert!(store.prepare_receive("peer-1", &offer).await.is_ok());
        assert!(store
            .append_chunk("peer-1", &test_chunk("t1", 0, vec![0u8; 200]))
            .await
            .is_err());
        assert_eq!(store.total_buffered_bytes().await, 0);
    }

    #[tokio::test]
    async fn abort_releases_buffer_and_allows_fresh_prepare() {
        let store = FileResumeStore::new();
        let offer = test_offer("t1", 1000);
        assert!(store.prepare_receive("peer-1", &offer).await.is_ok());
        assert!(store
            .append_chunk("peer-1", &test_chunk("t1", 0, vec![42u8; 100]))
            .await
            .is_ok());
        assert_eq!(store.total_buffered_bytes().await, 100);

        assert!(store.abort_receive("peer-1", "t1").await.is_ok());
        assert_eq!(store.total_buffered_bytes().await, 0);
        assert_eq!(store.active_transfer_count().await, 0);

        assert_eq!(store.prepare_receive("peer-1", &offer).await.ok(), Some(0));
    }
}
