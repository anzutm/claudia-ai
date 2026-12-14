pub mod queries;

use rusqlite::Connection;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct DbState(pub Mutex<Connection>);

pub fn resolve_db_path() -> Result<PathBuf, String> {
    let base_dir = dirs::data_local_dir()
        .ok_or_else(|| "Unable to determine local data directory".to_string())?;
    Ok(base_dir.join("claudia").join("claudia.db"))
}

fn run_migrations(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "
        PRAGMA foreign_keys = ON;
        PRAGMA journal_mode = WAL;

        CREATE TABLE IF NOT EXISTS sessions (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS messages (
            id TEXT PRIMARY KEY,
            session_id TEXT NOT NULL,
            role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
            character_id TEXT,
            content TEXT NOT NULL,
            emotion TEXT,
            reply_to_id TEXT,
            created_at INTEGER NOT NULL,
            FOREIGN KEY (session_id) REFERENCES sessions(id) ON DELETE CASCADE
        );

        CREATE INDEX IF NOT EXISTS idx_messages_session_created
            ON messages (session_id, created_at);
        ",
    )
    .map_err(|err| format!("Failed to initialize SQLite schema: {}", err))?;

    ensure_message_attachment_columns(conn)
}

fn ensure_message_attachment_columns(conn: &Connection) -> Result<(), String> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(messages)")
        .map_err(|err| format!("Failed to inspect messages table schema: {}", err))?;

    let cols = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|err| format!("Failed to read messages columns: {}", err))?;

    let mut has_image_col = false;
    let mut has_note_col = false;
    for col in cols {
        let name = col.map_err(|err| format!("Failed to decode column name: {}", err))?;
        match name.as_str() {
            "has_image" => has_image_col = true,
            "attachment_note" => has_note_col = true,
            _ => {}
        }
    }

    if !has_image_col {
        conn.execute(
            "ALTER TABLE messages ADD COLUMN has_image INTEGER NOT NULL DEFAULT 0",
            [],
        )
        .map_err(|err| format!("Failed to migrate has_image column: {}", err))?;
    }

    if !has_note_col {
        conn.execute(
            "ALTER TABLE messages ADD COLUMN attachment_note TEXT",
            [],
        )
        .map_err(|err| format!("Failed to migrate attachment_note column: {}", err))?;
    }

    Ok(())
}

pub fn init_database() -> Result<DbState, String> {
    let db_path = resolve_db_path()?;

    if let Some(parent) = db_path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "Failed to create database directory '{}': {}",
                parent.display(),
                err
            )
        })?;
    }

    let conn = Connection::open(&db_path).map_err(|err| {
        format!(
            "Failed to open SQLite database '{}': {}",
            db_path.display(),
            err
        )
    })?;

    run_migrations(&conn)?;
    queries::ensure_default_session(&conn)?;

    Ok(DbState(Mutex::new(conn)))
}
