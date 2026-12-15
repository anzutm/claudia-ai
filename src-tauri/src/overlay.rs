use serde::{Deserialize, Serialize};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;
use std::time::Duration;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager};
use tokio::process::Command;

use crate::config::{ConfigState, OverlayConfig};

pub const PEEK_WINDOW_LABEL: &str = "peek";
pub const PEEK_WINDOW_TITLE: &str = "Claudia Peek";

pub const EVENT_PEEK_BUBBLE: &str = "claudia://peek-bubble";
pub const EVENT_OVERLAY_CHANGED: &str = "claudia://overlay-changed";
pub const EVENT_EMOTION_CHANGED: &str = "claudia://emotion-changed";
pub const EVENT_PEEK_TOGGLE_QUICK_ASK: &str = "claudia://peek-toggle-quick-ask";

pub const PEEK_MARGIN: i32 = 16;
pub const IDLE_WIDTH: u32 = 68;
pub const IDLE_HEIGHT: u32 = 68;
pub const EXPANDED_WIDTH: u32 = 388;
pub const QUICK_ASK_HEIGHT: u32 = 104;
pub const BUBBLE_DEFAULT_HEIGHT: u32 = 152;
pub const GAMING_EXIT_MIN_SESSION_MS: i64 = 5 * 60 * 1000;

const HYPRCTL_OVERLAY_TIMEOUT: Duration = Duration::from_millis(800);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct OverlayStateSnapshot {
    pub enabled: bool,
    pub mode: String,
    pub auto_hide_bubble_secs: u64,
    pub ui_state: String,
    pub suppressed_by_guard: bool,
    pub visible: bool,
    pub emotion: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PeekActionChip {
    pub id: String,
    pub label: String,
    pub action_kind: String,
    pub command: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PeekBubbleEvent {
    pub session_id: String,
    pub text: String,
    pub emotion: String,
    pub trigger_kind: String,
    pub auto_hide_secs: u64,
    pub chips: Vec<PeekActionChip>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EmotionChangedEvent {
    pub emotion: String,
}

struct OverlayInner {
    ui_state: String,
    suppressed_by_guard: bool,
    last_emotion: String,
    last_anchor: Option<(i32, i32)>,
}

impl Default for OverlayInner {
    fn default() -> Self {
        Self {
            ui_state: "idle".to_string(),
            suppressed_by_guard: false,
            last_emotion: "neutral".to_string(),
            last_anchor: None,
        }
    }
}

pub struct OverlayState {
    inner: RwLock<OverlayInner>,
    lucid_timer_active: AtomicBool,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self {
            inner: RwLock::new(OverlayInner::default()),
            lucid_timer_active: AtomicBool::new(false),
        }
    }
}

impl OverlayState {
    pub fn snapshot(&self, cfg: &OverlayConfig) -> OverlayStateSnapshot {
        let guard = self.inner.read().ok();
        let (ui_state, suppressed, emotion) = match guard {
            Some(g) => (
                g.ui_state.clone(),
                g.suppressed_by_guard,
                g.last_emotion.clone(),
            ),
            None => ("idle".to_string(), false, "neutral".to_string()),
        };

        let visible = should_show_peek_window(cfg, &ui_state, suppressed);
        OverlayStateSnapshot {
            enabled: cfg.enabled,
            mode: cfg.mode.clone(),
            auto_hide_bubble_secs: cfg.auto_hide_bubble_secs,
            ui_state,
            suppressed_by_guard: suppressed,
            visible,
            emotion,
        }
    }

    pub fn set_ui_state(&self, state: &str) -> String {
        let clean = normalize_ui_state(state).to_string();
        if let Ok(mut guard) = self.inner.write() {
            guard.ui_state = clean.clone();
        }
        clean
    }

    pub fn ui_state(&self) -> String {
        self.inner
            .read()
            .map(|g| g.ui_state.clone())
            .unwrap_or_else(|_| "idle".to_string())
    }

    pub fn set_suppressed_by_guard(&self, suppressed: bool) -> bool {
        if let Ok(mut guard) = self.inner.write() {
            let changed = guard.suppressed_by_guard != suppressed;
            guard.suppressed_by_guard = suppressed;
            if suppressed {
                guard.ui_state = "idle".to_string();
            }
            return changed;
        }
        false
    }

    pub fn is_suppressed(&self) -> bool {
        self.inner
            .read()
            .map(|g| g.suppressed_by_guard)
            .unwrap_or(false)
    }

    pub fn set_last_emotion(&self, emotion: &str) {
        let clean = emotion.trim().to_ascii_lowercase();
        if clean.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.inner.write() {
            guard.last_emotion = clean;
        }
    }

    pub fn last_anchor(&self) -> Option<(i32, i32)> {
        self.inner.read().ok().and_then(|g| g.last_anchor)
    }

    pub fn set_last_anchor(&self, anchor: (i32, i32)) {
        if let Ok(mut guard) = self.inner.write() {
            guard.last_anchor = Some(anchor);
        }
    }

    pub fn mark_lucid_timer_active(&self, active: bool) {
        self.lucid_timer_active.store(active, Ordering::Relaxed);
    }

    pub fn is_lucid_timer_tracked(&self) -> bool {
        self.lucid_timer_active.load(Ordering::Relaxed)
    }
}

pub fn normalize_ui_state(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "bubble" => "bubble",
        "quick_ask" => "quick_ask",
        _ => "idle",
    }
}

pub fn normalize_overlay_mode(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pill" => Ok("pill".to_string()),
        "events_only" => Ok("events_only".to_string()),
        other => Err(format!("Unknown overlay mode: '{}'", other)),
    }
}

pub fn target_size_for_state(ui_state: &str, height_hint: Option<u32>) -> (u32, u32) {
    match normalize_ui_state(ui_state) {
        "quick_ask" => (
            EXPANDED_WIDTH,
            height_hint.unwrap_or(QUICK_ASK_HEIGHT).clamp(80, 220),
        ),
        "bubble" => (
            EXPANDED_WIDTH,
            height_hint.unwrap_or(BUBBLE_DEFAULT_HEIGHT).clamp(108, 230),
        ),
        _ => (IDLE_WIDTH, IDLE_HEIGHT),
    }
}

pub fn should_show_peek_window(
    cfg: &OverlayConfig,
    ui_state: &str,
    suppressed_by_guard: bool,
) -> bool {
    if !cfg.enabled || suppressed_by_guard {
        return false;
    }
    if cfg.mode.eq_ignore_ascii_case("events_only") {
        normalize_ui_state(ui_state) != "idle"
    } else {
        true
    }
}

pub fn should_emit_gaming_exit_greeting(
    session_duration_ms: i64,
    cfg: &OverlayConfig,
    main_focused: bool,
) -> bool {
    cfg.enabled && !main_focused && session_duration_ms >= GAMING_EXIT_MIN_SESSION_MS
}

pub fn fallback_monitor_anchor(monitor: MonitorRect) -> (i32, i32) {
    (
        monitor.x + monitor.width - PEEK_MARGIN,
        monitor.y + monitor.height - PEEK_MARGIN,
    )
}

pub fn compute_right_bottom_geometry(
    anchor_right: i32,
    anchor_bottom: i32,
    target_w: u32,
    target_h: u32,
    monitor: Option<MonitorRect>,
) -> (i32, i32, u32, u32) {
    let w = target_w as i32;
    let h = target_h as i32;
    let mut x = anchor_right - w;
    let mut y = anchor_bottom - h;

    if let Some(mon) = monitor {
        let min_x = mon.x + PEEK_MARGIN;
        let max_x = (mon.x + mon.width - w - PEEK_MARGIN).max(min_x);
        let min_y = mon.y + PEEK_MARGIN;
        let max_y = (mon.y + mon.height - h - PEEK_MARGIN).max(min_y);
        x = x.clamp(min_x, max_x);
        y = y.clamp(min_y, max_y);
    }

    (x, y, target_w, target_h)
}

#[derive(Debug, Deserialize)]
struct HyprClientGeom {
    #[serde(default)]
    title: String,
    #[serde(default)]
    at: [i32; 2],
    #[serde(default)]
    size: [i32; 2],
    #[serde(default)]
    monitor: i64,
}

#[derive(Debug, Deserialize)]
struct HyprMonitorGeom {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    x: i32,
    #[serde(default)]
    y: i32,
    #[serde(default)]
    width: i32,
    #[serde(default)]
    height: i32,
    #[serde(default = "default_scale")]
    scale: f64,
    #[serde(default)]
    focused: bool,
}

fn default_scale() -> f64 {
    1.0
}

impl HyprMonitorGeom {
    fn logical_rect(&self) -> MonitorRect {
        let scale = if self.scale > 0.1 { self.scale } else { 1.0 };
        MonitorRect {
            x: self.x,
            y: self.y,
            width: ((self.width as f64) / scale).round() as i32,
            height: ((self.height as f64) / scale).round() as i32,
        }
    }
}

async fn run_hyprctl(args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("hyprctl");
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);

    let output = tokio::time::timeout(HYPRCTL_OVERLAY_TIMEOUT, cmd.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

// Hyprland can tile a newly mapped Wayland window despite GTK's keep-above hint.
// Leave existing floating geometry and other Claudia instances alone.
pub(crate) fn on_main_shown(app: &AppHandle) {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        return;
    }
    let Ok(cfg) = app.state::<ConfigState>().snapshot() else {
        return;
    };
    if !cfg.window.always_on_top {
        return;
    }
    let script = format!(
        r#"for _, win in ipairs(hl.get_windows() or {{}}) do
            if win.pid == {} and win.title == 'Claudia' and not win.floating and (not win.fullscreen or win.fullscreen == 0) then
                hl.dispatch(hl.dsp.window.float({{ window = win, action = 'toggle' }}))
                hl.dispatch(hl.dsp.window.resize({{ window = win, x = {}, y = {}, relative = false }}))
            end
        end"#,
        std::process::id(),
        cfg.window.width.max(360),
        cfg.window.height.max(500)
    );
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(400)).await;
        let _ = run_hyprctl(&["eval", &script]).await;
    });
}

async fn probe_hyprland_anchor_and_monitor() -> (Option<(i32, i32)>, Option<MonitorRect>) {
    let monitors: Vec<HyprMonitorGeom> = run_hyprctl(&["monitors", "-j"])
        .await
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

    let focused_monitor = monitors
        .iter()
        .find(|m| m.focused)
        .or_else(|| monitors.first())
        .map(HyprMonitorGeom::logical_rect);

    let clients: Vec<HyprClientGeom> = run_hyprctl(&["clients", "-j"])
        .await
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

    if let Some(peek_client) = clients.into_iter().find(|c| c.title == PEEK_WINDOW_TITLE) {
        if peek_client.size[0] > 0 && peek_client.size[1] > 0 {
            let anchor = (
                peek_client.at[0] + peek_client.size[0],
                peek_client.at[1] + peek_client.size[1],
            );
            let mon = monitors
                .iter()
                .find(|m| m.id == peek_client.monitor)
                .map(HyprMonitorGeom::logical_rect)
                .or(focused_monitor);
            return (Some(anchor), mon);
        }
    }

    (None, focused_monitor)
}

pub fn is_main_window_focused(app: &AppHandle) -> bool {
    let Some(main_win) = app.get_webview_window("main") else {
        return false;
    };
    let visible = main_win.is_visible().unwrap_or(false);
    let focused = main_win.is_focused().unwrap_or(false);
    visible && focused
}

pub fn emit_overlay_changed(app: &AppHandle) {
    if let (Some(cfg_state), Some(overlay_state)) = (
        app.try_state::<ConfigState>(),
        app.try_state::<OverlayState>(),
    ) {
        if let Ok(cfg) = cfg_state.snapshot() {
            let snap = overlay_state.snapshot(&cfg.overlay);
            let _ = app.emit(EVENT_OVERLAY_CHANGED, snap);
        }
    }
}

pub fn emit_emotion_changed(app: &AppHandle, emotion: &str) {
    if let Some(overlay_state) = app.try_state::<OverlayState>() {
        overlay_state.set_last_emotion(emotion);
    }
    let _ = app.emit(
        EVENT_EMOTION_CHANGED,
        EmotionChangedEvent {
            emotion: emotion.to_string(),
        },
    );
}

pub async fn save_current_peek_anchor(app: &AppHandle) {
    let (live_anchor, _) = probe_hyprland_anchor_and_monitor().await;
    if let (Some(anchor), Some(overlay_state)) = (live_anchor, app.try_state::<OverlayState>()) {
        overlay_state.set_last_anchor(anchor);
    }
}

pub async fn apply_peek_ui_state(
    app: &AppHandle,
    raw_state: &str,
    height_hint: Option<u32>,
) -> Result<OverlayStateSnapshot, String> {
    let cfg = app
        .try_state::<ConfigState>()
        .ok_or_else(|| "Config state unavailable".to_string())?
        .snapshot()?
        .overlay;
    let overlay_state = app
        .try_state::<OverlayState>()
        .ok_or_else(|| "Overlay state unavailable".to_string())?;

    let clean_state = overlay_state.set_ui_state(raw_state);
    let should_show = should_show_peek_window(&cfg, &clean_state, overlay_state.is_suppressed());

    if let Some(peek_win) = app.get_webview_window(PEEK_WINDOW_LABEL) {
        let (target_w, target_h) = target_size_for_state(&clean_state, height_hint);

        let (live_anchor, monitor_rect) = probe_hyprland_anchor_and_monitor().await;
        let anchor = if let Some(a) = live_anchor {
            overlay_state.set_last_anchor(a);
            Some(a)
        } else if let Some(saved) = overlay_state.last_anchor() {
            Some(saved)
        } else {
            monitor_rect.map(fallback_monitor_anchor)
        };

        if !should_show {
            let _ = peek_win.hide();
        } else {
            if !peek_win.is_visible().unwrap_or(false) {
                let _ = peek_win.show();
            }

            if let Some((anchor_right, anchor_bottom)) = anchor {
                let (x, y, w, h) = compute_right_bottom_geometry(
                    anchor_right,
                    anchor_bottom,
                    target_w,
                    target_h,
                    monitor_rect,
                );

                // HyprLua (Hyprland 0.57+ Lua fork): resize FIRST (since Hyprland resizes
                // floating windows around their center), then move to exact (x, y) so the
                // right-bottom anchor stays locked to the exact pixel.
                let lua_script = format!(
                    "for _, win in ipairs(hl.get_windows() or {{}}) do if win.title == '{}' then hl.dispatch(hl.dsp.window.resize({{ window = win, x = {}, y = {}, relative = false }})); hl.dispatch(hl.dsp.window.move({{ window = win, x = {}, y = {}, relative = false }})); end end",
                    PEEK_WINDOW_TITLE, w, h, x, y
                );
                let hyprlua_ok = run_hyprctl(&["eval", &lua_script])
                    .await
                    .map(|out| !out.trim_start().starts_with("error:"))
                    .unwrap_or(false);

                if !hyprlua_ok {
                    let _ = peek_win.set_size(LogicalSize::new(target_w as f64, target_h as f64));
                    let batch = format!(
                        "dispatch resizewindowpixel exact {} {},title:^{}$; dispatch movewindowpixel exact {} {},title:^{}$",
                        w, h, PEEK_WINDOW_TITLE, x, y, PEEK_WINDOW_TITLE
                    );
                    if run_hyprctl(&["--batch", &batch]).await.is_none() {
                        let _ = peek_win.set_position(LogicalPosition::new(x as f64, y as f64));
                    }
                }
            } else {
                let _ = peek_win.set_size(LogicalSize::new(target_w as f64, target_h as f64));
            }

            if clean_state == "quick_ask" {
                let _ = peek_win.set_focus();
            }
        }
    }

    let snap = overlay_state.snapshot(&cfg);
    let _ = app.emit(EVENT_OVERLAY_CHANGED, snap.clone());
    Ok(snap)
}

pub async fn sync_peek_visibility(app: &AppHandle) {
    let Some(cfg_state) = app.try_state::<ConfigState>() else {
        return;
    };
    let Some(overlay_state) = app.try_state::<OverlayState>() else {
        return;
    };
    let Ok(cfg) = cfg_state.snapshot() else {
        return;
    };

    let current_ui = overlay_state.ui_state();
    let should_show =
        should_show_peek_window(&cfg.overlay, &current_ui, overlay_state.is_suppressed());

    if !should_show {
        save_current_peek_anchor(app).await;
        if let Some(peek_win) = app.get_webview_window(PEEK_WINDOW_LABEL) {
            let _ = peek_win.hide();
        }
        emit_overlay_changed(app);
    } else {
        let _ = apply_peek_ui_state(app, &current_ui, None).await;
    }
}

pub async fn dispatch_peek_bubble(app: &AppHandle, event: PeekBubbleEvent, allow_when_main_focused: bool) {
    let Some(cfg_state) = app.try_state::<ConfigState>() else {
        return;
    };
    let Some(overlay_state) = app.try_state::<OverlayState>() else {
        return;
    };
    let Ok(cfg) = cfg_state.snapshot() else {
        return;
    };

    if !cfg.overlay.enabled || overlay_state.is_suppressed() {
        return;
    }
    if !allow_when_main_focused && is_main_window_focused(app) {
        return;
    }

    overlay_state.set_last_emotion(&event.emotion);
    let approx_lines = (event.text.chars().count().max(1) + 39) / 40;
    let chips_extra = if event.chips.is_empty() { 0 } else { 32 };
    let height_hint = (86 + approx_lines as u32 * 20 + chips_extra).clamp(122, 230);
    let _ = apply_peek_ui_state(app, "bubble", Some(height_hint)).await;
    let _ = app.emit_to(PEEK_WINDOW_LABEL, EVENT_PEEK_BUBBLE, event);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_right_bottom_anchored_expansion_and_clamping() {
        let mon = MonitorRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let (anchor_r, anchor_b) = fallback_monitor_anchor(mon);
        assert_eq!((anchor_r, anchor_b), (1904, 1064));

        // Idle pill 68x68 at bottom-right
        let (ix, iy, iw, ih) =
            compute_right_bottom_geometry(anchor_r, anchor_b, IDLE_WIDTH, IDLE_HEIGHT, Some(mon));
        assert_eq!((ix, iy, iw, ih), (1836, 996, 68, 68));

        // Expand left to 388x152 — right edge stays 1904, bottom edge stays 1064
        let (bx, by, bw, bh) = compute_right_bottom_geometry(
            anchor_r,
            anchor_b,
            EXPANDED_WIDTH,
            BUBBLE_DEFAULT_HEIGHT,
            Some(mon),
        );
        assert_eq!(bx + bw as i32, 1904);
        assert_eq!(by + bh as i32, 1064);
        assert_eq!((bx, by), (1516, 912));

        // Clamps safely if user dragged pill near left edge
        let (cx, _, _, _) =
            compute_right_bottom_geometry(120, 1064, EXPANDED_WIDTH, BUBBLE_DEFAULT_HEIGHT, Some(mon));
        assert_eq!(cx, PEEK_MARGIN);
    }

    #[test]
    fn suppresses_peek_during_gaming_mode_and_respects_overlay_modes() {
        let pill_cfg = OverlayConfig {
            enabled: true,
            mode: "pill".to_string(),
            auto_hide_bubble_secs: 10,
        };
        assert!(should_show_peek_window(&pill_cfg, "idle", false));
        assert!(!should_show_peek_window(&pill_cfg, "idle", true));
        assert!(!should_show_peek_window(&pill_cfg, "bubble", true));

        let events_only_cfg = OverlayConfig {
            enabled: true,
            mode: "events_only".to_string(),
            auto_hide_bubble_secs: 10,
        };
        assert!(!should_show_peek_window(&events_only_cfg, "idle", false));
        assert!(should_show_peek_window(&events_only_cfg, "bubble", false));
        assert!(should_show_peek_window(&events_only_cfg, "quick_ask", false));

        let disabled_cfg = OverlayConfig {
            enabled: false,
            mode: "pill".to_string(),
            auto_hide_bubble_secs: 10,
        };
        assert!(!should_show_peek_window(&disabled_cfg, "bubble", false));
    }

    #[test]
    fn gaming_exit_greeting_requires_five_minute_session_and_unfocused_main() {
        let cfg = OverlayConfig::default();
        assert!(!should_emit_gaming_exit_greeting(60_000, &cfg, false));
        assert!(!should_emit_gaming_exit_greeting(
            GAMING_EXIT_MIN_SESSION_MS,
            &cfg,
            true
        ));
        assert!(should_emit_gaming_exit_greeting(
            GAMING_EXIT_MIN_SESSION_MS,
            &cfg,
            false
        ));
    }
}
