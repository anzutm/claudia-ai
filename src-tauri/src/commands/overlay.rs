use tauri::{AppHandle, Emitter, Manager, State};

use crate::config::ConfigState;
use crate::overlay::{
    apply_peek_ui_state, normalize_overlay_mode, sync_peek_visibility, OverlayState,
    OverlayStateSnapshot, EVENT_PEEK_TOGGLE_QUICK_ASK, PEEK_WINDOW_LABEL,
};

#[tauri::command]
pub fn get_overlay_state(
    config_state: State<'_, ConfigState>,
    overlay_state: State<'_, OverlayState>,
) -> Result<OverlayStateSnapshot, String> {
    let cfg = config_state.snapshot()?.overlay;
    Ok(overlay_state.snapshot(&cfg))
}

#[tauri::command]
pub async fn set_overlay_enabled(
    enabled: bool,
    mode: Option<String>,
    app: AppHandle,
    config_state: State<'_, ConfigState>,
    overlay_state: State<'_, OverlayState>,
) -> Result<OverlayStateSnapshot, String> {
    let normalized_mode = match mode {
        Some(m) => Some(normalize_overlay_mode(&m)?),
        None => None,
    };

    let updated = config_state.update_and_save(|cfg| {
        cfg.overlay.enabled = enabled;
        if let Some(m) = normalized_mode {
            cfg.overlay.mode = m;
        }
        Ok(())
    })?;

    if !enabled {
        overlay_state.set_ui_state("idle");
    }

    sync_peek_visibility(&app).await;
    Ok(overlay_state.snapshot(&updated.overlay))
}

#[tauri::command]
pub async fn set_peek_ui_state(
    state: String,
    height_hint: Option<u32>,
    app: AppHandle,
) -> Result<OverlayStateSnapshot, String> {
    apply_peek_ui_state(&app, &state, height_hint).await
}

#[tauri::command]
pub async fn open_main_from_peek(app: AppHandle) -> Result<(), String> {
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.unminimize();
        let _ = main_win.show();
        let _ = main_win.set_focus();
    }
    let _ = apply_peek_ui_state(&app, "idle", None).await;
    Ok(())
}

#[tauri::command]
pub async fn toggle_peek_quick_ask(
    app: AppHandle,
    overlay_state: State<'_, OverlayState>,
) -> Result<(), String> {
    if overlay_state.ui_state() == "quick_ask" {
        let _ = apply_peek_ui_state(&app, "idle", None).await;
    } else {
        let _ = apply_peek_ui_state(&app, "quick_ask", None).await;
    }
    let _ = app.emit_to(PEEK_WINDOW_LABEL, EVENT_PEEK_TOGGLE_QUICK_ASK, ());
    Ok(())
}
