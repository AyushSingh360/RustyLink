# RustyLink — Multi-Agent Architecture & Engineering Guardrails

RustyLink is a fast, lightweight, glassmorphic Phone-PC sync platform built around a **single shared Rust networking and protocol core** powering a **Tauri v2 desktop app** and a **native Android companion via UniFFI**.

## Monorepo Architecture Invariants

1. **Shared Rust Core (`crates/sync-core`, `crates/sync-proto`, `crates/sync-ffi`)**
   - `crates/sync-proto`: Single source of truth for all `.proto` definitions and `prost`-generated Rust types.
   - `crates/sync-core`: Pure Rust (`tokio`, `quinn` QUIC, `rustls`, `mdns-sd`, `iroh` off-LAN fallback). **Zero UI dependencies.** Implements `_rustylink._udp.local` mDNS discovery, Ed25519 Trust-On-First-Use (TOFU) pairing, mutual TLS certificate pinning, and the modular `SyncPlugin` trait.
   - `crates/sync-ffi`: Mozilla `UniFFI` bindings (`cargo-ndk`) exposing `sync-core` to Android/iOS.

2. **Desktop App (`apps/desktop`)**
   - **Tauri v2** (`src-tauri/` in Rust + React, TypeScript, Tailwind CSS).
   - Native OS frosted glass via `window-vibrancy` (`apply_mica` on Windows 11, `apply_liquid_glass` / `apply_vibrancy` on macOS) — **never** use `apply_acrylic` or `apply_blur` as default on Windows 11 due to drag/resize lag.
   - Frameless transparent window (`"transparent": true`, `"decorations": false` in `tauri.conf.json`) with CSS `backdrop-filter` glass layers and a single `tokens.css` design token source.
   - Desktop OS hooks: `arboard` (clipboard with SHA-256 loop prevention), `enigo` (input injection), Windows SMTC / Linux MPRIS.

3. **Android Companion (`apps/android`)**
   - **Kotlin + Jetpack Compose + UniFFI** (`arm64-v8a`, `x86_64` via `cargo-ndk`).
   - Must run the Rust client inside a persistent `ForegroundService` (`connectedDevice` type) to survive Doze mode and OEM battery killers.
   - Native hooks: `NotificationListenerService` + `RemoteInput`, `MediaProjection` + `MediaCodec`, `TelephonyCallback`, CameraX QR scanner.

## Mandatory Quality Gates

Before completing **any** Rust task, all three gates must pass:

```powershell
cargo fmt --check
cargo clippy -- -D warnings
cargo test
```

## Multi-Agent Workflow Rules

- **Contract-First:** Never modify `sync-proto` fields without updating both desktop and mobile adapters. Freeze `.proto` changes before fanning out to `rust-core-engineer`, `tauri-glass-ui`, and `android-companion`.
- **Scoped Execution:** Keep Rust, Tauri UI, and Android work in their respective subagent roles.
- **No Unsolicited Scaffolding:** Do not invent new crates, apps, or dependencies outside `PLAN.md` without explicit approval.
