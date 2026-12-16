use serde::Deserialize;
use std::fs;
use std::io::ErrorKind;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::process::Command;

use crate::config::ResourceGuardConfig;

const HYPRCTL_GUARD_TIMEOUT: Duration = Duration::from_millis(800);

#[derive(Debug, Deserialize)]
struct ActiveWindowProbe {
    #[serde(default)]
    class: String,
    #[serde(default)]
    fullscreen: serde_json::Value,
}

fn is_fullscreen_flag(val: &serde_json::Value) -> bool {
    match val {
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::Number(n) => n.as_i64().map(|v| v > 0).unwrap_or(false),
        _ => false,
    }
}

fn matches_process(raw_proc: &str, patterns: &[String]) -> bool {
    let name = raw_proc.trim().to_ascii_lowercase();
    let bare = name.strip_suffix(".exe").unwrap_or(&name);
    !name.is_empty()
        && patterns.iter().any(|pattern| {
            if pattern.ends_with(['_', '-']) {
                name.starts_with(pattern)
            } else {
                name == *pattern || bare == pattern
            }
        })
}

fn normalize_patterns(patterns: &[String]) -> Vec<String> {
    patterns
        .iter()
        .map(|pattern| pattern.trim().to_ascii_lowercase())
        .filter(|pattern| !pattern.is_empty())
        .collect()
}

#[cfg(test)]
fn match_heavy_process(proc_names: &[&str], patterns: &[String]) -> Option<String> {
    let patterns = normalize_patterns(patterns);
    proc_names
        .iter()
        .find(|name| matches_process(name, &patterns))
        .map(|name| name.trim().to_string())
}

pub fn scan_heavy_process_in_proc(patterns: &[String]) -> Option<String> {
    let patterns = normalize_patterns(patterns);
    if patterns.is_empty() {
        return None;
    }

    let entries = fs::read_dir("/proc").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }

        let comm_path = entry.path().join("comm");
        let Ok(comm) = fs::read_to_string(comm_path) else {
            continue;
        };
        let trimmed = comm.trim();
        if matches_process(trimmed, &patterns) {
            return Some(trimmed.to_string());
        }
    }

    None
}

pub fn is_heavy_fullscreen(
    is_fullscreen: bool,
    window_class: Option<&str>,
    ignore_classes: &[String],
) -> bool {
    if !is_fullscreen {
        return false;
    }

    let class_lower = window_class.unwrap_or("").trim().to_ascii_lowercase();
    if class_lower.is_empty() {
        return true;
    }

    if class_lower == "claudia" || class_lower == "com.anzu.claudia" {
        return false;
    }

    let ignored = ignore_classes.iter().any(|item| {
        let ig = item.trim().to_ascii_lowercase();
        !ig.is_empty() && (class_lower == ig || class_lower.contains(&ig))
    });

    !ignored
}

pub fn parse_hyprctl_activewindow_heavy_fullscreen(
    raw_json: &str,
    ignore_classes: &[String],
) -> Option<String> {
    let parsed: ActiveWindowProbe = serde_json::from_str(raw_json).ok()?;
    let fs = is_fullscreen_flag(&parsed.fullscreen);
    let class_trimmed = parsed.class.trim();
    let class_opt = if class_trimmed.is_empty() {
        None
    } else {
        Some(class_trimmed)
    };

    if is_heavy_fullscreen(fs, class_opt, ignore_classes) {
        Some(match class_opt {
            Some(c) => format!("Fullscreen: {}", c),
            None => "Fullscreen App".to_string(),
        })
    } else {
        None
    }
}

async fn detect_hyprland_fullscreen(
    ignore_classes: &[String],
    hyprctl_available: &AtomicBool,
) -> Option<String> {
    if !hyprctl_available.load(Ordering::Relaxed) {
        return None;
    }

    let mut cmd = Command::new("hyprctl");
    cmd.args(["activewindow", "-j"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);

    let output = match tokio::time::timeout(HYPRCTL_GUARD_TIMEOUT, cmd.output()).await {
        Ok(Ok(out)) => out,
        Ok(Err(err)) if err.kind() == ErrorKind::NotFound => {
            hyprctl_available.store(false, Ordering::Relaxed);
            return None;
        }
        _ => return None,
    };

    if !output.status.success() {
        return None;
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    parse_hyprctl_activewindow_heavy_fullscreen(&raw, ignore_classes)
}

pub async fn detect_heavy_workload(
    cfg: &ResourceGuardConfig,
    hyprctl_available: &AtomicBool,
) -> Option<String> {
    if !cfg.enabled {
        return None;
    }

    if let Some(proc_name) = scan_heavy_process_in_proc(&cfg.heavy_processes) {
        return Some(format!("Process: {}", proc_name));
    }

    if cfg.detect_fullscreen {
        if let Some(fs_reason) =
            detect_hyprland_fullscreen(&cfg.fullscreen_ignore_classes, hyprctl_available).await
        {
            return Some(fs_reason);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_heavy_processes_case_insensitively() {
        let patterns = vec![
            "gamescope".to_string(),
            "wine".to_string(),
            "steam_app_".to_string(),
            "blender".to_string(),
            "resolve".to_string(),
            "obs".to_string(),
        ];

        assert_eq!(
            match_heavy_process(&["systemd", "kitty", "Blender"], &patterns),
            Some("Blender".to_string())
        );
        assert_eq!(
            match_heavy_process(&["steam_app_123456"], &patterns),
            Some("steam_app_123456".to_string())
        );
        assert_eq!(
            match_heavy_process(&["wine.exe"], &patterns),
            Some("wine.exe".to_string())
        );
        assert_eq!(
            match_heavy_process(
                &["systemd-resolve", "obsidian", "firefox", "kitty", "bash"],
                &patterns
            ),
            None
        );
    }

    #[test]
    fn parses_fullscreen_and_respects_ignore_classes() {
        let ignore = vec!["firefox".to_string(), "mpv".to_string()];

        let firefox_fs = r#"{"class":"firefox","fullscreen":1}"#;
        assert_eq!(
            parse_hyprctl_activewindow_heavy_fullscreen(firefox_fs, &ignore),
            None
        );

        let mpv_fs = r#"{"class":"mpv","fullscreen":true}"#;
        assert_eq!(
            parse_hyprctl_activewindow_heavy_fullscreen(mpv_fs, &ignore),
            None
        );

        let game_fs = r#"{"class":"steam_app_2138720","fullscreen":2}"#;
        assert_eq!(
            parse_hyprctl_activewindow_heavy_fullscreen(game_fs, &ignore),
            Some("Fullscreen: steam_app_2138720".to_string())
        );

        let windowed = r#"{"class":"steam_app_2138720","fullscreen":0}"#;
        assert_eq!(
            parse_hyprctl_activewindow_heavy_fullscreen(windowed, &ignore),
            None
        );
    }
}
