use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, State};

use super::chat::run_llm_turn;
use crate::actions::{PendingActionStore, execute_validated_action};
use crate::config::{AppConfig, ConfigState};
use crate::db::DbState;
use crate::db::queries::{MessageRecord, get_active_session, insert_assistant_bubbles_batch};
use crate::llm::ollama_manager::{OllamaProcessManager, is_local_ollama_url};
use crate::llm::{LlmMessage, LlmRequest, MessageRole};

#[derive(Debug, Clone, Serialize)]
pub struct FailedSummary {
    id: String,
    output: String,
    error: String,
}

#[derive(Serialize)]
pub struct ReadReply {
    messages: Vec<MessageRecord>,
    failed_summary: Option<FailedSummary>,
}

pub struct ReadTurn {
    session: String,
    pub(super) request: LlmRequest,
    output: Option<String>,
    fallback_context: Option<String>,
    provider: String,
    endpoint: String,
}

impl ReadTurn {
    pub fn new(
        session: &str,
        request: LlmRequest,
        cfg: &AppConfig,
        fallback_context: Option<String>,
    ) -> Self {
        Self {
            session: session.into(),
            request,
            output: None,
            fallback_context,
            provider: cfg.llm.provider.clone(),
            endpoint: cfg.openai_compat.base_url.clone(),
        }
    }

    pub fn strip_desktop_context(&mut self) {
        if let Some(context) = self.fallback_context.take() {
            // Only the original user message carries extra_context.
            if let Some(message) = self
                .request
                .messages
                .iter_mut()
                .find(|m| m.extra_context.is_some())
            {
                message.extra_context = Some(context);
            }
        }
    }
}

// Keep attachments and raw tool output out of SQLite. Each ID is consumed once.
#[derive(Default, Clone)]
pub struct ReadTurns(Arc<Mutex<HashMap<String, PendingRead>>>);

struct PendingRead {
    turn: ReadTurn,
    expiry: tauri::async_runtime::JoinHandle<()>,
}

impl ReadTurns {
    pub fn save(&self, id: String, turn: ReadTurn) {
        let weak = Arc::downgrade(&self.0);
        let key = id.clone();
        let expiry = tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(600)).await;
            if let Some(entries) = weak.upgrade() {
                entries
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&key);
            }
        });
        let mut entries = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(previous) = entries.insert(id, PendingRead { turn, expiry }) {
            previous.expiry.abort();
        }
    }

    pub fn take(&self, id: &str) -> Option<ReadTurn> {
        let pending = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)?;
        pending.expiry.abort();
        Some(pending.turn)
    }

    pub fn clear(&self) {
        for (_, pending) in self.0.lock().unwrap_or_else(|e| e.into_inner()).drain() {
            pending.expiry.abort();
        }
    }

    pub fn failed(&self, mut turn: ReadTurn, output: String, error: String) -> FailedSummary {
        let id = uuid::Uuid::new_v4().to_string();
        turn.output = Some(output.clone());
        self.save(id.clone(), turn);
        FailedSummary { id, output, error }
    }
}

pub fn append_output(request: &mut LlmRequest, tool: &str, output: &str) {
    request.messages.push(LlmMessage {
        role: MessageRole::User,
        content: format!("[Hasil Tool: {tool}]\n{output}\n\nJawab permintaan pengguna berdasarkan hasil tool secara ringkas dan natural ala chat LINE. WAJIB isi \"tool_request\": null."),
        reply_to_snippet: None,
        extra_context: None,
        image: None,
    });
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn resume_read_turn(
    id: String,
    always_allow: Option<bool>,
    turns: State<'_, ReadTurns>,
    actions: State<'_, PendingActionStore>,
    config: State<'_, ConfigState>,
    db: State<'_, DbState>,
    manager: State<'_, OllamaProcessManager>,
    app: AppHandle,
) -> Result<ReadReply, String> {
    let _turn = super::chat::CHAT_TURN.lock().await;
    let cfg = config.snapshot()?;
    let mut turn = turns
        .take(&id)
        .ok_or("Request expired or already handled.")?;
    if turn.provider != cfg.llm.provider || turn.endpoint != cfg.openai_compat.base_url {
        return Err("Provider changed. Request cancelled.".into());
    }
    {
        let conn = db.0.lock().map_err(|_| "Database unavailable")?;
        if get_active_session(&conn)?.id != turn.session {
            return Err("Chat session changed.".into());
        }
    }
    if !cfg.context.enabled {
        turn.strip_desktop_context();
    }
    let output = match turn.output.take() {
        Some(saved) => saved,
        None => {
            let remember = always_allow.ok_or("Approval required.")?;
            let action = actions.take_valid(&id)?;
            let name = action.action_type();
            if remember {
                config.add_always_allowed_action(name)?;
            }
            let output = execute_validated_action(action, &app).await?;
            append_output(&mut turn.request, name, &output);
            output
        }
    };
    let local =
        cfg.llm.provider == "openai_compat" && is_local_ollama_url(&cfg.openai_compat.base_url);
    let result = async {
        if local {
            manager.ensure_running(&cfg.openai_compat.base_url).await?;
        }
        let reply = run_llm_turn(&cfg, local, &turn.request, None, "main", &app)
            .await
            .map_err(|err| err.to_user_message())?;
        let mut conn = db.0.lock().map_err(|_| "Database unavailable")?;
        insert_assistant_bubbles_batch(
            &mut conn,
            &turn.session,
            Some("claudia"),
            &reply.bubbles,
            Some(reply.emotion.as_str()),
            reply.sticker.as_deref(),
        )
    }
    .await;
    Ok(match result {
        Ok(messages) => ReadReply {
            messages,
            failed_summary: None,
        },
        Err(error) => ReadReply {
            messages: Vec::new(),
            failed_summary: Some(turns.failed(turn, output, error)),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabling_context_preserves_explicit_attachment_and_tool_result() {
        let mut request = LlmRequest {
            system_prompt: String::new(),
            messages: vec![LlmMessage {
                role: MessageRole::User,
                content: "question".into(),
                reply_to_snippet: None,
                extra_context: Some("track and attachment".into()),
                image: None,
            }],
            temperature: 0.0,
        };
        append_output(&mut request, "web_search", "results");
        let mut turn = ReadTurn::new(
            "session",
            request,
            &AppConfig::default(),
            Some("attachment".into()),
        );
        turn.strip_desktop_context();
        assert_eq!(
            turn.request.messages[0].extra_context.as_deref(),
            Some("attachment")
        );
        assert!(turn.request.messages[1].content.contains("results"));
    }

    #[tokio::test]
    async fn failed_summary_reuses_original_output_once_per_retry() {
        let turns = ReadTurns::default();
        let mut request = LlmRequest {
            system_prompt: String::new(),
            messages: Vec::new(),
            temperature: 0.0,
        };
        append_output(&mut request, "web_search", "original results");
        let turn = ReadTurn::new("session", request, &AppConfig::default(), None);
        let old = ReadTurn::new("old", turn.request.clone(), &AppConfig::default(), None);
        turns.save("old".into(), old);
        turns.clear();
        assert!(turns.take("old").is_none());
        let failure = turns.failed(turn, "original results".into(), "timeout".into());
        let retry = turns.take(&failure.id).expect("stored request");
        assert!(turns.take(&failure.id).is_none());
        assert_eq!(retry.output.as_deref(), Some("original results"));
        assert_eq!(retry.request.messages.len(), 1);
        assert!(
            retry.request.messages[0]
                .content
                .contains("original results")
        );
    }
}
