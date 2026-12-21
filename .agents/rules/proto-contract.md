---
trigger: glob
globs: "*.proto, **/crates/sync-proto/**"
description: "Protobuf schema backward-compatibility and framing rules for RustyLink."
---

# Protobuf Contract Guardrails

1. **Contract-First Discipline**: `crates/sync-proto` is the single source of truth for all wire messages (`Handshake`, `Notification`, `Clipboard`, `FileChunk`, `InputEvent`, `MediaState`) and QUIC stream conventions.
2. **Breaking Change Prevention**:
   - Never reuse or renumber existing Protobuf field tags.
   - Never remove or change the type of an existing field without a documented migration plan in `docs/PROTOCOL.md`.
3. **Cross-Platform Adapter Sync**:
   - Never modify `sync-proto` fields without updating both desktop (`apps/desktop`) and mobile (`apps/android` / `crates/sync-ffi`) adapters.
   - Freeze and verify `crates/sync-proto` (`cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`) before fanning out adapter work.
