use crate::config::ResourceGuardConfig;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardMode {
    Auto,
    ManualOn,
    ManualOff,
}

impl GuardMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ManualOn => "manual_on",
            Self::ManualOff => "manual_off",
        }
    }

    pub fn from_str(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "manual_on" | "on" => Ok(Self::ManualOn),
            "manual_off" | "off" => Ok(Self::ManualOff),
            other => Err(format!("Unknown resource guard mode: '{}'", other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionOutcome {
    pub changed: bool,
    pub entered: bool,
    pub active: bool,
    pub mode: String,
    pub reason: Option<String>,
}

#[derive(Debug)]
pub struct ResourceGuardTracker {
    pub mode: GuardMode,
    pub active: bool,
    pub reason: Option<String>,
    detected_since_ms: Option<i64>,
    clear_since_ms: Option<i64>,
}

impl Default for ResourceGuardTracker {
    fn default() -> Self {
        Self {
            mode: GuardMode::Auto,
            active: false,
            reason: None,
            detected_since_ms: None,
            clear_since_ms: None,
        }
    }
}

impl ResourceGuardTracker {
    pub fn set_mode(
        &mut self,
        mode: GuardMode,
        cfg: &ResourceGuardConfig,
        now_ms: i64,
    ) -> TransitionOutcome {
        let prev_active = self.active;
        let prev_mode = self.mode.clone();
        let prev_reason = self.reason.clone();

        self.mode = mode;
        self.detected_since_ms = None;
        self.clear_since_ms = None;

        match self.mode {
            GuardMode::ManualOn => {
                self.active = true;
                self.reason = Some("Manual Gaming Mode".to_string());
            }
            GuardMode::ManualOff => {
                self.active = false;
                self.reason = None;
            }
            GuardMode::Auto => {
                if !cfg.enabled {
                    self.active = false;
                    self.reason = None;
                } else if self.active && self.reason.as_deref() == Some("Manual Gaming Mode") {
                    self.active = false;
                    self.reason = None;
                }
                let _ = now_ms;
            }
        }

        let changed = prev_active != self.active
            || prev_mode != self.mode
            || prev_reason != self.reason;
        let entered = !prev_active && self.active;

        TransitionOutcome {
            changed,
            entered,
            active: self.active,
            mode: self.mode.as_str().to_string(),
            reason: self.reason.clone(),
        }
    }

    pub fn evaluate(
        &mut self,
        cfg: &ResourceGuardConfig,
        detected_reason: Option<String>,
        now_ms: i64,
    ) -> TransitionOutcome {
        let prev_active = self.active;
        let prev_reason = self.reason.clone();

        match self.mode {
            GuardMode::ManualOn => {
                self.active = true;
                if self.reason.is_none() {
                    self.reason = Some("Manual Gaming Mode".to_string());
                }
                return TransitionOutcome {
                    changed: !prev_active || prev_reason != self.reason,
                    entered: !prev_active,
                    active: self.active,
                    mode: self.mode.as_str().to_string(),
                    reason: self.reason.clone(),
                };
            }
            GuardMode::ManualOff => {
                self.active = false;
                self.reason = None;
                self.detected_since_ms = None;
                self.clear_since_ms = None;
                return TransitionOutcome {
                    changed: prev_active || prev_reason.is_some(),
                    entered: false,
                    active: false,
                    mode: self.mode.as_str().to_string(),
                    reason: None,
                };
            }
            GuardMode::Auto => {}
        }

        if !cfg.enabled {
            self.active = false;
            self.reason = None;
            self.detected_since_ms = None;
            self.clear_since_ms = None;
            return TransitionOutcome {
                changed: prev_active || prev_reason.is_some(),
                entered: false,
                active: false,
                mode: self.mode.as_str().to_string(),
                reason: None,
            };
        }

        let enter_ms = (cfg.enter_debounce_secs as i64).saturating_mul(1000);
        let exit_ms = (cfg.exit_debounce_secs as i64).saturating_mul(1000);

        if let Some(reason_str) = detected_reason {
            self.clear_since_ms = None;
            if self.active {
                self.reason = Some(reason_str);
            } else {
                let start = *self.detected_since_ms.get_or_insert(now_ms);
                if now_ms.saturating_sub(start) >= enter_ms {
                    self.active = true;
                    self.reason = Some(reason_str);
                    self.detected_since_ms = None;
                }
            }
        } else {
            self.detected_since_ms = None;
            if self.active {
                let start = *self.clear_since_ms.get_or_insert(now_ms);
                if now_ms.saturating_sub(start) >= exit_ms {
                    self.active = false;
                    self.reason = None;
                    self.clear_since_ms = None;
                }
            }
        }

        let changed = prev_active != self.active || prev_reason != self.reason;
        let entered = !prev_active && self.active;

        TransitionOutcome {
            changed,
            entered,
            active: self.active,
            mode: self.mode.as_str().to_string(),
            reason: self.reason.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debounces_enter_and_exit_to_prevent_alt_tab_flicker() {
        let cfg = ResourceGuardConfig::default(); // 10s enter, 25s exit
        let mut tracker = ResourceGuardTracker::default();

        // Detection at t=0 -> not active yet
        let t0 = tracker.evaluate(&cfg, Some("Process: blender".to_string()), 100_000);
        assert!(!t0.active);
        assert!(!t0.entered);

        // Still below 10s at t=9s -> still not active
        let t9 = tracker.evaluate(&cfg, Some("Process: blender".to_string()), 109_000);
        assert!(!t9.active);

        // At t=10s -> enters Gaming Mode!
        let t10 = tracker.evaluate(&cfg, Some("Process: blender".to_string()), 110_000);
        assert!(t10.active);
        assert!(t10.entered);
        assert!(t10.changed);

        // Signal drops at t=20s (short alt-tab) -> remains active
        let t20 = tracker.evaluate(&cfg, None, 120_000);
        assert!(t20.active);

        // Still clear at t=44s (24s elapsed < 25s) -> remains active
        let t44 = tracker.evaluate(&cfg, None, 144_000);
        assert!(t44.active);

        // At t=45s (25s clear) -> exits Gaming Mode cleanly
        let t45 = tracker.evaluate(&cfg, None, 145_000);
        assert!(!t45.active);
        assert!(t45.changed);
        assert!(t45.reason.is_none());
    }

    #[test]
    fn manual_override_controls_state_immediately() {
        let cfg = ResourceGuardConfig::default();
        let mut tracker = ResourceGuardTracker::default();

        let on = tracker.set_mode(GuardMode::ManualOn, &cfg, 1_000);
        assert!(on.active);
        assert!(on.entered);
        assert_eq!(on.mode, "manual_on");

        let off = tracker.set_mode(GuardMode::ManualOff, &cfg, 2_000);
        assert!(!off.active);
        assert_eq!(off.mode, "manual_off");

        // Even heavy workload signal is ignored under ManualOff
        let eval = tracker.evaluate(&cfg, Some("Process: gamescope".to_string()), 50_000);
        assert!(!eval.active);

        // Returning to Auto allows automatic detection again
        let auto = tracker.set_mode(GuardMode::Auto, &cfg, 60_000);
        assert!(!auto.active);
        assert_eq!(auto.mode, "auto");
    }
}
