mod commands;
mod config;
mod tray;

use config::{load_or_create_config, ConfigState};
use tauri::{Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let (loaded_config, config_path) = load_or_create_config()
                .map_err(|err| std::io::Error::new(std::io::ErrorKind::Other, err))?;

            let start_hidden = loaded_config.window.start_hidden;
            app.manage(ConfigState {
                config: loaded_config,
                path: config_path,
            });

            tray::setup_tray(app.handle())?;

            if start_hidden {
                if let Some(main_window) = app.get_webview_window("main") {
                    let _ = main_window.hide();
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            config::get_config,
            config::get_config_path,
            commands::window::toggle_window,
            commands::window::hide_window,
            commands::window::show_window,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
