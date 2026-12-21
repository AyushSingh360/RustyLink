# RustyLink: Rust-Powered Glassmorphic Phone-PC Sync Plan

A fast, lightweight, glassmorphic alternative to Microsoft Phone Link built around a **single shared Rust networking and protocol core** powering a **Tauri v2 desktop app** and a **native Android companion via UniFFI**, orchestrated in **Google Antigravity**.

## 1. Architecture & Tech Stack

| Layer                            | Technology                                                                            | Why It Fits                                                                                                                                                                                                 |
| -------------------------------- | ------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Shared Core (`sync-core`)**    | Rust, `tokio`, `quinn` (QUIC), `rustls`, `prost` (Protobuf), `mdns-sd`                | QUIC multiplexes control messages, file streams, and video frames over one encrypted connection without head-of-line blocking and handles Wi-Fi switches gracefully.                                        |
| **Desktop App (`apps/desktop`)** | **Tauri v2** (Rust backend + React, TypeScript, Tailwind CSS) + `window-vibrancy`     | Native OS frosted glass (`apply_mica` on Windows 11, `apply_liquid_glass` on macOS 26+) paired with CSS `backdrop-filter` glass layers and a lightweight Rust system daemon.                                |
| **Mobile App (`apps/android`)**  | Kotlin + Jetpack Compose + **Mozilla `UniFFI`** (`cargo-ndk`)                         | Android requires native services for notifications, SMS/calls, screen capture, and persistent background sockets. `UniFFI` compiles the Rust core into a `.so` library with auto-generated Kotlin bindings. |
| **Desktop OS Hooks**             | `arboard` (clipboard), `enigo` (mouse/keyboard injection), Windows SMTC / Linux MPRIS | Pure-Rust crates for cross-device clipboard, remote trackpad/keyboard control, and media sync.                                                                                                              |
| **Off-LAN Remote Sync**          | `iroh` (P2P hole-punching + encrypted relay)                                          | Keeps devices connected on mobile data or different Wi-Fi networks without requiring port forwarding.                                                                                                       |

> **Platform Scope Note:** Start with **PC + Android**. iOS strictly sandboxes SMS access, third-party notification replies, persistent background sockets, and screen control. Because the networking engine lives in `sync-core`, a lighter SwiftUI iOS companion (clipboard, AirDrop-style file drop, media remote) can be added later reusing the same Rust core via `UniFFI`.

### Monorepo Directory Structure

```text
rustylink/
├── docs/
│   ├── ARCHITECTURE.md       # System diagram, threat model, state machines
│   └── PROTOCOL.md           # Protobuf message contracts & QUIC stream IDs
├── crates/
│   ├── sync-proto/           # .proto files + generated Rust types
│   ├── sync-core/            # QUIC transport, mDNS discovery, E2EE pairing, plugins
│   └── sync-ffi/             # UniFFI bindings exposing sync-core to Android/iOS
├── apps/
│   ├── desktop/              # Tauri v2 (src-tauri/ in Rust + React Glass UI)
│   └── android/              # Kotlin + Jetpack Compose + ForegroundService
└── Cargo.toml                # Rust workspace root
```

## 2. Feature Blueprint

Build in strict tiers to reach a usable daily driver quickly without stalling on edge cases.

| Tier                                | Features                                                                                                                                                                                                 | Key Technical Mechanism                                                                                                                               |
| ----------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Tier 1: Phone Link Parity (MVP)** | Encrypted QR pairing, real-time notifications with inline replies, bi-directional text/image clipboard, resumable drag-and-drop file transfer, live battery/network/charging HUD                         | Ed25519 TOFU pairing, Android `NotificationListenerService` + `RemoteInput`, `arboard`, parallel QUIC file streams with SHA-256 checks                |
| **Tier 2: Beyond Phone Link**       | **Phone-as-Trackpad & Keyboard**, **Media Remote & Auto-Pause on Call**, **Remote Phone File Browser**, **Cross-Device Clipboard History**, **Quick Action Macros** (lock, sleep, run custom PC scripts) | Unreliable QUIC datagrams for sub-10 ms cursor movement (`enigo`), OS media session APIs, SFTP-like directory RPCs, SQLite (`rusqlite`) history store |
| **Tier 3: Power-User Flagships**    | **Low-Latency Screen Mirroring & Multi-App Streaming**, **Phone-as-HD-Webcam & Mic**, **Audio Routing** (stream phone audio to PC speakers), **Off-LAN Sync**                                            | Android `MediaProjection` + hardware `MediaCodec` (H.264/H.265) over QUIC decoded via WebCodecs on PC; Opus audio stream; `iroh` P2P relay            |

## 3. Step-by-Step Build Plan in Antigravity

Treat yourself as the **architect and reviewer**, and let Antigravity agents execute bounded, verifiable milestones using **Implementation Plans**, **Agent Skills**, **Artifacts**, and parallel **Subagents**.

### Step 1: Lock Down Architecture & Antigravity Workspace Guardrails

_Complete before generating any feature code._

- [ ] Create the monorepo folder structure (`docs/`, `crates/`, `apps/`).
- [ ] Write `docs/PROTOCOL.md` defining every message envelope (`Handshake`, `Notification`, `Clipboard`, `FileChunk`, `InputEvent`, `MediaState`) and QUIC stream convention.
- [ ] Configure **Workspace Rules** and reusable **Agent Skills** enforcing:
  1. `cargo fmt --check`, `cargo clippy -- -D warnings`, and `cargo test` must pass before finishing any Rust task.
  2. Never modify `sync-proto` fields without updating both desktop and mobile adapters.
  3. Enforce a single **Glassmorphism Design Token** file (`tokens.css`) so agents never invent mismatched blurs, opacities, or border colors.
- [ ] Have the agent generate an **Implementation Plan Artifact** for the workspace skeleton, review it in the Side Panel, and approve.

### Step 2: Build and Stress-Test the Shared Rust Core (`sync-core`)

_Pure Rust — zero UI dependencies._

- [ ] Implement `sync-proto` with `prost` for compact binary framing.
- [ ] Implement local device discovery using `mdns-sd` broadcasting `_rustylink._udp.local`.
- [ ] Implement **Trust-On-First-Use (TOFU) pairing**: PC generates an Ed25519 keypair and displays a QR code containing `{device_id, lan_ip, port, cert_fingerprint, one_time_pin}`; phone scans it and verifies the mutual TLS (`rustls`) certificate pin on connect.
- [ ] Build a modular plugin trait (`SyncPlugin`) in `sync-core` so every feature registers its own message type and stream handler cleanly.
- [ ] Run an end-to-end Rust integration test spinning up two mock peers over `127.0.0.1` transferring a 50 MB file and 100 concurrent notifications.

### Step 3: Build the Tauri v2 Desktop App & Glassmorphism Design System

_Visually verify in Antigravity's built-in Side Panel Browser._

- [ ] Scaffold `apps/desktop` with Tauri v2, React, TypeScript, and Tailwind CSS.
- [ ] Configure `tauri.conf.json` with `"transparent": true` and `"decorations": false` for a frameless window, and grant window drag/minimize/close permissions in `src-tauri/capabilities/default.json`.
- [ ] Set `html, body { background: transparent; }` and attach OS-level translucency in `src-tauri/src/lib.rs` via `window-vibrancy` (`apply_mica` on Windows 11, `apply_liquid_glass` / `apply_vibrancy` on macOS).
- [ ] Build a 3-layer glass UI in Tailwind CSS:
  - **Base layer:** Native OS Mica/Vibrancy backdrop.
  - **Card layer:** Translucent tinted panels (`bg-white/10` or `bg-zinc-900/45`), `backdrop-blur-xl`, subtle 1px top-lit specular border (`border-white/20`), and a faint SVG noise overlay to prevent gradient banding.
  - **Accessibility toggle:** Include a "Reduced Transparency" mode for readability and low-end GPUs.
- [ ] Use Antigravity's built-in browser subagent to capture screenshots of light/dark/accent states and polish spacing and contrast before wiring Tauri commands.

### Step 4: Bridge `sync-core` to Android via UniFFI

_Target Android 10+ first._

- [ ] Create `crates/sync-ffi` exposing a high-level API (`start_daemon`, `pair_with_qr`, `send_file`, `send_notification_reply`, and callback traits for incoming events).
- [ ] Configure `cargo-ndk` to cross-compile `sync-ffi` for `arm64-v8a` (physical phones) and `x86_64` (emulators), and generate Kotlin bindings with `uniffi-bindgen`.
- [ ] In `apps/android`, wrap the Rust runtime inside a persistent Android `ForegroundService` (`connectedDevice` type) so Android does not kill the QUIC socket when the screen turns off.
- [ ] Build a matching dark-glass Jetpack Compose UI (`RenderEffect.createBlurEffect` on Android 12+ with translucent fallback) and a CameraX QR scanner to complete the first real PC-to-Phone handshake.

### Step 5: Deliver Tier 1 MVP (Notifications, Clipboard, File Drop)

_First daily-driver milestone._

- [ ] **Notifications:** Hook Android's `NotificationListenerService` to forward app icons (cached by package name hash), title, body, and `RemoteInput` reply actions to PC. Display native OS toast notifications plus a glassmorphic notification center in Tauri.
- [ ] **Bi-directional Clipboard:** Watch system clipboard changes on PC via `arboard` and on Android (foreground/IME/quick-tile triggers), tagging each payload with a source device ID and SHA-256 hash to prevent infinite sync loops.
- [ ] **Resumable File Transfer:** Stream files in 64 KB chunks over dedicated QUIC streams with real-time progress bars, pause/resume offset tracking, and drag-and-drop directly onto the glass desktop window.
- [ ] **System Tray Daemon:** Minimize the Tauri window to the system tray so sync stays active while idle.

### Step 6: Parallelize Tier 2 Power Features with Antigravity Subagents

_One isolated plugin and conversation thread per feature._

- [ ] **Agent A — Remote Trackpad & Keyboard:** Stream pointer deltas and two-finger scroll events from Android over **QUIC unreliable datagrams** into `enigo` on PC.
- [ ] **Agent B — Media Controller & Call Auto-Pause:** Hook Windows SMTC / Linux MPRIS to show album art and playback controls on the phone; detect Android `TelephonyCallback` ringing state to automatically pause PC media and mute the PC mic during calls.
- [ ] **Agent C — Remote Phone File Explorer & Clipboard History:** Add RPC commands to browse, preview thumbnails, and pull/push files from Android shared storage inside a glassmorphic file pane; persist encrypted clipboard history locally in SQLite.
- [ ] Review each agent's **Walkthrough Artifact** and diff before merging into `main`.

### Step 7: Build Screen Mirroring, Off-LAN Sync & Release Packaging

_Performance tuning and distribution._

- [ ] **Screen Mirroring:** Capture Android display via `MediaProjection`, encode hardware H.264/H.265 with `MediaCodec` (low-latency CBR mode, 60 fps target), stream NAL units over a dedicated QUIC stream, and decode inside Tauri using **WebCodecs `VideoDecoder`** onto a `<canvas>` overlay. Forward mouse/keyboard input back to Android's `AccessibilityService`.
- [ ] **Off-LAN Fallback:** Integrate `iroh` so if mDNS local discovery times out, both devices automatically fall back to encrypted hole-punched P2P or relay connections.
- [ ] **Benchmarking & Packaging:** Profile idle RAM (target `< 40 MB` on PC), Android battery drain, and glass frame rate during window dragging. Bundle desktop installers (`.msi`/`.nsis`, `.dmg`, `.AppImage`) with Tauri's updater plugin and sign the release Android `.apk`/`.aab`.

## 4. Critical Engineering Pitfalls to Avoid

- **Windows 11 Acrylic Drag Lag:** In `window-vibrancy`, `apply_acrylic` and `apply_blur` suffer from severe lag when dragging or resizing windows on Windows 11 builds 22000+. Default to **`apply_mica`** (or Mica Alt) on Windows 11 and layer custom CSS glass tints on top so resizing stays at 60+ fps.
- **Android Battery Killers:** Stock Android Doze mode and aggressive OEM power managers (Xiaomi, Samsung, OnePlus) kill background sockets within minutes. Always run the Rust client inside a `ForegroundService` (`connectedDevice` type) and include an in-app onboarding card guiding users to disable battery optimization.
- **Clipboard Sync Infinite Loops:** Updating the PC clipboard from the phone immediately triggers the PC's local clipboard watcher. Always store the SHA-256 hash of the last received payload and ignore matching local change events within a short debounce window.
- **AI Agent Drift on Multi-Language Repos:** Never ask a single Antigravity agent to build a full-stack feature across Rust, Kotlin, and React in one prompt. Always update `sync-proto` first, commit it, and then spin up separate scoped tasks for Rust, Desktop, and Android against that frozen contract.
