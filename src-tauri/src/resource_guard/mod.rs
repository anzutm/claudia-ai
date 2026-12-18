pub mod detector;
pub mod state_machine;

use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

use crate::config::{ConfigState, ResourceGuardConfig};
use crate::llm::ollama_manager::OllamaProcessManager;
use crate::overlay::{
    dispatch_peek_bubble, is_main_window_focused, should_emit_gaming_exit_greeting,
    sync_peek_visibility, OverlayState, PeekBubbleEvent,
};
use state_machine::{GuardMode, ResourceGuardTracker};

pub const EVENT_RESOURCE_GUARD_CHANGED: &str = "claudia://resource-guard-changed";

#[derive(Debug, Clone, Serialize)]
pub struct ResourceGuardSnapshot {
    pub active: bool,
    pub mode: String,
    pub reason: Option<String>,
    pub vram_unloaded: bool,
    pub updated_at_ms: i64,
}

#[derive(Default)]
struct GuardInner {
    tracker: ResourceGuardTracker,
    vram_unloaded: bool,
    updated_at_ms: i64,
    entered_at_ms: Option<i64>,
    last_completed_session_ms: Option<i64>,
}

pub struct ResourceGuardState {
    inner: RwLock<GuardInner>,
    hyprctl_available: AtomicBool,
    unload_deferred: AtomicBool,
}

impl Default for ResourceGuardState {
    fn default() -> Self {
        Self {
            inner: RwLock::new(GuardInner::default()),
            hyprctl_available: AtomicBool::new(true),
            unload_deferred: AtomicBool::new(false),
        }
    }
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl ResourceGuardState {
    pub fn hyprctl_flag(&self) -> &AtomicBool {
        &self.hyprctl_available
    }

    pub fn is_active(&self) -> bool {
        self.inner
            .read()
            .map(|guard| guard.tracker.active)
            .unwrap_or(false)
    }

    pub fn snapshot(&self) -> ResourceGuardSnapshot {
        self.inner
            .read()
            .map(|guard| ResourceGuardSnapshot {
                active: guard.tracker.active,
                mode: guard.tracker.mode.as_str().to_string(),
                reason: guard.tracker.reason.clone(),
                vram_unloaded: guard.vram_unloaded,
                updated_at_ms: guard.updated_at_ms,
            })
            .unwrap_or(ResourceGuardSnapshot {
                active: false,
                mode: "auto".to_string(),
                reason: None,
                vram_unloaded: false,
                updated_at_ms: 0,
            })
    }

    pub fn set_mode(
        &self,
        cfg: &ResourceGuardConfig,
        raw_mode: &str,
    ) -> Result<(ResourceGuardSnapshot, bool), String> {
        let mode = GuardMode::from_str(raw_mode)?;
        let now_ms = now_epoch_ms();
        let mut guard = self
            .inner
            .write()
            .map_err(|_| "Resource guard lock poisoned".to_string())?;

        let outcome = guard.tracker.set_mode(mode, cfg, now_ms);
        if outcome.entered {
            guard.entered_at_ms = Some(now_ms);
            guard.last_completed_session_ms = None;
        } else if !outcome.active {
            guard.vram_unloaded = false;
            guard.last_completed_session_ms = guard
                .entered_at_ms
                .take()
                .map(|started| now_ms.saturating_sub(started));
        }
        guard.updated_at_ms = now_ms;

        Ok((
            ResourceGuardSnapshot {
                active: outcome.active,
                mode: outcome.mode,
                reason: outcome.reason,
                vram_unloaded: guard.vram_unloaded,
                updated_at_ms: now_ms,
            },
            outcome.entered,
        ))
    }

    pub fn evaluate_tick(
        &self,
        cfg: &ResourceGuardConfig,
        detected_reason: Option<String>,
    ) -> Option<(ResourceGuardSnapshot, bool)> {
        let now_ms = now_epoch_ms();
        let mut guard = self.inner.write().ok()?;
        let outcome = guard.tracker.evaluate(cfg, detected_reason, now_ms);
        if !outcome.changed {
            return None;
        }
        if outcome.entered {
            guard.entered_at_ms = Some(now_ms);
            guard.last_completed_session_ms = None;
        } else if !outcome.active {
            guard.vram_unloaded = false;
            guard.last_completed_session_ms = guard
                .entered_at_ms
                .take()
                .map(|started| now_ms.saturating_sub(started));
        }
        guard.updated_at_ms = now_ms;

        Some((
            ResourceGuardSnapshot {
                active: outcome.active,
                mode: outcome.mode,
                reason: outcome.reason,
                vram_unloaded: guard.vram_unloaded,
                updated_at_ms: now_ms,
            },
            outcome.entered,
        ))
    }

    pub fn take_last_completed_session_ms(&self) -> Option<i64> {
        self.inner
            .write()
            .ok()
            .and_then(|mut guard| guard.last_completed_session_ms.take())
    }

    pub fn mark_vram_unloaded(&self, unloaded: bool) -> ResourceGuardSnapshot {
        if let Ok(mut guard) = self.inner.write() {
            guard.vram_unloaded = unloaded;
            guard.updated_at_ms = now_epoch_ms();
            return ResourceGuardSnapshot {
                active: guard.tracker.active,
                mode: guard.tracker.mode.as_str().to_string(),
                reason: guard.tracker.reason.clone(),
                vram_unloaded: guard.vram_unloaded,
                updated_at_ms: guard.updated_at_ms,
            };
        }
        self.snapshot()
    }
}

pub(crate) async fn retry_deferred_unload(app: &AppHandle) -> Option<ResourceGuardSnapshot> {
    let state = app.try_state::<ResourceGuardState>()?;
    if !state.is_active() || !state.unload_deferred.swap(false, Ordering::Relaxed) {
        return None;
    }
    let manager = app.try_state::<OllamaProcessManager>()?;
    match manager.try_unload_loaded_models().await {
        Some(true) if state.is_active() => {
            let snapshot = state.mark_vram_unloaded(true);
            Some(snapshot)
        }
        None if state.is_active() => {
            state.unload_deferred.store(true, Ordering::Relaxed);
            None
        }
        _ => None,
    }
}

pub async fn apply_guard_transition_effects(
    app: &AppHandle,
    cfg: &ResourceGuardConfig,
    mut snapshot: ResourceGuardSnapshot,
    entered: bool,
) -> ResourceGuardSnapshot {
    if let Some(state) = app.try_state::<ResourceGuardState>() {
        state.unload_deferred.store(entered && cfg.unload_ollama_vram, Ordering::Relaxed);
        if let Some(updated) = retry_deferred_unload(app).await {
            snapshot = updated;
        }
    }

    let _ = app.emit(EVENT_RESOURCE_GUARD_CHANGED, snapshot.clone());

    if let Some(overlay_state) = app.try_state::<OverlayState>() {
        overlay_state.set_suppressed_by_guard(snapshot.active);
        sync_peek_visibility(app).await;

        if !snapshot.active {
            let duration_ms = app
                .try_state::<ResourceGuardState>()
                .and_then(|s| s.take_last_completed_session_ms())
                .unwrap_or(0);
            if let Some(cfg_state) = app.try_state::<ConfigState>()
                && let Ok(full_cfg) = cfg_state.snapshot()
                && should_emit_gaming_exit_greeting(
                    duration_ms,
                    &full_cfg.overlay,
                    is_main_window_focused(app),
                )
            {
                dispatch_peek_bubble(
                    app,
                    PeekBubbleEvent {
                        session_id: String::new(),
                        text: "Seru mainnya? Aku udah balik standby nih kalau butuh apa-apa."
                            .to_string(),
                        emotion: "happy".to_string(),
                        trigger_kind: "gaming_exit".to_string(),
                        auto_hide_secs: full_cfg.overlay.auto_hide_bubble_secs,
                        chips: Vec::new(),
                    },
                    false,
                )
                .await;
            }
        }
    }

    snapshot
}
