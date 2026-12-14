pub mod rules;

use chrono::{Local, Timelike};
use serde::Serialize;
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use tokio::process::Command;
use tokio::time::sleep;

use crate::config::ConfigState;
use crate::context::{collect_ambient_context, run_cmd_with_timeout};
use crate::db::queries::{
    get_active_session, get_last_message_timestamp, insert_message, load_recent_messages,
    MessageRecord,
};
use crate::db::DbState;
use crate::focus::{emit_focus_changed, FocusState};
use crate::llm::gemini::GeminiProvider;
use crate::llm::persona::{build_claudia_system_prompt, build_proactive_trigger_prompt};
use crate::llm::{Emotion, LlmMessage, LlmProvider, LlmRequest, MessageRole};
use crate::profile::{load_or_create_profile, UserProfile};
use crate::secrets::resolve_gemini_api_key;
use rules::{compute_night_key, parse_hyprctl_fullscreen, ProactiveEvalInput, ProactiveTracker, TriggerKind};

pub const EVENT_PROACTIVE_MESSAGE: &str = "claudia://proactive-message";
const HYPR_FULLSCREEN_TIMEOUT: Duration = Duration::from_millis(1500);
const NOTIFY_SEND_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Serialize)]
pub struct ProactiveMessageEvent {
    pub session_id: String,
    pub messages: Vec<MessageRecord>,
    pub emotion: String,
    pub trigger_kind: String,
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

async fn check_hyprland_fullscreen() -> bool {
    let Some(raw) = run_cmd_with_timeout("hyprctl", &["activewindow", "-j"], HYPR_FULLSCREEN_TIMEOUT).await else {
        return false;
    };
    parse_hyprctl_fullscreen(&raw)
}

async fn send_desktop_notification(title: &str, body: &str) {
    let mut cmd = Command::new("notify-send");
    cmd.args(["-a", "Claudia", "-t", "5000", title, body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);

    let _ = tokio::time::timeout(NOTIFY_SEND_TIMEOUT, cmd.output()).await;
}

fn local_fallback_proactive(kind: TriggerKind, profile: &UserProfile) -> (Emotion, Vec<String>) {
    let name = if profile.call_name.trim().is_empty() {
        "Anzu"
    } else {
        profile.call_name.trim()
    };

    match kind {
        TriggerKind::HighThermalOrRam => (
            Emotion::Worried,
            vec![
                format!("{}, laptopmu lagi kerasa panas atau penuh nih bebannya.", name),
                "Coba intip proses yang lagi jalan atau kasih napas bentar ya.".to_string(),
            ],
        ),
        TriggerKind::LateNightCare => (
            Emotion::Worried,
            vec![
                format!("Udah larut banget nih, {}.", name),
                "Jangan lupa istirahat ya, lanjutin besok pagi juga nggak apa-apa kok.".to_string(),
            ],
        ),
        TriggerKind::GentleCheckin => (
            Emotion::Happy,
            vec![format!(
                "Halo {}, udah lama nggak ngobrol nih. Lagi ngerjain apa sekarang?",
                name
            )],
        ),
    }
}

pub async fn dispatch_proactive_trigger(
    app: &AppHandle,
    kind: TriggerKind,
    detail: String,
) -> Result<ProactiveMessageEvent, String> {
    let config_state = app
        .try_state::<ConfigState>()
        .ok_or_else(|| "Config state tidak tersedia.".to_string())?;
    let db_state = app
        .try_state::<DbState>()
        .ok_or_else(|| "Database state tidak tersedia.".to_string())?;

    let cfg = config_state.snapshot()?;
    let llm_config = cfg.llm;
    let desktop_notifications = cfg.proactive.desktop_notifications;
    let profile = load_or_create_profile();

    let (session_id, mut history_msgs) = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let session = get_active_session(&conn)?;
        let recent = load_recent_messages(&conn, &session.id, 8)?;
        let mapped: Vec<LlmMessage> = recent
            .into_iter()
            .map(|msg| LlmMessage {
                role: if msg.role == "user" {
                    MessageRole::User
                } else {
                    MessageRole::Assistant
                },
                content: msg.content,
                reply_to_snippet: None,
                extra_context: None,
                image: None,
            })
            .collect();
        (session.id, mapped)
    };

    history_msgs.push(LlmMessage {
        role: MessageRole::User,
        content: build_proactive_trigger_prompt(&profile, kind.as_str(), &detail),
        reply_to_snippet: None,
        extra_context: None,
        image: None,
    });

    let (emotion, bubbles) = match resolve_gemini_api_key() {
        Ok(Some((api_key, _))) if llm_config.provider == "gemini" => {
            match GeminiProvider::new(api_key, llm_config.model) {
                Ok(provider) => {
                    let req = LlmRequest {
                        system_prompt: build_claudia_system_prompt(&profile),
                        messages: history_msgs,
                        temperature: llm_config.temperature,
                    };
                    match provider.generate(&req).await {
                        Ok(reply) => (reply.emotion, reply.bubbles),
                        Err(_) => local_fallback_proactive(kind, &profile),
                    }
                }
                Err(_) => local_fallback_proactive(kind, &profile),
            }
        }
        _ => local_fallback_proactive(kind, &profile),
    };

    let emotion_str = emotion.as_str().to_string();
    let saved_messages = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let mut items = Vec::with_capacity(bubbles.len());
        for bubble in &bubbles {
            let saved = insert_message(
                &conn,
                &session_id,
                "assistant",
                Some("claudia"),
                bubble,
                Some(&emotion_str),
                None,
                false,
                None,
            )?;
            items.push(saved);
        }
        items
    };

    let event = ProactiveMessageEvent {
        session_id,
        messages: saved_messages,
        emotion: emotion_str,
        trigger_kind: kind.as_str().to_string(),
    };

    let _ = app.emit(EVENT_PROACTIVE_MESSAGE, event.clone());

    let is_hidden = app
        .get_webview_window("main")
        .and_then(|win| win.is_visible().ok())
        .map(|vis| !vis)
        .unwrap_or(false);

    if is_hidden && desktop_notifications {
        let summary = bubbles.join(" ");
        send_desktop_notification("Claudia", &summary).await;
    }

    Ok(event)
}

pub fn spawn_proactive_watcher(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut tracker = ProactiveTracker::default();

        loop {
            let (proactive_cfg, context_cfg) = match app
                .try_state::<ConfigState>()
                .and_then(|state| state.snapshot().ok())
            {
                Some(cfg) => (cfg.proactive, cfg.context),
                None => break,
            };

            let poll_secs = proactive_cfg.poll_interval_secs.max(15);
            sleep(Duration::from_secs(poll_secs)).await;

            let focus_enabled = if let Some(focus_state) = app.try_state::<FocusState>() {
                if let Ok(Some(expired_snapshot)) = focus_state.check_expired() {
                    emit_focus_changed(&app, &expired_snapshot);
                    if proactive_cfg.desktop_notifications {
                        send_desktop_notification(
                            "Claudia — Mode Fokus",
                            "Sesi fokus selesai. Selamat beristirahat sebentar!",
                        )
                        .await;
                    }
                }
                focus_state
                    .snapshot()
                    .map(|s| s.enabled)
                    .unwrap_or(false)
            } else {
                false
            };

            if !proactive_cfg.enabled || focus_enabled {
                continue;
            }

            let is_fullscreen = if proactive_cfg.pause_on_fullscreen {
                check_hyprland_fullscreen().await
            } else {
                false
            };

            if proactive_cfg.pause_on_fullscreen && is_fullscreen {
                continue;
            }

            let snapshot = collect_ambient_context(&context_cfg).await;
            let last_message_ms = app.try_state::<DbState>().and_then(|db| {
                let conn = db.0.lock().ok()?;
                let session = get_active_session(&conn).ok()?;
                get_last_message_timestamp(&conn, &session.id).ok()?
            });

            let now_local = Local::now();
            let eval_input = ProactiveEvalInput {
                now_epoch_ms: now_epoch_ms(),
                local_hour: now_local.hour() as u8,
                night_key: compute_night_key(now_local),
                focus_enabled,
                is_fullscreen,
                cpu_temp_c: snapshot.system.as_ref().and_then(|s| s.cpu_temp_c),
                ram_used_percent: snapshot.system.as_ref().and_then(|s| s.ram_used_percent),
                has_active_window: snapshot.active_window.is_some(),
                last_message_ms,
            };

            if let Some((kind, detail)) = tracker.evaluate(&proactive_cfg, &eval_input) {
                let _ = dispatch_proactive_trigger(&app, kind, detail).await;
            }
        }
    });
}
