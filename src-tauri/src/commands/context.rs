use serde::Serialize;
use tauri::{AppHandle, State};

use crate::config::ConfigState;
use crate::context::clipboard::{read_wl_clipboard, ClipboardPayload};
use crate::context::screenshot::{capture_wayland_screenshot, ScreenshotCapture};
use crate::context::{AmbientContextCache, LinuxContextSnapshot};

#[derive(Debug, Clone, Serialize)]
pub struct AmbientContextPreview {
    pub enabled: bool,
    pub mpris_summary: Option<String>,
    pub window_summary: Option<String>,
    pub system_summary: Option<String>,
    pub snapshot: LinuxContextSnapshot,
}

pub(crate) fn summarize_snapshot(
    enabled: bool,
    snapshot: LinuxContextSnapshot,
) -> AmbientContextPreview {
    let mpris_summary = snapshot.mpris.as_ref().map(|m| {
        if m.artist.is_empty() {
            m.title.clone()
        } else {
            format!("{} — {}", m.artist, m.title)
        }
    });

    let window_summary = snapshot.active_window.as_ref().map(|w| {
        if w.redacted {
            "[tersembunyi demi privasi]".to_string()
        } else if !w.class.is_empty() {
            w.class.clone()
        } else {
            w.title.clone()
        }
    });

    let system_summary = snapshot.system.as_ref().and_then(|s| {
        let mut parts = Vec::new();
        if let Some(pct) = s.ram_used_percent {
            parts.push(format!("RAM {:.0}%", pct));
        }
        if let Some(cpu) = s.cpu_temp_c {
            parts.push(format!("{:.0}°C", cpu));
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join(" · "))
        }
    });

    AmbientContextPreview {
        enabled,
        mpris_summary,
        window_summary,
        system_summary,
        snapshot,
    }
}

#[tauri::command]
pub fn set_context_enabled(enabled: bool, config_state: State<'_, ConfigState>) -> Result<(), String> {
    config_state.update_and_save(|cfg| {
        cfg.context.enabled = enabled;
        Ok(())
    })?;
    Ok(())
}

#[tauri::command]
pub async fn get_ambient_context_preview(
    force_refresh: Option<bool>,
    config_state: State<'_, ConfigState>,
    context_cache: State<'_, AmbientContextCache>,
) -> Result<AmbientContextPreview, String> {
    let context_cfg = config_state.snapshot()?.context;
    let snapshot = context_cache
        .get_or_collect(&context_cfg, force_refresh.unwrap_or(false))
        .await;
    Ok(summarize_snapshot(context_cfg.enabled, snapshot))
}

#[tauri::command]
pub async fn read_clipboard_text(
    config_state: State<'_, ConfigState>,
) -> Result<ClipboardPayload, String> {
    let max_chars = config_state.snapshot()?.context.max_clipboard_chars;
    read_wl_clipboard(max_chars).await
}

#[tauri::command]
pub async fn capture_screenshot(
    mode: String,
    app: AppHandle,
) -> Result<Option<ScreenshotCapture>, String> {
    capture_wayland_screenshot(mode.trim(), &app).await
}
