//! UniFFI bindings exposing `sync-core` to Android and iOS.

uniffi::setup_scaffolding!();

/// Returns the RustyLink core crate version.
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
