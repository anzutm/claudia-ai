pub mod detector;
pub mod state_machine;

use serde::Serialize;
use std::sync::atomic::AtomicBool;
use std::sync::RwLock;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

use crate::config::ResourceGuardConfig;
use crate::llm::ollama_manager::OllamaProcessManager;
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
}

pub struct ResourceGuardState {
    inner: RwLock<GuardInner>,
    hyprctl_available: AtomicBool,
}

impl Default for ResourceGuardState {
    fn default() -> Self {
        Self {
            inner: RwLock::new(GuardInner::default()),
            hyprctl_available: AtomicBool::new(true),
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
        if !outcome.active {
            guard.vram_unloaded = false;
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
        if !outcome.active {
            guard.vram_unloaded = false;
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

pub async fn apply_guard_transition_effects(
    app: &AppHandle,
    cfg: &ResourceGuardConfig,
    mut snapshot: ResourceGuardSnapshot,
    entered: bool,
) -> ResourceGuardSnapshot {
    if entered && cfg.unload_ollama_vram {
        if let Some(ollama_mgr) = app.try_state::<OllamaProcessManager>() {
            if let Ok(unloaded_models) = ollama_mgr.unload_loaded_models().await {
                if !unloaded_models.is_empty() {
                    if let Some(guard_state) = app.try_state::<ResourceGuardState>() {
                        snapshot = guard_state.mark_vram_unloaded(true);
                    } else {
                        snapshot.vram_unloaded = true;
                    }
                }
            }
        }
    }

    let _ = app.emit(EVENT_RESOURCE_GUARD_CHANGED, snapshot.clone());
    snapshot
}
