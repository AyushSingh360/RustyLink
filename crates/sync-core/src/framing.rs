//! Wire framing and QUIC stream type IDs per `docs/PROTOCOL.md`.

use crate::error::SyncError;
use prost::Message;
use quinn::{RecvStream, SendStream};
use std::time::{SystemTime, UNIX_EPOCH};
use sync_proto::v1::Envelope;

/// Maximum permitted length-prefixed Protobuf frame (16 MiB).
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

/// Tighter frame bound enforced on pre-authentication `Handshake` frames (64 KiB).
pub const MAX_HANDSHAKE_FRAME_BYTES: usize = 64 * 1024;

/// Maximum bytes read in a single chunk when assembling a frame payload. Frames
/// are assembled incrementally so a forged length header cannot force a large
/// up-front allocation.
pub const FRAME_READ_CHUNK: usize = 64 * 1024;

/// QUIC stream type header bytes (`docs/PROTOCOL.md` §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum StreamType {
    /// Bidirectional control stream (`0x01`).
    Control = 0x01,
    /// Bidirectional file transfer stream (`0x02`).
    FileTransfer = 0x02,
    /// Unidirectional video stream (`0x03`, Tier 3 reserved).
    Video = 0x03,
    /// Unidirectional audio stream (`0x04`, Tier 3 reserved).
    Audio = 0x04,
}

impl TryFrom<u8> for StreamType {
    type Error = SyncError;

    fn try_from(byte: u8) -> Result<Self, Self::Error> {
        match byte {
            0x01 => Ok(Self::Control),
            0x02 => Ok(Self::FileTransfer),
            0x03 => Ok(Self::Video),
            0x04 => Ok(Self::Audio),
            other => Err(SyncError::Protocol(format!(
                "unknown QUIC stream type: 0x{other:02x}"
            ))),
        }
    }
}

/// Writes the 1-byte stream type header onto a newly opened QUIC send stream.
pub async fn write_stream_type(
    send: &mut SendStream,
    stream_type: StreamType,
) -> Result<(), SyncError> {
    send.write_all(&[stream_type as u8]).await?;
    Ok(())
}

/// Reads the 1-byte stream type header from an incoming QUIC receive stream.
pub async fn read_stream_type(recv: &mut RecvStream) -> Result<StreamType, SyncError> {
    let mut buf = [0u8; 1];
    match recv.read_exact(&mut buf).await {
        Ok(()) => StreamType::try_from(buf[0]),
        Err(quinn::ReadExactError::FinishedEarly(n)) => Err(SyncError::Protocol(format!(
            "unexpected EOF reading stream type ({n} of 1 bytes)"
        ))),
        Err(err) => Err(err.into()),
    }
}

/// Writes a length-prefixed (`u32` big-endian) Protobuf `Envelope` frame.
pub async fn write_envelope(send: &mut SendStream, envelope: &Envelope) -> Result<(), SyncError> {
    let encoded_len = envelope.encoded_len();
    if encoded_len == 0 || encoded_len > MAX_FRAME_BYTES {
        return Err(SyncError::Protocol(format!(
            "invalid outgoing envelope size {encoded_len} (max {MAX_FRAME_BYTES})"
        )));
    }
    let len = u32::try_from(encoded_len)
        .map_err(|_| SyncError::Protocol("envelope exceeds u32 length limit".to_string()))?;
    let payload = envelope.encode_to_vec();
    send.write_all(&len.to_be_bytes()).await?;
    send.write_all(&payload).await?;
    Ok(())
}

/// Reads a length-prefixed (`u32` big-endian) Protobuf `Envelope` frame using
/// [`MAX_FRAME_BYTES`]. Returns `Ok(None)` on clean EOF at a frame boundary.
pub async fn read_envelope(recv: &mut RecvStream) -> Result<Option<Envelope>, SyncError> {
    read_envelope_with_limit(recv, MAX_FRAME_BYTES).await
}

/// Reads a length-prefixed (`u32` big-endian) Protobuf `Envelope` frame capped at
/// `max_bytes`. Returns `Ok(None)` on clean EOF at a frame boundary.
///
/// The payload is read incrementally in capped [`FRAME_READ_CHUNK`] pieces into a
/// growing buffer bounded by `len` and `max_bytes`, so a peer advertising a
/// forged length header and then stalling or sending EOF cannot force a large
/// up-front allocation.
pub async fn read_envelope_with_limit(
    recv: &mut RecvStream,
    max_bytes: usize,
) -> Result<Option<Envelope>, SyncError> {
    let mut len_buf = [0u8; 4];
    match recv.read_exact(&mut len_buf).await {
        Ok(()) => {}
        Err(quinn::ReadExactError::FinishedEarly(0)) => return Ok(None),
        Err(quinn::ReadExactError::FinishedEarly(n)) => {
            return Err(SyncError::Protocol(format!(
                "truncated frame length header ({n} of 4 bytes)"
            )));
        }
        Err(err) => return Err(err.into()),
    }

    let len = u32::from_be_bytes(len_buf) as usize;
    let bound = max_bytes.min(MAX_FRAME_BYTES);
    if len == 0 || len > bound {
        return Err(SyncError::Protocol(format!(
            "invalid frame length {len} (max {bound})"
        )));
    }

    let mut payload = Vec::new();
    let mut scratch = vec![0u8; len.min(FRAME_READ_CHUNK)];
    let mut remaining = len;
    while remaining > 0 {
        let to_read = remaining.min(scratch.len());
        match recv.read_exact(&mut scratch[..to_read]).await {
            Ok(()) => {}
            Err(quinn::ReadExactError::FinishedEarly(n)) => {
                // EOF or stall mid-frame: only `scratch.len()` was ever allocated.
                return Err(SyncError::Protocol(format!(
                    "unexpected EOF reading frame payload ({n} of {to_read} bytes)"
                )));
            }
            Err(err) => return Err(err.into()),
        }
        payload.extend_from_slice(&scratch[..to_read]);
        remaining -= to_read;
    }
    let envelope = Envelope::decode(payload.as_slice())?;
    Ok(Some(envelope))
}

/// Current UNIX timestamp in milliseconds.
pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
