use tauri::{AppHandle, Manager};

pub fn toggle_main_window(app: &AppHandle) -> Result<bool, String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;

    let is_visible = window
        .is_visible()
        .map_err(|err| format!("Failed to query window visibility: {}", err))?;

    if is_visible {
        window
            .hide()
            .map_err(|err| format!("Failed to hide main window: {}", err))?;
        Ok(false)
    } else {
        window
            .show()
            .map_err(|err| format!("Failed to show main window: {}", err))?;
        let _ = window.unminimize();
        let _ = window.set_focus();
        crate::overlay::on_main_shown(app);
        Ok(true)
    }
}

pub fn hide_main_window(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;

    window
        .hide()
        .map_err(|err| format!("Failed to hide main window: {}", err))
}

#[tauri::command]
pub fn toggle_window(app: AppHandle) -> Result<bool, String> {
    toggle_main_window(&app)
}

#[tauri::command]
pub fn hide_window(app: AppHandle) -> Result<(), String> {
    hide_main_window(&app)
}

#[tauri::command]
pub fn show_window(app: AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;

    let was_hidden = matches!(window.is_visible(), Ok(false));
    window
        .show()
        .map_err(|err| format!("Failed to show main window: {}", err))?;
    if was_hidden {
        crate::overlay::on_main_shown(&app);
    }
    let _ = window.unminimize();
    let _ = window.set_focus();
    Ok(())
}
