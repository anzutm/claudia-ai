mod actions;
mod commands;
mod config;
mod context;
mod db;
mod focus;
mod llm;
mod memory;
mod proactive;
mod profile;
mod secrets;
mod tray;

use actions::PendingActionStore;
use config::{load_or_create_config, ConfigState};
use focus::FocusState;
use memory::extractor::MemoryExtractionState;
use tauri::{Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let (loaded_config, config_path) = load_or_create_config()
                .map_err(|err| std::io::Error::new(std::io::ErrorKind::Other, err))?;

            secrets::ensure_secrets_file()
                .map_err(|err| std::io::Error::new(std::io::ErrorKind::Other, err))?;

            let _ = profile::load_or_create_profile();

            let db_state = db::init_database()
                .map_err(|err| std::io::Error::new(std::io::ErrorKind::Other, err))?;

            let start_hidden = loaded_config.window.start_hidden;
            app.manage(ConfigState::new(loaded_config, config_path));
            app.manage(db_state);
            app.manage(FocusState::default());
            app.manage(PendingActionStore::default());
            app.manage(MemoryExtractionState::default());

            tray::setup_tray(app.handle())?;
            proactive::spawn_proactive_watcher(app.handle().clone());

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
            commands::secrets::get_api_key_status,
            commands::secrets::set_api_key,
            commands::secrets::clear_api_key,
            commands::chat::load_chat_history,
            commands::chat::send_message,
            commands::chat::reset_chat_session,
            commands::context::get_ambient_context_preview,
            commands::context::read_clipboard_text,
            commands::context::capture_screenshot,
            commands::focus::get_focus_state,
            commands::focus::set_focus_mode,
            commands::actions::confirm_local_action,
            commands::actions::reject_local_action,
            commands::proactive::trigger_proactive_test,
            commands::memory::list_memories,
            commands::memory::add_memory,
            commands::memory::delete_memory,
            commands::memory::extract_memories_now,
            commands::provider::get_provider_settings,
            commands::provider::update_provider_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
