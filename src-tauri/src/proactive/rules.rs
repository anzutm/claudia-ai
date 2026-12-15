use chrono::{DateTime, Duration as ChronoDuration, Local, Timelike};
#[cfg(test)]
use serde_json::Value;

use crate::config::ProactiveConfig;

const THERMAL_TRIGGER_COOLDOWN_MS: i64 = 60 * 60_000;
const GENTLE_CHECKIN_IDLE_MS: i64 = 3 * 60 * 60_000;
const GENTLE_CHECKIN_COOLDOWN_MS: i64 = 4 * 60 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerKind {
    HighThermalOrRam,
    LateNightCare,
    GentleCheckin,
}

impl TriggerKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::HighThermalOrRam => "high_thermal_or_ram",
            Self::LateNightCare => "late_night_care",
            Self::GentleCheckin => "gentle_checkin",
        }
    }

    pub fn from_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "high_thermal_or_ram" => Some(Self::HighThermalOrRam),
            "late_night_care" => Some(Self::LateNightCare),
            "gentle_checkin" => Some(Self::GentleCheckin),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProactiveEvalInput {
    pub now_epoch_ms: i64,
    pub local_hour: u8,
    pub night_key: String,
    pub focus_enabled: bool,
    pub is_fullscreen: bool,
    pub cpu_temp_c: Option<f64>,
    pub ram_used_percent: Option<f64>,
    pub has_active_window: bool,
    pub last_message_ms: Option<i64>,
}

#[derive(Debug, Default)]
pub struct ProactiveTracker {
    pub last_global_trigger_ms: Option<i64>,
    pub last_thermal_trigger_ms: Option<i64>,
    pub last_checkin_trigger_ms: Option<i64>,
    pub last_late_night_key: Option<String>,
    pub consecutive_high_cpu: u32,
}

pub fn compute_night_key(now: DateTime<Local>) -> String {
    let hour = now.hour() as u8;
    let effective_date = if hour < 12 {
        (now - ChronoDuration::days(1)).date_naive()
    } else {
        now.date_naive()
    };
    effective_date.format("%Y-%m-%d").to_string()
}

pub fn is_in_late_night_window(hour: u8, start_hour: u8, end_hour: u8) -> bool {
    let h = hour % 24;
    let start = start_hour % 24;
    let end = end_hour % 24;

    if start <= end {
        h >= start && h <= end
    } else {
        h >= start || h <= end
    }
}

#[cfg(test)]
pub fn parse_hyprctl_fullscreen(raw_json: &str) -> bool {
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw_json) else {
        return false;
    };

    match map.get("fullscreen") {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(num)) => num.as_i64().unwrap_or(0) != 0,
        _ => false,
    }
}

fn cooldown_elapsed(last_ms: Option<i64>, now_ms: i64, cooldown_ms: i64) -> bool {
    match last_ms {
        Some(prev) => now_ms.saturating_sub(prev) >= cooldown_ms,
        None => true,
    }
}

impl ProactiveTracker {
    pub fn evaluate(
        &mut self,
        cfg: &ProactiveConfig,
        input: &ProactiveEvalInput,
    ) -> Option<(TriggerKind, String)> {
        if !cfg.enabled || input.focus_enabled {
            return None;
        }
        if cfg.pause_on_fullscreen && input.is_fullscreen {
            return None;
        }

        let high_cpu = input
            .cpu_temp_c
            .map(|t| t >= cfg.cpu_temp_threshold_c as f64)
            .unwrap_or(false);
        if high_cpu {
            self.consecutive_high_cpu = self.consecutive_high_cpu.saturating_add(1);
        } else {
            self.consecutive_high_cpu = 0;
        }

        let global_cooldown_ms = (cfg.global_cooldown_mins as i64).saturating_mul(60_000);
        if !cooldown_elapsed(
            self.last_global_trigger_ms,
            input.now_epoch_ms,
            global_cooldown_ms,
        ) {
            return None;
        }

        let high_ram = input
            .ram_used_percent
            .map(|r| r >= cfg.ram_percent_threshold as f64)
            .unwrap_or(false);

        if (self.consecutive_high_cpu >= 2 || high_ram)
            && cooldown_elapsed(
                self.last_thermal_trigger_ms,
                input.now_epoch_ms,
                THERMAL_TRIGGER_COOLDOWN_MS,
            )
        {
            self.last_global_trigger_ms = Some(input.now_epoch_ms);
            self.last_thermal_trigger_ms = Some(input.now_epoch_ms);
            self.consecutive_high_cpu = 0;

            let detail = match (input.cpu_temp_c, input.ram_used_percent) {
                (Some(cpu), Some(ram)) => {
                    format!("Suhu CPU terdeteksi {:.0}°C dan pemakaian RAM {:.0}%.", cpu, ram)
                }
                (Some(cpu), None) => format!("Suhu CPU terdeteksi {:.0}°C.", cpu),
                (None, Some(ram)) => format!("Pemakaian RAM mencapai {:.0}%.", ram),
                (None, None) => "Beban sistem terdeteksi tinggi.".to_string(),
            };
            return Some((TriggerKind::HighThermalOrRam, detail));
        }

        let in_late_night = is_in_late_night_window(
            input.local_hour,
            cfg.late_night_start_hour,
            cfg.late_night_end_hour,
        );
        if in_late_night
            && input.has_active_window
            && self.last_late_night_key.as_deref() != Some(input.night_key.as_str())
        {
            self.last_global_trigger_ms = Some(input.now_epoch_ms);
            self.last_late_night_key = Some(input.night_key.clone());

            let detail = format!(
                "Sudah larut malam (jam {:02}:xx) dan pengguna masih aktif di depan layar.",
                input.local_hour
            );
            return Some((TriggerKind::LateNightCare, detail));
        }

        if !in_late_night
            && input.has_active_window
            && cooldown_elapsed(
                self.last_checkin_trigger_ms,
                input.now_epoch_ms,
                GENTLE_CHECKIN_COOLDOWN_MS,
            )
        {
            let is_idle = input
                .last_message_ms
                .map(|last| input.now_epoch_ms.saturating_sub(last) >= GENTLE_CHECKIN_IDLE_MS)
                .unwrap_or(false);
            if is_idle {
                self.last_global_trigger_ms = Some(input.now_epoch_ms);
                self.last_checkin_trigger_ms = Some(input.now_epoch_ms);
                let detail = "Sudah lebih dari 3 jam sejak obrolan terakhir.".to_string();
                return Some((TriggerKind::GentleCheckin, detail));
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_input(now_ms: i64) -> ProactiveEvalInput {
        ProactiveEvalInput {
            now_epoch_ms: now_ms,
            local_hour: 14,
            night_key: "2026-12-14".to_string(),
            focus_enabled: false,
            is_fullscreen: false,
            cpu_temp_c: Some(55.0),
            ram_used_percent: Some(45.0),
            has_active_window: true,
            last_message_ms: Some(now_ms - 60_000),
        }
    }

    #[test]
    fn focus_mode_and_fullscreen_suppress_proactive_triggers() {
        let cfg = ProactiveConfig::default();
        let mut tracker = ProactiveTracker::default();

        let mut focus_input = base_input(10_000_000);
        focus_input.focus_enabled = true;
        focus_input.ram_used_percent = Some(95.0);
        assert_eq!(tracker.evaluate(&cfg, &focus_input), None);

        let mut fs_input = base_input(10_060_000);
        fs_input.is_fullscreen = true;
        fs_input.ram_used_percent = Some(95.0);
        assert_eq!(tracker.evaluate(&cfg, &fs_input), None);
    }

    #[test]
    fn high_cpu_requires_two_consecutive_cycles_and_respects_global_cooldown() {
        let cfg = ProactiveConfig::default();
        let mut tracker = ProactiveTracker::default();

        let mut cycle1 = base_input(1_000_000);
        cycle1.cpu_temp_c = Some(89.0);
        assert_eq!(tracker.evaluate(&cfg, &cycle1), None);
        assert_eq!(tracker.consecutive_high_cpu, 1);

        let mut cycle2 = base_input(1_060_000);
        cycle2.cpu_temp_c = Some(88.0);
        let fired = tracker.evaluate(&cfg, &cycle2);
        assert_eq!(
            fired.as_ref().map(|(k, _)| *k),
            Some(TriggerKind::HighThermalOrRam)
        );

        let mut within_cooldown = base_input(1_500_000);
        within_cooldown.ram_used_percent = Some(96.0);
        assert_eq!(tracker.evaluate(&cfg, &within_cooldown), None);
    }

    #[test]
    fn late_night_care_wraps_around_midnight_and_fires_once_per_night() {
        let cfg = ProactiveConfig::default();
        let mut tracker = ProactiveTracker::default();

        assert!(is_in_late_night_window(23, 23, 4));
        assert!(is_in_late_night_window(1, 23, 4));
        assert!(is_in_late_night_window(4, 23, 4));
        assert!(!is_in_late_night_window(15, 23, 4));

        let mut late_input = base_input(10_000_000);
        late_input.local_hour = 1;
        late_input.night_key = "2026-12-14".to_string();

        let first = tracker.evaluate(&cfg, &late_input);
        assert_eq!(
            first.as_ref().map(|(k, _)| *k),
            Some(TriggerKind::LateNightCare)
        );

        let same_night = base_input(10_000_000 + 60 * 60_000);
        let mut same_night_input = same_night;
        same_night_input.local_hour = 2;
        same_night_input.night_key = "2026-12-14".to_string();
        assert_eq!(tracker.evaluate(&cfg, &same_night_input), None);
    }

    #[test]
    fn parses_hyprctl_fullscreen_both_int_and_bool() {
        assert!(parse_hyprctl_fullscreen(r#"{"class":"mpv","fullscreen":1}"#));
        assert!(parse_hyprctl_fullscreen(r#"{"class":"mpv","fullscreen":2}"#));
        assert!(parse_hyprctl_fullscreen(r#"{"class":"mpv","fullscreen":true}"#));
        assert!(!parse_hyprctl_fullscreen(r#"{"class":"kitty","fullscreen":0}"#));
        assert!(!parse_hyprctl_fullscreen(r#"{"class":"kitty","fullscreen":false}"#));
        assert!(!parse_hyprctl_fullscreen("{}"));
    }
}
