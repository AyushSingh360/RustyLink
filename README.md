# RustyLink

A fast, lightweight, glassmorphic Phone–PC sync platform built around a **single shared Rust networking and protocol core** powering a **Tauri v2 desktop app** and a **native Android companion via Mozilla UniFFI**.

## Monorepo Layout

```text
rustylink/
├── crates/
│   ├── sync-proto/     # Protobuf (proto3) schemas & prost-generated wire types
│   ├── sync-core/      # QUIC (quinn + rustls aws-lc-rs), mDNS, Ed25519 TOFU pairing, plugins
│   └── sync-ffi/       # UniFFI bindings exposing sync-core to Android/iOS
├── apps/
│   ├── desktop/        # Tauri v2 (Windows 11 Mica / macOS Liquid Glass) + React/Tailwind UI
│   └── android/        # Kotlin + Jetpack Compose + connectedDevice ForegroundService
├── docs/
│   └── PROTOCOL.md     # Wire envelope, QUIC stream IDs, datagrams, TOFU QR JSON schema
└── scripts/
    └── build-ndk.ps1   # Idempotent cargo-ndk + uniffi-bindgen Kotlin build script
```

## Quick Start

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

### 3. Android Companion (`apps/android`)

1. Cross-compile `libsync_ffi.so` (`arm64-v8a`, `x86_64`) and generate `uniffi.sync_ffi` Kotlin bindings:

   ```powershell
   .\scripts\build-ndk.ps1
   ```

2. Build the debug APK:

   ```powershell
   cd apps/android
   .\gradlew assembleDebug
   ```

- **Background Sync:** Runs `SyncDaemon` inside an Android 14/15 `connectedDevice` `ForegroundService`, with `NotificationListenerService` for `RemoteInput` replies and CameraX TOFU QR pairing.
- **Received Files:** Saved automatically to `Download/RustyLink` via `MediaStore.Downloads`.
