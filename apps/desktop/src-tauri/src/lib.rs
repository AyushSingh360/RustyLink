//! RustyLink Tauri v2 desktop backend: native glass backdrop, system tray daemon, and live `sync-core` IPC.

mod daemon;
pub mod os_hooks;

use daemon::{DaemonState, EVT_SYNC_PAUSED};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent};

/// Configures native OS frosted glass backdrops, system tray daemon, and live `sync-core` IPC.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if let Err(err) = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .ok_or("main webview window not found")?;

            #[cfg(target_os = "windows")]
            {
                // Always prefer Mica on Windows 11; apply_acrylic/apply_blur cause drag/resize lag.
                if let Err(err) = window_vibrancy::apply_mica(&window, Some(true)) {
                    eprintln!("RustyLink: Mica effect unavailable on this Windows build: {err}");
                }
            }

            #[cfg(target_os = "macos")]
            {
                use window_vibrancy::{
                    apply_liquid_glass, apply_vibrancy, LiquidGlassOptions, NSGlassEffectViewStyle,
                    NSVisualEffectMaterial,
                };

                let options = LiquidGlassOptions::new(NSGlassEffectViewStyle::Clear).radius(16.0);
                if let Err(err) = apply_liquid_glass(&window, options) {
                    eprintln!(
                        "RustyLink: apply_liquid_glass unavailable ({err}); falling back to HUD vibrancy"
                    );
                    if let Err(fallback_err) =
                        apply_vibrancy(&window, NSVisualEffectMaterial::HudWindow, None, None)
                    {
                        eprintln!("RustyLink: macOS vibrancy unavailable: {fallback_err}");
                    }
                }
            }

            let daemon = DaemonState::start(app.handle().clone())?;
            app.manage(daemon);

            // Build persistent system tray daemon menu.
            let show_item = MenuItem::with_id(app, "show", "Show RustyLink", true, None::<&str>)?;
            let pause_item = MenuItem::with_id(app, "pause", "Pause Sync", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let tray_menu = Menu::with_items(app, &[&show_item, &pause_item, &quit_item])?;

            let pause_item_handle = pause_item.clone();
            let mut tray_builder = TrayIconBuilder::new()
                .menu(&tray_menu)
                .tooltip("RustyLink — Phone-PC Sync")
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    "pause" => {
                        if let Some(state) = app.try_state::<DaemonState>() {
                            let paused = state.toggle_paused();
                            let label = if paused { "Resume Sync" } else { "Pause Sync" };
                            let _ = pause_item_handle.set_text(label);
                            let _ = app.emit(EVT_SYNC_PAUSED, paused);
                        }
                    }
                    "quit" => {
                        if let Some(state) = app.try_state::<DaemonState>() {
                            state.shutdown();
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            tray_builder.build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            // Minimize/close-to-tray so sync-core stays active in the background.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            daemon::get_daemon_snapshot,
            daemon::open_pairing_window,
            daemon::close_pairing_window,
            daemon::get_pairing_qr,
            daemon::send_notification_reply,
            daemon::send_clipboard_text,
            daemon::send_file,
            daemon::cancel_file_transfer,
            daemon::set_sync_paused,
            daemon::disconnect_peer,
            daemon::send_phone_media_control,
            daemon::control_pc_media,
            daemon::get_pc_media_state,
            daemon::get_quick_actions,
            daemon::save_custom_actions,
            daemon::run_quick_action_local,
            daemon::start_mirror_stream,
            daemon::start_mirror_audio,
            daemon::stop_mirror_audio,
            daemon::stop_mirror_stream,
            daemon::request_mirror_keyframe,
            daemon::send_remote_input,
            daemon::send_find_my_phone,
            daemon::send_open_url,
        ])
        .run(tauri::generate_context!())
    {
        eprintln!("RustyLink desktop exited with error: {err}");
    }
}
