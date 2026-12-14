pub mod extractor;

use rusqlite::Connection;
use std::collections::HashSet;

use crate::db::queries::{insert_memory, list_all_memories, update_memory, MemoryItem};

pub fn normalize_memory_category(raw: &str) -> Result<&'static str, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "preference" => Ok("preference"),
        "project" => Ok("project"),
        "habit" => Ok("habit"),
        "personal" => Ok("personal"),
        other => Err(format!(
            "Kategori memori '{}' tidak valid (gunakan: preference, project, habit, personal).",
            other
        )),
    }
}

fn tokenize_keywords(text: &str) -> HashSet<String> {
    text.to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|tok| tok.len() >= 3)
        .map(str::to_string)
        .collect()
}

fn jaccard_similarity(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let intersection = a.intersection(b).count() as f64;
    let union = a.union(b).count() as f64;
    if union == 0.0 {
        0.0
    } else {
        intersection / union
    }
}

pub fn select_relevant_memories(
    memories: &[MemoryItem],
    query_text: &str,
    max_items: usize,
) -> Vec<MemoryItem> {
    if memories.is_empty() || max_items == 0 {
        return Vec::new();
    }

    let query_tokens = tokenize_keywords(query_text);

    let mut scored: Vec<(i64, usize)> = memories
        .iter()
        .enumerate()
        .map(|(idx, item)| {
            let item_tokens = tokenize_keywords(&item.content);
            let overlap = query_tokens.intersection(&item_tokens).count() as i64;
            let score = (overlap * 10) + ((item.importance as i64) * 2);
            (score, idx)
        })
        .collect();

    scored.sort_by(|a, b| {
        b.0.cmp(&a.0).then_with(|| {
            memories[b.1]
                .updated_at
                .cmp(&memories[a.1].updated_at)
        })
    });

    scored
        .into_iter()
        .take(max_items)
        .map(|(_, idx)| memories[idx].clone())
        .collect()
}

pub fn format_memories_for_prompt(memories: &[MemoryItem]) -> Option<String> {
    if memories.is_empty() {
        return None;
    }

    let lines: Vec<String> = memories
        .iter()
        .map(|m| format!("- [{}] {}", m.category, m.content))
        .collect();

    Some(format!(
        "Memori Jangka Panjang tentang Anzu (gunakan secara alami bila relevan, jangan diulang kaku):\n{}",
        lines.join("\n")
    ))
}

pub fn upsert_or_deduplicate_memory(
    conn: &Connection,
    raw_category: &str,
    raw_content: &str,
    importance: u8,
) -> Result<MemoryItem, String> {
    let category = normalize_memory_category(raw_category)?;
    let content = raw_content.trim();
    if content.is_empty() {
        return Err("Isi memori tidak boleh kosong.".to_string());
    }

    let normalized_new = content.to_ascii_lowercase();
    let new_tokens = tokenize_keywords(content);
    let existing = list_all_memories(conn)?;

    for item in existing {
        if item.category != category {
            continue;
        }
        let normalized_old = item.content.trim().to_ascii_lowercase();
        let old_tokens = tokenize_keywords(&item.content);
        let is_substring =
            normalized_old == normalized_new
                || normalized_old.contains(&normalized_new)
                || normalized_new.contains(&normalized_old);

        if is_substring || jaccard_similarity(&old_tokens, &new_tokens) >= 0.65 {
            let next_importance = item.importance.max(importance.clamp(1, 5));
            let next_content = if content.chars().count() >= item.content.chars().count() {
                content
            } else {
                &item.content
            };
            return update_memory(conn, &item.id, next_content, next_importance);
        }
    }

    insert_memory(conn, category, content, importance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::queries::delete_memory_by_id;
    use crate::db::run_migrations;

    #[test]
    fn crud_and_deduplication_work_on_memories_table() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        run_migrations(&conn).expect("migrations");

        let first = upsert_or_deduplicate_memory(
            &conn,
            "project",
            "Sedang mengembangkan aplikasi desktop Claudia pakai Tauri dan Rust",
            3,
        )
        .expect("insert first memory");

        let dup = upsert_or_deduplicate_memory(
            &conn,
            "project",
            "Sedang mengembangkan aplikasi desktop Claudia pakai Tauri dan Rust di Linux",
            5,
        )
        .expect("deduplicate similar memory");

        assert_eq!(first.id, dup.id);
        assert_eq!(dup.importance, 5);
        assert!(dup.content.contains("Linux"));

        let all = list_all_memories(&conn).expect("list memories");
        assert_eq!(all.len(), 1);

        delete_memory_by_id(&conn, &dup.id).expect("delete memory");
        assert!(list_all_memories(&conn).expect("empty after delete").is_empty());
    }

    #[test]
    fn selects_relevant_memories_by_keyword_overlap_and_importance() {
        let items = vec![
            MemoryItem {
                id: "1".to_string(),
                category: "preference".to_string(),
                content: "Suka minum kopi hitam di pagi hari".to_string(),
                importance: 4,
                created_at: 10,
                updated_at: 10,
            },
            MemoryItem {
                id: "2".to_string(),
                category: "project".to_string(),
                content: "Membangun proyek Claudia dengan Rust Tauri dan SQLite".to_string(),
                importance: 3,
                created_at: 20,
                updated_at: 20,
            },
            MemoryItem {
                id: "3".to_string(),
                category: "habit".to_string(),
                content: "Sering begadang saat weekend".to_string(),
                importance: 2,
                created_at: 30,
                updated_at: 30,
            },
        ];

        let selected = select_relevant_memories(&items, "error sqlite rust di claudia", 2);
        assert_eq!(selected.len(), 2);
        assert_eq!(selected[0].id, "2");
    }
}
