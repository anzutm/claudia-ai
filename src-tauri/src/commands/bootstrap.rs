use serde::Serialize;
use tauri::State;

use crate::commands::chat::ChatHistoryPayload;
use crate::commands::provider::{build_provider_payload, ProviderSettingsPayload};
use crate::config::{AppConfig, ConfigState};
use crate::db::queries::{get_active_session, load_recent_messages};
use crate::db::DbState;
use crate::focus::{FocusSnapshot, FocusState};
use crate::llm::persona::build_welcome_greeting;
use crate::overlay::{OverlayState, OverlayStateSnapshot};
use crate::profile::load_or_create_profile;
use crate::resource_guard::{ResourceGuardSnapshot, ResourceGuardState};
use crate::secrets::{get_api_key_status_info, ApiKeyStatus};

#[derive(Debug, Clone, Serialize)]
pub struct BootstrapAppStatePayload {
    pub config: AppConfig,
    pub config_path: String,
    pub api_key_status: ApiKeyStatus,
    pub provider_settings: ProviderSettingsPayload,
    pub focus_state: FocusSnapshot,
    pub resource_guard_state: ResourceGuardSnapshot,
    pub overlay_state: OverlayStateSnapshot,
    pub chat_history: ChatHistoryPayload,
}

#[tauri::command]
pub fn bootstrap_app_state(
    history_limit: Option<usize>,
    config_state: State<'_, ConfigState>,
    db: State<'_, DbState>,
    focus_state: State<'_, FocusState>,
    guard_state: State<'_, ResourceGuardState>,
    overlay_state: State<'_, OverlayState>,
) -> Result<BootstrapAppStatePayload, String> {
    let config = config_state.snapshot()?;
    let config_path = config_state.path.to_string_lossy().into_owned();
    let api_key_status = get_api_key_status_info()?;
    let provider_settings = build_provider_payload(&config)?;
    let focus_snapshot = focus_state.snapshot()?;
    let resource_guard_state = guard_state.snapshot();
    let overlay_snapshot = overlay_state.snapshot(&config.overlay);

    let chat_history = {
        let conn = db
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let session = get_active_session(&conn)?;
        let messages = load_recent_messages(&conn, &session.id, history_limit.unwrap_or(50))?;
        let profile = load_or_create_profile();

        ChatHistoryPayload {
            session_id: session.id,
            title: session.title,
            messages,
            welcome_message: build_welcome_greeting(&profile),
        }
    };

    Ok(BootstrapAppStatePayload {
        config,
        config_path,
        api_key_status,
        provider_settings,
        focus_state: focus_snapshot,
        resource_guard_state,
        overlay_state: overlay_snapshot,
        chat_history,
    })
}
