//! Resumable 64 KiB chunked file transfer over dedicated `0x02` QUIC streams.
//!
//! Incoming offers and chunks come from untrusted peers. Transfers stream
//! directly to disk `.part` files in a configurable staging directory while a
//! streaming SHA-256 hasher verifies the result. Completed files are handed to
//! the platform callback by verified `.part` path instead of an in-memory
//! `Vec<u8>`, keeping memory usage constant for multi-GB transfers.
//!
//! Progress callbacks are throttled to at most every ~150 ms or 1% delta,
//! while always emitting start, completion, and failure updates.

use crate::error::SyncError;
use crate::framing::{now_millis, read_envelope, write_envelope, write_stream_type, StreamType};
use crate::pairing::sha256_hex;
use crate::plugin::{
    CompletedFileTransfer, FileTransferDirection, FileTransferProgress, FileTransferStatus,
    PluginRegistry,
};
use aws_lc_rs::digest::{Context, Digest, SHA256};
use quinn::{RecvStream, SendStream};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sync_proto::v1::{envelope, Envelope, FileAck, FileChunk, FileOffer};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::Mutex as AsyncMutex;

/// Fixed 64 KB chunk size per `docs/PROTOCOL.md` and `PLAN.md`.
pub const FILE_CHUNK_SIZE: usize = 64 * 1024;

/// Minimum interval between non-terminal progress callbacks.
pub const PROGRESS_MIN_INTERVAL: Duration = Duration::from_millis(150);

/// Minimum progress percentage delta between non-terminal callbacks.
pub const PROGRESS_MIN_DELTA_PERCENT: u64 = 1;

static NEXT_TRANSFER_MSG_ID: AtomicU64 = AtomicU64::new(1);

fn next_envelope(payload: envelope::Payload) -> Envelope {
    Envelope {
        message_id: NEXT_TRANSFER_MSG_ID.fetch_add(1, Ordering::Relaxed),
        timestamp_ms: now_millis(),
        payload: Some(payload),
    }
}

/// Safety bounds applied to inbound file transfers.
///
/// Disk-backed streaming removed the old in-memory size cap, so the defaults
/// allow multi-GB files. Callers may still apply tighter quotas explicitly.
#[derive(Debug, Clone, Copy)]
pub struct TransferLimits {
    /// Maximum declared `total_size` for a single file offer.
    pub max_file_size: u64,
    /// Maximum total bytes staged across all active partial transfers.
    pub max_total_buffered_bytes: u64,
    /// Maximum number of concurrently active partial transfers.
    pub max_active_transfers: usize,
}

impl Default for TransferLimits {
    fn default() -> Self {
        Self {
            max_file_size: u64::MAX,
            max_total_buffered_bytes: u64::MAX,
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

struct TransferIo {
    file: tokio::fs::File,
    hasher: Option<Context>,
    bytes_written: u64,
}

struct PartialTransfer {
    file_name: String,
    transfer_id: String,
    total_size: u64,
    expected_sha256: String,
    path: PathBuf,
    io: Arc<AsyncMutex<TransferIo>>,
    staged_bytes: Arc<AtomicU64>,
    in_flight: bool,
}

struct StoreState {
    limits: TransferLimits,
    staging_dir: PathBuf,
    partials: HashMap<TransferKey, PartialTransfer>,
}

impl Default for StoreState {
    fn default() -> Self {
        Self {
            limits: TransferLimits::default(),
            staging_dir: std::env::temp_dir().join("rustylink-incoming"),
            partials: HashMap::new(),
        }
    }
}

/// Resumable receive tracker backed by `.part` files on disk.
pub struct FileResumeStore {
    state: Mutex<StoreState>,
}

impl Default for FileResumeStore {
    fn default() -> Self {
        Self::new()
    }
}

impl FileResumeStore {
    /// Creates an empty resume tracker with default limits and temp staging dir.
    pub fn new() -> Self {
        Self {
            state: Mutex::new(StoreState::default()),
        }
    }

    /// Creates a resume tracker with custom limits and a staging directory.
    pub fn with_staging_dir(staging_dir: impl Into<PathBuf>) -> Self {
        Self {
            state: Mutex::new(StoreState {
                staging_dir: staging_dir.into(),
                ..Default::default()
            }),
        }
    }

    /// Creates a resume tracker with custom limits and staging directory.
    pub fn with_limits_and_staging_dir(
        limits: TransferLimits,
        staging_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            state: Mutex::new(StoreState {
                limits,
                staging_dir: staging_dir.into(),
                partials: HashMap::new(),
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

    /// Returns the configured staging directory.
    pub async fn staging_dir(&self) -> PathBuf {
        self.lock_state().staging_dir.clone()
    }

    /// Returns the number of active partial transfers (for tests/introspection).
    pub async fn active_transfer_count(&self) -> usize {
        self.lock_state().partials.len()
    }

    /// Returns total staged bytes across active partial transfers (for tests/introspection).
    pub async fn total_buffered_bytes(&self) -> u64 {
        self.lock_state()
            .partials
            .values()
            .map(|p| p.staged_bytes.load(Ordering::Relaxed))
            .sum()
    }

    /// Initializes or resumes a `.part` file and returns the resume offset.
    async fn prepare_receive(
        &self,
        peer_device_id: &str,
        offer: &FileOffer,
    ) -> Result<u64, SyncError> {
        validate_offer_metadata(offer)?;

        let limits = self.lock_state().limits;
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

        {
            let mut guard = self.lock_state();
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
                return Ok(existing.staged_bytes.load(Ordering::Relaxed));
            }

            if guard.partials.len() >= limits.max_active_transfers {
                return Err(SyncError::FileTransfer(
                    "too many active file transfers".to_string(),
                ));
            }
        }

        let staging_dir = self.lock_state().staging_dir.clone();
        tokio::fs::create_dir_all(&staging_dir).await.map_err(|e| {
            SyncError::FileTransfer(format!(
                "failed to create staging directory {}: {e}",
                staging_dir.display()
            ))
        })?;

        let path = staging_dir.join(format!("{}.part", offer.transfer_id));
        let file = tokio::fs::File::create(&path).await.map_err(|e| {
            SyncError::FileTransfer(format!(
                "failed to create staging file {}: {e}",
                path.display()
            ))
        })?;
        let io = Arc::new(AsyncMutex::new(TransferIo {
            file,
            hasher: Some(Context::new(&SHA256)),
            bytes_written: 0,
        }));
        let staged_bytes = Arc::new(AtomicU64::new(0));

        let duplicate = {
            let guard = self.lock_state();
            guard.partials.contains_key(&key)
        };
        if duplicate {
            let _ = tokio::fs::remove_file(&path).await;
            return Err(SyncError::FileTransfer(format!(
                "transfer {} was prepared concurrently",
                offer.transfer_id
            )));
        }
        let mut guard = self.lock_state();
        guard.partials.insert(
            key,
            PartialTransfer {
                file_name: offer.file_name.clone(),
                transfer_id: offer.transfer_id.clone(),
                total_size: offer.total_size,
                expected_sha256: offer.sha256.clone(),
                path,
                io,
                staged_bytes,
                in_flight: true,
            },
        );
        Ok(0)
    }

    /// Writes a received chunk at the expected offset and updates the hasher.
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

        let (io, staged_bytes) = {
            let guard = self.lock_state();
            let limits = guard.limits;
            let partial = guard.partials.get(&key).ok_or_else(|| {
                SyncError::FileTransfer(format!("unknown transfer_id {}", chunk.transfer_id))
            })?;

            if chunk.transfer_id != partial.transfer_id {
                return Err(SyncError::FileTransfer(format!(
                    "chunk transfer_id {} does not match offer {}",
                    chunk.transfer_id, partial.transfer_id
                )));
            }

            let current_len = partial.staged_bytes.load(Ordering::Relaxed);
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

            let total_staged: u64 = guard
                .partials
                .values()
                .map(|p| p.staged_bytes.load(Ordering::Relaxed))
                .sum();
            let new_total = total_staged
                .saturating_sub(current_len)
                .checked_add(chunk_end)
                .ok_or_else(|| SyncError::FileTransfer("staged size overflow".to_string()))?;
            if new_total > limits.max_total_buffered_bytes {
                return Err(SyncError::FileTransfer(format!(
                    "transfer would exceed max_total_buffered_bytes {}",
                    limits.max_total_buffered_bytes
                )));
            }

            (Arc::clone(&partial.io), Arc::clone(&partial.staged_bytes))
        };

        let mut io_guard = io.lock().await;
        if chunk.offset != io_guard.bytes_written {
            return Err(SyncError::FileTransfer(format!(
                "out-of-order chunk offset {} (expected {})",
                chunk.offset, io_guard.bytes_written
            )));
        }
        io_guard
            .file
            .seek(std::io::SeekFrom::Start(chunk.offset))
            .await
            .map_err(|e| SyncError::FileTransfer(format!("failed to seek staging file: {e}")))?;
        io_guard
            .file
            .write_all(&chunk.data)
            .await
            .map_err(|e| SyncError::FileTransfer(format!("failed to write staging file: {e}")))?;
        let hasher = io_guard.hasher.as_mut().ok_or_else(|| {
            SyncError::FileTransfer("staging hasher already finalized".to_string())
        })?;
        hasher.update(&chunk.data);
        let new_offset = io_guard.bytes_written + chunk.data.len() as u64;
        io_guard.bytes_written = new_offset;
        staged_bytes.store(new_offset, Ordering::Relaxed);
        Ok(new_offset)
    }

    /// Removes and verifies a completed transfer, deleting the `.part` on error.
    async fn finalize(
        &self,
        peer_device_id: &str,
        transfer_id: &str,
    ) -> Result<CompletedFileTransfer, SyncError> {
        let key = TransferKey {
            peer_device_id: peer_device_id.to_string(),
            transfer_id: transfer_id.to_string(),
        };
        let partial = {
            let mut guard = self.lock_state();
            guard.partials.remove(&key).ok_or_else(|| {
                SyncError::FileTransfer(format!("missing transfer {transfer_id} on finalize"))
            })?
        };

        let path = partial.path.clone();
        let file_name = partial.file_name.clone();
        let total_size = partial.total_size;
        let expected_sha256 = partial.expected_sha256.clone();

        let actual_sha256 = {
            let mut io_guard = partial.io.lock().await;
            let bytes_written = io_guard.bytes_written;
            if bytes_written != total_size {
                let _ = tokio::fs::remove_file(&path).await;
                return Err(SyncError::FileTransfer(format!(
                    "incomplete transfer {}: got {bytes_written} of {total_size} bytes",
                    transfer_id
                )));
            }
            let hasher = io_guard.hasher.take().ok_or_else(|| {
                SyncError::FileTransfer("staging hasher already finalized".to_string())
            })?;
            hex_digest(hasher.finish())
        };
        drop(partial);

        if !actual_sha256.eq_ignore_ascii_case(&expected_sha256) {
            let _ = tokio::fs::remove_file(&path).await;
            return Err(SyncError::FileTransfer(format!(
                "SHA-256 mismatch for {}: expected {}, got {actual_sha256}",
                file_name, expected_sha256
            )));
        }

        Ok(CompletedFileTransfer {
            transfer_id: transfer_id.to_string(),
            file_name,
            sha256: actual_sha256,
            file_path: path,
            total_size,
        })
    }

    /// Aborts a partial transfer and deletes its `.part` file immediately.
    pub async fn abort_receive(
        &self,
        peer_device_id: &str,
        transfer_id: &str,
    ) -> Result<(), SyncError> {
        if let Some(path) = self.remove_partial_sync(peer_device_id, transfer_id) {
            let _ = tokio::fs::remove_file(path).await;
            Ok(())
        } else {
            Err(SyncError::FileTransfer(format!(
                "missing transfer {transfer_id} on abort"
            )))
        }
    }

    fn remove_partial_sync(&self, peer_device_id: &str, transfer_id: &str) -> Option<PathBuf> {
        let mut guard = self.lock_state();
        let key = TransferKey {
            peer_device_id: peer_device_id.to_string(),
            transfer_id: transfer_id.to_string(),
        };
        guard.partials.remove(&key).map(|p| p.path)
    }
}

/// RAII cleanup guard ensuring errored, cancelled, or dropped receive streams
/// remove their `.part` files instead of leaking disk space.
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
            if let Some(path) = self
                .store
                .remove_partial_sync(&self.peer_device_id, &self.transfer_id)
            {
                let _ = std::fs::remove_file(path);
            }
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
    if offer.transfer_id == "."
        || offer.transfer_id == ".."
        || offer
            .transfer_id
            .chars()
            .any(|c| c == '/' || c == '\\' || c == '\0')
    {
        return Err(SyncError::FileTransfer(format!(
            "invalid unsafe transfer_id '{}'",
            offer.transfer_id
        )));
    }
    if offer.sha256.len() != 64 || !offer.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(SyncError::FileTransfer(
            "file offer sha256 must be 64 hex characters".to_string(),
        ));
    }
    Ok(())
}

fn hex_digest(digest: Digest) -> String {
    let mut hex = String::with_capacity(64);
    for b in digest.as_ref() {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

/// Throttles progress updates to at most every ~150 ms or 1% delta.
#[derive(Debug, Default)]
pub struct ProgressThrottle {
    last_emit: Option<Instant>,
    last_bytes: u64,
}

impl ProgressThrottle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.last_emit = None;
        self.last_bytes = 0;
    }

    pub fn should_emit(&mut self, bytes_transferred: u64, total_size: u64, terminal: bool) -> bool {
        self.should_emit_at(Instant::now(), bytes_transferred, total_size, terminal)
    }

    pub(crate) fn should_emit_at(
        &mut self,
        now: Instant,
        bytes_transferred: u64,
        total_size: u64,
        terminal: bool,
    ) -> bool {
        let due = if terminal {
            true
        } else if let Some(last_emit) = self.last_emit {
            let delta_bytes = bytes_transferred.saturating_sub(self.last_bytes);
            let delta_percent = if total_size == 0 {
                u64::from(delta_bytes > 0)
            } else {
                delta_bytes
                    .saturating_mul(100)
                    .checked_div(total_size)
                    .unwrap_or(0)
            };
            delta_percent >= PROGRESS_MIN_DELTA_PERCENT
                || now.saturating_duration_since(last_emit) >= PROGRESS_MIN_INTERVAL
        } else {
            true
        };

        if due {
            self.last_emit = Some(now);
            self.last_bytes = bytes_transferred;
        }
        due
    }
}

pub(crate) struct ProgressEmitter {
    plugins: PluginRegistry,
    peer_id: String,
    transfer_id: String,
    file_name: String,
    total_size: u64,
    sha256: String,
    direction: FileTransferDirection,
    throttle: ProgressThrottle,
    started: bool,
    last_bytes: u64,
}

impl ProgressEmitter {
    pub(crate) fn new(
        plugins: PluginRegistry,
        peer_id: &str,
        transfer_id: &str,
        file_name: &str,
        total_size: u64,
        sha256: &str,
        direction: FileTransferDirection,
    ) -> Self {
        Self {
            plugins,
            peer_id: peer_id.to_string(),
            transfer_id: transfer_id.to_string(),
            file_name: file_name.to_string(),
            total_size,
            sha256: sha256.to_string(),
            direction,
            throttle: ProgressThrottle::new(),
            started: false,
            last_bytes: 0,
        }
    }

    fn set_sha256(&mut self, sha256: &str) {
        self.sha256 = sha256.to_string();
    }

    async fn emit(&self, bytes_transferred: u64, status: FileTransferStatus) {
        let _ = self
            .plugins
            .dispatch_transfer_progress(
                &self.peer_id,
                FileTransferProgress {
                    transfer_id: self.transfer_id.clone(),
                    file_name: self.file_name.clone(),
                    total_size: self.total_size,
                    bytes_transferred,
                    sha256: self.sha256.clone(),
                    direction: self.direction,
                    status,
                },
            )
            .await;
    }

    async fn start(&mut self, bytes_transferred: u64) {
        if self.started {
            return;
        }
        self.started = true;
        self.last_bytes = bytes_transferred;
        self.throttle.reset();
        let _ = self
            .throttle
            .should_emit(bytes_transferred, self.total_size, false);
        self.emit(bytes_transferred, FileTransferStatus::Transferring)
            .await;
    }

    async fn progress(&mut self, bytes_transferred: u64) {
        if !self.started {
            return;
        }
        self.last_bytes = bytes_transferred;
        if self
            .throttle
            .should_emit(bytes_transferred, self.total_size, false)
        {
            self.emit(bytes_transferred, FileTransferStatus::Transferring)
                .await;
        }
    }

    async fn complete(&mut self, bytes_transferred: u64) {
        if !self.started {
            return;
        }
        self.last_bytes = bytes_transferred;
        let _ = self
            .throttle
            .should_emit(bytes_transferred, self.total_size, true);
        self.emit(bytes_transferred, FileTransferStatus::Completed)
            .await;
    }

    async fn fail(&mut self) {
        if !self.started {
            return;
        }
        let bytes = self.last_bytes;
        self.emit(bytes, FileTransferStatus::Failed).await;
    }
}

/// Result returned after a disk-backed file send completes and is acknowledged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSendResult {
    pub ack: FileAck,
    pub sha256: String,
    pub total_size: u64,
}

/// Sends an in-memory byte buffer over a dedicated `0x02` QUIC file transfer stream
/// in 64 KB chunks, honoring any resume offset returned by the peer's initial `FileAck`.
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

async fn compute_file_sha256(file: &mut tokio::fs::File) -> Result<String, SyncError> {
    file.seek(std::io::SeekFrom::Start(0))
        .await
        .map_err(|e| SyncError::FileTransfer(format!("failed to seek source file: {e}")))?;
    let mut hasher = Context::new(&SHA256);
    let mut buf = vec![0u8; FILE_CHUNK_SIZE];
    loop {
        let read = file
            .read(&mut buf)
            .await
            .map_err(|e| SyncError::FileTransfer(format!("failed to read source file: {e}")))?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(hex_digest(hasher.finish()))
}

/// Streams a file from disk to a dedicated `0x02` QUIC stream in 64 KiB chunks.
///
/// The SHA-256 digest is computed in a streaming pass first, then the file is
/// re-read from disk and sent chunk-by-chunk without buffering the whole file.
pub(crate) async fn send_file_stream_from_file(
    mut send: SendStream,
    mut recv: RecvStream,
    transfer_id: &str,
    file_name: &str,
    mut file: tokio::fs::File,
    total_size: u64,
    mut emitter: ProgressEmitter,
) -> Result<FileSendResult, SyncError> {
    let result: Result<FileSendResult, SyncError> = async {
        write_stream_type(&mut send, StreamType::FileTransfer).await?;
        emitter.start(0).await;

        let sha256 = compute_file_sha256(&mut file).await?;
        emitter.set_sha256(&sha256);

        let offer = FileOffer {
            transfer_id: transfer_id.to_string(),
            file_name: file_name.to_string(),
            total_size,
            sha256: sha256.clone(),
            resume_offset: 0,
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

        let offset = initial_ack.next_offset;
        if offset > total_size {
            return Err(SyncError::FileTransfer(format!(
                "peer requested invalid resume offset {offset} > {total_size}"
            )));
        }
        file.seek(std::io::SeekFrom::Start(offset))
            .await
            .map_err(|e| SyncError::FileTransfer(format!("failed to seek source file: {e}")))?;

        let mut sent_offset = offset;
        if sent_offset == total_size {
            let chunk = FileChunk {
                transfer_id: transfer_id.to_string(),
                offset: sent_offset,
                data: Vec::new(),
                is_last: true,
            };
            write_envelope(
                &mut send,
                &next_envelope(envelope::Payload::FileChunk(chunk)),
            )
            .await?;
            emitter.progress(sent_offset).await;
        } else {
            let mut buf = vec![0u8; FILE_CHUNK_SIZE];
            while sent_offset < total_size {
                let remaining = total_size - sent_offset;
                let want = (remaining as usize).min(FILE_CHUNK_SIZE);
                let mut filled = 0;
                while filled < want {
                    let read = file.read(&mut buf[filled..want]).await.map_err(|e| {
                        SyncError::FileTransfer(format!("failed to read source file: {e}"))
                    })?;
                    if read == 0 {
                        break;
                    }
                    filled += read;
                }
                if filled == 0 {
                    return Err(SyncError::FileTransfer(format!(
                        "source file ended at {sent_offset} bytes before declared total_size {total_size}"
                    )));
                }
                let end = sent_offset + filled as u64;
                let is_last = end == total_size;
                let chunk = FileChunk {
                    transfer_id: transfer_id.to_string(),
                    offset: sent_offset,
                    data: buf[..filled].to_vec(),
                    is_last,
                };
                write_envelope(
                    &mut send,
                    &next_envelope(envelope::Payload::FileChunk(chunk)),
                )
                .await?;
                sent_offset = end;
                emitter.progress(sent_offset).await;
            }
        }

        let _ = send.finish();

        let final_env = read_envelope(&mut recv).await?.ok_or_else(|| {
            SyncError::FileTransfer("peer closed stream before final FileAck".into())
        })?;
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

        Ok(FileSendResult {
            ack: final_ack,
            sha256,
            total_size,
        })
    }
    .await;

    match &result {
        Ok(res) => emitter.complete(res.total_size).await,
        Err(_) => emitter.fail().await,
    }
    result
}

/// Handles an incoming `0x02` file transfer stream after the stream type byte has been read.
pub async fn receive_file_stream(
    peer_device_id: &str,
    mut send: SendStream,
    mut recv: RecvStream,
    resume_store: Arc<FileResumeStore>,
    plugins: PluginRegistry,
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
    // removes the `.part` file automatically.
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

    let mut emitter = ProgressEmitter::new(
        plugins,
        peer_device_id,
        &offer.transfer_id,
        &offer.file_name,
        offer.total_size,
        &offer.sha256,
        FileTransferDirection::Receive,
    );
    emitter.start(resume_offset).await;

    let result: Result<CompletedFileTransfer, SyncError> = async {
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
                let _ = write_envelope(&mut send, &next_envelope(envelope::Payload::FileAck(nack)))
                    .await;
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
                    let _ =
                        write_envelope(&mut send, &next_envelope(envelope::Payload::FileAck(nack)))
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
                        let _ = write_envelope(
                            &mut send,
                            &next_envelope(envelope::Payload::FileAck(nack)),
                        )
                        .await;
                        return Err(err);
                    }
                }
            }
            emitter.progress(next_offset).await;
        }

        Err(SyncError::FileTransfer(format!(
            "transfer {} ended before completion",
            offer.transfer_id
        )))
    }
    .await;

    match &result {
        Ok(completed) => emitter.complete(completed.total_size).await,
        Err(_) => emitter.fail().await,
    }
    result
}

// Test-only helper plugin used to observe progress callbacks in loopback tests.
#[cfg(test)]
struct ProgressRecorder {
    events: Mutex<Vec<FileTransferProgress>>,
}

#[cfg(test)]
#[async_trait::async_trait]
impl crate::plugin::SyncPlugin for ProgressRecorder {
    fn name(&self) -> &'static str {
        "progress-recorder"
    }

    async fn on_transfer_progress(
        &self,
        _peer_id: &str,
        progress: FileTransferProgress,
    ) -> Result<(), SyncError> {
        if let Ok(mut guard) = self.events.lock() {
            guard.push(progress);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::SyncPlugin;
    use std::sync::atomic::AtomicUsize;

    static TEST_DIR_SEQ: AtomicUsize = AtomicUsize::new(1);

    fn temp_test_dir(name: &str) -> PathBuf {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "rustylink-transfer-test-{}-{}-{seq}",
            std::process::id(),
            name
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn test_offer(transfer_id: &str, total_size: u64) -> FileOffer {
        FileOffer {
            transfer_id: transfer_id.to_string(),
            file_name: "x.bin".to_string(),
            total_size,
            sha256: sha256_hex(b"content"),
            resume_offset: 0,
        }
    }

    fn test_offer_for(transfer_id: &str, data: &[u8]) -> FileOffer {
        FileOffer {
            transfer_id: transfer_id.to_string(),
            file_name: "stream.bin".to_string(),
            total_size: data.len() as u64,
            sha256: sha256_hex(data),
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
    async fn rejects_huge_total_size_above_explicit_limit_without_allocating() {
        let dir = temp_test_dir("huge-limit");
        let limits = TransferLimits {
            max_file_size: 1024,
            max_total_buffered_bytes: 1024,
            max_active_transfers: 8,
        };
        let store = FileResumeStore::with_limits_and_staging_dir(limits, &dir);
        let res = store
            .prepare_receive("peer-1", &test_offer("t1", u64::MAX))
            .await;
        assert!(res.is_err());
        assert_eq!(store.active_transfer_count().await, 0);
        assert_eq!(store.total_buffered_bytes().await, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn defaults_allow_multi_gb_offers_without_preallocation() {
        let dir = temp_test_dir("multi-gb");
        let store = FileResumeStore::with_staging_dir(&dir);
        let offer = test_offer("t1", 8 * 1024 * 1024 * 1024);
        assert_eq!(store.prepare_receive("peer-1", &offer).await.ok(), Some(0));
        let part = dir.join("t1.part");
        assert!(part.exists());
        assert_eq!(tokio::fs::metadata(&part).await.expect("metadata").len(), 0);
        store.abort_receive("peer-1", "t1").await.expect("abort");
        assert!(!part.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn rejects_unsafe_file_names_and_bad_sha256() {
        let dir = temp_test_dir("unsafe");
        let store = FileResumeStore::with_staging_dir(&dir);
        let mut traversal = test_offer("t1", 10);
        traversal.file_name = "../evil.exe".to_string();
        assert!(store.prepare_receive("peer-1", &traversal).await.is_err());

        let mut bad_hash = test_offer("t2", 10);
        bad_hash.sha256 = "not-hex".to_string();
        assert!(store.prepare_receive("peer-1", &bad_hash).await.is_err());

        let mut bad_id = test_offer("t3", 10);
        bad_id.transfer_id = "../escape".to_string();
        assert!(store.prepare_receive("peer-1", &bad_id).await.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn keys_by_peer_and_transfer_id_and_blocks_concurrent_streams() {
        let dir = temp_test_dir("keys");
        let store = FileResumeStore::with_staging_dir(&dir);
        let offer = test_offer("t1", 100);
        let offer2 = test_offer("t2", 100);
        assert!(store.prepare_receive("peer-1", &offer).await.is_ok());
        assert!(store.prepare_receive("peer-2", &offer2).await.is_ok());
        assert_eq!(store.active_transfer_count().await, 2);

        // Concurrent second stream on same (peer-1, t1) while in_flight is rejected.
        assert!(store.prepare_receive("peer-1", &offer).await.is_err());
        store.abort_receive("peer-1", "t1").await.expect("abort");
        store.abort_receive("peer-2", "t2").await.expect("abort");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn rejects_chunk_transfer_id_mismatch_and_aborts() {
        let dir = temp_test_dir("mismatch");
        let store = FileResumeStore::with_staging_dir(&dir);
        let offer = test_offer("t1", 100);
        assert!(store.prepare_receive("peer-1", &offer).await.is_ok());

        let bad = test_chunk("t2", 0, vec![0u8; 16]);
        assert!(store.append_chunk("peer-1", &bad).await.is_err());
        assert_eq!(store.active_transfer_count().await, 1);

        assert!(store.abort_receive("peer-1", "t1").await.is_ok());
        assert_eq!(store.active_transfer_count().await, 0);
        assert_eq!(store.total_buffered_bytes().await, 0);
        assert!(!dir.join("t1.part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn raii_receive_guard_cleans_up_part_file_on_drop() {
        let dir = temp_test_dir("guard");
        let store = Arc::new(FileResumeStore::with_staging_dir(&dir));
        let offer = test_offer("t1", 1000);
        assert!(store.prepare_receive("peer-1", &offer).await.is_ok());
        assert!(store
            .append_chunk("peer-1", &test_chunk("t1", 0, vec![7u8; 64]))
            .await
            .is_ok());
        assert_eq!(store.active_transfer_count().await, 1);
        assert_eq!(store.total_buffered_bytes().await, 64);
        assert!(dir.join("t1.part").exists());

        {
            let _guard = ReceiveGuard::new(Arc::clone(&store), "peer-1", "t1");
        }

        assert_eq!(store.active_transfer_count().await, 0);
        assert_eq!(store.total_buffered_bytes().await, 0);
        assert!(!dir.join("t1.part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn rejects_out_of_bounds_chunk_offsets_and_empty_chunks() {
        let dir = temp_test_dir("offsets");
        let store = FileResumeStore::with_staging_dir(&dir);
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
        assert_eq!(
            tokio::fs::metadata(dir.join("t1.part"))
                .await
                .unwrap()
                .len(),
            0
        );
        store.abort_receive("peer-1", "t1").await.expect("abort");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn respects_total_buffered_cap() {
        let dir = temp_test_dir("cap");
        let limits = TransferLimits {
            max_file_size: u64::MAX,
            max_total_buffered_bytes: 100,
            max_active_transfers: 8,
        };
        let store = FileResumeStore::with_limits_and_staging_dir(limits, &dir);
        let offer = test_offer("t1", 1000);
        assert!(store.prepare_receive("peer-1", &offer).await.is_ok());
        assert!(store
            .append_chunk("peer-1", &test_chunk("t1", 0, vec![0u8; 200]))
            .await
            .is_err());
        assert_eq!(store.total_buffered_bytes().await, 0);
        store.abort_receive("peer-1", "t1").await.expect("abort");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn abort_releases_part_file_and_allows_fresh_prepare() {
        let dir = temp_test_dir("abort");
        let store = FileResumeStore::with_staging_dir(&dir);
        let offer = test_offer("t1", 1000);
        assert!(store.prepare_receive("peer-1", &offer).await.is_ok());
        assert!(store
            .append_chunk("peer-1", &test_chunk("t1", 0, vec![42u8; 100]))
            .await
            .is_ok());
        assert_eq!(store.total_buffered_bytes().await, 100);
        assert!(dir.join("t1.part").exists());

        assert!(store.abort_receive("peer-1", "t1").await.is_ok());
        assert_eq!(store.total_buffered_bytes().await, 0);
        assert_eq!(store.active_transfer_count().await, 0);
        assert!(!dir.join("t1.part").exists());

        assert_eq!(store.prepare_receive("peer-1", &offer).await.ok(), Some(0));
        store.abort_receive("peer-1", "t1").await.expect("abort");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn streams_chunks_to_disk_part_and_finalizes_verified_path() {
        let dir = temp_test_dir("stream");
        let store = FileResumeStore::with_staging_dir(&dir);
        let payload: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let offer = test_offer_for("stream-1", &payload);
        assert_eq!(store.prepare_receive("peer-1", &offer).await.ok(), Some(0));

        let part = dir.join("stream-1.part");
        let mut offset = 0usize;
        while offset < payload.len() {
            let end = (offset + FILE_CHUNK_SIZE).min(payload.len());
            let mut chunk = test_chunk("stream-1", offset as u64, payload[offset..end].to_vec());
            chunk.is_last = end == payload.len();
            let next = store
                .append_chunk("peer-1", &chunk)
                .await
                .expect("append chunk");
            assert_eq!(next, end as u64);
            offset = end;
        }

        assert!(part.exists());
        assert_eq!(tokio::fs::metadata(&part).await.unwrap().len(), 200_000);
        assert_eq!(tokio::fs::read(&part).await.expect("read part"), payload);
        assert_eq!(store.total_buffered_bytes().await, 200_000);

        let completed = store
            .finalize("peer-1", "stream-1")
            .await
            .expect("finalize");
        assert_eq!(completed.file_name, "stream.bin");
        assert_eq!(completed.sha256, offer.sha256);
        assert_eq!(completed.file_path, part);
        assert_eq!(completed.total_size, payload.len() as u64);
        assert!(completed.file_path.exists());
        assert_eq!(store.active_transfer_count().await, 0);
        let _ = tokio::fs::remove_file(&completed.file_path).await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn hash_mismatch_deletes_part_file() {
        let dir = temp_test_dir("hash-mismatch");
        let store = FileResumeStore::with_staging_dir(&dir);
        let payload = vec![9u8; 70_000];
        let mut offer = test_offer_for("badhash", &payload);
        offer.sha256 = sha256_hex(b"different content");
        assert_eq!(store.prepare_receive("peer-1", &offer).await.ok(), Some(0));

        let mut first = test_chunk("badhash", 0, payload[..FILE_CHUNK_SIZE].to_vec());
        if payload.len() <= FILE_CHUNK_SIZE {
            first.is_last = true;
        }
        store
            .append_chunk("peer-1", &first)
            .await
            .expect("append first");
        let mut second = test_chunk(
            "badhash",
            FILE_CHUNK_SIZE as u64,
            payload[FILE_CHUNK_SIZE..].to_vec(),
        );
        second.is_last = true;
        store
            .append_chunk("peer-1", &second)
            .await
            .expect("append second");

        let part = dir.join("badhash.part");
        assert!(part.exists());
        let err = store.finalize("peer-1", "badhash").await;
        assert!(err.is_err());
        assert!(!part.exists());
        assert_eq!(store.active_transfer_count().await, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn progress_throttle_emits_on_start_terminal_or_delta_or_interval() {
        let mut throttle = ProgressThrottle::new();
        let t0 = Instant::now();
        let total = 1_000_000u64;

        assert!(throttle.should_emit_at(t0, 0, total, false));
        assert!(!throttle.should_emit_at(t0 + Duration::from_millis(50), 1_000, total, false));
        assert!(throttle.should_emit_at(t0 + Duration::from_millis(50), 10_000, total, false));
        assert!(!throttle.should_emit_at(t0 + Duration::from_millis(60), 10_001, total, false));
        assert!(throttle.should_emit_at(t0 + Duration::from_millis(201), 10_001, total, false));
        assert!(throttle.should_emit_at(t0 + Duration::from_millis(201), 10_001, total, true));
    }

    #[tokio::test]
    async fn progress_recorder_plugin_can_observe_events() {
        let recorder = Arc::new(ProgressRecorder {
            events: Mutex::new(Vec::new()),
        });
        let plugins = PluginRegistry::new();
        plugins
            .register(Arc::clone(&recorder) as Arc<dyn SyncPlugin>)
            .await;
        let mut emitter = ProgressEmitter::new(
            plugins,
            "peer-1",
            "p-1",
            "file.bin",
            1000,
            "",
            FileTransferDirection::Receive,
        );
        emitter.start(0).await;
        emitter.progress(10).await;
        emitter.complete(1000).await;
        let events = recorder.events.lock().expect("lock events");
        assert!(events.len() >= 3);
        assert_eq!(
            events.first().unwrap().status,
            FileTransferStatus::Transferring
        );
        assert_eq!(events.last().unwrap().status, FileTransferStatus::Completed);
        assert_eq!(events.last().unwrap().bytes_transferred, 1000);
    }
}
