pub mod app_index;
pub mod validator;
pub mod web_search;

use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use uuid::Uuid;

use crate::config::ActionsConfig;
use crate::context::clipboard::read_wl_clipboard;
use crate::db::queries::{get_active_session, insert_message};
use crate::db::DbState;
use crate::focus::{emit_focus_changed, FocusState};
use crate::llm::ToolRequest;
use crate::overlay::{dispatch_peek_bubble, OverlayState, PeekActionChip, PeekBubbleEvent};
use crate::proactive::{ProactiveMessageEvent, EVENT_PROACTIVE_MESSAGE};
use tauri::Emitter;
use validator::{validate_tool_request, PomodoroCommand, ValidatedAction};

const ACTION_EXPIRY_SECS: i64 = 600;
const ACTION_CLI_TIMEOUT: Duration = Duration::from_secs(2);
const READ_CLIPBOARD_TOOL_MAX_CHARS: usize = 2500;

#[derive(Debug, Clone, Serialize)]
pub struct PendingActionPayload {
    pub id: String,
    pub action: String,
    pub label: String,
    pub target_summary: String,
    pub reason: String,
    pub expires_at: i64,
    pub sends_to_provider: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveCardHint {
    pub kind: String,
    pub title: String,
    pub subtitle: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActionExecutionResult {
    pub action_id: String,
    pub status: String,
    pub message: String,
    pub live_card_hint: Option<LiveCardHint>,
}

pub fn build_live_card_hint(action: &ValidatedAction) -> Option<LiveCardHint> {
    match action {
        ValidatedAction::MediaControl { command, .. } => Some(LiveCardHint {
            kind: "media".to_string(),
            title: "Now Playing".to_string(),
            subtitle: format!("Media: {}", command.label()),
        }),
        ValidatedAction::SetTimer {
            duration_mins,
            label,
        } => Some(LiveCardHint {
            kind: "timer".to_string(),
            title: "Lucid Timer".to_string(),
            subtitle: format!("{} ({} min)", label, duration_mins),
        }),
        ValidatedAction::PomodoroControl { command, .. }
            if !matches!(command, PomodoroCommand::Stop) =>
        {
            Some(LiveCardHint {
                kind: "timer".to_string(),
                title: "Lucid Timer".to_string(),
                subtitle: command.label().to_string(),
            })
        }
        _ => None,
    }
}

struct StoredPendingAction {
    validated: ValidatedAction,
    expires_at: i64,
}

pub struct PendingActionStore(Mutex<HashMap<String, StoredPendingAction>>);

impl Default for PendingActionStore {
    fn default() -> Self {
        Self(Mutex::new(HashMap::new()))
    }
}

fn now_epoch_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl PendingActionStore {
    pub fn try_enqueue(
        &self,
        req: &ToolRequest,
        config: &ActionsConfig,
    ) -> Option<PendingActionPayload> {
        let validated = match validate_tool_request(req, config) {
            Ok(action) => action,
            Err(reason) => {
                eprintln!("[claudia][actions] rejected unsafe tool_request: {}", reason);
                return None;
            }
        };

        let now = now_epoch_secs();
        let expires_at = now + ACTION_EXPIRY_SECS;
        let id = Uuid::new_v4().to_string();

        let payload = PendingActionPayload {
            id: id.clone(),
            action: validated.action_type().to_string(),
            label: validated.action_label().to_string(),
            target_summary: validated.summary_target(),
            reason: req.reason.clone(),
            expires_at,
            sends_to_provider: false,
        };

        let mut guard = self.0.lock().ok()?;
        guard.retain(|_, item| item.expires_at > now);
        guard.insert(
            id,
            StoredPendingAction {
                validated,
                expires_at,
            },
        );

        Some(payload)
    }

    pub fn take_valid(&self, action_id: &str) -> Result<ValidatedAction, String> {
        let now = now_epoch_secs();
        let mut guard = self
            .0
            .lock()
            .map_err(|_| "Action store lock poisoned".to_string())?;
        guard.retain(|_, item| item.expires_at > now);

        let stored = guard
            .remove(action_id)
            .ok_or_else(|| "Permintaan aksi sudah kedaluwarsa atau tidak ditemukan.".to_string())?;

        if stored.expires_at <= now {
            return Err("Permintaan aksi sudah kedaluwarsa.".to_string());
        }

        Ok(stored.validated)
    }

    pub fn remove(&self, action_id: &str) -> Result<bool, String> {
        let now = now_epoch_secs();
        let mut guard = self
            .0
            .lock()
            .map_err(|_| "Action store lock poisoned".to_string())?;
        guard.retain(|_, item| item.expires_at > now);
        Ok(guard.remove(action_id).is_some())
    }
}

pub async fn execute_validated_action(
    action: ValidatedAction,
    app: &AppHandle,
) -> Result<String, String> {
    match action {
        ValidatedAction::OpenUrl { url } => {
            std::process::Command::new("xdg-open")
                .arg(&url)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|err| format!("Failed to open URL via xdg-open: {}", err))?;
            Ok(format!("Opened link: {}", url))
        }
        ValidatedAction::MediaControl { command, count } => {
            for idx in 0..count {
                let mut cmd = Command::new("playerctl");
                cmd.arg(command.as_playerctl_arg())
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped())
                    .kill_on_drop(true);

                let output = tokio::time::timeout(ACTION_CLI_TIMEOUT, cmd.output())
                    .await
                    .map_err(|_| "playerctl command timed out.".to_string())?
                    .map_err(|err| format!("Failed to run playerctl: {}", err))?;

                if !output.status.success() {
                    return Err("No active media player available to control.".to_string());
                }

                if idx + 1 < count {
                    tokio::time::sleep(Duration::from_millis(180)).await;
                }
            }
            if count > 1 {
                Ok(format!("Media control '{}' executed {} times.", command.label(), count))
            } else {
                Ok(format!("Media control '{}' executed.", command.label()))
            }
        }
        ValidatedAction::CopyToClipboard { text } => {
            let mut cmd = Command::new("wl-copy");
            cmd.stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .kill_on_drop(true);

            let mut child = cmd
                .spawn()
                .map_err(|err| format!("Failed to run wl-copy: {}", err))?;

            if let Some(mut stdin) = child.stdin.take() {
                stdin
                    .write_all(text.as_bytes())
                    .await
                    .map_err(|err| format!("Failed to write text to wl-copy: {}", err))?;
            }

            let status = tokio::time::timeout(ACTION_CLI_TIMEOUT, child.wait())
                .await
                .map_err(|_| "Clipboard copy timed out.".to_string())?
                .map_err(|err| format!("Failed to finish wl-copy: {}", err))?;

            if !status.success() {
                return Err("Failed to copy text to clipboard.".to_string());
            }
            Ok(format!("Copied to clipboard ({} chars).", text.chars().count()))
        }
        ValidatedAction::SetFocusMode {
            enabled,
            duration_mins,
        } => {
            let focus_state = app
                .try_state::<FocusState>()
                .ok_or_else(|| "Focus state tidak tersedia.".to_string())?;
            let snapshot = focus_state.set_mode(enabled, duration_mins)?;
            emit_focus_changed(app, &snapshot);

            if snapshot.enabled {
                match duration_mins {
                    Some(m) => Ok(format!("Focus Mode active for {} min.", m)),
                    None => Ok("Focus Mode enabled.".to_string()),
                }
            } else {
                Ok("Focus Mode disabled.".to_string())
            }
        }
        ValidatedAction::SetTimer {
            duration_mins,
            label,
        } => {
            let seconds_arg = timer_minutes_to_seconds_arg(duration_mins);
            if run_qs_timer_ipc(&["start", &seconds_arg]).await.is_ok() {
                if let Some(overlay_state) = app.try_state::<OverlayState>() {
                    overlay_state.mark_lucid_timer_active(true);
                }
                return Ok(format!(
                    "Lucid timer set: {} ({} min).",
                    label, duration_mins
                ));
            }

            let app_clone = app.clone();
            let timer_label = label.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(duration_mins as u64 * 60)).await;

                let notice = format!("Timer finished: {} ({} min).", timer_label, duration_mins);

                let peek_session_id = if let Some(db_state) = app_clone.try_state::<DbState>() {
                    if let Ok(conn) = db_state.0.lock() {
                        if let Ok(session) = get_active_session(&conn) {
                            if let Ok(saved) = insert_message(
                                &conn,
                                &session.id,
                                "assistant",
                                Some("claudia"),
                                &notice,
                                Some("happy"),
                                None,
                                None,
                                false,
                                None,
                            ) {
                                let event = ProactiveMessageEvent {
                                    session_id: session.id.clone(),
                                    messages: vec![saved],
                                    emotion: "happy".to_string(),
                                    trigger_kind: "timer".to_string(),
                                };
                                let _ = app_clone.emit(EVENT_PROACTIVE_MESSAGE, event);
                                Some(session.id)
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };

                if let Some(session_id) = peek_session_id {
                    dispatch_peek_bubble(
                        &app_clone,
                        PeekBubbleEvent {
                            session_id,
                            text: notice.clone(),
                            emotion: "happy".to_string(),
                            trigger_kind: "timer_done".to_string(),
                            auto_hide_secs: 10,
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

                let mut notify_cmd = Command::new("notify-send");
                notify_cmd
                    .args(["-a", "Claudia", "-t", "6000", "Claudia — Timer", &notice])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .kill_on_drop(true);
                let _ = tokio::time::timeout(ACTION_CLI_TIMEOUT, notify_cmd.output()).await;
            });

            Ok(format!("{} set for {} min.", label, duration_mins))
        }
        ValidatedAction::PomodoroControl { command, minutes } => {
            let result = match command {
                PomodoroCommand::Start => run_qs_timer_ipc(&["pomodoro"])
                    .await
                    .map(|_| "Lucid Pomodoro started.".to_string()),
                PomodoroCommand::Stop => run_qs_timer_ipc(&["pomodoroStop"])
                    .await
                    .map(|_| "Lucid Pomodoro stopped.".to_string()),
                PomodoroCommand::Skip => run_qs_timer_ipc(&["pomodoroSkip"])
                    .await
                    .map(|_| "Lucid Pomodoro phase skipped.".to_string()),
                PomodoroCommand::Add => {
                    let mins_str = minutes.unwrap_or(5).to_string();
                    run_qs_timer_ipc(&["pomodoroAdd", &mins_str])
                        .await
                        .map(|_| format!("Added {} min to Lucid Pomodoro.", mins_str))
                }
                PomodoroCommand::Status => run_qs_timer_ipc(&["status"]).await.map(|raw| {
                    let status = raw.trim();
                    if status.is_empty() {
                        "Lucid timer status: unknown".to_string()
                    } else {
                        format!("Current Lucid timer status: {}", status)
                    }
                }),
                PomodoroCommand::Stopwatch => run_qs_timer_ipc(&["stopwatch"]).await.map(|_| {
                    if let Some(overlay_state) = app.try_state::<OverlayState>() {
                        overlay_state.mark_lucid_timer_active(true);
                    }
                    "Lucid stopwatch started.".to_string()
                }),
            };

            result.map_err(|err| {
                format!(
                    "Pomodoro control requires Lucid (Quickshell) running ({}). You can use Focus Mode or a regular timer instead.",
                    err
                )
            })
        }
        ValidatedAction::ReadClipboard => {
            let payload = read_wl_clipboard(READ_CLIPBOARD_TOOL_MAX_CHARS).await?;
            let trunc_note = if payload.truncated {
                " [dipotong maksimal 2500 karakter]"
            } else {
                ""
            };
            Ok(format!("[Isi Clipboard{}]\n{}", trunc_note, payload.text))
        }
        ValidatedAction::WebSearch { query } => web_search::execute_web_search(&query).await,
        ValidatedAction::CreateNote {
            filename,
            content,
            notes_dir,
        } => {
            fs::create_dir_all(&notes_dir).map_err(|err| {
                format!(
                    "Gagal membuat direktori catatan '{}': {}",
                    notes_dir.display(),
                    err
                )
            })?;

            let target_path = notes_dir.join(&filename);
            if target_path.parent() != Some(notes_dir.as_path()) {
                return Err("Path catatan tidak valid.".to_string());
            }

            fs::write(&target_path, content).map_err(|err| {
                format!(
                    "Gagal menyimpan catatan '{}': {}",
                    target_path.display(),
                    err
                )
            })?;

            Ok(format!("Note saved: {}", target_path.display()))
        }
        ValidatedAction::LaunchApp {
            desktop_id,
            display_name,
            desktop_path,
        } => {
            let mut launched = false;
            if let Ok(mut child) = std::process::Command::new("gtk-launch")
                .arg(&desktop_id)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                // Brief check for immediate failure (e.g. missing .desktop in gtk-launch path)
                tokio::time::sleep(Duration::from_millis(60)).await;
                match child.try_wait() {
                    Ok(Some(status)) if !status.success() => {}
                    _ => launched = true,
                }
            }

            if !launched {
                std::process::Command::new("gio")
                    .arg("launch")
                    .arg(&desktop_path)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|err| {
                        format!(
                            "Failed to launch {} ({}): {}",
                            display_name, desktop_id, err
                        )
                    })?;
            }

            Ok(format!("Launched {} ({}).", display_name, desktop_id))
        }
    }
}

pub fn timer_minutes_to_seconds_arg(duration_mins: u32) -> String {
    duration_mins.saturating_mul(60).to_string()
}

async fn run_qs_timer_ipc(timer_args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("qs");
    cmd.args(["ipc", "call", "timer"])
        .args(timer_args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let output = tokio::time::timeout(ACTION_CLI_TIMEOUT, cmd.output())
        .await
        .map_err(|_| "Perintah qs ipc timer melebihi batas waktu.".to_string())?
        .map_err(|err| format!("Binary `qs` tidak tersedia: {}", err))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "Lucid IPC timer tidak merespons.".to_string()
        } else {
            stderr
        });
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[derive(Debug, Clone, Serialize)]
pub struct DirectControlStatus {
    pub ok: bool,
    pub status_text: String,
}

pub async fn run_direct_media_action(command: &str) -> Result<DirectControlStatus, String> {
    let arg = match command.trim().to_ascii_lowercase().as_str() {
        "play_pause" => "play-pause",
        "next" => "next",
        "previous" => "previous",
        other => return Err(format!("Unsupported media command '{}'.", other)),
    };

    let mut cmd = Command::new("playerctl");
    cmd.arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let output = tokio::time::timeout(ACTION_CLI_TIMEOUT, cmd.output())
        .await
        .map_err(|_| "playerctl command timed out.".to_string())?
        .map_err(|err| format!("Failed to run playerctl: {}", err))?;

    if !output.status.success() {
        return Err("No active media player available.".to_string());
    }

    tokio::time::sleep(Duration::from_millis(120)).await;
    let status_text = crate::context::mpris::read_mpris_context()
        .await
        .map(|m| {
            if m.artist.is_empty() {
                format!("{}: {}", m.status, m.title)
            } else {
                format!("{}: {} — {}", m.status, m.title, m.artist)
            }
        })
        .unwrap_or_else(|| "Media command executed.".to_string());

    Ok(DirectControlStatus {
        ok: true,
        status_text,
    })
}

pub async fn run_direct_timer_action(
    command: &str,
    app: &AppHandle,
) -> Result<DirectControlStatus, String> {
    let normalized = command.trim().to_ascii_lowercase();
    let status_text = match normalized.as_str() {
        "start_5m_break" => {
            run_qs_timer_ipc(&["start", "300"]).await?;
            if let Some(overlay_state) = app.try_state::<OverlayState>() {
                overlay_state.mark_lucid_timer_active(true);
            }
            "5m break timer started.".to_string()
        }
        "pomodoro" => {
            run_qs_timer_ipc(&["pomodoro"]).await?;
            if let Some(overlay_state) = app.try_state::<OverlayState>() {
                overlay_state.mark_lucid_timer_active(true);
            }
            "Pomodoro started.".to_string()
        }
        "stop" | "pause" => {
            run_qs_timer_ipc(&["pomodoroStop"]).await?;
            let status = run_qs_timer_ipc(&["status"]).await?;
            if let Some(active) = active_lucid_timer_status(&status) {
                return Err(format!(
                    "Lucid timer is still active: {active}. Only Pomodoro can be stopped remotely."
                ));
            }
            if let Some(overlay_state) = app.try_state::<OverlayState>() {
                overlay_state.mark_lucid_timer_active(false);
            }
            "Timer stopped.".to_string()
        }
        "skip" => {
            run_qs_timer_ipc(&["pomodoroSkip"]).await?;
            "Phase skipped.".to_string()
        }
        "add_5m" => {
            run_qs_timer_ipc(&["pomodoroAdd", "5"]).await?;
            "Added 5 min.".to_string()
        }
        "status" => {
            let raw = run_qs_timer_ipc(&["status"]).await?;
            if raw.is_empty() {
                "Timer: idle".to_string()
            } else {
                format!("Timer: {}", raw)
            }
        }
        other => return Err(format!("Unsupported timer command '{}'.", other)),
    };

    Ok(DirectControlStatus {
        ok: true,
        status_text,
    })
}

fn active_lucid_timer_status(status: &str) -> Option<&str> {
    let status = status.trim();
    (!status.is_empty() && !status.eq_ignore_ascii_case("idle")).then_some(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lucid_timer_status_distinguishes_idle_from_active_countdown() {
        assert_eq!(active_lucid_timer_status(" idle\n"), None);
        assert_eq!(active_lucid_timer_status(""), None);
        assert_eq!(
            active_lucid_timer_status("5 min timer 4:55"),
            Some("5 min timer 4:55")
        );
    }

    #[test]
    fn converts_timer_minutes_to_seconds_for_lucid_ipc() {
        assert_eq!(timer_minutes_to_seconds_arg(5), "300");
        assert_eq!(timer_minutes_to_seconds_arg(25), "1500");
    }
}
