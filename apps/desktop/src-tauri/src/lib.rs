use tauri::Manager;

/// Configures native OS frosted glass backdrops on the frameless `main` window and runs the Tauri app.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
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

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running RustyLink desktop application");
}
