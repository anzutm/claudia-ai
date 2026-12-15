use tauri::{AppHandle, State};

use crate::actions::{
    build_live_card_hint, execute_validated_action, run_direct_media_action,
    run_direct_timer_action, ActionExecutionResult, DirectControlStatus, PendingActionStore,
};
use crate::config::ConfigState;

#[tauri::command]
pub async fn confirm_local_action(
    action_id: String,
    always_allow: Option<bool>,
    store: State<'_, PendingActionStore>,
    config_state: State<'_, ConfigState>,
    app: AppHandle,
) -> Result<ActionExecutionResult, String> {
    let validated = store.take_valid(action_id.trim())?;

    if always_allow.unwrap_or(false) {
        config_state.add_always_allowed_action(validated.action_type())?;
    }

    let hint = build_live_card_hint(&validated);
    match execute_validated_action(validated, &app).await {
        Ok(message) => Ok(ActionExecutionResult {
            action_id,
            status: "executed".to_string(),
            message,
            live_card_hint: hint,
        }),
        Err(message) => Ok(ActionExecutionResult {
            action_id,
            status: "failed".to_string(),
            message,
            live_card_hint: None,
        }),
    }
}

#[tauri::command]
pub fn reject_local_action(
    turns: State<'_, super::read_turn::ReadTurns>,
    action_id: String,
    store: State<'_, PendingActionStore>,
) -> Result<ActionExecutionResult, String> {
    turns.take(action_id.trim());
    let _ = store.remove(action_id.trim())?;
    Ok(ActionExecutionResult {
        action_id,
        status: "rejected".to_string(),
        message: "Action cancelled by user.".to_string(),
        live_card_hint: None,
    })
}

#[tauri::command]
pub async fn run_direct_media_control(command: String) -> Result<DirectControlStatus, String> {
    run_direct_media_action(&command).await
}

#[tauri::command]
pub async fn run_direct_timer_control(
    command: String,
    app: AppHandle,
) -> Result<DirectControlStatus, String> {
    run_direct_timer_action(&command, &app).await
}
