use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

use super::run_cmd_with_timeout;

const HYPRCTL_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActiveWindowContext {
    pub class: String,
    pub title: String,
    pub redacted: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HyprlandClient {
    #[serde(default)]
    class: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    initial_title: String,
    #[serde(default = "default_mapped")]
    mapped: bool,
    #[serde(default = "default_focus_id", rename = "focusHistoryID")]
    focus_history_id: i64,
    #[serde(default)]
    fullscreen: Value,
}

#[derive(Debug, Clone, Default)]
pub struct HyprlandWindowBundle {
    pub active_window: Option<ActiveWindowContext>,
    pub is_fullscreen: bool,
}

fn is_fullscreen_value(val: &Value) -> bool {
    match val {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_i64().map(|v| v > 0).unwrap_or(false),
        _ => false,
    }
}

fn default_mapped() -> bool {
    true
}

fn default_focus_id() -> i64 {
    i64::MAX
}

fn is_claudia_window(class: &str, title: &str, initial_title: &str) -> bool {
    let c = class.trim().to_ascii_lowercase();
    let t = title.trim().to_ascii_lowercase();
    let it = initial_title.trim().to_ascii_lowercase();

    c == "claudia"
        || c == "com.anzu.claudia"
        || t == "claudia"
        || it == "claudia"
}

fn is_sensitive_window(class: &str, title: &str, blocked_keywords: &[String]) -> bool {
    let c = class.to_ascii_lowercase();
    let t = title.to_ascii_lowercase();

    blocked_keywords.iter().any(|kw| {
        let needle = kw.trim().to_ascii_lowercase();
        !needle.is_empty() && (c.contains(&needle) || t.contains(&needle))
    })
}

fn build_context_with_privacy(
    class: String,
    title: String,
    blocked_keywords: &[String],
) -> ActiveWindowContext {
    if is_sensitive_window(&class, &title, blocked_keywords) {
        ActiveWindowContext {
            class: String::new(),
            title: "[tersembunyi demi privasi]".to_string(),
            redacted: true,
        }
    } else {
        ActiveWindowContext {
            class: class.trim().to_string(),
            title: title.trim().to_string(),
            redacted: false,
        }
    }
}

pub fn parse_window_bundle_from_hyprctl_clients(
    raw_json: &str,
    blocked_keywords: &[String],
) -> Option<HyprlandWindowBundle> {
    let clients: Vec<HyprlandClient> = serde_json::from_str(raw_json).ok()?;

    let is_fullscreen = clients
        .iter()
        .find(|client| client.mapped && client.focus_history_id == 0)
        .map(|client| is_fullscreen_value(&client.fullscreen))
        .unwrap_or(false);

    let candidate = clients
        .into_iter()
        .filter(|client| {
            client.mapped
                && client.focus_history_id >= 0
                && !is_claudia_window(&client.class, &client.title, &client.initial_title)
        })
        .min_by_key(|client| client.focus_history_id);

    let active_window = candidate.map(|client| {
        build_context_with_privacy(client.class, client.title, blocked_keywords)
    });

    Some(HyprlandWindowBundle {
        active_window,
        is_fullscreen,
    })
}

#[cfg(test)]
pub fn select_window_from_hyprctl_clients(
    raw_json: &str,
    blocked_keywords: &[String],
) -> Option<ActiveWindowContext> {
    parse_window_bundle_from_hyprctl_clients(raw_json, blocked_keywords)
        .and_then(|bundle| bundle.active_window)
}

pub fn select_window_from_hyprctl_activewindow(
    raw_json: &str,
    blocked_keywords: &[String],
) -> Option<ActiveWindowContext> {
    let client: HyprlandClient = serde_json::from_str(raw_json).ok()?;
    if client.class.trim().is_empty() && client.title.trim().is_empty() {
        return None;
    }
    if is_claudia_window(&client.class, &client.title, &client.initial_title) {
        return None;
    }

    Some(build_context_with_privacy(
        client.class,
        client.title,
        blocked_keywords,
    ))
}

pub async fn read_hyprland_window_bundle(blocked_keywords: &[String]) -> HyprlandWindowBundle {
    if let Some(raw_clients) = run_cmd_with_timeout("hyprctl", &["clients", "-j"], HYPRCTL_TIMEOUT).await {
        if let Some(bundle) = parse_window_bundle_from_hyprctl_clients(&raw_clients, blocked_keywords) {
            if bundle.active_window.is_some() || bundle.is_fullscreen {
                return bundle;
            }
        }
    }

    let Some(raw_active) =
        run_cmd_with_timeout("hyprctl", &["activewindow", "-j"], HYPRCTL_TIMEOUT).await
    else {
        return HyprlandWindowBundle::default();
    };

    let parsed_val = serde_json::from_str::<HyprlandClient>(&raw_active).ok();
    let is_fullscreen = parsed_val
        .as_ref()
        .map(|c| is_fullscreen_value(&c.fullscreen))
        .unwrap_or(false);

    HyprlandWindowBundle {
        active_window: select_window_from_hyprctl_activewindow(&raw_active, blocked_keywords),
        is_fullscreen,
    }
}

pub async fn read_active_window_context(
    blocked_keywords: &[String],
) -> Option<ActiveWindowContext> {
    read_hyprland_window_bundle(blocked_keywords)
        .await
        .active_window
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_claudia_and_picks_lowest_focus_history_id() {
        let json = r#"[
            {"class":"claudia","title":"Claudia","initialTitle":"Claudia","mapped":true,"focusHistoryID":0},
            {"class":"firefox","title":"Docs","initialTitle":"Mozilla Firefox","mapped":true,"focusHistoryID":2},
            {"class":"code","title":"chat.rs - claudia","initialTitle":"Visual Studio Code","mapped":true,"focusHistoryID":1}
        ]"#;

        let selected = select_window_from_hyprctl_clients(json, &["incognito".to_string()])
            .expect("should pick code window");
        assert!(!selected.redacted);
        assert_eq!(selected.class, "code");
        assert_eq!(selected.title, "chat.rs - claudia");
    }

    #[test]
    fn redacts_window_matching_blocked_keywords() {
        let json = r#"[
            {"class":"com.anzu.claudia","title":"Claudia","mapped":true,"focusHistoryID":0},
            {"class":"org.keepassxc.KeePassXC","title":"Main Vault - KeePassXC","mapped":true,"focusHistoryID":1}
        ]"#;

        let blocked = vec!["keepass".to_string(), "vault".to_string()];
        let selected =
            select_window_from_hyprctl_clients(json, &blocked).expect("should return redacted");
        assert!(selected.redacted);
        assert_eq!(selected.class, "");
        assert_eq!(selected.title, "[tersembunyi demi privasi]");
    }
}
