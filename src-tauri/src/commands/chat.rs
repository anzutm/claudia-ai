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
    insert_assistant_bubbles_batch, insert_message, list_all_memories,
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
    let should_collect_ambient = include_ambient_context.unwrap_or(context_cfg.enabled);
    let (ambient_block, ambient_preview) = if should_collect_ambient && context_cfg.enabled {
        let snapshot = context_cache.get_or_collect(&context_cfg, false).await;
        let block = format_context_for_prompt(&snapshot);
        let preview = summarize_snapshot(true, snapshot);
        (block, Some(preview))
    } else {
        (None, None)
    };

    let live_line = read_live_media_and_timer_line().await;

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
            let all_memories = list_all_memories(&conn).unwrap_or_default();
            select_relevant_memories(&all_memories, &stored_content, effective_memory_limit)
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

    if let Some(last_msg) = llm_messages.last_mut() {
        if trimmed.is_empty() {
            last_msg.content = "Coba lihat lampiran ini.".to_string();
        }

        let mut extra_parts = vec![build_dynamic_turn_context(
            &injected_memories,
            session_summary.as_deref(),
            live_line.as_deref(),
        )];
        if let Some(ambient) = ambient_block {
            extra_parts.push(ambient);
        }
        if let Some(clip) = clean_clipboard {
            extra_parts.push(format!("[Clipboard Terlampir]\n{}", clip));
        }
        if !extra_parts.is_empty() {
            last_msg.extra_context = Some(extra_parts.join("\n\n"));
        }

        if let Some(img) = image {
            last_msg.image = Some(LlmImageAttachment {
                mime_type: img.mime_type,
                data_base64: img.data_base64,
            });
        }
    }

    let profile = load_or_create_profile();

    let mut request = LlmRequest {
        system_prompt: build_claudia_system_prompt(&profile),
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

    let mut pending_action = None;
    let mut auto_executed_action = None;

    if let Some(req) = reply.tool_request.clone() {
        match validate_tool_request(&req, &cfg.actions) {
            Ok(validated) => {
                if is_read_synthesis_tool(&validated) {
                    if cfg.actions.auto_allow_read_tools
                        || cfg.actions.is_always_allowed(validated.action_type())
                    {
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

                        let turn1_summary = if reply.bubbles.is_empty() {
                            "...".to_string()
                        } else {
                            reply.bubbles.join("\n")
                        };

                        request.messages.push(LlmMessage {
                            role: MessageRole::Assistant,
                            content: turn1_summary,
                            reply_to_snippet: None,
                            extra_context: None,
                            image: None,
                        });
                        request.messages.push(LlmMessage {
                            role: MessageRole::User,
                            content: format!(
                                "[Hasil Tool: {}]\n{}\n\nJawab permintaan {} berdasarkan hasil tool di atas secara ringkas dan natural ala chat LINE. WAJIB isi \"tool_request\": null.",
                                tool_name, tool_output, profile.call_name
                            ),
                            reply_to_snippet: None,
                            extra_context: None,
                            image: None,
                        });

                        let mut synthesized = match run_llm_turn(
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
                        synthesized.tool_request = None;
                        reply = synthesized;
                    } else {
                        pending_action = action_store.try_enqueue(&req, &cfg.actions);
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

async fn run_llm_turn(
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
