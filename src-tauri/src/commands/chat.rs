use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::actions::validator::validate_tool_request;
use crate::actions::{
    execute_validated_action, ActionExecutionResult, PendingActionPayload, PendingActionStore,
};
use crate::config::ConfigState;
use crate::context::{collect_ambient_context, format_context_for_prompt};
use crate::db::queries::{
    self, create_session, delete_message_by_id, get_active_session, insert_message,
    list_all_memories, load_recent_messages, MessageRecord,
};
use crate::db::DbState;
use crate::llm::ollama_manager::{is_local_ollama_url, OllamaProcessManager};
use crate::llm::persona::{
    build_claudia_system_prompt, build_dynamic_turn_context, build_welcome_greeting,
};
use crate::llm::{
    build_active_provider, LlmImageAttachment, LlmMessage, LlmRequest, MessageRole,
};
use crate::memory::extractor::{spawn_background_memory_extraction, MemoryExtractionState};
use crate::memory::select_relevant_memories;
use crate::profile::load_or_create_profile;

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
            notes.push(format!("Clipboard ({} kar)", len));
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
    config_state: State<'_, ConfigState>,
    db: State<'_, DbState>,
    action_store: State<'_, PendingActionStore>,
    extraction_state: State<'_, MemoryExtractionState>,
    ollama_manager: State<'_, OllamaProcessManager>,
    app: AppHandle,
) -> Result<SendMessagePayload, String> {
    let trimmed = content.trim();
    let clean_clipboard = clipboard_text
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string);

    if trimmed.is_empty() && clean_clipboard.is_none() && image.is_none() {
        return Err("Pesan tidak boleh kosong.".to_string());
    }

    let cfg = config_state.snapshot()?;
    let is_local_ollama = cfg.llm.provider.trim() == "openai_compat"
        && is_local_ollama_url(&cfg.openai_compat.base_url);
    if is_local_ollama {
        ollama_manager
            .ensure_running(&cfg.openai_compat.base_url)
            .await?;
    }
    let provider = build_active_provider(&cfg).map_err(|err| err.to_user_message())?;

    let llm_config = cfg.llm.clone();
    let effective_history_limit = if is_local_ollama {
        llm_config.max_history_messages.min(12)
    } else {
        llm_config.max_history_messages
    };
    let context_cfg = cfg.context.clone();
    let memory_cfg = cfg.memory.clone();
    let should_collect_ambient = include_ambient_context.unwrap_or(context_cfg.enabled);
    let ambient_block = if should_collect_ambient && context_cfg.enabled {
        let snapshot = collect_ambient_context(&context_cfg).await;
        format_context_for_prompt(&snapshot)
    } else {
        None
    };

    let stored_content = if trimmed.is_empty() {
        "[Lampiran]".to_string()
    } else {
        trimmed.to_string()
    };
    let attachment_note = build_attachment_note(image.as_ref(), clean_clipboard.as_deref());
    let has_image = image.is_some();

    let (session_id, user_message, mut llm_messages, injected_memories) = {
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
            select_relevant_memories(&all_memories, &stored_content, memory_cfg.max_injected_memories)
        } else {
            Vec::new()
        };

        (session.id, saved_user, mapped, memories)
    };

    if let Some(last_msg) = llm_messages.last_mut() {
        if trimmed.is_empty() {
            last_msg.content = "Coba lihat lampiran ini.".to_string();
        }

        let mut extra_parts = vec![build_dynamic_turn_context(&injected_memories)];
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

    let request = LlmRequest {
        system_prompt: build_claudia_system_prompt(&profile),
        messages: llm_messages,
        temperature: llm_config.temperature,
    };

    let reply = match provider.generate(&request).await {
        Ok(res) => res,
        Err(err) => {
            if let Ok(conn) = db.0.lock() {
                let _ = delete_message_by_id(&conn, &user_message.id);
            }
            return Err(err.to_user_message());
        }
    };

    let emotion_str = reply.emotion.as_str().to_string();
    let sticker_opt = reply.sticker.clone();
    let assistant_messages = {
        let conn = db
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;

        let last_idx = reply.bubbles.len().saturating_sub(1);
        let mut saved_bubbles = Vec::with_capacity(reply.bubbles.len());
        for (idx, bubble) in reply.bubbles.iter().enumerate() {
            let bubble_sticker = if idx == last_idx {
                sticker_opt.as_deref()
            } else {
                None
            };
            let saved = queries::insert_message(
                &conn,
                &session_id,
                "assistant",
                Some("claudia"),
                bubble,
                Some(&emotion_str),
                bubble_sticker,
                None,
                false,
                None,
            )?;
            saved_bubbles.push(saved);
        }
        saved_bubbles
    };

    if memory_cfg.enabled
        && extraction_state.record_user_message_and_check(memory_cfg.extract_every_n_user_messages)
    {
        spawn_background_memory_extraction(app.clone());
    }

    let mut pending_action = None;
    let mut auto_executed_action = None;

    if let Some(req) = reply.tool_request.as_ref() {
        match validate_tool_request(req, &cfg.actions) {
            Ok(validated) => {
                if cfg.actions.is_always_allowed(validated.action_type()) {
                    let result = match execute_validated_action(validated, &app).await {
                        Ok(message) => ActionExecutionResult {
                            action_id: "auto".to_string(),
                            status: "executed".to_string(),
                            message,
                        },
                        Err(message) => ActionExecutionResult {
                            action_id: "auto".to_string(),
                            status: "failed".to_string(),
                            message,
                        },
                    };
                    auto_executed_action = Some(result);
                } else {
                    pending_action = action_store.try_enqueue(req, &cfg.actions);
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

    Ok(SendMessagePayload {
        session_id,
        user_message,
        assistant_messages,
        emotion: emotion_str,
        pending_action,
        auto_executed_action,
    })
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
