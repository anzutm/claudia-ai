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

pub(crate) fn run_migrations(conn: &Connection) -> Result<(), String> {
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

        CREATE TABLE IF NOT EXISTS memories (
            id TEXT PRIMARY KEY,
            category TEXT NOT NULL CHECK (category IN ('preference', 'project', 'habit', 'personal')),
            content TEXT NOT NULL,
            importance INTEGER NOT NULL DEFAULT 3 CHECK (importance BETWEEN 1 AND 5),
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_memories_updated
            ON memories (updated_at DESC);
        ",
    )
    .map_err(|err| format!("Failed to initialize SQLite schema: {}", err))?;

    ensure_message_extra_columns(conn)
}

fn ensure_message_extra_columns(conn: &Connection) -> Result<(), String> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(messages)")
        .map_err(|err| format!("Failed to inspect messages table schema: {}", err))?;

    let cols = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|err| format!("Failed to read messages columns: {}", err))?;

    let mut has_image_col = false;
    let mut has_note_col = false;
    let mut has_sticker_col = false;

    for col in cols {
        let name = col.map_err(|err| format!("Failed to decode column name: {}", err))?;
        match name.as_str() {
            "has_image" => has_image_col = true,
            "attachment_note" => has_note_col = true,
            "sticker" => has_sticker_col = true,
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

    if !has_sticker_col {
        conn.execute("ALTER TABLE messages ADD COLUMN sticker TEXT", [])
            .map_err(|err| format!("Failed to migrate sticker column: {}", err))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_messages_table_without_losing_rows() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        conn.execute_batch(
            "
            CREATE TABLE sessions (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE messages (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                role TEXT NOT NULL,
                character_id TEXT,
                content TEXT NOT NULL,
                emotion TEXT,
                reply_to_id TEXT,
                created_at INTEGER NOT NULL
            );
            INSERT INTO sessions (id, title, created_at, updated_at)
            VALUES ('s1', 'Old Chat', 100, 100);
            INSERT INTO messages (id, session_id, role, character_id, content, emotion, reply_to_id, created_at)
            VALUES ('m1', 's1', 'user', NULL, 'halo lama', NULL, NULL, 101);
            ",
        )
        .expect("seed legacy schema");

        run_migrations(&conn).expect("migrations should succeed on legacy db");
        run_migrations(&conn).expect("migrations should be idempotent");

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM messages WHERE id = 'm1'", [], |r| r.get(0))
            .expect("query legacy message");
        assert_eq!(count, 1);

        let sticker_exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('messages') WHERE name = 'sticker'",
                [],
                |r| r.get(0),
            )
            .expect("check sticker column");
        assert_eq!(sticker_exists, 1);

        let memories_exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'memories'",
                [],
                |r| r.get(0),
            )
            .expect("check memories table");
        assert_eq!(memories_exists, 1);
    }
}
