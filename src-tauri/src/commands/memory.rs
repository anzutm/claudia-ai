use tauri::{AppHandle, State};

use crate::db::queries::{delete_memory_by_id, list_all_memories, MemoryItem};
use crate::db::DbState;
use crate::memory::extractor::extract_memories_from_recent_chat;
use crate::memory::upsert_or_deduplicate_memory;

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
pub fn delete_memory(id: String, db: State<'_, DbState>) -> Result<(), String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    delete_memory_by_id(&conn, id.trim())
}

#[tauri::command]
pub async fn extract_memories_now(app: AppHandle) -> Result<usize, String> {
    extract_memories_from_recent_chat(&app, 20).await
}
