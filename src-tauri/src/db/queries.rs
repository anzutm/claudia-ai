use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
pub struct SessionRecord {
    pub id: String,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReplyPreview {
    pub id: String,
    pub sender: String,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MessageRecord {
    pub id: String,
    pub session_id: String,
    pub role: String,
    pub character_id: Option<String>,
    pub content: String,
    pub emotion: Option<String>,
    pub reply_to_id: Option<String>,
    pub reply_to_preview: Option<ReplyPreview>,
    pub has_image: bool,
    pub attachment_note: Option<String>,
    pub created_at: i64,
}

pub fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn build_snippet(text: &str, max_chars: usize) -> String {
    let single_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = single_line.chars();
    let truncated: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}…", truncated)
    } else {
        truncated
    }
}

fn sender_label(role: &str, character_id: Option<&str>) -> String {
    if role == "user" {
        return "You".to_string();
    }
    match character_id {
        Some("claudia") | None => "Claudia".to_string(),
        Some(other) => other.to_string(),
    }
}

pub fn ensure_default_session(conn: &Connection) -> Result<SessionRecord, String> {
    if let Some(existing) = get_latest_session_optional(conn)? {
        return Ok(existing);
    }
    create_session(conn, "Obrolan Utama")
}

fn get_latest_session_optional(conn: &Connection) -> Result<Option<SessionRecord>, String> {
    conn.query_row(
        "SELECT id, title, created_at, updated_at
         FROM sessions
         ORDER BY updated_at DESC, rowid DESC
         LIMIT 1",
        [],
        |row| {
            Ok(SessionRecord {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at: row.get(2)?,
                updated_at: row.get(3)?,
            })
        },
    )
    .optional()
    .map_err(|err| format!("Failed to query active session: {}", err))
}

pub fn get_active_session(conn: &Connection) -> Result<SessionRecord, String> {
    ensure_default_session(conn)
}

pub fn create_session(conn: &Connection, title: &str) -> Result<SessionRecord, String> {
    let id = Uuid::new_v4().to_string();
    let now = now_epoch_ms();

    conn.execute(
        "INSERT INTO sessions (id, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?4)",
        params![id, title, now, now],
    )
    .map_err(|err| format!("Failed to create chat session: {}", err))?;

    Ok(SessionRecord {
        id,
        title: title.to_string(),
        created_at: now,
        updated_at: now,
    })
}

pub fn load_recent_messages(
    conn: &Connection,
    session_id: &str,
    limit: usize,
) -> Result<Vec<MessageRecord>, String> {
    let clamped_limit = limit.clamp(1, 200) as i64;

    let mut stmt = conn
        .prepare(
            "SELECT
                m.id,
                m.session_id,
                m.role,
                m.character_id,
                m.content,
                m.emotion,
                m.reply_to_id,
                m.has_image,
                m.attachment_note,
                m.created_at,
                r.id,
                r.role,
                r.character_id,
                r.content
             FROM messages m
             LEFT JOIN messages r ON m.reply_to_id = r.id
             WHERE m.session_id = ?1
             ORDER BY m.created_at DESC, m.rowid DESC
             LIMIT ?2",
        )
        .map_err(|err| format!("Failed to prepare messages query: {}", err))?;

    let rows = stmt
        .query_map(params![session_id, clamped_limit], |row| {
            let reply_target_id: Option<String> = row.get(10)?;
            let reply_to_preview = match reply_target_id {
                Some(target_id) => {
                    let target_role: String = row.get(11)?;
                    let target_character: Option<String> = row.get(12)?;
                    let target_content: String = row.get(13)?;
                    Some(ReplyPreview {
                        id: target_id,
                        sender: sender_label(&target_role, target_character.as_deref()),
                        snippet: build_snippet(&target_content, 80),
                    })
                }
                None => None,
            };

            let has_image_int: i64 = row.get(7)?;
            Ok(MessageRecord {
                id: row.get(0)?,
                session_id: row.get(1)?,
                role: row.get(2)?,
                character_id: row.get(3)?,
                content: row.get(4)?,
                emotion: row.get(5)?,
                reply_to_id: row.get(6)?,
                reply_to_preview,
                has_image: has_image_int != 0,
                attachment_note: row.get(8)?,
                created_at: row.get(9)?,
            })
        })
        .map_err(|err| format!("Failed to load messages: {}", err))?;

    let mut items = Vec::new();
    for item in rows {
        items.push(item.map_err(|err| format!("Failed to read message row: {}", err))?);
    }

    items.reverse();
    Ok(items)
}

pub fn get_reply_preview(
    conn: &Connection,
    session_id: &str,
    message_id: &str,
) -> Result<Option<ReplyPreview>, String> {
    conn.query_row(
        "SELECT id, role, character_id, content
         FROM messages
         WHERE id = ?1 AND session_id = ?2",
        params![message_id, session_id],
        |row| {
            let id: String = row.get(0)?;
            let role: String = row.get(1)?;
            let character_id: Option<String> = row.get(2)?;
            let content: String = row.get(3)?;
            Ok(ReplyPreview {
                id,
                sender: sender_label(&role, character_id.as_deref()),
                snippet: build_snippet(&content, 80),
            })
        },
    )
    .optional()
    .map_err(|err| format!("Failed to load reply target: {}", err))
}

pub fn insert_message(
    conn: &Connection,
    session_id: &str,
    role: &str,
    character_id: Option<&str>,
    content: &str,
    emotion: Option<&str>,
    reply_to_id: Option<&str>,
    has_image: bool,
    attachment_note: Option<&str>,
) -> Result<MessageRecord, String> {
    let id = Uuid::new_v4().to_string();
    let now = now_epoch_ms();

    let validated_reply = match reply_to_id {
        Some(target_id) if !target_id.trim().is_empty() => {
            get_reply_preview(conn, session_id, target_id.trim())?
        }
        _ => None,
    };
    let effective_reply_id = validated_reply.as_ref().map(|preview| preview.id.clone());

    conn.execute(
        "INSERT INTO messages (id, session_id, role, character_id, content, emotion, reply_to_id, has_image, attachment_note, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            id,
            session_id,
            role,
            character_id,
            content,
            emotion,
            effective_reply_id,
            if has_image { 1_i64 } else { 0_i64 },
            attachment_note,
            now
        ],
    )
    .map_err(|err| format!("Failed to save message: {}", err))?;

    conn.execute(
        "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
        params![now, session_id],
    )
    .map_err(|err| format!("Failed to update session timestamp: {}", err))?;

    Ok(MessageRecord {
        id,
        session_id: session_id.to_string(),
        role: role.to_string(),
        character_id: character_id.map(str::to_string),
        content: content.to_string(),
        emotion: emotion.map(str::to_string),
        reply_to_id: effective_reply_id,
        reply_to_preview: validated_reply,
        has_image,
        attachment_note: attachment_note.map(str::to_string),
        created_at: now,
    })
}

pub fn delete_message_by_id(conn: &Connection, message_id: &str) -> Result<(), String> {
    conn.execute("DELETE FROM messages WHERE id = ?1", params![message_id])
        .map_err(|err| format!("Failed to rollback message: {}", err))?;
    Ok(())
}

pub fn get_last_message_timestamp(
    conn: &Connection,
    session_id: &str,
) -> Result<Option<i64>, String> {
    conn.query_row(
        "SELECT MAX(created_at) FROM messages WHERE session_id = ?1",
        params![session_id],
        |row| row.get::<_, Option<i64>>(0),
    )
    .map_err(|err| format!("Failed to query last message timestamp: {}", err))
}
