pub mod rules;

use chrono::{Local, Timelike};
use serde::Serialize;
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use tokio::process::Command;
use tokio::time::sleep;

use crate::config::ConfigState;
use crate::context::collect_proactive_context;
use crate::db::queries::{
    get_active_session, get_last_message_timestamp, insert_assistant_bubbles_batch,
    load_recent_messages, MessageRecord,
};
use crate::db::DbState;
use crate::focus::{emit_focus_changed, FocusState};
use crate::llm::persona::{build_claudia_system_prompt, build_proactive_trigger_prompt};
use crate::llm::{build_active_provider, Emotion, LlmMessage, LlmRequest, MessageRole};
use crate::overlay::{
    dispatch_peek_bubble, emit_emotion_changed, OverlayState, PeekActionChip, PeekBubbleEvent,
};
use crate::profile::{load_or_create_profile, UserProfile};
use crate::resource_guard::{
    apply_guard_transition_effects, detector::detect_heavy_workload, ResourceGuardState,
};
use rules::{compute_night_key, ProactiveEvalInput, ProactiveTracker, TriggerKind};

pub const EVENT_PROACTIVE_MESSAGE: &str = "claudia://proactive-message";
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
    let desktop_notifications = cfg.proactive.desktop_notifications;
    let temperature = cfg.llm.temperature;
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

    let (emotion, bubbles) = match build_active_provider(&cfg) {
        Ok(provider) => {
            let req = LlmRequest {
                system_prompt: build_claudia_system_prompt(&profile),
                messages: history_msgs,
                temperature,
            };
            match provider.generate(&req).await {
                Ok(reply) => (reply.emotion, reply.bubbles),
                Err(_) => local_fallback_proactive(kind, &profile),
            }
        }
        Err(_) => local_fallback_proactive(kind, &profile),
    };

    let emotion_str = emotion.as_str().to_string();
    let saved_messages = {
        let mut conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        insert_assistant_bubbles_batch(
            &mut conn,
            &session_id,
            Some("claudia"),
            &bubbles,
            Some(&emotion_str),
            None,
        )?
    };

    let event = ProactiveMessageEvent {
        session_id,
        messages: saved_messages,
        emotion: emotion_str,
        trigger_kind: kind.as_str().to_string(),
    };

    let _ = app.emit(EVENT_PROACTIVE_MESSAGE, event.clone());
    emit_emotion_changed(app, &event.emotion);

    let summary = bubbles.join(" ");
    dispatch_peek_bubble(
        app,
        PeekBubbleEvent {
            session_id: event.session_id.clone(),
            text: summary.clone(),
            emotion: event.emotion.clone(),
            trigger_kind: "proactive".to_string(),
            auto_hide_secs: cfg.overlay.auto_hide_bubble_secs,
            chips: Vec::new(),
        },
        false,
    )
    .await;

    let is_hidden = app
        .get_webview_window("main")
        .and_then(|win| win.is_visible().ok())
        .map(|vis| !vis)
        .unwrap_or(false);

    if is_hidden && desktop_notifications {
        send_desktop_notification("Claudia", &summary).await;
    }

    Ok(event)
}

pub fn spawn_proactive_watcher(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut tracker = ProactiveTracker::default();
        let mut last_proactive_eval = Instant::now();
        let mut timer_probe_failures: u8 = 0;

        loop {
            let (proactive_cfg, context_cfg, guard_cfg) = match app
                .try_state::<ConfigState>()
                .and_then(|state| state.snapshot().ok())
            {
                Some(cfg) => (cfg.proactive, cfg.context, cfg.resource_guard),
                None => break,
            };

            let tick_secs = guard_cfg.check_interval_secs.clamp(3, 60);
            sleep(Duration::from_secs(tick_secs)).await;

            if let Some(guard_state) = app.try_state::<ResourceGuardState>() {
                let signal = if guard_cfg.enabled {
                    detect_heavy_workload(&guard_cfg, guard_state.hyprctl_flag()).await
                } else {
                    None
                };

                if let Some((snapshot, entered)) = guard_state.evaluate_tick(&guard_cfg, signal) {
                    let _ = apply_guard_transition_effects(&app, &guard_cfg, snapshot, entered).await;
                }
            }

            if let Some(overlay_state) = app.try_state::<OverlayState>() {
                if overlay_state.is_lucid_timer_tracked() {
                    let mut cmd = Command::new("qs");
                    cmd.args(["ipc", "call", "timer", "status"])
                        .stdin(Stdio::null())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::null())
                        .kill_on_drop(true);
                    match tokio::time::timeout(Duration::from_millis(800), cmd.output()).await {
                        Ok(Ok(out)) if out.status.success() => {
                            timer_probe_failures = 0;
                            let st = String::from_utf8_lossy(&out.stdout).trim().to_ascii_lowercase();
                            if st == "idle" || st.contains("idle") {
                                overlay_state.mark_lucid_timer_active(false);
                                let auto_hide = app
                                    .try_state::<ConfigState>()
                                    .and_then(|c| c.snapshot().ok())
                                    .map(|c| c.overlay.auto_hide_bubble_secs)
                                    .unwrap_or(10);
                                dispatch_peek_bubble(
                                    &app,
                                    PeekBubbleEvent {
                                        session_id: String::new(),
                                        text: "Lucid timer finished! Ready for a quick break?"
                                            .to_string(),
                                        emotion: "happy".to_string(),
                                        trigger_kind: "timer_done".to_string(),
                                        auto_hide_secs: auto_hide,
                                        chips: vec![PeekActionChip {
                                            id: "start-5m-break".to_string(),
                                            label: "Start 5m Break".to_string(),
                                            action_kind: "timer".to_string(),
                                            command: "start_5m_break".to_string(),
                                        }],
                                    },
                                    false,
                                )
                                .await;
                            }
                        }
                        _ => {
                            timer_probe_failures = timer_probe_failures.saturating_add(1);
                            if timer_probe_failures >= 3 {
                                overlay_state.mark_lucid_timer_active(false);
                                timer_probe_failures = 0;
                            }
                        }
                    }
                } else {
                    timer_probe_failures = 0;
                }
            }

            let guard_paused = guard_cfg.pause_background_llm
                && app
                    .try_state::<ResourceGuardState>()
                    .map(|s| s.is_active())
                    .unwrap_or(false);

            let focus_enabled = if let Some(focus_state) = app.try_state::<FocusState>() {
                if let Ok(Some(expired_snapshot)) = focus_state.check_expired() {
                    emit_focus_changed(&app, &expired_snapshot);
                    if proactive_cfg.desktop_notifications {
                        send_desktop_notification(
                            "Claudia — Focus Mode",
                            "Focus session completed. Take a short break!",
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

            let proactive_interval = Duration::from_secs(proactive_cfg.poll_interval_secs.max(15));
            if last_proactive_eval.elapsed() < proactive_interval {
                continue;
            }
            last_proactive_eval = Instant::now();

            if !proactive_cfg.enabled || focus_enabled || guard_paused {
                continue;
            }

            let (system, has_active_window, is_fullscreen) =
                collect_proactive_context(&context_cfg, proactive_cfg.pause_on_fullscreen).await;

            if proactive_cfg.pause_on_fullscreen && is_fullscreen {
                continue;
            }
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
                cpu_temp_c: system.as_ref().and_then(|s| s.cpu_temp_c),
                ram_used_percent: system.as_ref().and_then(|s| s.ram_used_percent),
                has_active_window,
                last_message_ms,
            };

            if let Some((kind, detail)) = tracker.evaluate(&proactive_cfg, &eval_input) {
                let _ = dispatch_proactive_trigger(&app, kind, detail).await;
            }
        }
    });
}
