use tauri::{AppHandle, State};

use crate::focus::{emit_focus_changed, FocusSnapshot, FocusState};

#[tauri::command]
pub fn get_focus_state(focus_state: State<'_, FocusState>) -> Result<FocusSnapshot, String> {
    focus_state.snapshot()
}

#[tauri::command]
pub fn set_focus_mode(
    enabled: bool,
    duration_mins: Option<u32>,
    focus_state: State<'_, FocusState>,
    app: AppHandle,
) -> Result<FocusSnapshot, String> {
    let snapshot = focus_state.set_mode(enabled, duration_mins)?;
    emit_focus_changed(&app, &snapshot);
    Ok(snapshot)
}
