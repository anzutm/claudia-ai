use serde::Deserialize;
use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::{AppHandle, Manager};

use crate::config::ConfigState;
use crate::db::queries::{get_active_session, list_all_memories, load_recent_messages};
use crate::db::DbState;
use crate::llm::{build_active_provider, LlmMessage, LlmRequest, MessageRole};
use crate::memory::upsert_or_deduplicate_memory;
use crate::profile::load_or_create_profile;

pub struct MemoryExtractionState(AtomicUsize);

impl Default for MemoryExtractionState {
    fn default() -> Self {
        Self(AtomicUsize::new(0))
    }
}

impl MemoryExtractionState {
    pub fn record_user_message_and_check(&self, every_n: usize) -> bool {
        let interval = every_n.max(1);
        let count = self.0.fetch_add(1, Ordering::Relaxed) + 1;
        count % interval == 0
    }
}

#[derive(Debug, Deserialize)]
struct ExtractedMemoryEntry {
    category: Option<String>,
    content: Option<String>,
    importance: Option<u8>,
}

#[derive(Debug, Deserialize)]
struct ExtractionResponse {
    memories: Option<Vec<ExtractedMemoryEntry>>,
}

fn strip_fence(raw: &str) -> String {
    let trimmed = raw.trim();
    if !trimmed.starts_with("```") {
        return trimmed.to_string();
    }
    let mut lines = trimmed.lines();
    let _ = lines.next();
    let mut collected: Vec<&str> = lines.collect();
    if let Some(last) = collected.last() {
        if last.trim() == "```" {
            collected.pop();
        }
    }
    collected.join("\n").trim().to_string()
}

fn parse_extracted_memories(raw: &str) -> Vec<ExtractedMemoryEntry> {
    let cleaned = strip_fence(raw);
    if let Ok(parsed) = serde_json::from_str::<ExtractionResponse>(&cleaned) {
        return parsed.memories.unwrap_or_default();
    }
    if let (Some(start), Some(end)) = (cleaned.find('{'), cleaned.rfind('}')) {
        if end > start {
            if let Ok(parsed) = serde_json::from_str::<ExtractionResponse>(&cleaned[start..=end]) {
                return parsed.memories.unwrap_or_default();
            }
        }
    }
    Vec::new()
}

pub async fn extract_memories_from_recent_chat(
    app: &AppHandle,
    recent_limit: usize,
) -> Result<usize, String> {
    let cfg = app
        .try_state::<ConfigState>()
        .ok_or_else(|| "Config state tidak tersedia.".to_string())?
        .snapshot()?;

    if !cfg.memory.enabled {
        return Ok(0);
    }

    let db_state = app
        .try_state::<DbState>()
        .ok_or_else(|| "Database state tidak tersedia.".to_string())?;

    let profile = load_or_create_profile();

    let (transcript, existing_summary) = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let session = get_active_session(&conn)?;
        let msgs = load_recent_messages(&conn, &session.id, recent_limit)?;
        if msgs.is_empty() {
            return Ok(0);
        }

        let transcript_lines: Vec<String> = msgs
            .into_iter()
            .map(|m| {
                let who = if m.role == "user" { "Anzu" } else { "Claudia" };
                format!("{}: {}", who, m.content)
            })
            .collect();

        let existing = list_all_memories(&conn)?
            .into_iter()
            .take(20)
            .map(|m| format!("- [{}] {}", m.category, m.content))
            .collect::<Vec<_>>()
            .join("\n");

        (transcript_lines.join("\n"), existing)
    };

    let provider = build_active_provider(&cfg).map_err(|err| err.to_user_message())?;

    let system_prompt = format!(
        r#"Tugasmu hanya mengekstrak 0 sampai 3 fakta jangka panjang baru tentang pengguna ({call_name}) dari potongan obrolan.
Abaikan basa-basi sesaat ("hi", "ok", "skip lagu"). Jangan mengulang fakta yang sudah ada di bio profil atau memori eksisting.
Balas HANYA dalam JSON valid:
{{"memories":[{{"category":"preference|project|habit|personal","content":"kalimat ringkas","importance":1..5}}]}}
Jika tidak ada fakta jangka panjang baru, balas {{"memories":[]}}.

Bio Profil Dasar:
{bio}

Memori Tersimpan Saat Ini:
{existing}"#,
        call_name = profile.call_name,
        bio = profile.bio,
        existing = if existing_summary.is_empty() {
            "(belum ada)".to_string()
        } else {
            existing_summary
        }
    );

    let request = LlmRequest {
        system_prompt,
        messages: vec![LlmMessage {
            role: MessageRole::User,
            content: format!("Potongan obrolan terbaru:\n{}", transcript),
            reply_to_snippet: None,
            extra_context: None,
            image: None,
        }],
        temperature: 0.2,
    };

    let raw_reply = provider
        .generate_raw_text(&request)
        .await
        .map_err(|err| err.to_user_message())?;

    let entries = parse_extracted_memories(&raw_reply);
    if entries.is_empty() {
        return Ok(0);
    }

    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;

    let mut saved_count = 0usize;
    for entry in entries.into_iter().take(3) {
        let Some(cat) = entry.category else {
            continue;
        };
        let Some(content) = entry.content else {
            continue;
        };
        let importance = entry.importance.unwrap_or(3).clamp(1, 5);
        if upsert_or_deduplicate_memory(&conn, &cat, &content, importance).is_ok() {
            saved_count += 1;
        }
    }

    Ok(saved_count)
}

pub fn spawn_background_memory_extraction(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        if let Err(err) = extract_memories_from_recent_chat(&app, 14).await {
            eprintln!("[claudia][memory] background extraction skipped: {}", err);
        }
    });
}
