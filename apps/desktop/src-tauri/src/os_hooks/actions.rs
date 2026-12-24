//! Win32 PC Quick-Actions (`lock_pc`, `sleep_pc`, `master_mute`, `set_volume`, `set_brightness`, `ping_pc`)
//! plus allowlisted custom scripts loaded strictly from `%APPDATA%\RustyLink\actions.json`.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use sync_proto::v1::{QuickActionItem, QuickActionList, QuickActionRequest, QuickActionResult};
use tracing::{info, warn};

/// Built-in allowlisted action IDs.
pub const ACTION_LOCK_PC: &str = "lock_pc";
pub const ACTION_SLEEP_PC: &str = "sleep_pc";
pub const ACTION_MASTER_MUTE: &str = "master_mute";
pub const ACTION_SET_VOLUME: &str = "set_volume";
pub const ACTION_SET_BRIGHTNESS: &str = "set_brightness";
pub const ACTION_PING_PC: &str = "ping_pc";
pub const ACTION_RING_PHONE: &str = "ring_phone";

const BUILTIN_IDS: [&str; 7] = [
    ACTION_LOCK_PC,
    ACTION_SLEEP_PC,
    ACTION_MASTER_MUTE,
    ACTION_SET_VOLUME,
    ACTION_SET_BRIGHTNESS,
    ACTION_PING_PC,
    ACTION_RING_PHONE,
];

/// User-configured allowlisted script entry in `%APPDATA%\RustyLink\actions.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomQuickAction {
    pub action_id: String,
    pub label: String,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub requires_confirm: bool,
}

/// Combined view returned to the desktop UI config editor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickActionsConfigSnapshot {
    pub actions_json_path: String,
    pub builtin_actions: Vec<QuickActionItemView>,
    pub custom_actions: Vec<CustomQuickAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickActionItemView {
    pub action_id: String,
    pub label: String,
    pub icon: String,
    pub requires_confirm: bool,
}

/// Resolves `%APPDATA%\RustyLink\actions.json` (or `$HOME/.config/RustyLink/actions.json` on non-Windows).
pub fn actions_json_path() -> Result<PathBuf, String> {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return Ok(PathBuf::from(appdata)
            .join("RustyLink")
            .join("actions.json"));
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        return Ok(PathBuf::from(home)
            .join(".config")
            .join("RustyLink")
            .join("actions.json"));
    }
    Err("unable to locate APPDATA or HOME directory for actions.json".to_string())
}

/// Loads custom allowlisted actions strictly from `%APPDATA%\RustyLink\actions.json`.
pub fn load_custom_actions() -> Vec<CustomQuickAction> {
    let Ok(path) = actions_json_path() else {
        return Vec::new();
    };
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    match serde_json::from_str::<Vec<CustomQuickAction>>(&raw) {
        Ok(items) => sanitize_custom_actions(items),
        Err(err) => {
            warn!("failed to parse {}: {err}", path.display());
            Vec::new()
        }
    }
}

/// Validates and persists custom allowlisted actions to `%APPDATA%\RustyLink\actions.json`.
pub fn save_custom_actions_to_disk(
    actions: Vec<CustomQuickAction>,
) -> Result<Vec<CustomQuickAction>, String> {
    let path = actions_json_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
    }
    let clean = sanitize_custom_actions(actions);
    let json = serde_json::to_string_pretty(&clean).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| format!("failed to write {}: {e}", path.display()))?;
    info!(
        "saved {} custom allowlisted quick action(s) to {}",
        clean.len(),
        path.display()
    );
    Ok(clean)
}

fn sanitize_custom_actions(items: Vec<CustomQuickAction>) -> Vec<CustomQuickAction> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for mut item in items {
        item.action_id = item.action_id.trim().to_string();
        item.label = item.label.trim().to_string();
        item.program = item.program.trim().to_string();
        if item.action_id.is_empty()
            || item.program.is_empty()
            || BUILTIN_IDS.contains(&item.action_id.as_str())
            || !seen.insert(item.action_id.clone())
        {
            continue;
        }
        if item.label.is_empty() {
            item.label = item.action_id.clone();
        }
        out.push(item);
    }
    out
}

/// Returns built-in quick actions metadata for UI and wire advertisement.
pub fn builtin_quick_action_views() -> Vec<QuickActionItemView> {
    vec![
        QuickActionItemView {
            action_id: ACTION_LOCK_PC.to_string(),
            label: "Lock PC".to_string(),
            icon: "lock".to_string(),
            requires_confirm: false,
        },
        QuickActionItemView {
            action_id: ACTION_SLEEP_PC.to_string(),
            label: "Sleep PC".to_string(),
            icon: "moon".to_string(),
            requires_confirm: true,
        },
        QuickActionItemView {
            action_id: ACTION_MASTER_MUTE.to_string(),
            label: "Mute Audio".to_string(),
            icon: "volume_off".to_string(),
            requires_confirm: false,
        },
        QuickActionItemView {
            action_id: ACTION_SET_VOLUME.to_string(),
            label: "Master Volume".to_string(),
            icon: "volume_up".to_string(),
            requires_confirm: false,
        },
        QuickActionItemView {
            action_id: ACTION_SET_BRIGHTNESS.to_string(),
            label: "Brightness".to_string(),
            icon: "sun".to_string(),
            requires_confirm: false,
        },
        QuickActionItemView {
            action_id: ACTION_PING_PC.to_string(),
            label: "Ping PC".to_string(),
            icon: "ring".to_string(),
            requires_confirm: false,
        },
    ]
}

/// Builds the full allowlisted `QuickActionList` sent to the phone on connect/update.
pub fn build_quick_action_list() -> QuickActionList {
    let mut actions: Vec<QuickActionItem> = builtin_quick_action_views()
        .into_iter()
        .map(|v| QuickActionItem {
            action_id: v.action_id,
            label: v.label,
            icon: v.icon,
            requires_confirm: v.requires_confirm,
        })
        .collect();

    for custom in load_custom_actions() {
        actions.push(QuickActionItem {
            action_id: custom.action_id,
            label: custom.label,
            icon: "terminal".to_string(),
            requires_confirm: custom.requires_confirm,
        });
    }

    QuickActionList { actions }
}

/// Returns the combined built-in + custom quick-actions snapshot for the desktop UI.
pub fn get_quick_actions_snapshot() -> QuickActionsConfigSnapshot {
    let path_str = actions_json_path()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "%APPDATA%\\RustyLink\\actions.json".to_string());
    QuickActionsConfigSnapshot {
        actions_json_path: path_str,
        builtin_actions: builtin_quick_action_views(),
        custom_actions: load_custom_actions(),
    }
}

/// Executes an allowlisted quick action by exact `action_id`.
///
/// SECURITY: Unknown `action_id`s are rejected; arbitrary shell commands or arguments
/// received over QUIC are NEVER executed.
pub async fn execute_quick_action(request: &QuickActionRequest) -> QuickActionResult {
    let req_id = request.request_id.clone();
    let action_id = request.action_id.as_str();

    let outcome: Result<String, String> = match action_id {
        ACTION_LOCK_PC => lock_pc(),
        ACTION_SLEEP_PC => sleep_pc(),
        ACTION_MASTER_MUTE => toggle_master_mute(),
        ACTION_SET_VOLUME => {
            let level = request.int_value.unwrap_or(50).min(100);
            set_master_volume(level)
        }
        ACTION_SET_BRIGHTNESS => {
            let level = request.int_value.unwrap_or(50).min(100);
            set_brightness(level)
        }
        ACTION_PING_PC | ACTION_RING_PHONE => ping_pc(),
        other => execute_custom_allowlisted(other).await,
    };

    match outcome {
        Ok(msg) => QuickActionResult {
            request_id: req_id,
            ok: true,
            message: msg,
        },
        Err(err) => QuickActionResult {
            request_id: req_id,
            ok: false,
            message: err,
        },
    }
}

async fn execute_custom_allowlisted(action_id: &str) -> Result<String, String> {
    let custom = load_custom_actions()
        .into_iter()
        .find(|a| a.action_id == action_id)
        .ok_or_else(|| format!("rejected unknown or non-allowlisted action_id '{action_id}'"))?;

    let program = custom.program.clone();
    let args = custom.args.clone();
    let label = custom.label.clone();

    tokio::task::spawn_blocking(move || {
        let status = Command::new(&program)
            .args(&args)
            .status()
            .map_err(|e| format!("failed to launch '{program}': {e}"))?;
        if status.success() {
            Ok(format!("Executed '{label}'"))
        } else {
            Err(format!("'{label}' exited with status {status}"))
        }
    })
    .await
    .map_err(|e| format!("quick-action task failed: {e}"))?
}

#[cfg(target_os = "windows")]
fn lock_pc() -> Result<String, String> {
    use windows::Win32::System::Shutdown::LockWorkStation;
    unsafe { LockWorkStation() }
        .map(|_| "Workstation locked".to_string())
        .map_err(|e| format!("LockWorkStation failed: {e}"))
}

#[cfg(not(target_os = "windows"))]
fn lock_pc() -> Result<String, String> {
    Err("lock_pc is only supported on Windows".to_string())
}

#[cfg(target_os = "windows")]
fn sleep_pc() -> Result<String, String> {
    use windows::Win32::System::Power::SetSuspendState;
    let ok = unsafe { SetSuspendState(false, false, false) };
    if ok {
        Ok("PC entering sleep".to_string())
    } else {
        Err("SetSuspendState failed".to_string())
    }
}

#[cfg(not(target_os = "windows"))]
fn sleep_pc() -> Result<String, String> {
    Err("sleep_pc is only supported on Windows".to_string())
}

#[cfg(target_os = "windows")]
fn toggle_master_mute() -> Result<String, String> {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    unsafe {
        let com_init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let res: Result<String, String> = (|| {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| e.to_string())?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .map_err(|e| e.to_string())?;
            let endpoint: IAudioEndpointVolume = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| e.to_string())?;
            let currently_muted = endpoint.GetMute().map_err(|e| e.to_string())?.as_bool();
            let next_muted = !currently_muted;
            endpoint
                .SetMute(next_muted, std::ptr::null())
                .map_err(|e| e.to_string())?;
            Ok(if next_muted {
                "Master audio muted".to_string()
            } else {
                "Master audio unmuted".to_string()
            })
        })();
        if com_init.is_ok() {
            CoUninitialize();
        }
        res
    }
}

#[cfg(not(target_os = "windows"))]
fn toggle_master_mute() -> Result<String, String> {
    Err("master_mute is only supported on Windows".to_string())
}

#[cfg(target_os = "windows")]
fn set_master_volume(level_0_to_100: u32) -> Result<String, String> {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    let clamped = level_0_to_100.min(100);
    let scalar = (clamped as f32) / 100.0;

    unsafe {
        let com_init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let res: Result<String, String> = (|| {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| e.to_string())?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .map_err(|e| e.to_string())?;
            let endpoint: IAudioEndpointVolume = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| e.to_string())?;
            endpoint
                .SetMasterVolumeLevelScalar(scalar, std::ptr::null())
                .map_err(|e| e.to_string())?;
            Ok(format!("Master volume set to {clamped}%"))
        })();
        if com_init.is_ok() {
            CoUninitialize();
        }
        res
    }
}

#[cfg(not(target_os = "windows"))]
fn set_master_volume(_level_0_to_100: u32) -> Result<String, String> {
    Err("set_volume is only supported on Windows".to_string())
}

#[cfg(target_os = "windows")]
fn set_brightness(level_0_to_100: u32) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const NO_PENDING: u32 = u32::MAX;
    static IN_FLIGHT: AtomicBool = AtomicBool::new(false);
    static PENDING_LEVEL: AtomicU32 = AtomicU32::new(NO_PENDING);

    let clamped = level_0_to_100.min(100);
    if IN_FLIGHT
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        PENDING_LEVEL.store(clamped, Ordering::SeqCst);
        return Ok(format!("Display brightness queued: {clamped}%"));
    }

    struct InFlightGuard;
    impl Drop for InFlightGuard {
        fn drop(&mut self) {
            IN_FLIGHT.store(false, Ordering::SeqCst);
        }
    }
    let _guard = InFlightGuard;

    let mut target = clamped;
    let mut last_result: Result<String, String>;

    loop {
        let script = format!(
            "Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{ Timeout = [uint32]1; Brightness = [byte]{target} }} | Out-Null"
        );
        let wmi_output = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        last_result = match wmi_output {
            Ok(out) if out.status.success() => {
                Ok(format!("Display brightness set to {target}% (WMI)"))
            }
            Ok(out) => {
                if try_ddc_ci_brightness(target) {
                    Ok(format!("Display brightness set to {target}% (DDC/CI)"))
                } else {
                    let first_line = String::from_utf8_lossy(&out.stderr)
                        .lines()
                        .map(str::trim)
                        .find(|l| !l.is_empty())
                        .unwrap_or("no supported WMI or DDC/CI monitor")
                        .chars()
                        .take(120)
                        .collect::<String>();
                    Err(format!("Unable to set brightness: {first_line}"))
                }
            }
            Err(err) => {
                if try_ddc_ci_brightness(target) {
                    Ok(format!("Display brightness set to {target}% (DDC/CI)"))
                } else {
                    Err(format!("Unable to set brightness: {err}"))
                }
            }
        };

        let next = PENDING_LEVEL.swap(NO_PENDING, Ordering::SeqCst);
        if next == NO_PENDING {
            break;
        }
        target = next;
    }

    last_result
}

#[cfg(target_os = "windows")]
fn try_ddc_ci_brightness(level_0_to_100: u32) -> bool {
    use windows::core::BOOL;
    use windows::Win32::Devices::Display::{
        DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
    };
    use windows::Win32::Foundation::{LPARAM, RECT, TRUE};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};

    struct Ctx {
        level: u32,
        updated: bool,
    }

    unsafe extern "system" fn enum_cb(
        hmonitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx);
        let mut count = 0u32;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(hmonitor, &mut count).is_err() || count == 0 {
            return TRUE;
        }
        let mut monitors = vec![PHYSICAL_MONITOR::default(); count as usize];
        if GetPhysicalMonitorsFromHMONITOR(hmonitor, &mut monitors).is_ok() {
            for mon in &monitors {
                let mut min_b = 0u32;
                let mut cur_b = 0u32;
                let mut max_b = 0u32;
                if GetMonitorBrightness(mon.hPhysicalMonitor, &mut min_b, &mut cur_b, &mut max_b)
                    != 0
                    && max_b > min_b
                {
                    let target = min_b + ((max_b - min_b) * ctx.level) / 100;
                    if SetMonitorBrightness(mon.hPhysicalMonitor, target) != 0 {
                        ctx.updated = true;
                    }
                }
            }
            let _ = DestroyPhysicalMonitors(&monitors);
        }
        TRUE
    }

    let mut ctx = Ctx {
        level: level_0_to_100,
        updated: false,
    };
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_cb),
            LPARAM(&mut ctx as *mut Ctx as isize),
        );
    }
    ctx.updated
}

#[cfg(not(target_os = "windows"))]
fn set_brightness(_level_0_to_100: u32) -> Result<String, String> {
    Err("set_brightness is only supported on Windows".to_string())
}

#[cfg(target_os = "windows")]
fn ping_pc() -> Result<String, String> {
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK;
    unsafe { MessageBeep(MB_ICONASTERISK) }.map_err(|e| format!("MessageBeep failed: {e}"))?;
    Ok("Pinged PC".to_string())
}

#[cfg(not(target_os = "windows"))]
fn ping_pc() -> Result<String, String> {
    Err("ping_pc is only supported on Windows".to_string())
}
