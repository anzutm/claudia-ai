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
        PRAGMA secure_delete = ON;
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA busy_timeout = 5000;
        PRAGMA temp_store = MEMORY;
        PRAGMA cache_size = -8000;

        CREATE TABLE IF NOT EXISTS user_skills (
            id TEXT PRIMARY KEY NOT NULL,
            name TEXT NOT NULL UNIQUE,
            schema_version INTEGER NOT NULL,
            steps_json TEXT NOT NULL
        );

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

        CREATE TABLE IF NOT EXISTS memory_provenance (
            memory_id TEXT PRIMARY KEY,
            source_message_id TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS memory_versions (
            memory_id TEXT NOT NULL,
            superseded_content TEXT NOT NULL,
            source_message_id TEXT,
            superseded_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_memory_versions_id ON memory_versions(memory_id);
        CREATE TABLE IF NOT EXISTS memory_checkpoints (
            session_id TEXT PRIMARY KEY,
            processed_through INTEGER NOT NULL
        );
        CREATE TRIGGER IF NOT EXISTS trg_memory_cleanup AFTER DELETE ON memories BEGIN
            DELETE FROM memory_versions WHERE memory_id = old.id;
            DELETE FROM memory_provenance WHERE memory_id = old.id;
        END;
        CREATE INDEX IF NOT EXISTS idx_memories_updated
            ON memories (updated_at DESC);
        ",
    )
    .map_err(|err| format!("Failed to initialize SQLite schema: {}", err))?;

    ensure_message_extra_columns(conn)?;
    ensure_session_extra_columns(conn)?;
    ensure_messages_fts(conn)?;
    ensure_memories_fts(conn).map_err(|err| format!("Failed to migrate memory search index: {err}"))
}

fn ensure_memories_fts(conn: &Connection) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    let existed: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name = 'memories_fts')",
        [],
        |row| row.get(0),
    )?;
    // The public ID is a UUID. Use SQLite's integer rowid for the FTS link.
    tx.execute_batch(
        "
        CREATE INDEX IF NOT EXISTS idx_memories_category ON memories (category);
        CREATE INDEX IF NOT EXISTS idx_memories_priority
            ON memories (importance DESC, updated_at DESC);
        CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(
            content, category, content='memories', content_rowid='rowid',
            tokenize='unicode61', prefix='2 3'
        );
        CREATE TRIGGER IF NOT EXISTS trg_memories_fts_ai AFTER INSERT ON memories BEGIN
            INSERT INTO memories_fts(rowid, content, category)
            VALUES (new.rowid, new.content, new.category);
        END;
        CREATE TRIGGER IF NOT EXISTS trg_memories_fts_ad AFTER DELETE ON memories BEGIN
            INSERT INTO memories_fts(memories_fts, rowid, content, category)
            VALUES ('delete', old.rowid, old.content, old.category);
        END;
        CREATE TRIGGER IF NOT EXISTS trg_memories_fts_au AFTER UPDATE ON memories
        WHEN old.rowid <> new.rowid OR old.content <> new.content OR old.category <> new.category
        BEGIN
            INSERT INTO memories_fts(memories_fts, rowid, content, category)
            VALUES ('delete', old.rowid, old.content, old.category);
            INSERT INTO memories_fts(rowid, content, category)
            VALUES (new.rowid, new.content, new.category);
        END;
    ",
    )?;
    if !existed {
        tx.execute(
            "INSERT INTO memories_fts(memories_fts) VALUES('rebuild')",
            [],
        )?;
    }
    tx.execute(
        "INSERT INTO memories_fts(memories_fts, rank) VALUES('secure-delete', 1)",
        [],
    )?;
    tx.commit()
}

fn ensure_session_extra_columns(conn: &Connection) -> Result<(), String> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(sessions)")
        .map_err(|err| format!("Failed to inspect sessions table schema: {}", err))?;

    let cols = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|err| format!("Failed to read sessions columns: {}", err))?;

    let mut has_summary = false;
    let mut has_until_rowid = false;
    let mut has_summary_updated = false;

    for col in cols {
        let name = col.map_err(|err| format!("Failed to decode session column name: {}", err))?;
        match name.as_str() {
            "summary" => has_summary = true,
            "summarized_until_rowid" => has_until_rowid = true,
            "summary_updated_at" => has_summary_updated = true,
            _ => {}
        }
    }

    if !has_summary {
        conn.execute("ALTER TABLE sessions ADD COLUMN summary TEXT", [])
            .map_err(|err| format!("Failed to migrate sessions.summary: {}", err))?;
    }
    if !has_until_rowid {
        conn.execute(
            "ALTER TABLE sessions ADD COLUMN summarized_until_rowid INTEGER NOT NULL DEFAULT 0",
            [],
        )
        .map_err(|err| format!("Failed to migrate sessions.summarized_until_rowid: {}", err))?;
    }
    if !has_summary_updated {
        conn.execute(
            "ALTER TABLE sessions ADD COLUMN summary_updated_at INTEGER",
            [],
        )
        .map_err(|err| format!("Failed to migrate sessions.summary_updated_at: {}", err))?;
    }

    Ok(())
}

fn ensure_messages_fts(conn: &Connection) -> Result<(), String> {
    let fts_existed: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'messages_fts'",
            [],
            |row| row.get(0),
        )
        .map_err(|err| format!("Failed to check messages_fts existence: {}", err))?;

    conn.execute_batch(
        "
        CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
            content,
            message_id UNINDEXED,
            session_id UNINDEXED,
            tokenize='unicode61'
        );

        CREATE TRIGGER IF NOT EXISTS trg_messages_fts_ai
        AFTER INSERT ON messages
        BEGIN
            INSERT INTO messages_fts (rowid, content, message_id, session_id)
            VALUES (new.rowid, new.content, new.id, new.session_id);
        END;

        CREATE TRIGGER IF NOT EXISTS trg_messages_fts_ad
        AFTER DELETE ON messages
        BEGIN
            DELETE FROM messages_fts WHERE rowid = old.rowid;
        END;

        CREATE TRIGGER IF NOT EXISTS trg_messages_fts_au
        AFTER UPDATE OF content ON messages
        BEGIN
            DELETE FROM messages_fts WHERE rowid = old.rowid;
            INSERT INTO messages_fts (rowid, content, message_id, session_id)
            VALUES (new.rowid, new.content, new.id, new.session_id);
        END;
        ",
    )
    .map_err(|err| format!("Failed to initialize FTS5 chat search index: {}", err))?;

    if fts_existed == 0 {
        conn.execute(
            "INSERT INTO messages_fts (rowid, content, message_id, session_id)
             SELECT rowid, content, id, session_id FROM messages",
            [],
        )
        .map_err(|err| format!("Failed to backfill messages_fts index: {}", err))?;
    }

    Ok(())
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
    fn test_fts_sync_triggers() {
        use queries::{
            delete_memory_by_id, insert_memory, search_relevant_memories, update_memory,
        };
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE memories (id TEXT PRIMARY KEY, category TEXT, content TEXT,
                                    importance INTEGER, created_at INTEGER, updated_at INTEGER);
             INSERT INTO memories VALUES ('legacy-uuid', 'project', 'Hyprland layout', 3, 1, 1);",
        )
        .unwrap();
        run_migrations(&conn).unwrap();
        run_migrations(&conn).unwrap();
        let find = |query| search_relevant_memories(&conn, query, 8).unwrap();
        assert_eq!(find("Hyprl")[0].id, "legacy-uuid");
        let item = insert_memory(&conn, "project", "Wayland overlay", 3).unwrap();
        assert_eq!(find("\"Wayl*\":")[0].id, item.id);
        assert_eq!(find("aylan")[0].id, item.id); // LIKE fallback
        assert!(find("what and the").is_empty());
        update_memory(&conn, &item.id, "habit", "Sway workspace", 4).unwrap();
        assert!(find("Wayland").is_empty());
        assert_eq!(find("Sway")[0].category, "habit");
        delete_memory_by_id(&conn, &item.id).unwrap();
        assert!(find("Sway").is_empty());
        assert_eq!(find("Hyprland").len(), 1);
    }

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

        let fts_backfilled: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM messages_fts WHERE messages_fts MATCH 'halo'",
                [],
                |r| r.get(0),
            )
            .expect("check backfilled fts5 row");
        assert_eq!(fts_backfilled, 1);

        let summary_col_exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name = 'summarized_until_rowid'",
                [],
                |r| r.get(0),
            )
            .expect("check summarized_until_rowid column");
        assert_eq!(summary_col_exists, 1);
    }
}
