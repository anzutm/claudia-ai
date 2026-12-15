use serde::Deserialize;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

use crate::config::ConfigState;
use crate::db::queries::{get_active_session, list_all_memories, load_recent_messages};
use crate::db::DbState;
use crate::llm::{build_active_provider, LlmMessage, LlmRequest, MessageRole};
use crate::memory::upsert_or_deduplicate_memory;
use crate::profile::load_or_create_profile;
use crate::resource_guard::ResourceGuardState;

const LOCAL_OLLAMA_IDLE_SECS: i64 = 30;
const IDLE_POLL_INTERVAL_SECS: u64 = 5;
const MAX_IDLE_WAIT_SECS: u64 = 180;

pub struct MemoryExtractionState {
    user_message_count: AtomicUsize,
    last_chat_activity_ms: AtomicI64,
    extraction_running: AtomicBool,
}

impl Default for MemoryExtractionState {
    fn default() -> Self {
        Self {
            user_message_count: AtomicUsize::new(0),
            last_chat_activity_ms: AtomicI64::new(0),
            extraction_running: AtomicBool::new(false),
        }
    }
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

struct ExtractionRunningGuard<'a>(&'a MemoryExtractionState);

impl<'a> Drop for ExtractionRunningGuard<'a> {
    fn drop(&mut self) {
        self.0.extraction_running.store(false, Ordering::SeqCst);
    }
}

impl MemoryExtractionState {
    pub fn mark_chat_activity(&self) {
        self.last_chat_activity_ms
            .store(now_epoch_ms(), Ordering::Relaxed);
    }

    pub fn is_idle_for(&self, min_idle_ms: i64) -> bool {
        let last = self.last_chat_activity_ms.load(Ordering::Relaxed);
        if last <= 0 {
            return true;
        }
        now_epoch_ms().saturating_sub(last) >= min_idle_ms
    }

    pub fn record_user_message_and_check(&self, every_n: usize) -> bool {
        self.mark_chat_activity();
        let interval = every_n.max(1);
        let count = self.user_message_count.fetch_add(1, Ordering::Relaxed) + 1;
        count % interval == 0
    }

    fn try_acquire(&self) -> Option<ExtractionRunningGuard<'_>> {
        if self
            .extraction_running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            Some(ExtractionRunningGuard(self))
        } else {
            None
        }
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

    if cfg.resource_guard.pause_background_llm
        && app
            .try_state::<ResourceGuardState>()
            .map(|s| s.is_active())
            .unwrap_or(false)
    {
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

pub fn spawn_background_memory_extraction(app: AppHandle, is_local_ollama: bool) {
    tauri::async_runtime::spawn(async move {
        if is_local_ollama {
            let min_idle_ms = LOCAL_OLLAMA_IDLE_SECS * 1000;
            let max_loops = MAX_IDLE_WAIT_SECS / IDLE_POLL_INTERVAL_SECS;
            for _ in 0..max_loops {
                tokio::time::sleep(Duration::from_secs(IDLE_POLL_INTERVAL_SECS)).await;
                let Some(state) = app.try_state::<MemoryExtractionState>() else {
                    return;
                };
                if state.is_idle_for(min_idle_ms) {
                    break;
                }
            }
        }

        if let (Some(cfg_state), Some(guard_state)) = (
            app.try_state::<ConfigState>(),
            app.try_state::<ResourceGuardState>(),
        ) {
            if cfg_state
                .snapshot()
                .map(|c| c.resource_guard.pause_background_llm)
                .unwrap_or(true)
                && guard_state.is_active()
            {
                return;
            }
        }

        let Some(state) = app.try_state::<MemoryExtractionState>() else {
            return;
        };
        let Some(_guard) = state.try_acquire() else {
            return;
        };

        if let Err(err) = extract_memories_from_recent_chat(&app, 14).await {
            eprintln!("[claudia][memory] background extraction skipped: {}", err);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_extraction_idle_guard_respects_30s_cooldown_and_single_flight() {
        let state = MemoryExtractionState::default();
        assert!(state.is_idle_for(30_000));

        let should_run = state.record_user_message_and_check(1);
        assert!(should_run);
        assert!(!state.is_idle_for(30_000));

        let g1 = state.try_acquire();
        assert!(g1.is_some());
        assert!(state.try_acquire().is_none());
        drop(g1);
        assert!(state.try_acquire().is_some());
    }
}
