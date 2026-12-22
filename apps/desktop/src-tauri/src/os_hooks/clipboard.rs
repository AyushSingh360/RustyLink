//! OS clipboard watcher powered by `arboard` with `sync-core` SHA-256 loop protection.

use arboard::Clipboard;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use sync_core::{sha256_hex, ClipboardGuard};
use tracing::{debug, warn};

/// Polling interval for the OS clipboard watcher thread.
const CLIPBOARD_POLL_INTERVAL: Duration = Duration::from_millis(450);

/// Event emitted when a local OS clipboard change passes the loop guard.
#[derive(Debug, Clone)]
pub struct LocalClipboardChange {
    pub source_device_id: String,
    pub sha256: String,
    pub mime_type: String,
    pub text: String,
}

/// Background OS clipboard watcher thread handle.
pub struct ClipboardWatcher {
    stop_flag: Arc<AtomicBool>,
    join_handle: Option<JoinHandle<()>>,
}

impl ClipboardWatcher {
    /// Spawns a background thread polling the OS clipboard via `arboard`.
    ///
    /// Local changes are checked against `guard.prepare_outgoing(...)` so remote
    /// updates written to the local clipboard are never echoed back.
    pub fn spawn<F>(
        local_device_id: String,
        guard: Arc<ClipboardGuard>,
        paused: Arc<AtomicBool>,
        on_local_change: F,
    ) -> Self
    where
        F: Fn(LocalClipboardChange) + Send + 'static,
    {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop_flag);

        let handle = thread::Builder::new()
            .name("rustylink-clipboard".to_string())
            .spawn(move || {
                let mut clipboard = match Clipboard::new() {
                    Ok(cb) => cb,
                    Err(err) => {
                        warn!("arboard clipboard unavailable: {err}");
                        return;
                    }
                };

                // Seed last_seen_sha256 so startup does not broadcast pre-existing clipboard.
                let mut last_seen_sha256 = clipboard
                    .get_text()
                    .ok()
                    .map(|t| sha256_hex(t.as_bytes()))
                    .unwrap_or_default();

                while !thread_stop.load(Ordering::Relaxed) {
                    thread::sleep(CLIPBOARD_POLL_INTERVAL);
                    if thread_stop.load(Ordering::Relaxed) {
                        break;
                    }
                    if paused.load(Ordering::Relaxed) {
                        continue;
                    }

                    let Ok(text) = clipboard.get_text() else {
                        continue;
                    };
                    if text.is_empty() {
                        continue;
                    }

                    let digest = sha256_hex(text.as_bytes());
                    if digest == last_seen_sha256 {
                        continue;
                    }
                    last_seen_sha256 = digest;

                    // Drop echoed hashes that originated from a remote peer.
                    let Some(approved_sha256) = guard.prepare_outgoing(text.as_bytes()) else {
                        debug!("clipboard watcher suppressed echo loop");
                        continue;
                    };

                    on_local_change(LocalClipboardChange {
                        source_device_id: local_device_id.clone(),
                        sha256: approved_sha256,
                        mime_type: "text/plain".to_string(),
                        text,
                    });
                }
            })
            .ok();

        Self {
            stop_flag,
            join_handle: handle,
        }
    }

    /// Signals the clipboard watcher thread to exit and joins it.
    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ClipboardWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Applies a remote clipboard text payload to the OS clipboard via `arboard`.
pub fn write_os_clipboard_text(text: &str) -> Result<(), String> {
    let mut clipboard =
        Clipboard::new().map_err(|err| format!("failed to open OS clipboard: {err}"))?;
    clipboard
        .set_text(text.to_string())
        .map_err(|err| format!("failed to write OS clipboard: {err}"))
}
