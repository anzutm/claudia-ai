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
    pub sticker: Option<String>,
    pub reply_to_id: Option<String>,
    pub reply_to_preview: Option<ReplyPreview>,
    pub has_image: bool,
    pub attachment_note: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MemoryItem {
    pub id: String,
    pub category: String,
    pub content: String,
    pub importance: u8,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SessionSummaryInfo {
    pub session_id: String,
    pub summary: Option<String>,
    pub summarized_until_rowid: i64,
    pub summary_updated_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SearchMessageHit {
    pub id: String,
    pub session_id: String,
    pub role: String,
    pub content_snippet: String,
    pub emotion: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct OverflowMessageRow {
    pub rowid: i64,
    pub role: String,
    pub content: String,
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
    let clamped_limit = limit.clamp(1, 500) as i64;

    let mut stmt = conn
        .prepare(
            "SELECT
                m.id,
                m.session_id,
                m.role,
                m.character_id,
                m.content,
                m.emotion,
                m.sticker,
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
            let reply_target_id: Option<String> = row.get(11)?;
            let reply_to_preview = match reply_target_id {
                Some(target_id) => {
                    let target_role: String = row.get(12)?;
                    let target_character: Option<String> = row.get(13)?;
                    let target_content: String = row.get(14)?;
                    Some(ReplyPreview {
                        id: target_id,
                        sender: sender_label(&target_role, target_character.as_deref()),
                        snippet: build_snippet(&target_content, 80),
                    })
                }
                None => None,
            };

            let has_image_int: i64 = row.get(8)?;
            Ok(MessageRecord {
                id: row.get(0)?,
                session_id: row.get(1)?,
                role: row.get(2)?,
                character_id: row.get(3)?,
                content: row.get(4)?,
                emotion: row.get(5)?,
                sticker: row.get(6)?,
                reply_to_id: row.get(7)?,
                reply_to_preview,
                has_image: has_image_int != 0,
                attachment_note: row.get(9)?,
                created_at: row.get(10)?,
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

pub fn load_messages_including_target(
    conn: &Connection,
    session_id: &str,
    target_message_id: &str,
    default_limit: usize,
) -> Result<Vec<MessageRecord>, String> {
    let target_pos: Option<(i64, i64)> = conn
        .query_row(
            "SELECT created_at, rowid FROM messages WHERE id = ?1 AND session_id = ?2",
            params![target_message_id, session_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|err| format!("Failed to locate target message: {}", err))?;

    let Some((target_created_at, target_rowid)) = target_pos else {
        return Err("Pesan target tidak ditemukan di sesi aktif.".to_string());
    };

    let newer_or_equal: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM messages
             WHERE session_id = ?1
               AND (created_at > ?2 OR (created_at = ?2 AND rowid >= ?3))",
            params![session_id, target_created_at, target_rowid],
            |row| row.get(0),
        )
        .map_err(|err| format!("Failed to count newer messages: {}", err))?;

    let needed = (newer_or_equal.max(1) as usize + 12).clamp(default_limit.max(50), 500);
    load_recent_messages(conn, session_id, needed)
}

fn build_safe_fts5_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split_whitespace()
        .map(|part| part.replace('"', "").trim().to_string())
        .filter(|part| !part.is_empty())
        .take(12)
        .collect();

    if tokens.is_empty() {
        return None;
    }

    let formatted: Vec<String> = tokens
        .into_iter()
        .map(|tok| format!("\"{}\"*", tok))
        .collect();
    Some(formatted.join(" "))
}

fn make_search_snippet(content: &str, query: &str, max_chars: usize) -> String {
    let normalized = content.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower_norm = normalized.to_ascii_lowercase();
    let first_word = query
        .split_whitespace()
        .next()
        .map(|w| w.to_ascii_lowercase())
        .unwrap_or_default();

    if !first_word.is_empty()
        && let Some(byte_pos) = lower_norm.find(&first_word)
    {
        let char_idx = normalized[..byte_pos].chars().count();
        let start_char = char_idx.saturating_sub(36);
        let total_chars = normalized.chars().count();
        let slice: String = normalized
            .chars()
            .skip(start_char)
            .take(max_chars)
            .collect();
        let prefix = if start_char > 0 { "…" } else { "" };
        let suffix = if start_char + max_chars < total_chars {
            "…"
        } else {
            ""
        };
        return format!("{}{}{}", prefix, slice, suffix);
    }

    build_snippet(&normalized, max_chars)
}

pub fn search_messages_in_session(
    conn: &Connection,
    session_id: &str,
    raw_query: &str,
    limit: usize,
) -> Result<Vec<SearchMessageHit>, String> {
    let trimmed = raw_query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let clamped_limit = limit.clamp(1, 50) as i64;

    if let Some(fts_query) = build_safe_fts5_query(trimmed)
        && let Ok(mut stmt) = conn.prepare(
            "SELECT m.id, m.session_id, m.role, m.content, m.emotion, m.created_at
             FROM messages_fts f
             JOIN messages m ON m.rowid = f.rowid
             WHERE messages_fts MATCH ?1 AND m.session_id = ?2
             ORDER BY m.created_at DESC, m.rowid DESC
             LIMIT ?3",
        )
        && let Ok(rows) = stmt.query_map(params![fts_query, session_id, clamped_limit], |row| {
            let content: String = row.get(3)?;
            Ok(SearchMessageHit {
                id: row.get(0)?,
                session_id: row.get(1)?,
                role: row.get(2)?,
                content_snippet: make_search_snippet(&content, trimmed, 140),
                emotion: row.get(4)?,
                created_at: row.get(5)?,
            })
        })
    {
        let mut hits = Vec::new();
        for item in rows {
            hits.push(item.map_err(|err| format!("Failed to read search hit: {}", err))?);
        }
        if !hits.is_empty() {
            return Ok(hits);
        }
    }

    let escaped_like = trimmed
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    let pattern = format!("%{}%", escaped_like);
    let mut stmt = conn
        .prepare(
            "SELECT id, session_id, role, content, emotion, created_at
             FROM messages
             WHERE session_id = ?1 AND content LIKE ?2 ESCAPE '\\'
             ORDER BY created_at DESC, rowid DESC
             LIMIT ?3",
        )
        .map_err(|err| format!("Failed to prepare fallback search query: {}", err))?;

    let rows = stmt
        .query_map(params![session_id, pattern, clamped_limit], |row| {
            let content: String = row.get(3)?;
            Ok(SearchMessageHit {
                id: row.get(0)?,
                session_id: row.get(1)?,
                role: row.get(2)?,
                content_snippet: make_search_snippet(&content, trimmed, 140),
                emotion: row.get(4)?,
                created_at: row.get(5)?,
            })
        })
        .map_err(|err| format!("Failed to execute chat search: {}", err))?;

    let mut hits = Vec::new();
    for item in rows {
        hits.push(item.map_err(|err| format!("Failed to decode search hit: {}", err))?);
    }
    Ok(hits)
}

pub fn get_session_summary(conn: &Connection, session_id: &str) -> Result<SessionSummaryInfo, String> {
    conn.query_row(
        "SELECT id, summary, summarized_until_rowid, summary_updated_at
         FROM sessions
         WHERE id = ?1",
        params![session_id],
        |row| {
            Ok(SessionSummaryInfo {
                session_id: row.get(0)?,
                summary: row.get(1)?,
                summarized_until_rowid: row.get(2)?,
                summary_updated_at: row.get(3)?,
            })
        },
    )
    .map_err(|err| format!("Failed to load session summary: {}", err))
}

pub fn save_session_summary(
    conn: &Connection,
    session_id: &str,
    summary: &str,
    prior_cursor: i64,
    next_cursor: i64,
) -> Result<bool, String> {
    let affected = conn.execute(
        "UPDATE sessions
         SET summary = ?1, summarized_until_rowid = ?2, summary_updated_at = ?3
         WHERE id = ?4 AND summarized_until_rowid = ?5 AND ?2 > ?5",
        params![summary, next_cursor, now_epoch_ms(), session_id, prior_cursor],
    ).map_err(|err| format!("Failed to save session summary: {err}"))?;
    Ok(affected == 1)
}

pub fn clear_session_summary_by_id(
    conn: &Connection,
    session_id: &str,
) -> Result<SessionSummaryInfo, String> {
    conn.execute(
        "UPDATE sessions
         SET summary = NULL, summarized_until_rowid = 0, summary_updated_at = NULL
         WHERE id = ?1",
        params![session_id],
    )
    .map_err(|err| format!("Failed to reset session summary: {}", err))?;

    get_session_summary(conn, session_id)
}

pub fn load_unsummarized_overflow_messages(
    conn: &Connection,
    session_id: &str,
    active_window_limit: usize,
) -> Result<(Vec<OverflowMessageRow>, i64), String> {
    let keep = active_window_limit.max(1) as i64;
    let cutoff_rowid: Option<i64> = conn
        .query_row(
            "SELECT MIN(rowid) FROM (
                SELECT rowid FROM messages
                WHERE session_id = ?1
                ORDER BY rowid DESC
                LIMIT ?2
             )",
            params![session_id, keep],
            |row| row.get(0),
        )
        .optional()
        .map_err(|err| format!("Failed to compute sliding window cutoff: {}", err))?
        .flatten();

    let Some(cutoff) = cutoff_rowid else {
        return Ok((Vec::new(), 0));
    };

    let active_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM messages WHERE session_id = ?1 AND rowid >= ?2",
            params![session_id, cutoff],
            |row| row.get(0),
        )
        .map_err(|err| format!("Failed to count active window messages: {}", err))?;

    if active_count < keep {
        return Ok((Vec::new(), 0));
    }

    let info = get_session_summary(conn, session_id)?;
    let mut stmt = conn
        .prepare(
            "SELECT rowid, role, content
             FROM messages
             WHERE session_id = ?1
               AND rowid < ?2
               AND rowid > ?3
             ORDER BY rowid ASC LIMIT 28",
        )
        .map_err(|err| format!("Failed to prepare overflow messages query: {}", err))?;

    let rows = stmt
        .query_map(params![session_id, cutoff, info.summarized_until_rowid], |row| {
            Ok(OverflowMessageRow {
                rowid: row.get(0)?,
                role: row.get(1)?,
                content: row.get(2)?,
            })
        })
        .map_err(|err| format!("Failed to query overflow messages: {}", err))?;

    let mut items = Vec::new();
    let mut max_rowid = info.summarized_until_rowid;
    for row in rows {
        let item = row.map_err(|err| format!("Failed to decode overflow message: {}", err))?;
        if item.rowid > max_rowid {
            max_rowid = item.rowid;
        }
        items.push(item);
    }

    Ok((items, max_rowid))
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

#[allow(clippy::too_many_arguments)]
pub fn insert_message(
    conn: &Connection,
    session_id: &str,
    role: &str,
    character_id: Option<&str>,
    content: &str,
    emotion: Option<&str>,
    sticker: Option<&str>,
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
        "INSERT INTO messages (id, session_id, role, character_id, content, emotion, sticker, reply_to_id, has_image, attachment_note, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            id,
            session_id,
            role,
            character_id,
            content,
            emotion,
            sticker,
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
        sticker: sticker.map(str::to_string),
        reply_to_id: effective_reply_id,
        reply_to_preview: validated_reply,
        has_image,
        attachment_note: attachment_note.map(str::to_string),
        created_at: now,
    })
}

pub fn insert_assistant_bubbles_batch(
    conn: &mut Connection,
    session_id: &str,
    character_id: Option<&str>,
    bubbles: &[String],
    emotion: Option<&str>,
    sticker: Option<&str>,
) -> Result<Vec<MessageRecord>, String> {
    if bubbles.is_empty() {
        return Ok(Vec::new());
    }

    let tx = conn
        .transaction()
        .map_err(|err| format!("Failed to start SQLite transaction: {}", err))?;

    let base_now = now_epoch_ms();
    let last_idx = bubbles.len().saturating_sub(1);
    let mut saved = Vec::with_capacity(bubbles.len());

    {
        let mut insert_stmt = tx
            .prepare(
                "INSERT INTO messages (id, session_id, role, character_id, content, emotion, sticker, reply_to_id, has_image, attachment_note, created_at)
                 VALUES (?1, ?2, 'assistant', ?3, ?4, ?5, ?6, NULL, 0, NULL, ?7)",
            )
            .map_err(|err| format!("Failed to prepare batch message insert: {}", err))?;

        for (idx, bubble) in bubbles.iter().enumerate() {
            let id = Uuid::new_v4().to_string();
            let created_at = base_now;
            let bubble_sticker = if idx == last_idx { sticker } else { None };

            insert_stmt
                .execute(params![
                    id,
                    session_id,
                    character_id,
                    bubble,
                    emotion,
                    bubble_sticker,
                    created_at
                ])
                .map_err(|err| format!("Failed to insert assistant bubble: {}", err))?;

            saved.push(MessageRecord {
                id,
                session_id: session_id.to_string(),
                role: "assistant".to_string(),
                character_id: character_id.map(str::to_string),
                content: bubble.clone(),
                emotion: emotion.map(str::to_string),
                sticker: bubble_sticker.map(str::to_string),
                reply_to_id: None,
                reply_to_preview: None,
                has_image: false,
                attachment_note: None,
                created_at,
            });
        }
    }

    let final_ts = base_now;
    tx.execute(
        "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
        params![final_ts, session_id],
    )
    .map_err(|err| format!("Failed to update session timestamp: {}", err))?;

    tx.commit()
        .map_err(|err| format!("Failed to commit assistant bubbles transaction: {}", err))?;

    Ok(saved)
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

fn read_memory(row: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryItem> {
    Ok(MemoryItem {
        id: row.get(0)?,
        category: row.get(1)?,
        content: row.get(2)?,
        importance: row.get::<_, i64>(3)?.clamp(1, 5) as u8,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

fn query_memories(
    conn: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<MemoryItem>, String> {
    (|| {
        let mut stmt = conn.prepare_cached(sql)?;
        let rows = stmt.query_map(params, read_memory)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })()
    .map_err(|err| format!("Failed to read memories: {err}"))
}

pub fn list_all_memories(conn: &Connection) -> Result<Vec<MemoryItem>, String> {
    query_memories(conn,
        "SELECT id, category, content, importance, created_at, updated_at
         FROM memories ORDER BY importance DESC, updated_at DESC, id", [])
}

pub fn get_memories_by_category(conn: &Connection, category: &str) -> Result<Vec<MemoryItem>, String> {
    query_memories(conn,
        "SELECT id, category, content, importance, created_at, updated_at
         FROM memories WHERE category = ?1 ORDER BY updated_at DESC, id",
        params![category])
}

pub(crate) fn memory_keywords(text: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "yang", "dan", "atau", "ini", "itu", "aku", "saya", "kamu", "dia", "clau", "claudia",
        "apa", "ada", "halo", "tolong", "ingat", "masih", "please", "remember", "dari", "untuk", "dengan", "pada", "tentang", "the", "and", "for",
        "with", "what", "about", "this", "that", "you", "are", "was", "have", "how", "can",
    ];
    let mut keywords = Vec::new();
    for word in text.split(|ch: char| !ch.is_alphanumeric()) {
        if word.len() < 2 || word.len() > 64 {
            continue;
        }
        let word = word.to_lowercase();
        if !STOP.contains(&word.as_str()) && !keywords.contains(&word) {
            keywords.push(word);
            if keywords.len() == 16 {
                break;
            }
        }
    }
    keywords
}

pub fn search_relevant_memories(
    conn: &Connection, query_text: &str, limit: usize,
) -> Result<Vec<MemoryItem>, String> {
    let tokens = memory_keywords(query_text);
    let limit = limit.min(32) as i64;
    if limit == 0 {
        return Ok(Vec::new());
    }
    if !tokens.is_empty() {
        let expression = tokens.iter().map(|word| format!(r#""{word}"*"#))
            .collect::<Vec<_>>().join(" OR ");
        let matches = query_memories(conn,
            "SELECT m.id, m.category, m.content, m.importance, m.created_at, m.updated_at
             FROM memories_fts JOIN memories m ON m.rowid = memories_fts.rowid
             WHERE memories_fts MATCH ?1
             ORDER BY bm25(memories_fts, 1.0, 0.15) - 0.22 * m.importance,
                      m.updated_at DESC, m.id LIMIT ?2",
            params![expression, limit])?;
        if !matches.is_empty() {
            return Ok(matches);
        }
    }
    // Single-character terms can still match literally. Empty/stop-word queries add no noise.
    let terms = if tokens.is_empty() {
        let literal = query_text.trim();
        if literal.chars().count() != 1 || !literal.chars().all(char::is_alphanumeric) {
            return Ok(Vec::new());
        }
        vec![literal.to_lowercase()]
    } else {
        tokens
    };
    let json = serde_json::json!(terms);
    query_memories(conn,
        "SELECT m.id, m.category, m.content, m.importance, m.created_at, m.updated_at
         FROM memories m JOIN json_each(?1) k ON
             (CASE WHEN length(k.value) = 1 THEN lower(m.content) = k.value
                   ELSE m.content LIKE '%' || k.value || '%' END)
         GROUP BY m.id
         ORDER BY COUNT(*) DESC, m.importance DESC, m.updated_at DESC, m.id LIMIT ?2",
        params![json.to_string(), limit])
}

pub fn update_memory_entry(
    conn: &Connection, original: &MemoryItem, content: &str, importance: u8,
) -> Result<MemoryItem, String> {
    update_memory(conn, &original.id, &original.category, content, importance)
}

pub fn insert_memory(
    conn: &Connection,
    category: &str,
    content: &str,
    importance: u8,
) -> Result<MemoryItem, String> {
    let id = Uuid::new_v4().to_string();
    let now = now_epoch_ms();
    let clamped_importance = importance.clamp(1, 5);

    conn.execute(
        "INSERT INTO memories (id, category, content, importance, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, category, content, clamped_importance as i64, now, now],
    )
    .map_err(|err| format!("Failed to insert memory: {}", err))?;

    Ok(MemoryItem {
        id,
        category: category.to_string(),
        content: content.to_string(),
        importance: clamped_importance,
        created_at: now,
        updated_at: now,
    })
}

pub fn update_memory(
    conn: &Connection,
    id: &str,
    category: &str,
    content: &str,
    importance: u8,
) -> Result<MemoryItem, String> {
    let now = now_epoch_ms();
    let clamped_importance = importance.clamp(1, 5);

    let affected = conn
        .execute(
            "UPDATE memories SET category = ?1, content = ?2, importance = ?3, updated_at = ?4 WHERE id = ?5",
            params![category, content, clamped_importance as i64, now, id],
        )
        .map_err(|err| format!("Failed to update memory: {}", err))?;

    if affected == 0 {
        return Err("Memory not found.".to_string());
    }

    conn.query_row(
        "SELECT id, category, content, importance, created_at, updated_at
         FROM memories
         WHERE id = ?1",
        params![id],
        |row| {
            let imp: i64 = row.get(3)?;
            Ok(MemoryItem {
                id: row.get(0)?,
                category: row.get(1)?,
                content: row.get(2)?,
                importance: imp.clamp(1, 5) as u8,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
            })
        },
    )
    .map_err(|err| format!("Failed to reload updated memory: {}", err))
}

pub fn delete_memory_by_id(conn: &Connection, id: &str) -> Result<(), String> {
    let affected = conn
        .execute("DELETE FROM memories WHERE id = ?1", params![id])
        .map_err(|err| format!("Failed to delete memory: {}", err))?;
    if affected == 0 {
        return Err("Memory not found.".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::run_migrations;

    #[test]
    fn failed_bubble_batch_leaves_no_partial_reply_and_recovers() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();
        let session = create_session(&conn, "Retry").unwrap();
        conn.execute_batch(
            "CREATE TRIGGER fail_bubble BEFORE INSERT ON messages
            WHEN NEW.content='fail' BEGIN SELECT RAISE(ABORT, 'test'); END;",
        )
        .unwrap();
        let result = insert_assistant_bubbles_batch(
            &mut conn,
            &session.id,
            None,
            &["partial".into(), "fail".into()],
            None,
            None,
        );
        assert!(result.is_err());
        assert!(
            load_recent_messages(&conn, &session.id, 10)
                .unwrap()
                .is_empty()
        );
        insert_assistant_bubbles_batch(&mut conn, &session.id, None, &["retry".into()], None, None)
            .unwrap();
        assert_eq!(
            load_recent_messages(&conn, &session.id, 10).unwrap().len(),
            1
        );
    }

    #[test]
    fn inserts_assistant_bubbles_in_single_transaction() {
        let mut conn = Connection::open_in_memory().expect("in-memory sqlite");
        run_migrations(&conn).expect("migrations");
        let session = create_session(&conn, "Batch Test").expect("session");

        let bubbles = vec![
            "Bubble pertama".to_string(),
            "Bubble kedua".to_string(),
            "Bubble ketiga".to_string(),
        ];

        let saved = insert_assistant_bubbles_batch(
            &mut conn,
            &session.id,
            Some("claudia"),
            &bubbles,
            Some("happy"),
            Some("cheer"),
        )
        .expect("batch insert should succeed");

        assert_eq!(saved.len(), 3);
        assert_eq!(saved[0].sticker, None);
        assert_eq!(saved[1].sticker, None);
        assert_eq!(saved[2].sticker.as_deref(), Some("cheer"));

        let loaded = load_recent_messages(&conn, &session.id, 10).expect("load");
        assert_eq!(loaded.len(), 3);
        assert_eq!(loaded[0].content, "Bubble pertama");
        assert_eq!(loaded[2].content, "Bubble ketiga");
    }

    #[test]
    fn searches_active_session_with_fts5_and_handles_special_chars() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        run_migrations(&conn).expect("migrations");
        let s1 = create_session(&conn, "Sesi Aktif").expect("s1");
        let s2 = create_session(&conn, "Sesi Lama").expect("s2");

        insert_message(
            &conn,
            &s2.id,
            "user",
            None,
            "borrow checker di sesi lama",
            None,
            None,
            None,
            false,
            None,
        )
        .expect("old msg");

        insert_message(
            &conn,
            &s1.id,
            "user",
            None,
            "error borrow-checker Rust di CachyOS",
            None,
            None,
            None,
            false,
            None,
        )
        .expect("active msg");

        let hits = search_messages_in_session(&conn, &s1.id, "borrow-checker", 10)
            .expect("search should succeed");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].session_id, s1.id);
        assert!(hits[0].content_snippet.contains("borrow-checker"));

        let empty_hits =
            search_messages_in_session(&conn, &s1.id, "\"unclosed *:", 10).expect("safe query");
        assert!(empty_hits.is_empty());
    }

    #[test]
    fn summary_backlog_starts_at_the_oldest_uncovered_row() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();
        let session = create_session(&conn, "Backlog").unwrap();
        for index in 1..=41 {
            insert_message(&conn, &session.id, "user", None, &index.to_string(), None, None, None, false, None).unwrap();
        }
        let (rows, cursor) = load_unsummarized_overflow_messages(&conn, &session.id, 1).unwrap();
        assert_eq!(rows.len(), 28);
        assert_eq!(rows.first().unwrap().content, "1");
        assert_eq!(rows.last().unwrap().content, "28");
        assert_eq!(rows.last().unwrap().rowid, cursor);
        assert!(save_session_summary(&conn, &session.id, "first batch", 0, cursor).unwrap());
        assert!(!save_session_summary(&conn, &session.id, "stale batch", 0, cursor + 1).unwrap());
        let (remaining, _) = load_unsummarized_overflow_messages(&conn, &session.id, 1).unwrap();
        assert_eq!(remaining.len(), 12);
        assert_eq!(remaining.first().unwrap().content, "29");
    }

    #[test]
    fn tracks_overflow_by_rowid_even_when_timestamps_match() {
        let mut conn = Connection::open_in_memory().expect("in-memory sqlite");
        run_migrations(&conn).expect("migrations");
        let s1 = create_session(&conn, "Overflow Test").expect("s1");

        // Insert 3 bubbles in one batch (adjacent rowids) and 2 more messages.
        insert_assistant_bubbles_batch(
            &mut conn,
            &s1.id,
            Some("claudia"),
            &[
                "Satu".to_string(),
                "Dua".to_string(),
                "Tiga".to_string(),
            ],
            Some("happy"),
            None,
        )
        .expect("batch");
        insert_message(&conn, &s1.id, "user", None, "Empat", None, None, None, false, None)
            .expect("m4");
        insert_message(&conn, &s1.id, "user", None, "Lima", None, None, None, false, None)
            .expect("m5");

        let (overflow, max_rowid) =
            load_unsummarized_overflow_messages(&conn, &s1.id, 2).expect("overflow");
        assert_eq!(overflow.len(), 3);
        assert_eq!(overflow[0].content, "Satu");
        assert_eq!(overflow[2].content, "Tiga");

        assert!(save_session_summary(&conn, &s1.id, "Ringkasan awal", 0, max_rowid).unwrap());
        assert_eq!(get_session_summary(&conn, &s1.id).unwrap().summarized_until_rowid, max_rowid);

        let (overflow_after, _) =
            load_unsummarized_overflow_messages(&conn, &s1.id, 2).expect("after summary");
        assert!(overflow_after.is_empty());

        let cleared = clear_session_summary_by_id(&conn, &s1.id).expect("clear");
        assert!(cleared.summary.is_none());
        assert_eq!(cleared.summarized_until_rowid, 0);
    }
}
