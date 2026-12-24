# RustyLink Wire Protocol (`v1`)

This document defines the Tier 1 wire contract, QUIC stream conventions, unreliable datagram format, and Ed25519 Trust-On-First-Use (TOFU) pairing payload for RustyLink.

## 1. Transport & TLS Backend

- **Transport:** QUIC (`quinn` 0.11.x) over UDP, discovered locally via mDNS (`_rustylink._udp.local`) or connected off-LAN via `iroh` relay.
- **TLS & Cryptography:** Mutual TLS via `rustls` 0.23.x.
  > **Note:** `rustls` 0.23.x defaults to the `aws-lc-rs` crypto provider (the `ring` backend is deprecated in `rustls` 0.23.48+). All peers should use the default `aws-lc-rs` provider.

## 2. QUIC Stream Conventions

Every QUIC connection multiplexes typed streams. Each stream begins with a 1-byte **Stream Type ID** header:

| Stream Type ID | Direction | Purpose | Framing |
| :--- | :--- | :--- | :--- |
| `0x01` | Bidirectional | **Control Stream** | Length-prefixed (`u32` big-endian) `rustylink.sync.v1.Envelope` |
| `0x02` | Bidirectional | **File Transfer Stream** | Length-prefixed (`u32` big-endian) `Envelope` (`FileOffer`, `FileChunk`, `FileAck`) |
| `0x03` | Unidirectional | **Video Stream (Tier 3)** | 20-byte big-endian binary header + raw H.264 Annex-B NAL payload (max 2 MB/frame) |
| `0x04` | Unidirectional | **Audio Stream (Tier 3)** | 18-byte big-endian binary header + Opus or PCM payload (max 64 KiB/packet) |

### Control Stream (`0x01`)
Opened immediately after QUIC handshake completes. Carries:
- `Handshake` (must be the first message on the control stream)
- `Ping` (keepalive / RTT measurement)
- `DeviceStatus` (battery, charging state, network type)
- `Notification` / `NotificationReply`
- `ClipboardPayload` (includes `source_device_id` and `sha256` for loop prevention)
- `MediaState` / `MediaControl` (two-way playback metadata, per-app volumes, `artwork_jpeg` capped at 128 KB, and `AUTO_PAUSE_CALL` / `AUTO_RESUME_CALL` call triggers)
- `QuickActionList` / `QuickActionRequest` / `QuickActionResult` (desktop-allowlisted quick-action IDs only; no arbitrary shell commands)
- `MirrorControl` / `RemoteInputEvent` (screen mirroring start/stop/keyframe and reliable touch-down/up/key/text input; `MirrorControl.include_audio` defaults to `true` when absent)
- `OpenUrl` (desktop-to-phone request to open a validated `http://` or `https://` URL; max 2048 bytes)
- `FindMyPhone` (start or stop the alarm-volume phone ringer)

### Video Stream (`0x03`)
Unidirectional QUIC stream opened by the mirroring sender. After the 1-byte `0x03` stream type header, each frame has a **20-byte big-endian binary header**:

| Offset | Size | Type | Field |
| :--- | :--- | :--- | :--- |
| `0` | 1 | `u8` | `codec` (`1` = H.264 Annex-B) |
| `1` | 1 | `u8` | `flags` bitmask (`0x01` = `CONFIG` SPS/PPS, `0x02` = `KEYFRAME`) |
| `2` | 2 | `u16` | `rotation_deg` (`0`, `90`, `180`, `270`) |
| `4` | 2 | `u16` | `width` |
| `6` | 2 | `u16` | `height` |
| `8` | 8 | `u64` | `pts_us` (presentation timestamp in microseconds) |
| `16` | 4 | `u32` | `payload_len` (max `2,097,152` bytes / 2 MiB) |
| `20` | `payload_len` | `bytes` | Raw Annex-B NAL unit bytes |

### Audio Stream (`0x04`)
Unidirectional QUIC stream opened by the mirroring sender when `MirrorControl.include_audio` is not explicitly `false`. After the 1-byte `0x04` stream type header, each packet has an **18-byte big-endian binary header**:

| Offset | Size | Type | Field |
| :--- | :--- | :--- | :--- |
| `0` | 1 | `u8` | `codec` (`1` = Opus, `2` = PCM signed 16-bit little-endian interleaved) |
| `1` | 1 | `u8` | `channels` (`1`–`8`; default `2`) |
| `2` | 4 | `u32` | `sample_rate` in Hz (`8,000`–`192,000`; default `48,000`) |
| `6` | 8 | `u64` | `pts_us` (presentation timestamp in microseconds) |
| `14` | 4 | `u32` | `payload_len` (`1`–`65,536` bytes; max 64 KiB) |
| `18` | `payload_len` | `bytes` | Raw codec payload (Opus packet without CSD, or 20 ms stereo PCM = 3,840 bytes) |

Encode/decode rules:
- Reject unknown codec IDs, zero or out-of-range channels, sample rates outside 8–192 kHz, empty payloads, and payloads over 64 KiB.
- Reject truncated or oversized headers; read payloads incrementally so a forged length cannot force a large allocation.
- The sender keeps a bounded capacity-8 drop-oldest queue. Audio always stays real-time and never blocks behind video; dropped frames are counted.
- 20 ms stereo 48 kHz PCM frames are 960 sample frames × 2 channels × 2 bytes = 3,840 bytes.

### Unreliable Remote Input Datagrams (`0x02` Tag)
High-frequency `RemoteInputKind::TOUCH_MOVE` events are sent as QUIC unreliable datagrams (`0x02` 1-byte tag followed by Protobuf-encoded `RemoteInputEvent`), falling back to Control Stream `0x01` if datagrams are disabled.

### File Transfer Stream (`0x02`)
A dedicated stream is opened per file transfer to avoid head-of-line blocking on the control stream. Transfers are disk-backed and have **no file-size cap**; `total_size` and all offsets are `u64`.
1. Sender computes SHA-256 in a streaming 64 KiB pass over the source file (path or owned fd), then sends `FileOffer` (`transfer_id`, `file_name`, `total_size`, SHA-256, optional resume offset).
2. Receiver replies with `FileAck` (accepted/rejected + resume offset).
3. Sender streams `FileChunk` messages (64 KiB chunks) read directly from disk without loading the file into memory.
4. Receiver writes each chunk sequentially to `<staging_dir>/<transfer_id>.part` and updates an incremental SHA-256 hasher.
5. On completion, the receiver verifies final size and SHA-256 against `FileOffer.sha256`, sends the final `FileAck`, and hands the verified `.part` path to the platform callback for final storage. The `.part` file is deleted immediately on cancel, stream error, or hash mismatch.
6. Progress callbacks (`on_transfer_progress`) emit on start, completion/failure, and at most every ~150 ms or 1% progress delta, so multi-GB transfers do not flood UI IPC.

The per-frame limit (`MAX_FRAME_BYTES = 16 MiB`) and `FILE_CHUNK_SIZE = 64 KiB` remain unchanged.

## 3. Unreliable QUIC Datagrams (Tier 2 Trackpad / Input)

Low-latency pointer and scroll events use QUIC unreliable datagrams (`send_datagram`) to avoid retransmission stalls.

**Binary Layout (13 bytes, big-endian):**

| Offset | Size | Type | Field |
| :--- | :--- | :--- | :--- |
| `0` | 1 | `u8` | `version` (`0x01`) |
| `1` | 1 | `u8` | `event_type` (`1` = move, `2` = scroll, `3` = button) |
| `2` | 2 | `i16` | `dx` (pointer delta X or horizontal scroll) |
| `4` | 2 | `i16` | `dy` (pointer delta Y or vertical scroll) |
| `6` | 1 | `u8` | `buttons` bitmask (`bit 0` = left, `bit 1` = right, `bit 2` = middle) |
| `7` | 1 | `u8` | `modifiers` bitmask (`bit 0` = ctrl, `bit 1` = shift, `bit 2` = alt, `bit 3` = meta) |
| `8` | 4 | `u32` | `seq` (monotonic sequence number; out-of-order stale datagrams are dropped) |
| `12` | 1 | `u8` | `reserved` (`0x00`) |

## 4. Ed25519 TOFU QR Pairing Payload

During initial pairing, the desktop host generates an Ed25519 keypair and self-signed mTLS certificate, then displays a QR code containing UTF-8 JSON:

```json
{
  "v": 1,
  "device_id": "550e8400-e29b-41d4-a716-446655440000",
  "device_name": "Workstation-PC",
  "lan_ip": "192.168.1.42",
  "port": 44330,
  "cert_fingerprint": "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
  "one_time_pin": "849201"
}
```

### Verification Flow
1. Phone scans the QR code and connects to `lan_ip:port` over QUIC.
2. Phone verifies the server's TLS certificate SHA-256 fingerprint matches `cert_fingerprint` (TOFU pin).
3. Phone sends `Handshake` containing its own `device_id`, `device_name`, and `one_time_pin`.
4. Desktop verifies `one_time_pin`, pins the phone's client certificate fingerprint, and replies with `Handshake` (`accepted = true`).
