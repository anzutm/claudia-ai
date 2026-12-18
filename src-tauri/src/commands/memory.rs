use tauri::{AppHandle, Manager, State};

use crate::config::{AppConfig, ConfigState};
use crate::llm::ollama_manager::{is_local_ollama_url, OllamaProcessManager};
use crate::resource_guard::ResourceGuardState;

use crate::db::queries::{
    clear_session_summary_by_id, delete_memory_by_id, get_active_session,
    get_session_summary as query_session_summary, list_all_memories, MemoryItem,
    SessionSummaryInfo,
};
use crate::db::DbState;
use crate::memory::extractor::extract_memories_from_recent_chat;
use crate::memory::{
    deduplicate_existing_memories, edit_memory_entry, upsert_or_deduplicate_memory,
};

#[tauri::command]
pub fn list_memories(db: State<'_, DbState>) -> Result<Vec<MemoryItem>, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    list_all_memories(&conn)
}

#[tauri::command]
pub fn add_memory(
    category: String,
    content: String,
    importance: u8,
    db: State<'_, DbState>,
) -> Result<MemoryItem, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    upsert_or_deduplicate_memory(&conn, &category, &content, importance)
}

#[tauri::command]
pub fn update_memory(
    id: String,
    category: String,
    content: String,
    importance: u8,
    db: State<'_, DbState>,
) -> Result<MemoryItem, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    edit_memory_entry(&conn, &id, &category, &content, importance)
}

#[tauri::command]
pub fn delete_memory(id: String, db: State<'_, DbState>) -> Result<(), String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    delete_memory_by_id(&conn, id.trim())
}

#[tauri::command]
pub fn deduplicate_memories(db: State<'_, DbState>) -> Result<usize, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    deduplicate_existing_memories(&conn)
}

#[tauri::command]
pub fn get_session_summary(db: State<'_, DbState>) -> Result<SessionSummaryInfo, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    let session = get_active_session(&conn)?;
    query_session_summary(&conn, &session.id)
}

#[tauri::command]
pub fn clear_session_summary(db: State<'_, DbState>) -> Result<SessionSummaryInfo, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    let session = get_active_session(&conn)?;
    clear_session_summary_by_id(&conn, &session.id)
}

#[tauri::command]
pub async fn extract_memories_now(app: AppHandle) -> Result<usize, String> {
    let _turn = super::chat::CHAT_TURN.try_lock().map_err(|_| super::chat::BUSY)?;
    let cfg = prepare_manual_memory_request(&app).await?;
    extract_memories_from_recent_chat(&app, 20, cfg).await
}

#[tauri::command]
pub async fn summarize_session_now(app: AppHandle) -> Result<bool, String> {
    let _turn = super::chat::CHAT_TURN.try_lock().map_err(|_| super::chat::BUSY)?;
    let cfg = prepare_manual_memory_request(&app).await?;
    let history_limit = if uses_local_ollama(&cfg) {
        cfg.llm.max_history_messages.min(12)
    } else {
        cfg.llm.max_history_messages
    };
    crate::memory::summarizer::run_rolling_summarization(&app, history_limit, cfg).await
}

fn uses_local_ollama(cfg: &AppConfig) -> bool {
    cfg.llm.provider == "openai_compat" && is_local_ollama_url(&cfg.openai_compat.base_url)
}

fn manual_memory_blocked_by_guard(cfg: &AppConfig, guard_active: bool) -> bool {
    uses_local_ollama(cfg) && cfg.resource_guard.pause_background_llm && guard_active
}

async fn prepare_manual_memory_request(app: &AppHandle) -> Result<AppConfig, String> {
    let cfg = app.state::<ConfigState>().snapshot()?;
    if !cfg.memory.enabled {
        return Err("Memory is disabled.".into());
    }
    if manual_memory_blocked_by_guard(&cfg, app.state::<ResourceGuardState>().is_active()) {
        return Err("Resource Guard is active. Try again when the workload has passed.".into());
    }
    if uses_local_ollama(&cfg) {
        let stats = crate::context::system::read_system_stats_context().await;
        if stats.is_some_and(|stats| {
            [stats.cpu_temp_c, stats.gpu_temp_c]
                .into_iter()
                .flatten()
                .any(|temp| temp >= f64::from(cfg.proactive.cpu_temp_threshold_c))
                || stats.ram_used_percent.is_some_and(|ram| {
                    ram >= f64::from(cfg.proactive.ram_percent_threshold)
                })
        }) {
            return Err("System resources are under pressure. Try again later.".into());
        }
        app.state::<OllamaProcessManager>()
            .ensure_running(&cfg.openai_compat.base_url, cfg.openai_compat.local_context_tokens())
            .await?;
        if manual_memory_blocked_by_guard(&cfg, app.state::<ResourceGuardState>().is_active()) {
            return Err("Resource Guard is active. Try again when the workload has passed.".into());
        }
    }
    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_resource_guard_blocks_manual_memory_only_for_local_ollama() {
        let mut cfg = AppConfig::default();
        cfg.resource_guard.pause_background_llm = true;
        cfg.openai_compat.base_url = "http://localhost:11434/v1".into();

        cfg.llm.provider = "gemini".into();
        assert!(!manual_memory_blocked_by_guard(&cfg, true));

        cfg.llm.provider = "openai_compat".into();
        assert!(manual_memory_blocked_by_guard(&cfg, true));
        assert!(!manual_memory_blocked_by_guard(&cfg, false));

        cfg.openai_compat.base_url = "https://example.invalid/v1".into();
        assert!(!manual_memory_blocked_by_guard(&cfg, true));

        cfg.openai_compat.base_url = "http://localhost:11434/v1".into();
        cfg.resource_guard.pause_background_llm = false;
        assert!(!manual_memory_blocked_by_guard(&cfg, true));
    }
}
