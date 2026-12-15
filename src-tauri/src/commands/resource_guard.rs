use tauri::{AppHandle, State};

use crate::config::{AppConfig, ConfigState};
use crate::resource_guard::{
    apply_guard_transition_effects, ResourceGuardSnapshot, ResourceGuardState,
};

#[tauri::command]
pub fn get_resource_guard_state(
    guard_state: State<'_, ResourceGuardState>,
) -> Result<ResourceGuardSnapshot, String> {
    Ok(guard_state.snapshot())
}

#[tauri::command]
pub async fn set_resource_guard_mode(
    mode: String,
    app: AppHandle,
    config_state: State<'_, ConfigState>,
    guard_state: State<'_, ResourceGuardState>,
) -> Result<ResourceGuardSnapshot, String> {
    let cfg = config_state.snapshot()?.resource_guard;
    let (snapshot, entered) = guard_state.set_mode(&cfg, &mode)?;
    let final_snapshot = apply_guard_transition_effects(&app, &cfg, snapshot, entered).await;
    Ok(final_snapshot)
}

#[tauri::command]
pub fn set_dynamic_tint(
    enabled: bool,
    config_state: State<'_, ConfigState>,
) -> Result<AppConfig, String> {
    config_state.update_and_save(|cfg| {
        cfg.appearance.dynamic_tint = enabled;
        Ok(())
    })
}
