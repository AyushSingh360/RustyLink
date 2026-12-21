//! Resumable 64 KB chunked file transfer over dedicated `0x02` QUIC streams.

use crate::error::SyncError;
use crate::framing::{now_millis, read_envelope, write_envelope, write_stream_type, StreamType};
use crate::pairing::sha256_hex;
use crate::plugin::CompletedFileTransfer;
use quinn::{RecvStream, SendStream};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use sync_proto::v1::{envelope, Envelope, FileAck, FileChunk, FileOffer};
use tokio::sync::Mutex;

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

/// Partial file state tracked across resumed `0x02` streams.
#[derive(Debug, Default)]
pub struct FileResumeStore {
    partials: Mutex<HashMap<String, PartialTransfer>>,
}

#[derive(Debug)]
struct PartialTransfer {
    file_name: String,
    total_size: u64,
    expected_sha256: String,
    buffer: Vec<u8>,
}

impl FileResumeStore {
    /// Creates an empty resume tracker.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initializes or retrieves an existing transfer buffer and returns the resume offset.
    async fn prepare_receive(&self, offer: &FileOffer) -> Result<u64, SyncError> {
        if offer.file_name.is_empty() || offer.transfer_id.is_empty() {
            return Err(SyncError::FileTransfer(
                "file offer missing transfer_id or file_name".to_string(),
            ));
        }

        let mut guard = self.partials.lock().await;
        if let Some(existing) = guard.get(&offer.transfer_id) {
            if existing.total_size != offer.total_size
                || !existing.expected_sha256.eq_ignore_ascii_case(&offer.sha256)
            {
                return Err(SyncError::FileTransfer(format!(
                    "resume metadata mismatch for transfer {}",
                    offer.transfer_id
                )));
            }
            return Ok(existing.buffer.len() as u64);
        }

        let initial_cap = usize::try_from(offer.total_size).unwrap_or(0);
        guard.insert(
            offer.transfer_id.clone(),
            PartialTransfer {
                file_name: offer.file_name.clone(),
                total_size: offer.total_size,
                expected_sha256: offer.sha256.clone(),
                buffer: Vec::with_capacity(initial_cap),
            },
        );
        Ok(0)
    }

    /// Appends a received chunk at the expected offset.
    async fn append_chunk(&self, chunk: &FileChunk) -> Result<u64, SyncError> {
        let mut guard = self.partials.lock().await;
        let partial = guard.get_mut(&chunk.transfer_id).ok_or_else(|| {
            SyncError::FileTransfer(format!("unknown transfer_id {}", chunk.transfer_id))
        })?;

        let current_len = partial.buffer.len() as u64;
        if chunk.offset != current_len {
            return Err(SyncError::FileTransfer(format!(
                "out-of-order chunk offset {} (expected {current_len})",
                chunk.offset
            )));
        }

        let new_len = current_len.saturating_add(chunk.data.len() as u64);
        if new_len > partial.total_size {
            return Err(SyncError::FileTransfer(format!(
                "chunk exceeds declared total_size {} ({new_len})",
                partial.total_size
            )));
        }

        partial.buffer.extend_from_slice(&chunk.data);
        Ok(partial.buffer.len() as u64)
    }

    /// Removes and validates a completed transfer against its expected SHA-256.
    async fn finalize(&self, transfer_id: &str) -> Result<CompletedFileTransfer, SyncError> {
        let mut guard = self.partials.lock().await;
        let partial = guard.remove(transfer_id).ok_or_else(|| {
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

    let resume_offset = match resume_store.prepare_receive(&offer).await {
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
                ))
            }
        };

        let next_offset = match resume_store.append_chunk(&chunk).await {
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
            match resume_store.finalize(&offer.transfer_id).await {
                Ok(completed) => {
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
