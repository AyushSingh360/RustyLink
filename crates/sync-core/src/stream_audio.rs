//! Low-latency audio stream (`0x04`) framing and bounded drop-oldest send queue.
//!
//! After the 1-byte `0x04` stream type header, each packet is an 18-byte
//! big-endian binary header followed by raw codec payload bytes.

use crate::error::SyncError;
use crate::framing::{write_stream_type, StreamType};
use quinn::{RecvStream, SendStream};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

/// Audio codec identifier for Opus packets (without container framing).
pub const AUDIO_CODEC_OPUS: u8 = 1;

/// Audio codec identifier for raw interleaved signed 16-bit little-endian PCM.
pub const AUDIO_CODEC_PCM_I16_LE: u8 = 2;

/// Fixed 18-byte big-endian binary header size for stream `0x04` frames.
pub const AUDIO_FRAME_HEADER_BYTES: usize = 18;

/// Hard cap per audio payload (64 KiB) to prevent untrusted allocations.
pub const MAX_AUDIO_FRAME_BYTES: usize = 64 * 1024;

/// Bounded capacity of the audio send queue (real-time drop-oldest policy).
pub const AUDIO_QUEUE_CAPACITY: usize = 8;

/// Default channel count for PCM capture.
pub const DEFAULT_CHANNELS: u8 = 2;

/// Default sample rate for PCM capture.
pub const DEFAULT_SAMPLE_RATE_HZ: u32 = 48_000;

/// 20 ms of 48 kHz stereo signed 16-bit PCM (960 frames * 2 ch * 2 bytes).
pub const PCM_20MS_STEREO_BYTES: usize = 3_840;

const MIN_SAMPLE_RATE_HZ: u32 = 8_000;
const MAX_SAMPLE_RATE_HZ: u32 = 192_000;
const MAX_CHANNELS: u8 = 8;
const AUDIO_READ_CHUNK: usize = 64 * 1024;

/// Decoded audio frame from QUIC stream `0x04`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioFrame {
    pub codec: u8,
    pub channels: u8,
    pub sample_rate: u32,
    pub pts_us: u64,
    pub payload: Vec<u8>,
}

impl AudioFrame {
    /// Builds a 20 ms 48 kHz stereo PCM frame from an AudioRecord-sized chunk.
    pub fn pcm_20ms(pts_us: u64, payload: Vec<u8>) -> Result<Self, SyncError> {
        if payload.is_empty() || payload.len() > PCM_20MS_STEREO_BYTES {
            return Err(SyncError::Protocol(format!(
                "invalid 20 ms PCM payload size: {} bytes",
                payload.len()
            )));
        }
        if !payload.len().is_multiple_of(DEFAULT_CHANNELS as usize * 2) {
            return Err(SyncError::Protocol(format!(
                "PCM payload size {} is not aligned to stereo i16 frames",
                payload.len()
            )));
        }
        Ok(Self {
            codec: AUDIO_CODEC_PCM_I16_LE,
            channels: DEFAULT_CHANNELS,
            sample_rate: DEFAULT_SAMPLE_RATE_HZ,
            pts_us,
            payload,
        })
    }

    /// Validates a header field combination.
    pub fn validate_header(
        codec: u8,
        channels: u8,
        sample_rate: u32,
        payload_len: usize,
    ) -> Result<(), SyncError> {
        if codec != AUDIO_CODEC_OPUS && codec != AUDIO_CODEC_PCM_I16_LE {
            return Err(SyncError::Protocol(format!(
                "unsupported audio codec id: {codec}"
            )));
        }
        if channels == 0 || channels > MAX_CHANNELS {
            return Err(SyncError::Protocol(format!(
                "invalid audio channel count: {channels}"
            )));
        }
        if !(MIN_SAMPLE_RATE_HZ..=MAX_SAMPLE_RATE_HZ).contains(&sample_rate) {
            return Err(SyncError::Protocol(format!(
                "invalid audio sample rate: {sample_rate} Hz"
            )));
        }
        if payload_len == 0 || payload_len > MAX_AUDIO_FRAME_BYTES {
            return Err(SyncError::Protocol(format!(
                "invalid audio payload size: {payload_len} bytes (max {MAX_AUDIO_FRAME_BYTES})"
            )));
        }
        Ok(())
    }

    /// Encodes the 18-byte big-endian binary header, validating all fields.
    pub fn encode_header(&self) -> Result<[u8; AUDIO_FRAME_HEADER_BYTES], SyncError> {
        Self::validate_header(
            self.codec,
            self.channels,
            self.sample_rate,
            self.payload.len(),
        )?;
        let payload_len = u32::try_from(self.payload.len())
            .map_err(|_| SyncError::Protocol("audio payload overflows u32".to_string()))?;

        let mut hdr = [0u8; AUDIO_FRAME_HEADER_BYTES];
        hdr[0] = self.codec;
        hdr[1] = self.channels;
        hdr[2..6].copy_from_slice(&self.sample_rate.to_be_bytes());
        hdr[6..14].copy_from_slice(&self.pts_us.to_be_bytes());
        hdr[14..18].copy_from_slice(&payload_len.to_be_bytes());
        Ok(hdr)
    }

    /// Encodes `[18-byte header | payload]` into a single contiguous buffer.
    pub fn encode_packet(&self) -> Result<Vec<u8>, SyncError> {
        let hdr = self.encode_header()?;
        let mut packet = Vec::with_capacity(AUDIO_FRAME_HEADER_BYTES + self.payload.len());
        packet.extend_from_slice(&hdr);
        packet.extend_from_slice(&self.payload);
        Ok(packet)
    }
}

/// Decoded fields from an 18-byte big-endian audio frame header.
pub type DecodedAudioHeader = (u8, u8, u32, u64, usize);

/// Decodes an 18-byte big-endian audio frame header and returns
/// `(codec, channels, sample_rate, pts_us, payload_len)`.
pub fn decode_audio_header(
    hdr: &[u8; AUDIO_FRAME_HEADER_BYTES],
) -> Result<DecodedAudioHeader, SyncError> {
    let codec = hdr[0];
    let channels = hdr[1];
    let sample_rate = u32::from_be_bytes([hdr[2], hdr[3], hdr[4], hdr[5]]);
    let pts_us = u64::from_be_bytes([
        hdr[6], hdr[7], hdr[8], hdr[9], hdr[10], hdr[11], hdr[12], hdr[13],
    ]);
    let payload_len = u32::from_be_bytes([hdr[14], hdr[15], hdr[16], hdr[17]]) as usize;
    AudioFrame::validate_header(codec, channels, sample_rate, payload_len)?;
    Ok((codec, channels, sample_rate, pts_us, payload_len))
}

/// Writes an [`AudioFrame`] onto an open `0x04` QUIC send stream.
pub async fn write_audio_frame(send: &mut SendStream, frame: &AudioFrame) -> Result<(), SyncError> {
    let hdr = frame.encode_header()?;
    send.write_all(&hdr).await?;
    send.write_all(&frame.payload).await?;
    Ok(())
}

/// Reads an [`AudioFrame`] incrementally from a `0x04` QUIC receive stream.
/// Returns `Ok(None)` on clean EOF at a frame boundary.
pub async fn read_audio_frame(recv: &mut RecvStream) -> Result<Option<AudioFrame>, SyncError> {
    let mut hdr = [0u8; AUDIO_FRAME_HEADER_BYTES];
    match recv.read_exact(&mut hdr).await {
        Ok(()) => {}
        Err(quinn::ReadExactError::FinishedEarly(0)) => return Ok(None),
        Err(quinn::ReadExactError::FinishedEarly(n)) => {
            return Err(SyncError::Protocol(format!(
                "truncated audio frame header ({n} of {AUDIO_FRAME_HEADER_BYTES} bytes)"
            )));
        }
        Err(err) => return Err(err.into()),
    }

    let (codec, channels, sample_rate, pts_us, payload_len) = decode_audio_header(&hdr)?;

    let mut payload = Vec::new();
    let mut scratch = vec![0u8; payload_len.min(AUDIO_READ_CHUNK)];
    let mut remaining = payload_len;
    while remaining > 0 {
        let to_read = remaining.min(scratch.len());
        match recv.read_exact(&mut scratch[..to_read]).await {
            Ok(()) => {}
            Err(quinn::ReadExactError::FinishedEarly(n)) => {
                return Err(SyncError::Protocol(format!(
                    "unexpected EOF reading audio payload ({n} of {to_read} bytes)"
                )));
            }
            Err(err) => return Err(err.into()),
        }
        payload.extend_from_slice(&scratch[..to_read]);
        remaining -= to_read;
    }

    Ok(Some(AudioFrame {
        codec,
        channels,
        sample_rate,
        pts_us,
        payload,
    }))
}

#[derive(Debug)]
struct QueueState {
    buf: VecDeque<AudioFrame>,
    closed: bool,
    dropped: u64,
}

/// Bounded capacity-8 async audio send queue. Congestion always drops the oldest
/// queued frame so audio stays real-time and never blocks behind video.
#[derive(Clone)]
pub struct AudioSendQueue {
    capacity: usize,
    state: Arc<Mutex<QueueState>>,
    notify: Arc<Notify>,
}

impl Default for AudioSendQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioSendQueue {
    /// Creates a bounded audio queue with [`AUDIO_QUEUE_CAPACITY`] (minimum 1).
    pub fn new() -> Self {
        Self::with_capacity(AUDIO_QUEUE_CAPACITY)
    }

    /// Creates a bounded audio queue with a custom capacity (minimum 1).
    pub fn with_capacity(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            capacity,
            state: Arc::new(Mutex::new(QueueState {
                buf: VecDeque::with_capacity(capacity),
                closed: false,
                dropped: 0,
            })),
            notify: Arc::new(Notify::new()),
        }
    }

    /// Enqueues `frame`, dropping the oldest queued frame when full.
    /// Returns `Err(SyncError::Closed)` if the queue has been closed.
    pub fn push(&self, frame: AudioFrame) -> Result<(), SyncError> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.closed {
            return Err(SyncError::Closed);
        }
        while guard.buf.len() >= self.capacity {
            guard.buf.pop_front();
            guard.dropped += 1;
        }
        guard.buf.push_back(frame);
        drop(guard);
        self.notify.notify_one();
        Ok(())
    }

    /// Waits for the next [`AudioFrame`] or returns `None` once closed and drained.
    pub async fn pop(&self) -> Option<AudioFrame> {
        loop {
            let notified = self.notify.notified();
            {
                let mut guard = self
                    .state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if let Some(frame) = guard.buf.pop_front() {
                    return Some(frame);
                }
                if guard.closed {
                    return None;
                }
            }
            notified.await;
        }
    }

    /// Marks the queue closed and wakes any waiting sender task.
    pub fn close(&self) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.closed = true;
        drop(guard);
        self.notify.notify_waiters();
    }

    /// Returns the number of oldest frames dropped due to backpressure.
    pub fn dropped_count(&self) -> u64 {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .dropped
    }

    /// Returns the current queued frame count.
    pub fn len(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .buf
            .len()
    }

    /// Returns `true` when no frames are queued.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Drives an outgoing unidirectional `0x04` QUIC audio stream from a [`AudioSendQueue`].
pub async fn run_audio_sender(
    mut send: SendStream,
    queue: AudioSendQueue,
) -> Result<(), SyncError> {
    write_stream_type(&mut send, StreamType::Audio).await?;
    while let Some(frame) = queue.pop().await {
        write_audio_frame(&mut send, &frame).await?;
    }
    let _ = send.finish();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_frame(pts_us: u64, payload_len: usize) -> AudioFrame {
        AudioFrame {
            codec: AUDIO_CODEC_OPUS,
            channels: 2,
            sample_rate: 48_000,
            pts_us,
            payload: vec![0xAA; payload_len],
        }
    }

    #[test]
    fn header_is_18_bytes_big_endian_and_round_trips() {
        let frame = AudioFrame {
            codec: AUDIO_CODEC_OPUS,
            channels: 2,
            sample_rate: 48_000,
            pts_us: 0x0102_0304_0506_0708,
            payload: vec![1, 2, 3],
        };
        let encoded = frame.encode_packet().expect("encode packet");
        assert_eq!(encoded.len(), AUDIO_FRAME_HEADER_BYTES + 3);
        assert_eq!(encoded[0], AUDIO_CODEC_OPUS);
        assert_eq!(encoded[1], 2);
        assert_eq!(&encoded[2..6], &48_000u32.to_be_bytes());
        assert_eq!(encoded[6..14], 0x0102_0304_0506_0708u64.to_be_bytes());
        assert_eq!(&encoded[14..18], &3u32.to_be_bytes());

        let hdr: [u8; AUDIO_FRAME_HEADER_BYTES] = encoded[..18].try_into().expect("header");
        let (codec, channels, rate, pts, len) = decode_audio_header(&hdr).expect("decode header");
        assert_eq!(codec, AUDIO_CODEC_OPUS);
        assert_eq!(channels, 2);
        assert_eq!(rate, 48_000);
        assert_eq!(pts, 0x0102_0304_0506_0708);
        assert_eq!(len, 3);
    }

    #[test]
    fn accepts_pcm_and_max_payload_frame() {
        let pcm = AudioFrame::pcm_20ms(20_000, vec![0x11; PCM_20MS_STEREO_BYTES])
            .expect("valid 20 ms pcm");
        assert_eq!(pcm.codec, AUDIO_CODEC_PCM_I16_LE);
        let packet = pcm.encode_packet().expect("encode pcm");
        assert_eq!(
            packet.len(),
            AUDIO_FRAME_HEADER_BYTES + PCM_20MS_STEREO_BYTES
        );

        let max = make_frame(1, MAX_AUDIO_FRAME_BYTES);
        assert!(max.encode_header().is_ok());
    }

    #[test]
    fn rejects_invalid_codec_channels_rate_and_payload() {
        // Unknown codec
        let mut bad = make_frame(1, 16);
        bad.codec = 9;
        assert!(bad.encode_header().is_err());

        // Channels out of range
        let mut bad = make_frame(1, 16);
        bad.channels = 0;
        assert!(bad.encode_header().is_err());
        let mut bad = make_frame(1, 16);
        bad.channels = 9;
        assert!(bad.encode_header().is_err());

        // Sample rate out of sensible range
        let mut bad = make_frame(1, 16);
        bad.sample_rate = 4_000;
        assert!(bad.encode_header().is_err());
        let mut bad = make_frame(1, 16);
        bad.sample_rate = 384_000;
        assert!(bad.encode_header().is_err());

        // Empty and oversized payload
        assert!(make_frame(1, 0).encode_header().is_err());
        assert!(make_frame(1, MAX_AUDIO_FRAME_BYTES + 1)
            .encode_header()
            .is_err());

        // Invalid header (unknown codec) is rejected by header decode
        let mut bad_hdr = [0u8; AUDIO_FRAME_HEADER_BYTES];
        bad_hdr[0] = 9;
        bad_hdr[1] = 2;
        bad_hdr[2..6].copy_from_slice(&48_000u32.to_be_bytes());
        bad_hdr[14..18].copy_from_slice(&1u32.to_be_bytes());
        assert!(decode_audio_header(&bad_hdr).is_err());
    }

    #[tokio::test]
    async fn queue_capacity_8_drops_oldest_and_tracks_dropped() {
        let queue = AudioSendQueue::new();
        for i in 0..12u64 {
            queue.push(make_frame(i, 8)).expect("push");
        }
        assert_eq!(queue.len(), 8);
        assert_eq!(queue.dropped_count(), 4);

        queue.close();
        let mut drained = Vec::new();
        while let Some(frame) = queue.pop().await {
            drained.push(frame.pts_us);
        }
        assert_eq!(drained, vec![4, 5, 6, 7, 8, 9, 10, 11]);
    }

    #[test]
    fn closed_queue_rejects_pushes() {
        let queue = AudioSendQueue::new();
        queue.push(make_frame(1, 8)).expect("push");
        queue.close();
        assert!(matches!(
            queue.push(make_frame(2, 8)),
            Err(SyncError::Closed)
        ));
    }
}
