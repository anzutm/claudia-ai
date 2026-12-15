use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

use crate::config::ConfigState;
use crate::db::queries::{
    get_active_session, get_session_summary, load_unsummarized_overflow_messages,
    save_session_summary, OverflowMessageRow,
};
use crate::db::DbState;
use crate::llm::{build_active_provider, LlmMessage, LlmRequest, MessageRole};
use crate::memory::extractor::MemoryExtractionState;
use crate::profile::load_or_create_profile;
use crate::resource_guard::ResourceGuardState;

const FAILURE_COOLDOWN_MS: i64 = 8 * 60 * 1000;
const LOCAL_OLLAMA_IDLE_SECS: i64 = 35;
const IDLE_POLL_INTERVAL_SECS: u64 = 5;
const MAX_IDLE_WAIT_SECS: u64 = 240;
const MAX_LINE_CHARS: usize = 280;
const MAX_LINES_PER_BATCH: usize = 28;

#[derive(Default)]
pub struct SummarizationState {
    running: AtomicBool,
    last_failure_ms: AtomicI64,
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

struct SummarizationRunningGuard<'a>(&'a SummarizationState);

impl<'a> Drop for SummarizationRunningGuard<'a> {
    fn drop(&mut self) {
        self.0.running.store(false, Ordering::SeqCst);
    }
}

impl SummarizationState {
    pub fn is_in_failure_cooldown_at(&self, now_ms: i64) -> bool {
        let last_fail = self.last_failure_ms.load(Ordering::Relaxed);
        if last_fail <= 0 {
            return false;
        }
        now_ms.saturating_sub(last_fail) < FAILURE_COOLDOWN_MS
    }

    pub fn is_in_failure_cooldown(&self) -> bool {
        self.is_in_failure_cooldown_at(now_epoch_ms())
    }

    pub fn record_failure_at(&self, now_ms: i64) {
        self.last_failure_ms.store(now_ms, Ordering::Relaxed);
    }

    pub fn record_failure(&self) {
        self.record_failure_at(now_epoch_ms());
    }

    pub fn clear_failure(&self) {
        self.last_failure_ms.store(0, Ordering::Relaxed);
    }

    fn try_acquire(&self) -> Option<SummarizationRunningGuard<'_>> {
        if self
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            Some(SummarizationRunningGuard(self))
        } else {
            None
        }
    }
}

pub fn clip_text(raw: &str, max_chars: usize) -> String {
    let limit = max_chars.max(1);
    let compact = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = compact.chars();
    let head: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        format!("{}…", head)
    } else {
        head
    }
}

fn clean_summary_output(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    let stripped = if trimmed.starts_with("```") {
        let mut lines = trimmed.lines();
        let _ = lines.next();
        let mut collected: Vec<&str> = lines.collect();
        if let Some(last) = collected.last() {
            if last.trim() == "```" {
                collected.pop();
            }
        }
        collected.join("\n").trim().to_string()
    } else {
        trimmed.to_string()
    };

    let mut chars = stripped.chars();
    let bounded: String = chars.by_ref().take(max_chars.max(100)).collect();
    bounded.trim().to_string()
}

fn format_overflow_transcript(rows: &[OverflowMessageRow], call_name: &str) -> String {
    let slice = if rows.len() > MAX_LINES_PER_BATCH {
        &rows[rows.len() - MAX_LINES_PER_BATCH..]
    } else {
        rows
    };

    slice
        .iter()
        .map(|row| {
            let who = if row.role == "user" {
                call_name
            } else {
                "Claudia"
            };
            format!("{}: {}", who, clip_text(&row.content, MAX_LINE_CHARS))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub async fn run_rolling_summarization(
    app: &AppHandle,
    active_window_limit: usize,
) -> Result<bool, String> {
    let cfg = app
        .try_state::<ConfigState>()
        .ok_or_else(|| "Config state tidak tersedia.".to_string())?
        .snapshot()?;

    if !cfg.memory.enabled || !cfg.memory.enable_rolling_summary {
        return Ok(false);
    }

    if cfg.resource_guard.pause_background_llm
        && app
            .try_state::<ResourceGuardState>()
            .map(|s| s.is_active())
            .unwrap_or(false)
    {
        return Ok(false);
    }

    let db_state = app
        .try_state::<DbState>()
        .ok_or_else(|| "Database state tidak tersedia.".to_string())?;
    let profile = load_or_create_profile();
    let call_name = if profile.call_name.trim().is_empty() {
        "Anzu"
    } else {
        profile.call_name.trim()
    };

    let threshold = cfg.memory.summarize_every_n_overflow_messages.max(6);
    let max_chars = cfg.memory.max_summary_chars.clamp(400, 2000);

    let (session_id, previous_summary, overflow_rows, target_rowid) = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let session = get_active_session(&conn)?;
        let summary_info = get_session_summary(&conn, &session.id)?;
        let (overflow, max_rowid) =
            load_unsummarized_overflow_messages(&conn, &session.id, active_window_limit)?;
        (session.id, summary_info.summary, overflow, max_rowid)
    };

    if overflow_rows.len() < threshold || target_rowid <= 0 {
        return Ok(false);
    }

    let transcript = format_overflow_transcript(&overflow_rows, call_name);
    let prev_block = previous_summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("(belum ada ringkasan sebelumnya)");

    let provider = build_active_provider(&cfg).map_err(|err| err.to_user_message())?;

    let system_prompt = format!(
        "Tugasmu membuat ringkasan berjalan (rolling summary) yang sangat padat dari percakapan antara {call_name} dan Claudia.\n\
        Tulis dalam Bahasa Indonesia naratif ringkas maksimal 150-200 kata (<= {max_chars} karakter), berisi topik utama, keputusan/kode penting, dan konteks yang masih berjalan.\n\
        Gabungkan ringkasan sebelumnya dengan pesan lama terbaru secara berkesinambungan. Balas HANYA teks ringkasan polos tanpa JSON atau markdown heading.",
        call_name = call_name,
        max_chars = max_chars
    );

    let request = LlmRequest {
        system_prompt,
        messages: vec![LlmMessage {
            role: MessageRole::User,
            content: format!(
                "Ringkasan Sebelumnya:\n{}\n\nPesan Lama yang Keluar dari Jendela Aktif:\n{}",
                prev_block, transcript
            ),
            reply_to_snippet: None,
            extra_context: None,
            image: None,
        }],
        temperature: 0.25,
    };

    let raw_summary = provider
        .generate_raw_text(&request)
        .await
        .map_err(|err| err.to_user_message())?;

    let clean = clean_summary_output(&raw_summary, max_chars);
    if clean.is_empty() {
        return Err("Hasil ringkasan kosong.".to_string());
    }

    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    save_session_summary(&conn, &session_id, &clean, target_rowid)?;

    Ok(true)
}

pub fn spawn_background_rolling_summary_if_needed(
    app: AppHandle,
    active_window_limit: usize,
    is_local_ollama: bool,
) {
    let Some(sum_state) = app.try_state::<SummarizationState>() else {
        return;
    };
    if sum_state.is_in_failure_cooldown() {
        return;
    }

    let should_spawn = {
        let Some(cfg_state) = app.try_state::<ConfigState>() else {
            return;
        };
        let Ok(cfg) = cfg_state.snapshot() else {
            return;
        };
        if !cfg.memory.enabled || !cfg.memory.enable_rolling_summary {
            return;
        }
        if cfg.resource_guard.pause_background_llm
            && app
                .try_state::<ResourceGuardState>()
                .map(|s| s.is_active())
                .unwrap_or(false)
        {
            return;
        }
        let threshold = cfg.memory.summarize_every_n_overflow_messages.max(6);
        let Some(db_state) = app.try_state::<DbState>() else {
            return;
        };
        let Ok(conn) = db_state.0.lock() else {
            return;
        };
        let Ok(session) = get_active_session(&conn) else {
            return;
        };
        let Ok((overflow, _)) =
            load_unsummarized_overflow_messages(&conn, &session.id, active_window_limit)
        else {
            return;
        };
        overflow.len() >= threshold
    };

    if !should_spawn {
        return;
    }

    tauri::async_runtime::spawn(async move {
        if is_local_ollama {
            let min_idle_ms = LOCAL_OLLAMA_IDLE_SECS * 1000;
            let max_loops = MAX_IDLE_WAIT_SECS / IDLE_POLL_INTERVAL_SECS;
            for _ in 0..max_loops {
                tokio::time::sleep(Duration::from_secs(IDLE_POLL_INTERVAL_SECS)).await;
                let Some(ext_state) = app.try_state::<MemoryExtractionState>() else {
                    return;
                };
                if ext_state.is_idle_for(min_idle_ms) {
                    break;
                }
            }
        }

        let Some(sum_state) = app.try_state::<SummarizationState>() else {
            return;
        };
        if sum_state.is_in_failure_cooldown() {
            return;
        }
        let Some(_guard) = sum_state.try_acquire() else {
            return;
        };

        match run_rolling_summarization(&app, active_window_limit).await {
            Ok(_) => sum_state.clear_failure(),
            Err(err) => {
                sum_state.record_failure();
                eprintln!(
                    "[claudia][summary] background summarization skipped (8m cooldown): {}",
                    err
                );
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_cooldown_blocks_immediate_retries_and_expires_after_window() {
        let state = SummarizationState::default();
        assert!(!state.is_in_failure_cooldown_at(1_000_000));

        state.record_failure_at(1_000_000);
        assert!(state.is_in_failure_cooldown_at(1_000_000 + 60_000));
        assert!(!state.is_in_failure_cooldown_at(1_000_000 + FAILURE_COOLDOWN_MS + 1));

        state.clear_failure();
        assert!(!state.is_in_failure_cooldown_at(1_000_000 + 60_000));
    }

    #[test]
    fn summary_output_respects_max_chars_and_strips_fences() {
        let fenced = format!("```text\n{}\n```", "A".repeat(1500));
        let cleaned = clean_summary_output(&fenced, 1200);
        assert_eq!(cleaned.chars().count(), 1200);
        assert!(!cleaned.contains("```"));
    }
}
