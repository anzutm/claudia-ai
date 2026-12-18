use tauri::{AppHandle, Manager};

use crate::config::ConfigState;
use crate::db::DbState;
use crate::db::queries::{
    OverflowMessageRow, get_active_session, get_session_summary,
    load_unsummarized_overflow_messages, save_session_summary,
};
use crate::llm::{LlmMessage, LlmRequest, MessageRole, build_active_provider};
use crate::profile::load_or_create_profile;

const MAX_LINE_CHARS: usize = 280;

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
        if let Some(last) = collected.last()
            && last.trim() == "```"
        {
            collected.pop();
        }
        collected.join("\n").trim().to_string()
    } else {
        trimmed.to_string()
    };

    let mut chars = stripped.chars();
    let bounded: String = chars.by_ref().take(max_chars.max(100)).collect();
    bounded.trim().to_string()
}

fn format_overflow_transcript(
    rows: &[OverflowMessageRow],
    call_name: &str,
    max_bytes: usize,
) -> (String, Option<i64>) {
    let mut transcript = String::new();
    let mut last_row = None;
    for row in rows {
        let who = if row.role == "user" { call_name } else { "Claudia" };
        let line = format!("{who}: {}", clip_text(&row.content, MAX_LINE_CHARS));
        if transcript.len() + line.len() + 1 > max_bytes { break; }
        transcript.push_str(&line);
        transcript.push('\n');
        last_row = Some(row.rowid);
    }
    (transcript, last_row)
}

pub async fn run_rolling_summarization(
    app: &AppHandle,
    active_window_limit: usize,
    cfg: crate::config::AppConfig,
) -> Result<bool, String> {
    if !cfg.memory.enabled || !cfg.memory.enable_rolling_summary {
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

    let max_chars = cfg.memory.max_summary_chars.clamp(400, 2000);

    let (session_id, previous_summary, prior_cursor, overflow_rows, target_rowid) = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let session = get_active_session(&conn)?;
        let summary_info = get_session_summary(&conn, &session.id)?;
        let (overflow, max_rowid) =
            load_unsummarized_overflow_messages(&conn, &session.id, active_window_limit)?;
        (session.id, summary_info.summary, summary_info.summarized_until_rowid, overflow, max_rowid)
    };

    if overflow_rows.is_empty() || target_rowid <= 0 {
        return Ok(false);
    }

    let prev_block = previous_summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("(belum ada ringkasan sebelumnya)");

    let is_local = cfg.llm.provider == "openai_compat"
        && crate::llm::ollama_manager::is_local_ollama_url(&cfg.openai_compat.base_url);
    let transcript_budget = if is_local {
        // Reserve output, framing, instructions, and the previous summary.
        (cfg.openai_compat.local_context_tokens().saturating_sub(900) * 3)
            .saturating_sub(prev_block.len())
    } else { 12_000 };
    let (transcript, covered_until) = format_overflow_transcript(&overflow_rows, call_name, transcript_budget);
    let Some(covered_until) = covered_until else { return Ok(false); };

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
    let current = app.state::<ConfigState>().snapshot()?;
    if !current.memory.enabled || !current.memory.enable_rolling_summary
        || get_active_session(&conn)?.id != session_id {
        return Ok(false);
    }
    save_session_summary(&conn, &session_id, &clean, prior_cursor, covered_until)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_budget_advances_only_through_the_formatted_prefix() {
        let rows = vec![
            OverflowMessageRow { rowid: 4, role: "user".into(), content: "first".into() },
            OverflowMessageRow { rowid: 5, role: "user".into(), content: "second".into() },
        ];
        let (transcript, cursor) = format_overflow_transcript(&rows, "User", 12);
        assert_eq!(transcript, "User: first\n");
        assert_eq!(cursor, Some(4));
    }

    #[test]
    fn summary_output_respects_max_chars_and_strips_fences() {
        let fenced = format!("```text\n{}\n```", "A".repeat(1500));
        let cleaned = clean_summary_output(&fenced, 1200);
        assert_eq!(cleaned.chars().count(), 1200);
        assert!(!cleaned.contains("```"));
    }
}
