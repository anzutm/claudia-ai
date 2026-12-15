use super::read_turn::{append_output, FailedSummary, ReadTurn, ReadTurns};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::actions::validator::{validate_tool_request, PomodoroCommand, ValidatedAction};
use crate::actions::{
    build_live_card_hint, execute_validated_action, ActionExecutionResult, PendingActionPayload,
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
use crate::llm::ollama_manager::{is_local_ollama_url, OllamaProcessManager};
use crate::llm::openai_compat::OpenAiCompatibleProvider;
use crate::llm::persona::{
    build_claudia_system_prompt, build_dynamic_turn_context, build_welcome_greeting,
};
use crate::llm::{
    build_active_provider, ClaudiaReply, LlmError, LlmImageAttachment, LlmMessage, LlmProvider,
    LlmRequest, MessageRole,
};
use crate::memory::extractor::{spawn_background_memory_extraction, MemoryExtractionState};
use crate::memory::select_relevant_memories;
use crate::memory::summarizer::spawn_background_rolling_summary_if_needed;
use crate::overlay::emit_emotion_changed;
use crate::profile::load_or_create_profile;
use crate::secrets::resolve_openai_api_key;

// Keep room for the provider's 1024-token reply and ChatML framing. Byte
// estimates only prune optional history; the current message and attachments stay intact.
fn trim_qwen_history(system_prompt: &str, messages: &mut Vec<LlmMessage>) {
    fn estimate(text: &str) -> usize {
        text.len().div_ceil(3)
    }
    fn message_cost(message: &LlmMessage) -> usize {
        12 + estimate(&message.content)
            + message.extra_context.as_deref().map_or(0, estimate)
            + message.reply_to_snippet.as_deref().map_or(0, estimate)
    }
    let Some((current, history)) = messages.split_last() else {
        return;
    };
    let mut remaining = 2944usize.saturating_sub(estimate(system_prompt) + message_cost(current));
    let keep = history.iter().rev().take_while(|message| {
        let cost = message_cost(message);
        if cost > remaining {
            return false;
        }
        remaining -= cost;
        true
    }).count();
    let drop_count = history.len() - keep;
    messages.drain(..drop_count);
}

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

#[tauri::command]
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
    extraction_state: State<'_, MemoryExtractionState>,
    ollama_manager: State<'_, OllamaProcessManager>,
    context_cache: State<'_, AmbientContextCache>,
    app: AppHandle,
) -> Result<SendMessagePayload, String> {
    let trimmed = content.trim();
    let clean_clipboard = clipboard_text
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string);

    if trimmed.is_empty() && clean_clipboard.is_none() && image.is_none() {
        return Err("Message cannot be empty.".to_string());
    }

    extraction_state.mark_chat_activity();

    let cfg = config_state.snapshot()?;
    let is_local_ollama = cfg.llm.provider.trim() == "openai_compat"
        && is_local_ollama_url(&cfg.openai_compat.base_url);
    if is_local_ollama {
        ollama_manager
            .ensure_running(&cfg.openai_compat.base_url)
            .await?;
    }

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
    let (ambient_block, ambient_preview, live_line) =
        if context_allowed(context_cfg.enabled, include_ambient_context) {
            let (snapshot, live) = tokio::join!(
                context_cache.get_or_collect(&context_cfg, false),
                read_live_media_and_timer_line(context_cfg.include_mpris),
            );
            let block = format_context_for_prompt(&snapshot);
            (block, Some(summarize_snapshot(true, snapshot)), live)
        } else {
            (None, None, None)
        };

    let stored_content = if trimmed.is_empty() {
        "[Lampiran]".to_string()
    } else {
        trimmed.to_string()
    };
    let attachment_note = build_attachment_note(image.as_ref(), clean_clipboard.as_deref());
    let has_image = image.is_some();

    let (session_id, user_message, mut llm_messages, injected_memories, session_summary) = {
        let conn = db
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;

        let session = get_active_session(&conn)?;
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

        (session.id, saved_user, mapped, memories, summary)
    };

    let assemble = |live: Option<&str>, ambient: Option<&str>| {
        let mut parts = vec![build_dynamic_turn_context(
            &injected_memories,
            session_summary.as_deref(),
            live,
        )];
        if let Some(block) = ambient {
            parts.push(block.to_owned());
        }
        if let Some(clip) = &clean_clipboard {
            parts.push(format!("[Clipboard Terlampir]\n{}", clip));
        }
        parts.join("\n\n")
    };
    if let Some(last_msg) = llm_messages.last_mut() {
        if trimmed.is_empty() {
            last_msg.content = "Coba lihat lampiran ini.".to_string();
        }

        last_msg.extra_context = Some(assemble(live_line.as_deref(), ambient_block.as_deref()));

        if let Some(img) = image {
            last_msg.image = Some(LlmImageAttachment {
                mime_type: img.mime_type,
                data_base64: img.data_base64,
            });
        }
    }

    let profile = load_or_create_profile();

    let system_prompt = build_claudia_system_prompt(&profile);
    if is_local_ollama
        && cfg.openai_compat.model.trim().eq_ignore_ascii_case("qwen2.5:3b")
    {
        trim_qwen_history(&system_prompt, &mut llm_messages);
    }

    let request = LlmRequest {
        system_prompt,
        messages: llm_messages,
        temperature: llm_config.temperature,
    };

    let from_peek = source.as_deref() == Some("peek");
    let stream_target = if from_peek { "peek" } else { "main" };

    let clean_stream_id = stream_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let mut reply = match run_llm_turn(
        &cfg,
        is_local_ollama,
        &request,
        clean_stream_id.as_deref(),
        stream_target,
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

    if let Some(req) = reply.tool_request.clone() {
        match validate_tool_request(&req, &cfg.actions) {
            Ok(validated) => {
                if is_read_synthesis_tool(&validated) {
                    let fallback_context = (live_line.is_some() || ambient_block.is_some())
                        .then(|| assemble(None, None));
                    let mut turn = ReadTurn::new(&session_id, request, &cfg, fallback_context);
                    turn.request.messages.push(LlmMessage {
                        role: MessageRole::Assistant,
                        content: reply.bubbles.join("\n"),
                        reply_to_snippet: None,
                        extra_context: None,
                        image: None,
                    });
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
                        let tool_output = match execute_validated_action(validated, &app).await {
                            Ok(output) => output,
                            Err(err_msg) => format!("[Tool Gagal: {}]", err_msg),
                        };

                        if !config_state.snapshot().is_ok_and(|current| current.context.enabled) {
                            turn.strip_desktop_context();
                        }
                        append_output(&mut turn.request, tool_name, &tool_output);
                        let mut synthesized = match run_llm_turn(
                            &cfg,
                            is_local_ollama,
                            &turn.request,
                            clean_stream_id.as_deref(),
                            stream_target,
                            &app,
                        )
                        .await
                        {
                            Ok(res) => res,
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
                        pending_action = action_store.try_enqueue(&req, &cfg.actions);
                        if let Some(action) = &mut pending_action {
                            action.sends_to_provider = true;
                            turns.save(action.id.clone(), turn);
                        }
                    }
                } else if cfg.actions.is_always_allowed(validated.action_type()) {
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
                        },
                        Err(message) => ActionExecutionResult {
                            action_id: "auto".to_string(),
                            status: "failed".to_string(),
                            message,
                            live_card_hint: None,
                        },
                    };
                    auto_executed_action = Some(result);
                } else {
                    pending_action = action_store.try_enqueue(&req, &cfg.actions);
                }
            }
            Err(err) => {
                eprintln!(
                    "[claudia][actions] rejected tool_request ({:?}): {}",
                    req, err
                );
            }
        }
    }

    let emotion_str = reply.emotion.as_str().to_string();
    let sticker_opt = reply.sticker.clone();
    let assistant_messages = {
        let mut conn = db
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        insert_assistant_bubbles_batch(
            &mut conn,
            &session_id,
            Some("claudia"),
            &reply.bubbles,
            Some(&emotion_str),
            sticker_opt.as_deref(),
        )?
    };

    if memory_cfg.enabled
        && extraction_state.record_user_message_and_check(memory_cfg.extract_every_n_user_messages)
    {
        spawn_background_memory_extraction(app.clone(), is_local_ollama);
    }

    if memory_cfg.enabled && memory_cfg.enable_rolling_summary {
        spawn_background_rolling_summary_if_needed(
            app.clone(),
            effective_history_limit,
            is_local_ollama,
        );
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
    cfg.is_always_allowed(action.action_type())
        || (cfg.auto_allow_read_tools && !matches!(action, ValidatedAction::ReadClipboard))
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
    is_local_ollama: bool,
    request: &LlmRequest,
    stream_id: Option<&str>,
    stream_target: &str,
    app: &AppHandle,
) -> Result<ClaudiaReply, LlmError> {
    if is_local_ollama {
        let api_key = resolve_openai_api_key()
            .map_err(LlmError::ProviderError)?
            .map(|(k, _)| k);
        let ollama_provider = OpenAiCompatibleProvider::new(
            cfg.openai_compat.base_url.clone(),
            cfg.openai_compat.model.clone(),
            api_key,
        )?;

        if let Some(sid) = stream_id {
            let sid_owned = sid.to_string();
            let target_owned = stream_target.to_string();
            let app_stream = app.clone();
            ollama_provider
                .generate_with_stream(request, move |chunk| {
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
            ollama_provider.generate(request).await
        }
    } else {
        let provider = build_active_provider(cfg)?;
        provider.generate(request).await
    }
}

#[tauri::command]
pub fn reset_chat_session(db: State<'_, DbState>) -> Result<ChatHistoryPayload, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;

    let session = create_session(&conn, "Obrolan Baru")?;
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
        trim_qwen_history(&"system ".repeat(600), &mut messages);
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].content, "recent");
        assert_eq!(messages[1].content, "Current question");
        assert_eq!(messages[1].extra_context.as_deref(), Some("Attached context"));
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
}
