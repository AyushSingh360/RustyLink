//! Low-latency binary video stream (`0x03`) framing and bounded keyframe-preserving send queue.

use crate::error::SyncError;
use crate::framing::{write_stream_type, StreamType};
use quinn::{RecvStream, SendStream};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

/// Video codec identifier for H.264 Annex-B NAL units.
pub const VIDEO_CODEC_H264: u8 = 1;

/// Frame flag indicating SPS/PPS codec configuration data.
pub const VIDEO_FLAG_CONFIG: u8 = 0x01;

/// Frame flag indicating an IDR keyframe.
pub const VIDEO_FLAG_KEYFRAME: u8 = 0x02;

/// Fixed 20-byte big-endian binary header size for stream `0x03` frames.
pub const VIDEO_FRAME_HEADER_BYTES: usize = 20;

/// Hard cap per video frame payload (2 MiB) to prevent untrusted allocations.
pub const MAX_VIDEO_FRAME_BYTES: usize = 2 * 1024 * 1024;

/// Bounded capacity of the video send queue before non-keyframes are dropped.
pub const VIDEO_QUEUE_CAPACITY: usize = 4;

const VIDEO_READ_CHUNK: usize = 64 * 1024;

/// Decoded video frame from QUIC stream `0x03`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoFrame {
    pub codec: u8,
    pub flags: u8,
    pub rotation_deg: u16,
    pub width: u16,
    pub height: u16,
    pub pts_us: u64,
    pub payload: Vec<u8>,
}

impl VideoFrame {
    /// Returns `true` if this frame carries codec config (`0x01`) or a keyframe (`0x02`).
    pub fn is_priority(&self) -> bool {
        (self.flags & (VIDEO_FLAG_CONFIG | VIDEO_FLAG_KEYFRAME)) != 0
    }

    /// Encodes the 20-byte big-endian binary header, validating `payload.len() <= MAX_VIDEO_FRAME_BYTES`.
    pub fn encode_header(&self) -> Result<[u8; VIDEO_FRAME_HEADER_BYTES], SyncError> {
        if self.payload.len() > MAX_VIDEO_FRAME_BYTES {
            return Err(SyncError::Protocol(format!(
                "video frame payload {} exceeds max {MAX_VIDEO_FRAME_BYTES}",
                self.payload.len()
            )));
        }
        let payload_len = u32::try_from(self.payload.len())
            .map_err(|_| SyncError::Protocol("video payload overflows u32".to_string()))?;

        let mut hdr = [0u8; VIDEO_FRAME_HEADER_BYTES];
        hdr[0] = self.codec;
        hdr[1] = self.flags;
        hdr[2..4].copy_from_slice(&self.rotation_deg.to_be_bytes());
        hdr[4..6].copy_from_slice(&self.width.to_be_bytes());
        hdr[6..8].copy_from_slice(&self.height.to_be_bytes());
        hdr[8..16].copy_from_slice(&self.pts_us.to_be_bytes());
        hdr[16..20].copy_from_slice(&payload_len.to_be_bytes());
        Ok(hdr)
    }

    /// Encodes `[20-byte header | payload]` into a single contiguous buffer for IPC forwarding.
    pub fn encode_packet(&self) -> Result<Vec<u8>, SyncError> {
        let hdr = self.encode_header()?;
        let mut packet = Vec::with_capacity(VIDEO_FRAME_HEADER_BYTES + self.payload.len());
        packet.extend_from_slice(&hdr);
        packet.extend_from_slice(&self.payload);
        Ok(packet)
    }
}

/// Decoded fields from a 20-byte big-endian video frame header.
pub type DecodedVideoHeader = (u8, u8, u16, u16, u16, u64, usize);

/// Decodes a 20-byte big-endian video frame header and returns `(codec, flags, rotation, width, height, pts_us, payload_len)`.
pub fn decode_video_header(
    hdr: &[u8; VIDEO_FRAME_HEADER_BYTES],
) -> Result<DecodedVideoHeader, SyncError> {
    let codec = hdr[0];
    if codec != VIDEO_CODEC_H264 {
        return Err(SyncError::Protocol(format!(
            "unsupported video codec id: {codec}"
        )));
    }
    let flags = hdr[1];
    let rotation_deg = u16::from_be_bytes([hdr[2], hdr[3]]);
    let width = u16::from_be_bytes([hdr[4], hdr[5]]);
    let height = u16::from_be_bytes([hdr[6], hdr[7]]);
    let pts_us = u64::from_be_bytes([
        hdr[8], hdr[9], hdr[10], hdr[11], hdr[12], hdr[13], hdr[14], hdr[15],
    ]);
    let payload_len = u32::from_be_bytes([hdr[16], hdr[17], hdr[18], hdr[19]]) as usize;
    if payload_len == 0 || payload_len > MAX_VIDEO_FRAME_BYTES {
        return Err(SyncError::Protocol(format!(
            "invalid video frame payload_len {payload_len} (max {MAX_VIDEO_FRAME_BYTES})"
        )));
    }
    Ok((
        codec,
        flags,
        rotation_deg,
        width,
        height,
        pts_us,
        payload_len,
    ))
}

/// Writes a [`VideoFrame`] onto an open `0x03` QUIC send stream.
pub async fn write_video_frame(send: &mut SendStream, frame: &VideoFrame) -> Result<(), SyncError> {
    let hdr = frame.encode_header()?;
    send.write_all(&hdr).await?;
    send.write_all(&frame.payload).await?;
    Ok(())
}

/// Reads a [`VideoFrame`] incrementally from a `0x03` QUIC receive stream.
/// Returns `Ok(None)` on clean EOF at a frame boundary.
pub async fn read_video_frame(recv: &mut RecvStream) -> Result<Option<VideoFrame>, SyncError> {
    let mut hdr = [0u8; VIDEO_FRAME_HEADER_BYTES];
    match recv.read_exact(&mut hdr).await {
        Ok(()) => {}
        Err(quinn::ReadExactError::FinishedEarly(0)) => return Ok(None),
        Err(quinn::ReadExactError::FinishedEarly(n)) => {
            return Err(SyncError::Protocol(format!(
                "truncated video frame header ({n} of {VIDEO_FRAME_HEADER_BYTES} bytes)"
            )));
        }
        Err(err) => return Err(err.into()),
    }

    let (codec, flags, rotation_deg, width, height, pts_us, payload_len) =
        decode_video_header(&hdr)?;

    let mut payload = Vec::new();
    let mut scratch = vec![0u8; payload_len.min(VIDEO_READ_CHUNK)];
    let mut remaining = payload_len;
    while remaining > 0 {
        let to_read = remaining.min(scratch.len());
        match recv.read_exact(&mut scratch[..to_read]).await {
            Ok(()) => {}
            Err(quinn::ReadExactError::FinishedEarly(n)) => {
                return Err(SyncError::Protocol(format!(
                    "unexpected EOF reading video payload ({n} of {to_read} bytes)"
                )));
            }
            Err(err) => return Err(err.into()),
        }
        payload.extend_from_slice(&scratch[..to_read]);
        remaining -= to_read;
    }

    Ok(Some(VideoFrame {
        codec,
        flags,
        rotation_deg,
        width,
        height,
        pts_us,
        payload,
    }))
}

#[derive(Debug)]
struct QueueState {
    buf: VecDeque<VideoFrame>,
    closed: bool,
    dropped_non_keyframes: u64,
}

/// Bounded capacity-4 async video send queue. Under congestion, queued non-keyframes
/// are dropped so `CONFIG` and `KEYFRAME` frames are prioritized and latency never accumulates.
#[derive(Clone)]
pub struct VideoSendQueue {
    capacity: usize,
    state: Arc<Mutex<QueueState>>,
    notify: Arc<Notify>,
}

impl Default for VideoSendQueue {
    fn default() -> Self {
        Self::new(VIDEO_QUEUE_CAPACITY)
    }
}

impl VideoSendQueue {
    /// Creates a bounded video queue with `capacity` (minimum 1).
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            state: Arc::new(Mutex::new(QueueState {
                buf: VecDeque::with_capacity(capacity.max(1)),
                closed: false,
                dropped_non_keyframes: 0,
            })),
            notify: Arc::new(Notify::new()),
        }
    }

    /// Enqueues `frame`, dropping non-keyframes if congested. Returns `Err(SyncError::Closed)`
    /// if the queue has been closed.
    pub fn push(&self, frame: VideoFrame) -> Result<(), SyncError> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.closed {
            return Err(SyncError::Closed);
        }

        if guard.buf.len() >= self.capacity {
            // Prefer evicting the oldest queued non-priority (non-config, non-keyframe) frame.
            if let Some(pos) = guard.buf.iter().position(|f| !f.is_priority()) {
                guard.buf.remove(pos);
                guard.dropped_non_keyframes += 1;
            } else if !frame.is_priority() {
                // Queue is full of priority frames; drop incoming delta frame.
                guard.dropped_non_keyframes += 1;
                return Ok(());
            } else {
                // Queue full of priority frames and incoming is priority: evict oldest non-config.
                if let Some(pos) = guard
                    .buf
                    .iter()
                    .position(|f| (f.flags & VIDEO_FLAG_CONFIG) == 0)
                {
                    guard.buf.remove(pos);
                } else {
                    guard.buf.pop_front();
                }
            }
        }

        guard.buf.push_back(frame);
        drop(guard);
        self.notify.notify_one();
        Ok(())
    }

    /// Waits for the next [`VideoFrame`] or returns `None` once closed and drained.
    pub async fn pop(&self) -> Option<VideoFrame> {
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

    /// Returns total number of non-keyframes dropped due to backpressure.
    pub fn dropped_non_keyframes(&self) -> u64 {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .dropped_non_keyframes
    }
}

/// Drives an outgoing unidirectional `0x03` QUIC video stream from a [`VideoSendQueue`].
pub async fn run_video_sender(
    mut send: SendStream,
    queue: VideoSendQueue,
) -> Result<(), SyncError> {
    write_stream_type(&mut send, StreamType::Video).await?;
    while let Some(frame) = queue.pop().await {
        write_video_frame(&mut send, &frame).await?;
    }
    let _ = send.finish();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_frame(flags: u8, pts_us: u64, payload_len: usize) -> VideoFrame {
        VideoFrame {
            codec: VIDEO_CODEC_H264,
            flags,
            rotation_deg: 90,
            width: 720,
            height: 1600,
            pts_us,
            payload: vec![0xAA; payload_len],
        }
    }

    #[test]
    fn binary_header_round_trip() {
        let frame = make_frame(VIDEO_FLAG_KEYFRAME, 123_456_789, 512);
        let hdr = frame.encode_header().expect("encode header");
        let (codec, flags, rot, w, h, pts, len) = decode_video_header(&hdr).expect("decode header");
        assert_eq!(codec, VIDEO_CODEC_H264);
        assert_eq!(flags, VIDEO_FLAG_KEYFRAME);
        assert_eq!(rot, 90);
        assert_eq!(w, 720);
        assert_eq!(h, 1600);
        assert_eq!(pts, 123_456_789);
        assert_eq!(len, 512);

        let pkt = frame.encode_packet().expect("encode packet");
        assert_eq!(pkt.len(), VIDEO_FRAME_HEADER_BYTES + 512);
    }

    #[test]
    fn rejects_oversized_and_zero_video_frames() {
        let huge = make_frame(VIDEO_FLAG_KEYFRAME, 1, MAX_VIDEO_FRAME_BYTES + 1);
        assert!(matches!(huge.encode_header(), Err(SyncError::Protocol(_))));

        let mut bad_hdr = [0u8; VIDEO_FRAME_HEADER_BYTES];
        bad_hdr[0] = VIDEO_CODEC_H264;
        // payload_len = 0
        assert!(matches!(
            decode_video_header(&bad_hdr),
            Err(SyncError::Protocol(_))
        ));
    }

    #[tokio::test]
    async fn queue_drops_non_keyframes_and_keeps_keyframe_under_backpressure() {
        let q = VideoSendQueue::new(4);
        q.push(make_frame(VIDEO_FLAG_CONFIG, 1, 16)).expect("cfg");
        q.push(make_frame(0, 2, 16)).expect("delta1");
        q.push(make_frame(0, 3, 16)).expect("delta2");
        q.push(make_frame(0, 4, 16)).expect("delta3");

        // 5th push is a KEYFRAME: must evict delta1 (oldest non-keyframe) and keep CONFIG + KEYFRAME.
        q.push(make_frame(VIDEO_FLAG_KEYFRAME, 5, 16))
            .expect("keyframe");
        assert_eq!(q.dropped_non_keyframes(), 1);

        let mut popped = Vec::new();
        q.close();
        while let Some(f) = q.pop().await {
            popped.push((f.flags, f.pts_us));
        }
        assert_eq!(
            popped,
            vec![
                (VIDEO_FLAG_CONFIG, 1),
                (0, 3),
                (0, 4),
                (VIDEO_FLAG_KEYFRAME, 5),
            ]
        );
    }
}
