use tauri::{AppHandle, State};

use crate::actions::{execute_validated_action, ActionExecutionResult, PendingActionStore};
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

    match execute_validated_action(validated, &app).await {
        Ok(message) => Ok(ActionExecutionResult {
            action_id,
            status: "executed".to_string(),
            message,
        }),
        Err(message) => Ok(ActionExecutionResult {
            action_id,
            status: "failed".to_string(),
            message,
        }),
    }
}

#[tauri::command]
pub fn reject_local_action(
    action_id: String,
    store: State<'_, PendingActionStore>,
) -> Result<ActionExecutionResult, String> {
    let _ = store.remove(action_id.trim())?;
    Ok(ActionExecutionResult {
        action_id,
        status: "rejected".to_string(),
        message: "Aksi dibatalkan oleh pengguna.".to_string(),
    })
}
