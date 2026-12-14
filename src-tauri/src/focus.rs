use serde::Serialize;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

pub const EVENT_FOCUS_CHANGED: &str = "claudia://focus-changed";

#[derive(Debug, Clone, Default)]
struct FocusRuntime {
    enabled: bool,
    until_timestamp: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FocusSnapshot {
    pub enabled: bool,
    pub until_timestamp: Option<i64>,
    pub remaining_secs: Option<u64>,
}

pub struct FocusState(Mutex<FocusRuntime>);

impl Default for FocusState {
    fn default() -> Self {
        Self(Mutex::new(FocusRuntime::default()))
    }
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn build_snapshot(runtime: &FocusRuntime, now_ms: i64) -> FocusSnapshot {
    let remaining_secs = if runtime.enabled {
        runtime.until_timestamp.map(|until| {
            let diff_ms = (until - now_ms).max(0) as u64;
            diff_ms.div_ceil(1000)
        })
    } else {
        None
    };

    FocusSnapshot {
        enabled: runtime.enabled,
        until_timestamp: if runtime.enabled {
            runtime.until_timestamp
        } else {
            None
        },
        remaining_secs,
    }
}

impl FocusState {
    pub fn snapshot(&self) -> Result<FocusSnapshot, String> {
        let mut guard = self
            .0
            .lock()
            .map_err(|_| "Focus state lock poisoned".to_string())?;
        let now_ms = now_epoch_ms();
        Self::expire_if_needed(&mut guard, now_ms);
        Ok(build_snapshot(&guard, now_ms))
    }

    pub fn set_mode(
        &self,
        enabled: bool,
        duration_mins: Option<u32>,
    ) -> Result<FocusSnapshot, String> {
        let mut guard = self
            .0
            .lock()
            .map_err(|_| "Focus state lock poisoned".to_string())?;
        let now_ms = now_epoch_ms();

        guard.enabled = enabled;
        guard.until_timestamp = if enabled {
            duration_mins
                .filter(|&m| m > 0)
                .map(|m| now_ms + (m.min(240) as i64) * 60_000)
        } else {
            None
        };

        Ok(build_snapshot(&guard, now_ms))
    }

    pub fn toggle(&self) -> Result<FocusSnapshot, String> {
        let mut guard = self
            .0
            .lock()
            .map_err(|_| "Focus state lock poisoned".to_string())?;
        let now_ms = now_epoch_ms();
        Self::expire_if_needed(&mut guard, now_ms);

        guard.enabled = !guard.enabled;
        guard.until_timestamp = None;
        Ok(build_snapshot(&guard, now_ms))
    }

    pub fn check_expired(&self) -> Result<Option<FocusSnapshot>, String> {
        let mut guard = self
            .0
            .lock()
            .map_err(|_| "Focus state lock poisoned".to_string())?;
        let now_ms = now_epoch_ms();
        if Self::expire_if_needed(&mut guard, now_ms) {
            Ok(Some(build_snapshot(&guard, now_ms)))
        } else {
            Ok(None)
        }
    }

    fn expire_if_needed(runtime: &mut FocusRuntime, now_ms: i64) -> bool {
        if runtime.enabled {
            if let Some(until) = runtime.until_timestamp {
                if now_ms >= until {
                    runtime.enabled = false;
                    runtime.until_timestamp = None;
                    return true;
                }
            }
        }
        false
    }
}

pub fn emit_focus_changed(app: &AppHandle, snapshot: &FocusSnapshot) {
    let _ = app.emit(EVENT_FOCUS_CHANGED, snapshot.clone());
}

pub fn toggle_focus_from_tray(app: &AppHandle) {
    let Some(state) = app.try_state::<FocusState>() else {
        return;
    };
    if let Ok(snapshot) = state.toggle() {
        emit_focus_changed(app, &snapshot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expires_timed_focus_mode_when_deadline_passes() {
        let mut runtime = FocusRuntime {
            enabled: true,
            until_timestamp: Some(1_000),
        };
        assert!(!FocusState::expire_if_needed(&mut runtime, 999));
        assert!(runtime.enabled);

        assert!(FocusState::expire_if_needed(&mut runtime, 1_000));
        assert!(!runtime.enabled);
        assert_eq!(runtime.until_timestamp, None);
    }

    #[test]
    fn toggle_flips_enabled_state() {
        let state = FocusState::default();
        let first = state.toggle().expect("toggle on");
        assert!(first.enabled);
        let second = state.toggle().expect("toggle off");
        assert!(!second.enabled);
    }
}
