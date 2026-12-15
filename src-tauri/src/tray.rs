use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle,
};

use crate::commands::window::toggle_main_window;
use crate::config::ConfigState;
use crate::focus::toggle_focus_from_tray;
use crate::overlay::sync_peek_visibility;
use tauri::Manager;

const TRAY_ID: &str = "claudia-tray";
const MENU_TOGGLE_ID: &str = "tray-toggle";
const MENU_PEEK_ID: &str = "tray-peek";
const MENU_FOCUS_ID: &str = "tray-focus";
const MENU_QUIT_ID: &str = "tray-quit";

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let toggle_item =
        MenuItem::with_id(app, MENU_TOGGLE_ID, "Show / Hide Claudia", true, None::<&str>)?;
    let peek_item = MenuItem::with_id(
        app,
        MENU_PEEK_ID,
        "Toggle Peek Companion",
        true,
        None::<&str>,
    )?;
    let focus_item =
        MenuItem::with_id(app, MENU_FOCUS_ID, "Toggle Focus Mode", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT_ID, "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&toggle_item, &peek_item, &focus_item, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Claudia")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_TOGGLE_ID => {
                let _ = toggle_main_window(app);
            }
            MENU_PEEK_ID => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Some(cfg_state) = app_handle.try_state::<ConfigState>() {
                        let _ = cfg_state.update_and_save(|cfg| {
                            cfg.overlay.enabled = !cfg.overlay.enabled;
                            Ok(())
                        });
                    }
                    sync_peek_visibility(&app_handle).await;
                });
            }
            MENU_FOCUS_ID => {
                toggle_focus_from_tray(app);
            }
            MENU_QUIT_ID => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = toggle_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}
