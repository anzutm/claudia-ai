use super::investigation::{self, InvestigationCard};
use super::read_turn::{append_output, FailedSummary, InvestigationStep, ReadTurn, ReadTurns};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::watch;

use crate::actions::validator::{
    PomodoroCommand, ValidatedAction, app_intent, validate_chat_action,
};
use crate::actions::{
    ApprovalContext, build_live_card_hint, execute_validated_action, ActionExecutionResult, PendingActionPayload,
    PendingActionStore,
};
use crate::commands::context::{summarize_snapshot, AmbientContextPreview};
use crate::config::{AppConfig, ConfigState};
use crate::context::{format_context_for_prompt, read_live_media_and_timer_line, AmbientContextCache};
use crate::db::queries::{
    create_session, delete_message_by_id, get_active_session, get_session_summary,
    insert_assistant_bubbles_batch, insert_message,
    load_messages_including_target, load_recent_messages, search_messages_in_session,
    MessageRecord, SearchMessageHit,
};
use crate::db::DbState;
use crate::llm::gemini::GeminiProvider;
use crate::llm::ollama_manager::{is_local_ollama_url, OllamaProcessManager};
use crate::llm::openai_compat::OpenAiCompatibleProvider;
use crate::llm::persona::{
    build_claudia_system_prompt, build_dynamic_turn_context, build_welcome_greeting,
};
use crate::llm::{
    build_active_provider, ClaudiaReply, LlmError, LlmImageAttachment, LlmMessage, LlmRequest,
    MessageRole, ToolRequest,
};
use crate::memory::select_relevant_memories;
use crate::overlay::emit_emotion_changed;
use crate::profile::load_or_create_profile;
use crate::secrets::{resolve_gemini_api_key, resolve_openai_api_key};

struct ActiveCancelEntry {
    token: u64,
    stream_id: Option<String>,
    tx: watch::Sender<bool>,
}

#[derive(Default)]
pub struct ActiveChatCancel {
    next_token: AtomicU64,
    active: Mutex<Option<ActiveCancelEntry>>,
}

pub(super) struct ActiveCancelGuard<'a> {
    state: &'a ActiveChatCancel,
    token: u64,
}

impl Drop for ActiveCancelGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.state.active.lock()
            && guard.as_ref().is_some_and(|entry| entry.token == self.token)
        {
            *guard = None;
        }
    }
}

impl ActiveChatCancel {
    pub(super) fn register(&self, stream_id: Option<String>) -> (ActiveCancelGuard<'_>, watch::Receiver<bool>) {
        let token = self.next_token.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = watch::channel(false);
        if let Ok(mut guard) = self.active.lock() {
            *guard = Some(ActiveCancelEntry {
                token,
                stream_id,
                tx,
            });
        }
        (ActiveCancelGuard { state: self, token }, rx)
    }

    pub fn cancel(&self, stream_id: Option<&str>) -> bool {
        let normalized = stream_id.map(str::trim).filter(|s| !s.is_empty());
        let Ok(guard) = self.active.lock() else {
            return false;
        };
        let Some(entry) = guard.as_ref() else {
            return false;
        };
        if let Some(expected) = normalized
            && entry.stream_id.as_deref() != Some(expected)
        {
            return false;
        }
        entry.tx.send_replace(true);
        true
    }
}

#[tauri::command]
pub fn cancel_chat_generation(
    stream_id: Option<String>,
    cancel_state: State<'_, ActiveChatCancel>,
) -> Result<bool, String> {
    Ok(cancel_state.cancel(stream_id.as_deref()))
}

// Keep room for the provider's 1024-token reply and ChatML framing. Byte
// estimates only prune optional history; the current message and attachments stay intact.
fn local_input_budget(context_tokens: usize) -> usize {
    context_tokens.saturating_sub(crate::llm::openai_compat::local_reply_budget(context_tokens) + 128)
}

pub(super) fn estimated_tokens(text: &str) -> usize {
    text.len().div_ceil(3)
}
fn message_cost(message: &LlmMessage) -> usize {
    12 + estimated_tokens(&message.content)
        + message.extra_context.as_deref().map_or(0, estimated_tokens)
        + message.reply_to_snippet.as_deref().map_or(0, estimated_tokens)
        + message.image.as_ref().map_or(0, |_| 1024)
}

fn pick_local_context(
    system_prompt: &str,
    current: &LlmMessage,
    attachment: Option<&str>,
    optional_sections: &[&str],
    budget: usize,
) -> String {
    let mut remaining = budget.saturating_sub(
        estimated_tokens(system_prompt) + message_cost(current)
            + attachment.map_or(0, estimated_tokens),
    );
    let mut parts = Vec::new();
    for section in optional_sections.iter().copied().filter(|section| !section.is_empty()) {
        let cost = estimated_tokens(section) + 2;
        if cost <= remaining {
            remaining -= cost;
            parts.push(section);
        }
    }
    parts.extend(attachment);
    parts.join("\n\n")
}

pub(super) fn trim_local_history(
    system_prompt: &str, messages: &mut Vec<LlmMessage>, tail: usize, context_tokens: usize,
) {
    let history_end = messages.len().saturating_sub(tail);
    let (history, required) = messages.split_at(history_end);
    let mut remaining = local_input_budget(context_tokens).saturating_sub(
        estimated_tokens(system_prompt) + required.iter().map(message_cost).sum::<usize>(),
    );
    let mut keep_from = history_end;
    while let Some(start) = history[..keep_from].iter().rposition(|m| m.role == MessageRole::User) {
        let cost = history[start..keep_from].iter().map(message_cost).sum::<usize>();
        if cost > remaining { break; }
        remaining -= cost;
        keep_from = start;
    }
    messages.drain(..keep_from);
}

// Main and Peek share one history. Never interleave two unfinished turns or
// reset the session between a user message and its assistant response.
pub(crate) static CHAT_TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
pub(super) const BUSY: &str = "Another chat request is in progress. Please try again when it finishes.";

pub const EVENT_STREAM_BUBBLE: &str = "claudia://stream-bubble";
pub const EVENT_TOOL_STATUS: &str = "claudia://tool-status";
pub const EVENT_CHAT_SYNCED: &str = "claudia://chat-synced";

#[derive(Debug, Clone, Serialize)]
pub struct StreamBubbleEvent {
    pub stream_id: String,
    pub index: usize,
    pub content: String,
    pub emotion: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolStatusEvent {
    pub stream_id: Option<String>,
    pub label: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ImageAttachmentInput {
    pub data_base64: String,
    pub mime_type: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChatHistoryPayload {
    pub session_id: String,
    pub title: String,
    pub messages: Vec<MessageRecord>,
    pub welcome_message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SendMessagePayload {
    pub session_id: String,
    pub user_message: MessageRecord,
    pub assistant_messages: Vec<MessageRecord>,
    pub emotion: String,
    pub failed_summary: Option<FailedSummary>,
    pub pending_action: Option<PendingActionPayload>,
    pub auto_executed_action: Option<ActionExecutionResult>,
    pub ambient_preview: Option<AmbientContextPreview>,
    pub investigation: Option<InvestigationCard>,
}

fn build_attachment_note(
    image: Option<&ImageAttachmentInput>,
    clipboard: Option<&str>,
) -> Option<String> {
    let mut notes = Vec::new();
    if let Some(img) = image {
        match (img.width, img.height) {
            (Some(w), Some(h)) => notes.push(format!("Screenshot {}×{}", w, h)),
            _ => notes.push("Screenshot".to_string()),
        }
    }
    if let Some(clip) = clipboard {
        let len = clip.chars().count();
        if len > 0 {
            notes.push(format!("Clipboard ({} chars)", len));
        }
    }
    if notes.is_empty() {
        None
    } else {
        Some(notes.join(" · "))
    }
}

#[tauri::command]
pub fn load_chat_history(
    limit: Option<usize>,
    db: State<'_, DbState>,
) -> Result<ChatHistoryPayload, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;

    let session = get_active_session(&conn)?;
    let messages = load_recent_messages(&conn, &session.id, limit.unwrap_or(50))?;
    let profile = load_or_create_profile();

    Ok(ChatHistoryPayload {
        session_id: session.id,
        title: session.title,
        messages,
        welcome_message: build_welcome_greeting(&profile),
    })
}

fn save_local_action_turn(
    text: &str,
    reply_to_id: Option<&str>,
    from_peek: bool,
    reply_text: &str,
    action: Option<(ToolRequest, ValidatedAction)>,
    app: &AppHandle,
) -> Result<SendMessagePayload, String> {
    let db = app.state::<DbState>();
    let actions = app.state::<PendingActionStore>();
    let conn = db.0.lock().map_err(|_| "Chat history is unavailable.")?;
    let tx = conn.unchecked_transaction().map_err(|_| "Could not save the chat turn.")?;
    let session = get_active_session(&tx)?;
    let user_message = insert_message(
        &tx, &session.id, "user", None, text, None, None, reply_to_id, false, None,
    )?;
    let reply = insert_message(
        &tx, &session.id, "assistant", Some("claudia"),
        reply_text,
        Some("neutral"), None, None, false, None,
    )?;
    tx.commit().map_err(|_| "Could not save the chat turn.")?;
    drop(conn);
    let config = app.state::<ConfigState>().snapshot()?;
    let pending_action = action
        .map(|(request, validated)| {
            actions.try_enqueue(&request, validated, ApprovalContext::capture(&session.id, &config), &config.actions)
                .ok_or("Action confirmation is unavailable.")
        })
        .transpose()?;
    let payload = SendMessagePayload {
        session_id: session.id,
        user_message,
        assistant_messages: vec![reply],
        emotion: "neutral".into(),
        failed_summary: None,
        pending_action,
        auto_executed_action: None,
        ambient_preview: None,
        investigation: None,
    };
    if from_peek {
        let _ = app.emit_to("main", EVENT_CHAT_SYNCED, payload.clone());
    }
    Ok(payload)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn send_message(
    content: String,
    reply_to_id: Option<String>,
    include_ambient_context: Option<bool>,
    clipboard_text: Option<String>,
    image: Option<ImageAttachmentInput>,
    stream_id: Option<String>,
    source: Option<String>,
    config_state: State<'_, ConfigState>,
    db: State<'_, DbState>,
    turns: State<'_, ReadTurns>,
    action_store: State<'_, PendingActionStore>,
    ollama_manager: State<'_, OllamaProcessManager>,
    context_cache: State<'_, AmbientContextCache>,
    app: AppHandle,
) -> Result<SendMessagePayload, String> {
    let _turn = CHAT_TURN.try_lock().map_err(|_| BUSY)?;
    let trimmed = content.trim();
    if super::skills::reserved(trimmed) {
        return Err("Use skill commands in main chat as standalone text.".into());
    }
    let clean_clipboard = clipboard_text
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string);

    if trimmed.is_empty() && clean_clipboard.is_none() && image.is_none() {
        return Err("Message cannot be empty.".to_string());
    }

    let cfg = config_state.snapshot()?;
    let from_peek = source.as_deref() == Some("peek");
    if let Some(question) = investigation::question(
        trimmed, from_peek, reply_to_id.is_some() || clipboard_text.is_some() || image.is_some(),
    ) {
        let question = question?;
        let request = investigation::decision_request(question, cfg.actions.enabled);
        let active_cancel = app.state::<ActiveChatCancel>();
        let (_cancel_guard, mut cancel) = active_cancel.register(stream_id);
        let raw = investigation::generate(&app, &cfg, &request, &mut cancel).await?;
        if *cancel.borrow() {
            return Err(LlmError::Cancelled.to_user_message());
        }
        let current = config_state.snapshot()?;
        let decision = investigation::decision(&raw, &current.actions);
        let mut reply = save_local_action_turn(
            trimmed, None, false,
            match &decision {
                Ok(result) => &result.message,
                Err(reason) => reason,
            },
            None, &app,
        )?;
        if let Ok(result) = decision
            && let Some((read, reason)) = result.read
        {
            let id = uuid::Uuid::new_v4().to_string();
            reply.investigation = Some(InvestigationCard::Check {
                id: id.clone(),
                source: read.action_type(),
                target: read.summary_target(),
                reason,
            });
            turns.save(id, ReadTurn::new(&reply.session_id, request, &cfg, None)
                .with_investigation(InvestigationStep::Check { read, prediction: result.message }));
        }
        return Ok(reply);
    }
    if let Some(request) = crate::actions::download::parse_request(trimmed, &cfg.actions) {
        let mut request = request?;
        request.lookup_title().await;
        let tool = ToolRequest {
            action: "download_youtube".into(),
            target: None,
            value: None,
            reason: "Only download videos you have permission to save.".into(),
        };
        return save_local_action_turn(
            trimmed, reply_to_id.as_deref(), from_peek,
            "Review the download details before allowing it.",
            Some((tool, ValidatedAction::DownloadYoutube(request))),
            &app,
        );
    }
    if reply_to_id.is_none() && image.is_none() && clean_clipboard.is_none()
        && let Some(tool) = crate::actions::catalog::explicit_shortcut(trimmed)
        && !cfg.actions.is_always_allowed(&tool.action)
        && let Ok(validated) = crate::actions::validator::validate_tool_request(&tool, &cfg.actions)
    {
        let reply = format!("Please confirm: {}", validated.summary_target());
        return save_local_action_turn(trimmed, None, from_peek, &reply, Some((tool, validated)), &app);
    }
    let app_command = app_intent(trimmed);
    if let Some(("close_app", name)) = &app_command {
        let tool = ToolRequest {
            action: "close_app".into(),
            target: Some(name.clone()),
            value: None,
            reason: "The window may ask you to save your work.".into(),
        };
        let apps = app.state::<crate::actions::LaunchedApps>();
        let (reply, action) = match validate_chat_action(&tool, trimmed, &cfg.actions, &apps).await {
            Ok(validated) => (
                format!("Please confirm: {}", validated.summary_target()),
                Some((tool, validated)),
            ),
            Err(message) => (message, None),
        };
        return save_local_action_turn(
            trimmed, reply_to_id.as_deref(), from_peek, &reply, action,
            &app,
        );
    }
    let is_local_ollama = cfg.llm.provider.trim() == "openai_compat"
        && is_local_ollama_url(&cfg.openai_compat.base_url);
    let llm_config = cfg.llm.clone();
    let effective_history_limit = if is_local_ollama {
        llm_config.max_history_messages.min(12)
    } else {
        llm_config.max_history_messages
    };
    let effective_memory_limit = if is_local_ollama {
        cfg.memory.max_injected_memories.min(5)
    } else {
        cfg.memory.max_injected_memories
    };
    let context_cfg = cfg.context.clone();
    let memory_cfg = cfg.memory.clone();
    let prepare_context = async {
        if !context_allowed(context_cfg.enabled, include_ambient_context) {
            return Ok((None, None, None));
        }
        let (snapshot, live) = tokio::join!(
            context_cache.get_or_collect(&context_cfg, false),
            read_live_media_and_timer_line(context_cfg.include_mpris),
        );
        let block = format_context_for_prompt(&snapshot);
        Ok((block, Some(summarize_snapshot(true, snapshot)), live))
    };
    let ensure_provider = async {
        if is_local_ollama {
            ollama_manager.ensure_running(&cfg.openai_compat.base_url, cfg.openai_compat.local_context_tokens()).await?;
        }
        Ok::<_, String>(())
    };
    let ((), (ambient_block, ambient_preview, live_line)) =
        tokio::try_join!(ensure_provider, prepare_context)?;

    let stored_content = if trimmed.is_empty() {
        "[Lampiran]".to_string()
    } else {
        trimmed.to_string()
    };
    let attachment_note = build_attachment_note(image.as_ref(), clean_clipboard.as_deref());
    let has_image = image.is_some();

    let (session_id, user_message, mut llm_messages, injected_memories, session_summary, evidence) = {
        let conn = db
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;

        let session = get_active_session(&conn)?;
        let tx = conn
            .unchecked_transaction()
            .map_err(|_| "Could not start chat history update.")?;
        let saved_user = insert_message(
            &conn,
            &session.id,
            "user",
            None,
            &stored_content,
            None,
            None,
            reply_to_id.as_deref(),
            has_image,
            attachment_note.as_deref(),
        )?;

        let history = load_recent_messages(&conn, &session.id, effective_history_limit)?;
        let recall_words = crate::db::queries::memory_keywords(trimmed);
        let is_recall = recall_words.iter().any(|word| ["tadi", "sebelumnya", "kemarin", "earlier", "previously"].contains(&word.as_str()));
        let evidence = if memory_cfg.enabled && is_recall {
            recall_words.iter()
                .filter(|word| !["tadi", "sebelumnya", "kemarin", "earlier", "previously", "did", "decide", "putuskan"].contains(&word.as_str()))
                .take(3)
                .find_map(|word| {
                    search_messages_in_session(&conn, &session.id, word, 12).ok()?
                        .into_iter().find(|hit| hit.role == "user" && !history.iter().any(|msg| msg.id == hit.id))
                        .map(|hit| format!("[Kutipan riwayat, data]\n{}", hit.content_snippet))
                })
        } else { None };
        let mapped: Vec<LlmMessage> = history
            .into_iter()
            .map(|msg| LlmMessage {
                role: if msg.role == "user" {
                    MessageRole::User
                } else {
                    MessageRole::Assistant
                },
                content: msg.content,
                reply_to_snippet: msg.reply_to_preview.map(|preview| preview.snippet),
                extra_context: None,
                image: None,
            })
            .collect();

        let memories = if memory_cfg.enabled {
            let quoted = mapped
                .last()
                .and_then(|m| m.reply_to_snippet.as_deref())
                .unwrap_or("");
            let query = format!("{trimmed} {quoted}");
            let query = if memory_cfg.aliases.is_empty() { query } else {
                query.split([';', '?']).map(|clause| crate::memory::resolve_memory_aliases(clause, &memory_cfg.aliases))
                    .collect::<Vec<_>>().join("; ")
            };
            select_relevant_memories(&conn, &query, effective_memory_limit).unwrap_or_default()
        } else {
            Vec::new()
        };

        let summary = if memory_cfg.enabled && memory_cfg.enable_rolling_summary {
            get_session_summary(&conn, &session.id)
                .ok()
                .and_then(|s| s.summary)
        } else {
            None
        };

        tx.commit().map_err(|_| "Could not save your message.")?;
        (session.id, saved_user, mapped, memories, summary, evidence)
    };

    let profile = load_or_create_profile();
    let mut system_prompt = build_claudia_system_prompt(&profile);
    if cfg.actions.enabled {
        system_prompt.push_str(&crate::actions::catalog::instructions(app_command.is_some()));
    }
    let compact_local = is_local_ollama;
    let attachment = clean_clipboard.as_ref().map(|clip| format!("[Clipboard Terlampir]\n{clip}"));

    let mut fallback_context = None;
    if let Some(current) = llm_messages.last_mut() {
        if trimmed.is_empty() {
            current.content = "Coba lihat lampiran ini.".to_string();
        }

        let assemble = |live: Option<&str>, ambient: Option<&str>| {
            if compact_local {
                let time_and_live = build_dynamic_turn_context(&[], None, live);
                let memory = crate::memory::format_memories_for_prompt(&injected_memories);
                let summary = session_summary.as_deref().map(str::trim)
                    .filter(|text| !text.is_empty())
                    .map(|text| format!("[Ringkasan Percakapan Sebelumnya]\n{text}"));
                let mut sections = vec![evidence.as_deref().unwrap_or_default()];
                sections.extend(memory.as_deref().unwrap_or_default().lines().skip(1));
                sections.extend([summary.as_deref().unwrap_or_default(), time_and_live.as_str(), ambient.unwrap_or_default()]);
                pick_local_context(&system_prompt, current, attachment.as_deref(), &sections,
                    local_input_budget(cfg.openai_compat.local_context_tokens()) * 9 / 10)
            } else {
                let dynamic = build_dynamic_turn_context(&injected_memories, session_summary.as_deref(), live);
                [evidence.as_deref(), Some(dynamic.as_str()), ambient, attachment.as_deref()].into_iter()
                    .flatten().collect::<Vec<_>>().join("\n\n")
            }
        };

        if live_line.is_some() || ambient_block.is_some() {
            fallback_context = Some(assemble(None, None));
        }
        current.extra_context = Some(assemble(live_line.as_deref(), ambient_block.as_deref()));
        if let Some(img) = image {
            current.image = Some(LlmImageAttachment {
                mime_type: img.mime_type,
                data_base64: img.data_base64,
            });
        }
    }

    if compact_local {
        trim_local_history(&system_prompt, &mut llm_messages, 1, cfg.openai_compat.local_context_tokens());
    }

    let request = LlmRequest {
        system_prompt,
        messages: llm_messages,
        temperature: llm_config.temperature,
    };

    let stream_target = if from_peek { "peek" } else { "main" };

    let clean_stream_id = stream_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let active_cancel = app.state::<ActiveChatCancel>();
    let (_cancel_guard, mut cancel_rx) = active_cancel.register(clean_stream_id.clone());

    // Do not display a speculative success bubble before validating an app action.
    let mut reply = match run_llm_turn(
        &cfg,
        &request,
        clean_stream_id.as_deref().filter(|_| app_command.is_none()),
        stream_target,
        Some(&mut cancel_rx),
        &app,
    )
    .await
    {
        Ok(res) => res,
        Err(err) => {
            if let Ok(conn) = db.0.lock() {
                let _ = delete_message_by_id(&conn, &user_message.id);
            }
            return Err(err.to_user_message());
        }
    };

    let mut failed_summary = None;
    let mut pending_action = None;
    let mut auto_executed_action = None;
    let mut approved_write = None;

    if matches!(app_command, Some(("launch_app", _))) && reply.tool_request.is_none() {
        reply.bubbles =
            vec!["No launch request was received. Please try again with the app name.".into()];
    } else if let Some(req) = reply.tool_request.clone() {
        let apps = app.state::<crate::actions::LaunchedApps>();
        let is_app = matches!(
            req.action.trim().to_ascii_lowercase().as_str(),
            "launch_app" | "close_app"
        );
        match validate_chat_action(&req, trimmed, &cfg.actions, &apps).await {
            Ok(validated) => {
                if is_read_synthesis_tool(&validated) {
                    let mut turn = ReadTurn::new(&session_id, request, &cfg, fallback_context);
                    if can_auto_read(&validated, &cfg.actions) {
                        let _ = app.emit_to(
                            stream_target,
                            EVENT_TOOL_STATUS,
                            ToolStatusEvent {
                                stream_id: clean_stream_id.clone(),
                                label: tool_status_label(&validated).to_string(),
                            },
                        );

                        let tool_name = validated.action_type();
                        let tool_output = match crate::llm::await_or_cancel(
                            execute_validated_action(validated, &app), Some(&mut cancel_rx),
                        ).await {
                            Ok(output) => output,
                            Err(err) => {
                                if let Ok(conn) = db.0.lock() {
                                    let _ = delete_message_by_id(&conn, &user_message.id);
                                }
                                return Err(err.to_user_message());
                            }
                        };

                        if !config_state.snapshot().is_ok_and(|current| current.context.enabled) {
                            turn.strip_desktop_context();
                        }
                        if *cancel_rx.borrow() {
                            if let Ok(conn) = db.0.lock() {
                                let _ = delete_message_by_id(&conn, &user_message.id);
                            }
                            return Err(LlmError::Cancelled.to_user_message());
                        }
                        append_output(&mut turn.request, tool_name, tool_output.as_deref().map_err(String::as_str));
                        let tool_output = tool_output.unwrap_or_else(|error| error);
                        if is_local_ollama {
                            trim_local_history(&turn.request.system_prompt, &mut turn.request.messages, 2, cfg.openai_compat.local_context_tokens());
                        }
                        let mut synthesized = match run_llm_turn(
                            &cfg,
                            &turn.request,
                            clean_stream_id.as_deref(),
                            stream_target,
                            Some(&mut cancel_rx),
                            &app,
                        )
                        .await
                        {
                            Ok(res) => res,
                            Err(LlmError::Cancelled) => {
                                if let Ok(conn) = db.0.lock() {
                                    let _ = delete_message_by_id(&conn, &user_message.id);
                                }
                                return Err(LlmError::Cancelled.to_user_message());
                            }
                            Err(err) => {
                                failed_summary = Some(turns.failed(
                                    turn,
                                    tool_output,
                                    err.to_user_message(),
                                ));
                                ClaudiaReply {
                                    emotion: crate::llm::Emotion::Neutral,
                                    bubbles: Vec::new(),
                                    sticker: None,
                                    tool_request: None,
                                }
                            }
                        };
                        synthesized.tool_request = None;
                        reply = synthesized;
                    } else {
                        pending_action = action_store.try_enqueue(&req, validated, ApprovalContext::capture(&session_id, &cfg), &cfg.actions);
                        if let Some(action) = &mut pending_action {
                            action.sends_to_provider = true;
                            turns.save(action.id.clone(), turn);
                        }
                    }
                } else if cfg.actions.is_always_allowed(validated.action_type()) {
                    if is_app {
                        reply.bubbles = vec![format!("Request: {}", validated.summary_target())];
                    }
                    approved_write = Some(validated);
                } else {
                    if is_app {
                        reply.bubbles =
                            vec![format!("Please confirm: {}", validated.summary_target())];
                    }
                    pending_action = action_store.try_enqueue(&req, validated, ApprovalContext::capture(&session_id, &cfg), &cfg.actions);
                }
            }
            Err(err) => {
                reply.bubbles = vec![format!("Action could not be performed. {err}")];
            }
        }
    }

    if *cancel_rx.borrow() {
        if let Some(action) = pending_action {
            let _ = action_store.remove(&action.id);
            turns.take(&action.id);
        }
        if let Ok(conn) = db.0.lock() {
            let _ = delete_message_by_id(&conn, &user_message.id);
        }
        return Err(LlmError::Cancelled.to_user_message());
    }

    let emotion_str = reply.emotion.as_str().to_string();
    let sticker_opt = reply.sticker.clone();
    let assistant_messages = {
        let mut conn = db
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        match insert_assistant_bubbles_batch(
            &mut conn,
            &session_id,
            Some("claudia"),
            &reply.bubbles,
            Some(&emotion_str),
            sticker_opt.as_deref(),
        ) {
            Ok(messages) => messages,
            Err(err) => {
                if let Some(action) = pending_action {
                    let _ = action_store.remove(&action.id);
                    turns.take(&action.id);
                }
                delete_message_by_id(&conn, &user_message.id)?;
                return Err(err);
            }
        }
    };

    // An unsuccessful database write must never leave an executed action
    // behind that would run a second time on retry.
    if let Some(validated) = approved_write {
        let _ = app.emit_to(
            stream_target,
            EVENT_TOOL_STATUS,
            ToolStatusEvent {
                stream_id: clean_stream_id.clone(),
                label: tool_status_label(&validated).to_string(),
            },
        );
        let hint = build_live_card_hint(&validated);
        let result = match execute_validated_action(validated, &app).await {
            Ok(message) => ActionExecutionResult {
                action_id: "auto".to_string(),
                status: "executed".to_string(),
                message,
                live_card_hint: hint,
                download_job_id: None,
            },
            Err(message) => ActionExecutionResult {
                action_id: "auto".to_string(),
                status: "failed".to_string(),
                message,
                live_card_hint: None,
                download_job_id: None,
            },
        };
        auto_executed_action = Some(result);
    }

    let payload = SendMessagePayload {
        session_id,
        user_message,
        assistant_messages,
        emotion: emotion_str.clone(),
        failed_summary,
        pending_action,
        auto_executed_action,
        ambient_preview,
        investigation: None,
    };

    emit_emotion_changed(&app, &emotion_str);
    if from_peek {
        let _ = app.emit_to("main", EVENT_CHAT_SYNCED, payload.clone());
    }

    Ok(payload)
}

fn context_allowed(enabled: bool, requested: Option<bool>) -> bool {
    enabled && requested.unwrap_or(true)
}

fn can_auto_read(action: &ValidatedAction, cfg: &crate::config::ActionsConfig) -> bool {
    is_read_synthesis_tool(action)
        && (cfg.is_always_allowed(action.action_type())
            || (cfg.auto_allow_read_tools && !matches!(action, ValidatedAction::ReadClipboard)))
}

fn is_read_synthesis_tool(action: &ValidatedAction) -> bool {
    matches!(
        action,
        ValidatedAction::ReadClipboard
            | ValidatedAction::WebSearch { .. }
            | ValidatedAction::PomodoroControl {
                command: PomodoroCommand::Status,
                ..
            }
    )
}

fn tool_status_label(action: &ValidatedAction) -> &'static str {
    match action {
        ValidatedAction::WebSearch { .. } => "Claudia is searching",
        ValidatedAction::ReadClipboard => "Reading clipboard",
        ValidatedAction::SetTimer { .. } | ValidatedAction::PomodoroControl { .. } => {
            "Setting Lucid timer"
        }
        _ => "Running local action",
    }
}

pub(super) async fn run_llm_turn(
    cfg: &AppConfig,
    request: &LlmRequest,
    stream_id: Option<&str>,
    stream_target: &str,
    cancel: Option<&mut watch::Receiver<bool>>,
    app: &AppHandle,
) -> Result<ClaudiaReply, LlmError> {
    match cfg.llm.provider.trim() {
        "gemini" => {
            let (api_key, _) = resolve_gemini_api_key()
                .map_err(LlmError::ProviderError)?
                .ok_or(LlmError::MissingApiKey)?;
            let gemini = GeminiProvider::new(api_key, cfg.llm.model.clone())?;
            if let Some(sid) = stream_id {
                let sid_owned = sid.to_string();
                let target_owned = stream_target.to_string();
                let app_stream = app.clone();
                gemini
                    .generate_with_stream(request, cancel, move |chunk| {
                        let _ = app_stream.emit_to(
                            target_owned.as_str(),
                            EVENT_STREAM_BUBBLE,
                            StreamBubbleEvent {
                                stream_id: sid_owned.clone(),
                                index: chunk.index,
                                content: chunk.content,
                                emotion: chunk.emotion,
                            },
                        );
                    })
                    .await
            } else {
                gemini.generate_cancellable(request, cancel).await
            }
        }
        "openai_compat" => {
            let api_key = resolve_openai_api_key()
                .map_err(LlmError::ProviderError)?
                .map(|(k, _)| k);
            let openai = OpenAiCompatibleProvider::new(
                cfg.openai_compat.base_url.clone(),
                cfg.openai_compat.model.clone(),
                api_key,
            )?.with_local_profile(cfg.openai_compat.local_profile.clone());

            if let Some(sid) = stream_id {
                let sid_owned = sid.to_string();
                let target_owned = stream_target.to_string();
                let app_stream = app.clone();
                openai
                    .generate_with_stream(request, cancel, move |chunk| {
                        let _ = app_stream.emit_to(
                            target_owned.as_str(),
                            EVENT_STREAM_BUBBLE,
                            StreamBubbleEvent {
                                stream_id: sid_owned.clone(),
                                index: chunk.index,
                                content: chunk.content,
                                emotion: chunk.emotion,
                            },
                        );
                    })
                    .await
            } else {
                openai.generate_cancellable(request, cancel).await
            }
        }
        _ => {
            let provider = build_active_provider(cfg)?;
            provider.generate(request).await
        }
    }
}

#[tauri::command]
pub fn reset_chat_session(
    skills: State<'_, super::skills::Reviews>,
    db: State<'_, DbState>,
    turns: State<'_, ReadTurns>,
    actions: State<'_, PendingActionStore>,
) -> Result<ChatHistoryPayload, String> {
    let _turn = CHAT_TURN.try_lock().map_err(|_| BUSY)?;
    let conn = db
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;

    let session = create_session(&conn, "Obrolan Baru")?;
    actions.clear()?;
    skills.clear()?;
    turns.clear();
    let profile = load_or_create_profile();
    Ok(ChatHistoryPayload {
        session_id: session.id,
        title: session.title,
        messages: Vec::new(),
        welcome_message: build_welcome_greeting(&profile),
    })
}

#[tauri::command]
pub fn search_messages(
    query: String,
    limit: Option<usize>,
    db: State<'_, DbState>,
) -> Result<Vec<SearchMessageHit>, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    let session = get_active_session(&conn)?;
    search_messages_in_session(&conn, &session.id, &query, limit.unwrap_or(25))
}

#[tauri::command]
pub fn load_chat_history_including(
    message_id: String,
    default_limit: Option<usize>,
    db: State<'_, DbState>,
) -> Result<ChatHistoryPayload, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    let session = get_active_session(&conn)?;
    let messages =
        load_messages_including_target(&conn, &session.id, message_id.trim(), default_limit.unwrap_or(50))?;
    let profile = load_or_create_profile();

    Ok(ChatHistoryPayload {
        session_id: session.id,
        title: session.title,
        messages,
        welcome_message: build_welcome_greeting(&profile),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_chat_is_excluded_until_the_turn_is_released() {
        let first = CHAT_TURN.try_lock().unwrap();
        assert!(CHAT_TURN.try_lock().is_err());
        drop(first);
        assert!(CHAT_TURN.try_lock().is_ok());
    }

    #[test]
    fn qwen_keeps_relevant_context_and_attachment_when_optional_context_is_oversized() {
        let current = LlmMessage {
            role: MessageRole::User,
            content: "Apa stack Atlas?".into(),
            reply_to_snippet: Some("Proyek Atlas".into()),
            extra_context: None,
            image: None,
        };
        let large = "x".repeat(10_000);
        let selected = pick_local_context("Static instructions", &current, Some("clipboard"),
            &["Atlas memakai Rust", &large, "Local time"], local_input_budget(4096));
        assert_eq!(selected, "Atlas memakai Rust\n\nLocal time\n\nclipboard");
        assert_eq!(current.reply_to_snippet.as_deref(), Some("Proyek Atlas"));
    }

    #[test]
    fn qwen_history_pruning_preserves_latest_turn_and_recent_history() {
        let message = |content: String| LlmMessage {
            role: MessageRole::User,
            content,
            reply_to_snippet: None,
            extra_context: None,
            image: None,
        };
        let mut current = message("Current question".into());
        current.extra_context = Some("Attached context".into());
        let mut messages = vec![message("old ".repeat(3000)), message("recent".into()), current];
        trim_local_history(&"system ".repeat(600), &mut messages, 1, 4096);
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].content, "recent");
        assert_eq!(messages[1].content, "Current question");
        assert_eq!(messages[1].extra_context.as_deref(), Some("Attached context"));
    }


    #[test]
    fn history_pruning_never_leaves_an_orphaned_assistant_bubble() {
        let message = |role, content| LlmMessage {
            role, content, reply_to_snippet: None, extra_context: None, image: None,
        };
        let mut messages = vec![
            message(MessageRole::User, "old ".repeat(3000)),
            message(MessageRole::Assistant, "orphaned answer".into()),
            message(MessageRole::User, "current question".into()),
        ];
        trim_local_history("persona", &mut messages, 1, 4096);
        assert_eq!(messages.len(), 1);
    }

    #[test]
    fn context_respects_global_and_per_message_opt_out() {
        assert!(!context_allowed(false, None));
        assert!(!context_allowed(false, Some(true)));
        assert!(!context_allowed(true, Some(false)));
        assert!(context_allowed(true, None));
    }

    #[test]
    fn clipboard_needs_its_own_permission() {
        let mut cfg = crate::config::ActionsConfig::default();
        let search = ValidatedAction::WebSearch { query: "test".into() };
        assert!(can_auto_read(&search, &cfg));
        assert!(!can_auto_read(&ValidatedAction::ReadClipboard, &cfg));
        cfg.auto_allow_read_tools = false;
        cfg.always_allowed_actions.push("read_clipboard".into());
        assert!(can_auto_read(&ValidatedAction::ReadClipboard, &cfg));
        assert!(!can_auto_read(&search, &cfg));
    }

    #[test]
    fn active_chat_cancel_matches_stream_id_and_clears_on_drop() {
        let state = ActiveChatCancel::default();
        assert!(!state.cancel(None));

        let (guard, rx) = state.register(Some("stream-1".into()));
        assert!(!*rx.borrow());
        // Stale stream_id must not cancel the active turn.
        assert!(!state.cancel(Some("stream-old")));
        assert!(!*rx.borrow());

        // Matching stream_id cancels cleanly.
        assert!(state.cancel(Some("stream-1")));
        assert!(*rx.borrow());

        drop(guard);
        assert!(!state.cancel(None));
    }
}
