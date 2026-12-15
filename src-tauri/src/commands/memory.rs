use tauri::{AppHandle, State};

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
    extract_memories_from_recent_chat(&app, 20).await
}
