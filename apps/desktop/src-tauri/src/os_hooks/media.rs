//! Windows SMTC media mirror, WASAPI per-app volume control, and Auto-Pause on Call state machine.

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use sync_core::MAX_MEDIA_ARTWORK_BYTES;
use sync_proto::v1::{AppVolume, MediaAction, MediaControl, MediaState};
use tracing::{info, warn};

/// Maximum dimension (px) when re-encoding album artwork to fit within 128 KB.
const MAX_ARTWORK_DIM: u32 = 320;

/// Caps raw image bytes to a valid JPEG buffer at or below `MAX_MEDIA_ARTWORK_BYTES` (128 KB).
pub fn cap_artwork_jpeg(raw: &[u8]) -> Vec<u8> {
    if raw.is_empty() {
        return Vec::new();
    }
    // Fast path: already JPEG and within the 128 KB wire cap.
    if raw.starts_with(&[0xFF, 0xD8, 0xFF]) && raw.len() <= MAX_MEDIA_ARTWORK_BYTES {
        return raw.to_vec();
    }

    let Ok(img) = image::load_from_memory(raw) else {
        return Vec::new();
    };

    for (max_dim, quality) in [(MAX_ARTWORK_DIM, 82u8), (256, 72), (192, 62), (128, 52)] {
        let resized = if img.width() > max_dim || img.height() > max_dim {
            img.resize(max_dim, max_dim, FilterType::Triangle)
        } else {
            img.clone()
        };
        let rgb = resized.to_rgb8();
        let mut buf = Cursor::new(Vec::new());
        let mut encoder = JpegEncoder::new_with_quality(&mut buf, quality);
        if encoder.encode_image(&rgb).is_ok() {
            let encoded = buf.into_inner();
            if encoded.len() <= MAX_MEDIA_ARTWORK_BYTES {
                return encoded;
            }
        }
    }

    Vec::new()
}

/// Manages PC SMTC media state, WASAPI per-app volume, and the Auto-Pause on Call state machine.
pub struct MediaService {
    state: Arc<RwLock<MediaState>>,
    paused_by_call: Arc<AtomicBool>,
    #[cfg(target_os = "windows")]
    controller: Option<smtc_suite::MediaController>,
}

impl MediaService {
    /// Starts the SMTC listener (Windows) and invokes `on_change` whenever `MediaState` updates.
    pub fn start<F>(on_change: F) -> Self
    where
        F: Fn(MediaState) + Send + Sync + 'static,
    {
        let state = Arc::new(RwLock::new(MediaState::default()));
        let paused_by_call = Arc::new(AtomicBool::new(false));
        let on_change = Arc::new(on_change);

        #[cfg(target_os = "windows")]
        let controller = {
            match smtc_suite::MediaManager::start() {
                Ok((ctrl, mut rx)) => {
                    let state_ref = Arc::clone(&state);
                    let cb = Arc::clone(&on_change);
                    tauri::async_runtime::spawn(async move {
                        while let Some(update) = rx.recv().await {
                            let changed = {
                                let mut guard = match state_ref.write() {
                                    Ok(g) => g,
                                    Err(_) => continue,
                                };
                                apply_smtc_update(&mut guard, update);
                                guard.app_volumes = list_app_volumes();
                                guard.clone()
                            };
                            cb(changed);
                        }
                    });
                    Some(ctrl)
                }
                Err(err) => {
                    warn!("SMTC MediaManager unavailable: {err}");
                    None
                }
            }
        };

        Self {
            state,
            paused_by_call,
            #[cfg(target_os = "windows")]
            controller,
        }
    }

    /// Returns the latest PC `MediaState` snapshot, refreshing WASAPI app volumes.
    pub fn snapshot(&self) -> MediaState {
        let mut snap = self.state.read().map(|g| g.clone()).unwrap_or_default();
        snap.app_volumes = list_app_volumes();
        snap
    }

    /// Returns whether playback is currently paused due to an incoming phone call.
    pub fn is_paused_by_call(&self) -> bool {
        self.paused_by_call.load(Ordering::SeqCst)
    }

    /// Executes an incoming or local `MediaControl` command, enforcing Auto-Pause on Call rules.
    pub fn handle_media_control(&self, control: MediaControl) -> Result<(), String> {
        let action = MediaAction::try_from(control.action)
            .map_err(|_| format!("unknown MediaAction: {}", control.action))?;

        match action {
            MediaAction::Play => {
                self.paused_by_call.store(false, Ordering::SeqCst);
                self.send_smtc_play()
            }
            MediaAction::Pause => self.send_smtc_pause(),
            MediaAction::Toggle => {
                self.paused_by_call.store(false, Ordering::SeqCst);
                self.send_smtc_toggle()
            }
            MediaAction::Next => self.send_smtc_next(),
            MediaAction::Previous => self.send_smtc_previous(),
            MediaAction::Seek => self.send_smtc_seek(control.seek_ms),
            MediaAction::SetAppVolume => {
                set_app_volume(&control.app_id, control.volume_0_to_100, control.muted)
            }
            MediaAction::AutoPauseCall => {
                let is_playing = self.state.read().map(|g| g.is_playing).unwrap_or(false);
                if is_playing {
                    self.paused_by_call.store(true, Ordering::SeqCst);
                    info!("Auto-Pause on Call: pausing active PC playback");
                    self.send_smtc_pause()?;
                } else {
                    self.paused_by_call.store(false, Ordering::SeqCst);
                }
                Ok(())
            }
            MediaAction::AutoResumeCall => {
                // Only resume on AUTO_RESUME_CALL if we paused it for the call.
                if self.paused_by_call.swap(false, Ordering::SeqCst) {
                    info!("Auto-Resume on Call: resuming PC playback");
                    self.send_smtc_play()?;
                }
                Ok(())
            }
            MediaAction::Unspecified => Ok(()),
        }
    }

    #[cfg(target_os = "windows")]
    fn send_smtc_command(
        &self,
        cmd: smtc_suite::SmtcControlCommand,
        label: &str,
    ) -> Result<(), String> {
        let ctrl = self
            .controller
            .as_ref()
            .ok_or_else(|| "SMTC controller unavailable".to_string())?;
        ctrl.command_tx
            .try_send(smtc_suite::MediaCommand::Control(cmd))
            .map_err(|e| format!("SMTC {label} failed: {e}"))
    }

    #[cfg(target_os = "windows")]
    fn send_smtc_play(&self) -> Result<(), String> {
        self.send_smtc_command(smtc_suite::SmtcControlCommand::Play, "Play")
    }

    #[cfg(target_os = "windows")]
    fn send_smtc_pause(&self) -> Result<(), String> {
        self.send_smtc_command(smtc_suite::SmtcControlCommand::Pause, "Pause")
    }

    #[cfg(target_os = "windows")]
    fn send_smtc_toggle(&self) -> Result<(), String> {
        let is_playing = self.state.read().map(|g| g.is_playing).unwrap_or(false);
        if is_playing {
            self.send_smtc_pause()
        } else {
            self.send_smtc_play()
        }
    }

    #[cfg(target_os = "windows")]
    fn send_smtc_next(&self) -> Result<(), String> {
        self.send_smtc_command(smtc_suite::SmtcControlCommand::SkipNext, "Next")
    }

    #[cfg(target_os = "windows")]
    fn send_smtc_previous(&self) -> Result<(), String> {
        self.send_smtc_command(smtc_suite::SmtcControlCommand::SkipPrevious, "Previous")
    }

    #[cfg(target_os = "windows")]
    fn send_smtc_seek(&self, seek_ms: u64) -> Result<(), String> {
        self.send_smtc_command(smtc_suite::SmtcControlCommand::SeekTo(seek_ms), "Seek")
    }

    #[cfg(not(target_os = "windows"))]
    fn send_smtc_play(&self) -> Result<(), String> {
        Err("SMTC is only supported on Windows".to_string())
    }
    #[cfg(not(target_os = "windows"))]
    fn send_smtc_pause(&self) -> Result<(), String> {
        Err("SMTC is only supported on Windows".to_string())
    }
    #[cfg(not(target_os = "windows"))]
    fn send_smtc_toggle(&self) -> Result<(), String> {
        Err("SMTC is only supported on Windows".to_string())
    }
    #[cfg(not(target_os = "windows"))]
    fn send_smtc_next(&self) -> Result<(), String> {
        Err("SMTC is only supported on Windows".to_string())
    }
    #[cfg(not(target_os = "windows"))]
    fn send_smtc_previous(&self) -> Result<(), String> {
        Err("SMTC is only supported on Windows".to_string())
    }
    #[cfg(not(target_os = "windows"))]
    fn send_smtc_seek(&self, _seek_ms: u64) -> Result<(), String> {
        Err("SMTC is only supported on Windows".to_string())
    }
}

#[cfg(target_os = "windows")]
fn apply_smtc_update(state: &mut MediaState, update: smtc_suite::MediaUpdate) {
    match update {
        smtc_suite::MediaUpdate::TrackChanged(info) => {
            if let Some(title) = info.title {
                state.title = title;
            }
            if let Some(artist) = info.artist {
                state.artist = artist;
            }
            if let Some(album) = info.album_title {
                state.album = album;
            }
            if let Some(pos) = info.position_ms {
                state.position_ms = pos;
            }
            if let Some(dur) = info.duration_ms {
                state.duration_ms = dur;
            }
            if let Some(status) = info.playback_status {
                state.is_playing = status == smtc_suite::PlaybackStatus::Playing;
            }
            if let Some(cover) = info.cover_data {
                state.artwork_jpeg = cap_artwork_jpeg(&cover);
            }
        }
        smtc_suite::MediaUpdate::SessionsChanged(sessions) => {
            if let Some(first) = sessions.first() {
                state.source_app = if first.display_name.is_empty() {
                    first.source_app_user_model_id.clone()
                } else {
                    first.display_name.clone()
                };
            } else {
                *state = MediaState::default();
            }
        }
        smtc_suite::MediaUpdate::SelectedSessionVanished(_) => {
            *state = MediaState::default();
        }
        _ => {}
    }
}

/// Lists active per-app WASAPI audio sessions on Windows.
#[cfg(target_os = "windows")]
pub fn list_app_volumes() -> Vec<AppVolume> {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
        ISimpleAudioVolume, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };

    unsafe {
        let com_init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut results = Vec::new();

        let result: windows::core::Result<()> = (|| {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            let session_enum = manager.GetSessionEnumerator()?;
            let count = session_enum.GetCount()?;

            for idx in 0..count {
                let Ok(ctrl) = session_enum.GetSession(idx) else {
                    continue;
                };
                let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let pid = ctrl2.GetProcessId().unwrap_or(0);
                if pid == 0 {
                    continue;
                }

                let raw_name = ctrl2
                    .GetDisplayName()
                    .ok()
                    .map(|pwstr| {
                        let s = pwstr.to_string().unwrap_or_default();
                        CoTaskMemFree(Some(pwstr.0 as *const _));
                        s
                    })
                    .unwrap_or_default();

                let display_name = if raw_name.is_empty() || raw_name.starts_with('@') {
                    process_name_from_pid(pid).unwrap_or_else(|| format!("App ({pid})"))
                } else {
                    raw_name
                };

                let Ok(vol_iface) = ctrl.cast::<ISimpleAudioVolume>() else {
                    continue;
                };
                let level = vol_iface.GetMasterVolume().unwrap_or(1.0);
                let muted = vol_iface.GetMute().map(|b| b.as_bool()).unwrap_or(false);

                results.push(AppVolume {
                    app_id: format!("pid:{pid}"),
                    display_name,
                    volume_0_to_100: (level.clamp(0.0, 1.0) * 100.0).round() as u32,
                    muted,
                });
            }
            Ok(())
        })();

        if let Err(err) = result {
            warn!("WASAPI list_app_volumes error: {err}");
        }
        if com_init.is_ok() {
            CoUninitialize();
        }
        results
    }
}

#[cfg(not(target_os = "windows"))]
pub fn list_app_volumes() -> Vec<AppVolume> {
    Vec::new()
}

/// Sets per-app WASAPI volume (`0..=100`) and mute state for the matching `app_id`.
#[cfg(target_os = "windows")]
pub fn set_app_volume(app_id: &str, volume_0_to_100: u32, muted: bool) -> Result<(), String> {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
        ISimpleAudioVolume, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    let target_pid: Option<u32> = app_id
        .strip_prefix("pid:")
        .and_then(|s| s.parse::<u32>().ok());
    let scalar = (volume_0_to_100.min(100) as f32) / 100.0;

    unsafe {
        let com_init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let res: Result<(), String> = (|| {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| e.to_string())?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .map_err(|e| e.to_string())?;
            let manager: IAudioSessionManager2 = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| e.to_string())?;
            let session_enum = manager.GetSessionEnumerator().map_err(|e| e.to_string())?;
            let count = session_enum.GetCount().map_err(|e| e.to_string())?;

            let mut matched = false;
            for idx in 0..count {
                let Ok(ctrl) = session_enum.GetSession(idx) else {
                    continue;
                };
                let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let pid = ctrl2.GetProcessId().unwrap_or(0);
                let is_match = match target_pid {
                    Some(t) => pid == t,
                    None => process_name_from_pid(pid)
                        .map(|n| n.eq_ignore_ascii_case(app_id))
                        .unwrap_or(false),
                };
                if is_match {
                    if let Ok(vol_iface) = ctrl.cast::<ISimpleAudioVolume>() {
                        vol_iface
                            .SetMasterVolume(scalar, std::ptr::null())
                            .map_err(|e| e.to_string())?;
                        vol_iface
                            .SetMute(muted, std::ptr::null())
                            .map_err(|e| e.to_string())?;
                        matched = true;
                    }
                }
            }

            if matched {
                Ok(())
            } else {
                Err(format!("audio session '{app_id}' not found"))
            }
        })();

        if com_init.is_ok() {
            CoUninitialize();
        }
        res
    }
}

#[cfg(not(target_os = "windows"))]
pub fn set_app_volume(_app_id: &str, _volume_0_to_100: u32, _muted: bool) -> Result<(), String> {
    Err("WASAPI per-app volume is only supported on Windows".to_string())
}

#[cfg(target_os = "windows")]
unsafe fn process_name_from_pid(pid: u32) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut buf = [0u16; 260];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(
        handle,
        PROCESS_NAME_FORMAT(0),
        PWSTR(buf.as_mut_ptr()),
        &mut len,
    )
    .is_ok();
    let _ = CloseHandle(handle);
    if !ok || len == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..len as usize]);
    std::path::Path::new(&full)
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::to_string)
}
