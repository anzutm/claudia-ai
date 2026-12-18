mod actions;
mod commands;
mod config;
mod context;
mod db;
mod focus;
mod llm;
mod memory;
mod overlay;
mod proactive;
mod profile;
mod resource_guard;
mod secrets;
mod tray;

use actions::{LaunchedApps, PendingActionStore};
use config::{load_or_create_config, ConfigState};
use context::AmbientContextCache;
use focus::FocusState;
use llm::ollama_manager::{is_local_ollama_url, OllamaProcessManager};
use overlay::{sync_peek_visibility, OverlayState};
use resource_guard::ResourceGuardState;
use tauri::{Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let (loaded_config, config_path) =
                load_or_create_config().map_err(std::io::Error::other)?;

            secrets::ensure_secrets_file().map_err(std::io::Error::other)?;

            let _ = profile::load_or_create_profile();

            let db_state = db::init_database().map_err(std::io::Error::other)?;

            let start_hidden = loaded_config.window.start_hidden;
            let startup_ollama_url = if loaded_config.llm.provider.trim() == "openai_compat"
                && is_local_ollama_url(&loaded_config.openai_compat.base_url)
            {
                Some((loaded_config.openai_compat.base_url.clone(), loaded_config.openai_compat.local_context_tokens()))
            } else {
                None
            };

            app.manage(ConfigState::new(loaded_config, config_path));
            app.manage(db_state);
            app.manage(FocusState::default());
            app.manage(PendingActionStore::default());
            app.manage(actions::download::Downloads::default());
            app.manage(LaunchedApps::default());
            app.manage(commands::read_turn::ReadTurns::default());
            app.manage(commands::skills::Reviews::default());
            app.manage(commands::chat::ActiveChatCancel::default());
            app.manage(OllamaProcessManager::default());
            app.manage(AmbientContextCache::default());
            app.manage(ResourceGuardState::default());
            app.manage(OverlayState::default());

            if let Some((base_url, context_tokens)) = startup_ollama_url {
                let app_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let manager = app_handle.state::<OllamaProcessManager>();
                    if let Err(err) = manager.ensure_running(&base_url, context_tokens).await {
                        eprintln!("[claudia][ollama] startup auto-start failed: {}", err);
                    }
                });
            }

            tray::setup_tray(app.handle())?;
            proactive::spawn_proactive_watcher(app.handle().clone());

            {
                let app_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                    sync_peek_visibility(&app_handle).await;
                });
            }

            if start_hidden {
                if let Some(main_window) = app.get_webview_window("main") {
                    let _ = main_window.hide();
                }
            } else {
                overlay::on_main_shown(app.handle());
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main"
                && let WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            config::get_config,
            config::get_config_path,
            commands::bootstrap::bootstrap_app_state,
            commands::window::toggle_window,
            commands::window::hide_window,
            commands::window::show_window,
            commands::secrets::get_api_key_status,
            commands::secrets::set_api_key,
            commands::secrets::clear_api_key,
            commands::chat::load_chat_history,
            commands::chat::load_chat_history_including,
            commands::chat::search_messages,
            commands::chat::send_message,
            commands::skills::skill_command,
            commands::skills::skill_decision,
            commands::chat::cancel_chat_generation,
            commands::read_turn::resume_read_turn,
            commands::chat::reset_chat_session,
            commands::context::set_context_enabled,
            commands::context::get_ambient_context_preview,
            commands::context::read_clipboard_text,
            commands::context::capture_screenshot,
            commands::focus::get_focus_state,
            commands::focus::set_focus_mode,
            commands::actions::confirm_local_action,
            commands::actions::list_downloads,
            commands::actions::cancel_download,
            commands::actions::dismiss_download,
            commands::actions::show_download_folder,
            commands::actions::reject_local_action,
            commands::actions::run_direct_media_control,
            commands::actions::run_direct_timer_control,
            commands::proactive::trigger_proactive_test,
            commands::memory::list_memories,
            commands::memory::add_memory,
            commands::memory::update_memory,
            commands::memory::delete_memory,
            commands::memory::deduplicate_memories,
            commands::memory::get_session_summary,
            commands::memory::clear_session_summary,
            commands::memory::summarize_session_now,
            commands::memory::extract_memories_now,
            commands::provider::get_provider_settings,
            commands::provider::list_local_ollama_models,
            commands::provider::update_provider_settings,
            commands::resource_guard::get_resource_guard_state,
            commands::resource_guard::set_resource_guard_mode,
            commands::resource_guard::set_dynamic_tint,
            commands::overlay::get_overlay_state,
            commands::overlay::set_overlay_enabled,
            commands::overlay::set_peek_ui_state,
            commands::overlay::open_main_from_peek,
            commands::overlay::toggle_peek_quick_ask,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            if let tauri::RunEvent::ExitRequested { api, code, .. } = &event {
                let downloads = app_handle.state::<actions::download::Downloads>();
                if let Some(first) = downloads.shutdown() {
                    api.prevent_exit();
                    if first {
                        let app = app_handle.clone();
                        let code = code.unwrap_or(0);
                        tauri::async_runtime::spawn(async move {
                            let downloads = app.state::<actions::download::Downloads>();
                            while downloads.has_active() {
                                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                            }
                            app.exit(code);
                        });
                    }
                }
            }
            if let tauri::RunEvent::Exit = event {
                let manager = app_handle.state::<OllamaProcessManager>();
                manager.stop_blocking();
            }
        });
}
