# RustyLink

<p align="center">
  <img src="docs/assets/banner.svg" alt="RustyLink — glassmorphic Phone–PC sync on a shared Rust QUIC core" width="100%"/>
</p>

<p align="center">
  <img src="docs/assets/badge-rust.svg" alt="Rust workspace"/>
  <img src="docs/assets/badge-tauri.svg" alt="Tauri v2 desktop"/>
  <img src="docs/assets/badge-android.svg" alt="Android Jetpack Compose"/>
  <img src="docs/assets/badge-protocol.svg" alt="Protocol v1 QUIC mTLS"/>
  <img src="docs/assets/badge-license.svg" alt="License MIT OR Apache-2.0"/>
</p>

A fast, lightweight, glassmorphic Phone–PC sync platform built around a **single shared Rust networking and protocol core** powering a **Tauri v2 desktop app** and a **native Android companion via Mozilla UniFFI**.

RustyLink keeps your phone and PC connected over the local network with QUIC, mutual-TLS Ed25519 Trust-On-First-Use (TOFU) pairing, clipboard sync, notification mirroring and replies, file transfer, two-way media control, quick actions, and low-latency H.264 screen mirroring with remote input.

---

## Features

<p align="center">
  <img src="docs/assets/capabilities.svg" alt="RustyLink capability matrix: clipboard sync, file transfer, notification mirroring, two-way media, quick actions, screen mirroring, remote input, and TOFU pairing" width="100%"/>
</p>

| Capability | Desktop | Android | Notes |
| :--- | :---: | :---: | :--- |
| Local peer discovery (mDNS `_rustylink._udp.local.`) | ✅ | ✅ | `mdns-sd` |
| QUIC transport + mutual TLS (`quinn` + `rustls` / `aws-lc-rs`) | ✅ | ✅ | Shared `sync-core` |
| Ed25519 TOFU QR pairing with one-time PIN | ✅ | ✅ | 6-digit PIN, 5 max failed attempts, 120s TTL |
| Device telemetry (battery, charging, network) | ✅ | ✅ | `DeviceStatus` |
| Clipboard sync with SHA-256 loop prevention | ✅ | ✅ | 3s debounce guard |
| Notification mirroring + inline `RemoteInput` replies | ✅ | ✅ | `NotificationListenerService` |
| File transfer with SHA-256 verification | ✅ | ✅ | 64 KiB chunks; disk-backed streaming with no size cap |
| Two-way media control (play/pause/next/seek, per-app volume) | ✅ | ✅ | Windows SMTC + WASAPI; Android `MediaSessionManager` |
| Auto-Pause on Call | ✅ | ✅ | Auto-pauses PC media playback during phone calls and resumes only if paused by the call (`TelephonyCallback`) |
| Quick actions (lock, sleep, mute, volume, brightness, custom allowlisted scripts) | ✅ | ✅ | Custom actions in `%APPDATA%\RustyLink\actions.json` |
| Screen mirroring (MediaProjection → WebCodecs H.264 Annex-B) | ✅ | ✅ | 2 MiB/frame cap, keyframe requests |
| Remote input (touch, scroll, key, text via Accessibility) | ✅ | ✅ | High-frequency pointer events use QUIC datagrams |
| Native glassmorphism | ✅ | ✅ | Windows 11 Mica / macOS Liquid Glass; Android Compose glass theme + Haze 1.6.10 live backdrop blur |
| System tray + custom frameless window | ✅ | — | Tauri v2 |
| Trusted-peer persistence | ✅ | ✅ | Android `SharedPreferences` |

---

## Architecture

<p align="center">
  <img src="docs/assets/architecture.svg" alt="RustyLink architecture: Tauri v2 desktop app and Jetpack Compose Android app on a shared Rust sync-core with UniFFI bridge" width="100%"/>
</p>

- **`crates/sync-core`** has **zero UI dependencies** and owns all networking, framing, cryptography, pairing, transfers, clipboard guards, media state, and the modular `SyncPlugin` trait.
- **`crates/sync-proto`** is the single source of truth for the wire format. Changes must be frozen here before updating the desktop and Android adapters.
- **`crates/sync-ffi`** exposes `SyncDaemon` and callback interfaces to Kotlin via UniFFI 0.33.
- The desktop app embeds `sync-core` directly as a Tauri backend; Android calls it through generated UniFFI bindings.

### Tech Stack

| Layer | Technologies |
| :--- | :--- |
| Rust workspace | Rust 2021, `tokio` 1, `quinn` 0.11 / `quinn-proto`, `rustls` 0.23 (`aws-lc-rs`), `mdns-sd` 0.21, `prost` 0.14, `uniffi` 0.33 |
| Desktop shell | Tauri v2, `window-vibrancy` 0.8, `arboard` 3, `smtc-suite` 2.6, `windows` 0.62 |
| Desktop frontend | React 18, TypeScript 5.7, Vite 6, Tailwind CSS 3.4, lucide-react, qrcode.react |
| Android | Kotlin 2.0.21, Jetpack Compose (BOM 2024.12.01), Haze 1.6.10 (live backdrop blur), CameraX 1.4.1, ZXing 3.5.3, Coroutines 1.9.0, AGP 8.7.3 |
| Android platform | compileSdk/targetSdk 35, minSdk 29, ABIs `arm64-v8a` + `x86_64` |

---

## Monorepo Layout

```text
rustylink/
├── crates/
│   ├── sync-proto/       # Protobuf (proto3) schemas & prost-generated wire types
│   ├── sync-core/        # QUIC, mDNS, Ed25519 TOFU pairing, plugins, protocol logic
│   └── sync-ffi/         # UniFFI bindings exposing sync-core to Android/iOS
├── apps/
│   ├── desktop/          # Tauri v2 shell + React/Tailwind glass UI
│   │   ├── src/          # React frontend (components, types, tauri IPC wrappers)
│   │   └── src-tauri/    # Rust daemon, Tauri commands/events, OS hooks
│   └── android/          # Kotlin + Jetpack Compose companion app
│       └── app/src/main/
│           ├── java/     # dev.rustylink.android + generated uniffi.sync_ffi
│           └── res/      # Launcher icons, drawables
├── docs/
│   ├── assets/           # Architecture, protocol, pairing, and capability SVGs
│   └── PROTOCOL.md       # Envelope, QUIC stream IDs, datagrams, TOFU QR schema
├── scripts/
│   └── build-ndk.ps1     # cargo-ndk + uniffi-bindgen Android binding builder
├── AGENTS.md             # Multi-agent engineering guardrails
├── plan.md               # Product roadmap and architecture decisions
├── Cargo.toml            # Rust workspace root
└── README.md
```

---

## Quick Start

### Prerequisites

- **Rust** (stable toolchain via `rustup`) with workspace targets (`rustup target add aarch64-linux-android x86_64-linux-android` for Android)
- **Node.js + npm** for the desktop frontend
- **Android SDK + NDK** (API 29+), **JDK 17**, plus:
  - `cargo install cargo-ndk`
  - `cargo install uniffi --version 0.33.0 --features cli --bin uniffi-bindgen`

### 1. Rust Core Verification

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### 2. Desktop App (`apps/desktop`)

```powershell
cd apps/desktop
npm install
npm run tauri dev
```

- **Glassmorphism:** Native Windows 11 Mica (`apply_mica`) / macOS Liquid Glass (`apply_liquid_glass`) with a 3-layer `tokens.css` system and Reduced Transparency mode.
- **Received Files:** Saved automatically to `Downloads\RustyLink\` after SHA-256 verification.
- **Frontend-only build:** `npm run build` runs `tsc && vite build`.
- **Desktop Rust checks:** Because `apps/desktop/src-tauri` is a standalone Cargo package outside the root workspace, also run `cargo fmt --check`, `cargo clippy -- -D warnings`, and `cargo test` inside `apps/desktop/src-tauri`.

### 3. Android Companion (`apps/android`)

1. Cross-compile `libsync_ffi.so` (`arm64-v8a`, `x86_64`) and regenerate `uniffi.sync_ffi` Kotlin bindings:

   ```powershell
   .\scripts\build-ndk.ps1
   ```

   Options: `-Profile debug|release` (default `release`), `-AndroidPlatform` (default `29`), `-JniLibsOut`, `-KotlinOut`, `-Offline`, `-NoFormat`. The script is idempotent and installs missing Rust Android targets unless `-Offline` is set.

2. Build the debug APK:

   ```powershell
   cd apps/android
   .\gradlew.bat assembleDebug
   ```

- **Background Sync:** Runs `SyncDaemon` inside an Android 14/15 `connectedDevice` `ForegroundService`, with `NotificationListenerService` for `RemoteInput` replies and CameraX TOFU QR pairing.
- **Received Files:** Saved automatically to `Download/RustyLink` via `MediaStore.Downloads`.

### Troubleshooting / First Run

- **Windows Defender Firewall:** On first launch, allow `rustylink-desktop` on **Private networks** for UDP mDNS (`5353`) and QUIC (`_rustylink._udp.local.`) discovery/connections.
- **Android 13–15 Sideloaded Accessibility:** When installing the debug APK directly, Android restricts Accessibility permissions for sideloaded apps. Open **App Info → 3-dot menu → Allow restricted settings** before enabling `RustyLink Remote Control` in Accessibility Settings.

---

## How It Works

### Pairing (TOFU)

<p align="center">
  <img src="docs/assets/pairing-flow.svg" alt="TOFU pairing sequence diagram between the desktop host and Android companion" width="100%"/>
</p>

- The desktop binds a pairing window and QR with a default 120-second TTL (clamped 15–600s).
- Failed pairing attempts are capped at `MAX_FAILED_PAIRING_ATTEMPTS = 5`.
- The protocol version is `PROTOCOL_VERSION = 1`; mismatches are rejected during handshake (`10s` timeout).

### Wire Protocol (`v1`)

Full details live in [`docs/PROTOCOL.md`](docs/PROTOCOL.md).

<p align="center">
  <img src="docs/assets/protocol.svg" alt="RustyLink wire protocol v1: QUIC stream IDs, 20-byte video frame header layout, Envelope oneof, and 13-byte remote input datagram layout" width="100%"/>
</p>

| Stream / Datagram | ID | Purpose |
| :--- | :---: | :--- |
| Control stream | `0x01` | Bidirectional length-prefixed `Envelope` (`Handshake`, `Ping`, clipboard, notifications, media, quick actions, mirror control, remote input) |
| File transfer stream | `0x02` | One stream per transfer: `FileOffer` → `FileAck` → 64 KiB `FileChunk`s → final `FileAck` |
| Video stream | `0x03` | Unidirectional 20-byte big-endian header + H.264 Annex-B NAL payload (max 2 MiB/frame) |
| Audio stream | `0x04` | Reserved (Opus, 8-byte PTS header) |
| Remote input datagrams | `0x02` tag | Unreliable QUIC datagrams for `TOUCH_MOVE` with `0x01` control-stream fallback |

Notable limits: `MAX_FRAME_BYTES = 16 MiB`, `MAX_HANDSHAKE_FRAME_BYTES = 64 KiB`, `FILE_CHUNK_SIZE = 64 KiB`, `VIDEO_FRAME_HEADER_BYTES = 20`, `MAX_VIDEO_FRAME_BYTES = 2 MiB`, `MAX_MEDIA_ARTWORK_BYTES = 128 KiB`, clipboard debounce `3s`.

### Desktop Internals

- **Rust backend (`apps/desktop/src-tauri`)** — `daemon.rs` hosts `DaemonState` / `DesktopSyncPlugin` and exposes Tauri commands:
  `get_daemon_snapshot`, `open_pairing_window`, `close_pairing_window`, `get_pairing_qr`, `send_notification_reply`, `send_clipboard_text`, `send_file`, `cancel_file_transfer`, `set_sync_paused`, `disconnect_peer`, `send_phone_media_control`, `control_pc_media`, `get_pc_media_state`, `get_quick_actions`, `save_custom_actions`, `run_quick_action_local`, `start_mirror_stream`, `stop_mirror_stream`, `request_mirror_keyframe`, `send_remote_input`.
- **Events emitted to the frontend** — `rustylink://peer-connection`, `rustylink://device-status`, `rustylink://notification`, `rustylink://clipboard`, `rustylink://transfer-progress`, `rustylink://sync-paused`, `rustylink://pairing-completed`, `rustylink://phone-media-state`, `rustylink://pc-media-state`, `rustylink://quick-action-result`.
- **OS hooks** (`src-tauri/src/os_hooks/`):
  - `clipboard.rs` — `arboard` polling every 450 ms with a SHA-256 debounce guard.
  - `media.rs` — Windows SMTC mirroring, WASAPI per-app volume, Auto-Pause on Call, artwork re-encode cap (128 KiB JPEG).
  - `actions.rs` — built-in `lock_pc`, `sleep_pc`, `master_mute`, `set_volume`, `set_brightness`; custom scripts are allowlisted in `%APPDATA%\RustyLink\actions.json`.
- **Frontend (`apps/desktop/src`)** — `App.tsx` orchestrates the glass UI; `lib/tauriSync.ts` wraps commands and event streams; components include the titlebar, device HUD, clipboard panel, notifications panel, media cards, file drop zone, QR pairing modal, quick-actions panel, and the WebCodecs `MirrorModal`. The window is frameless/transparent with custom minimize/maximize/close controls in `lib/tauriWindow.ts`.

### Android Internals

- **Services** (`dev.rustylink.android.service`):
  - `RustyLinkForegroundService` — persistent `connectedDevice` foreground service hosting the Rust daemon and call-state Auto-Pause.
  - `RustyLinkNotificationListener` + `PhoneMediaBridge` — notification mirroring with `RemoteInput` replies and two-way `MediaSessionManager` media control.
  - `ScreenMirrorForegroundService` — `MediaProjection` + `MediaCodec` hardware H.264 Annex-B capture.
  - `RustyLinkAccessibilityService` — injects remote touch, scroll, navigation, and text events.
- **Data layer** — `SyncRepository` / `SyncRepositoryImpl` bridge UniFFI `SyncDaemon` calls to Kotlin `Flow`s; `TrustedPeerStore` persists the pinned peer (`peer_device_id`, `peer_device_name`, `peer_fingerprint`) in `SharedPreferences` (`rustylink_trusted_peers`). `FileUriReader` resolves `ContentResolver` metadata and sanitizes filenames. Seekable providers pass a detached file descriptor straight to Rust; non-seekable providers stream in 64 KiB chunks to `cacheDir/outgoing/` and pass the temporary path, deleted in `finally`. Incoming files stage to `cacheDir/incoming/<transfer_id>.part` in Rust, then copy in 64 KiB chunks into `MediaStore.Downloads/RustyLink` before the `.part` file is deleted. There is no file-size cap.
- **UI** — Jetpack Compose with a glass theme (`GlassTheme.kt`: `RustyGlassTokens`, `GlassCard`, `GlassBackdrop`, `FloatingGlassNavBar`) and tabs from `RustyTab`: Dashboard, Files, Media, Actions; CameraX QR scanner modal; reduced-transparency accessibility toggle.

---

## Configuration

| Setting | Where | Default |
| :--- | :--- | :--- |
| Pairing window TTL | `open_pairing_window(ttl_secs)` | `120s` (clamped 15–600s) |
| Pairing PIN length | `crates/sync-core/src/pairing.rs` | minimum 6 digits, max 5 failed attempts |
| Clipboard echo debounce | `crates/sync-core/src/clipboard.rs` | `3s` |
| Desktop clipboard poll interval | `apps/desktop/src-tauri/src/os_hooks/clipboard.rs` | `450 ms` |
| Custom quick actions | `%APPDATA%\RustyLink\actions.json` | allowlisted `{ action_id, label, program, args, requires_confirm }` |
| File transfer streaming | `sync-core` `transfer.rs` + platform staging dirs | Disk-backed `.part` streaming; no size cap |
| Max media artwork size | `crates/sync-core/src/lib.rs` | `128 KiB` |
| Max video frame size | `crates/sync-core/src/stream_video.rs` | `2 MiB` |
| Desktop CSP | `apps/desktop/src-tauri/tauri.conf.json` | `default-src 'self'` (no remote origins) |
| Desktop dev server | `vite.config.ts` / `tauri.conf.json` | `http://localhost:1420` |

Incoming files stream to `.part` files in a staging directory (`Downloads\RustyLink\.part` on desktop, `cacheDir/incoming` on Android) while SHA-256 is updated incrementally. After verification, the desktop atomically moves the verified file into `Downloads\RustyLink\` with a collision-safe name. Android copies it into `MediaStore.Downloads/RustyLink` and deletes the staged `.part`. Cancelled, failed, or hash-mismatched transfers delete the `.part` file immediately.

---

## Development Workflow

### Required quality gates (Rust changes)

```powershell
cargo fmt --check
cargo clippy -- -D warnings
cargo test
```

At workspace scope:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### Contract-first rule

Never change `crates/sync-proto` fields without updating both the desktop adapter (`apps/desktop/src-tauri`) and the Android adapter (`apps/android/.../data/SyncRepositoryImpl.kt`). Freeze `.proto` changes before fanning out UI work. See [`AGENTS.md`](AGENTS.md) for multi-agent guardrails.

---

## Security Model

- **Transport:** QUIC with mutual TLS; all peers use the `rustls` default `aws-lc-rs` crypto provider.
- **Identity:** Ed25519 keypairs, self-signed certificates, SHA-256 certificate pinning, and Trust-On-First-Use verification through the pairing QR.
- **Pairing:** Ephemeral QR with one-time PIN, bounded TTL, and failed-attempt limiting.
- **Integrity:** Files are verified against SHA-256 after transfer; clipboard payloads carry source device ID + SHA-256 to prevent echo loops.
- **Least privilege:** Quick-action execution is restricted to desktop-allowlisted IDs and local custom scripts; no arbitrary remote shell commands are accepted.
- **Frontend isolation:** Tauri CSP restricts scripts and connections to `self`.

---

## Roadmap

Planned items tracked in [`plan.md`](plan.md) include off-LAN P2P connectivity via `iroh` (not yet wired into `sync-core`), disk-streamed file transfers, audio streaming (`0x04`), and HD webcam mode. See `plan.md` for the full tiered roadmap.

---

## Documentation

- [`docs/PROTOCOL.md`](docs/PROTOCOL.md) — wire protocol, stream framing, datagrams, and QR pairing schema.
- [`AGENTS.md`](AGENTS.md) — repo architecture invariants and engineering guardrails.
- [`plan.md`](plan.md) — roadmap and design decisions.

---

## License

Dual-licensed under either of:

- Apache License, Version 2.0 ([`LICENSE-APACHE`](LICENSE-APACHE))
- MIT License ([`LICENSE-MIT`](LICENSE-MIT))

at your option.
