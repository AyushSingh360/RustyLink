//! UniFFI bindings exposing `sync-core` to Android and iOS.

uniffi::setup_scaffolding!();

/// Returns the RustyLink core crate version.
#[uniffi::export]
pub fn core_version() -> String {
    let _ = sync_core::PROTOCOL_VERSION;
    env!("CARGO_PKG_VERSION").to_string()
}
