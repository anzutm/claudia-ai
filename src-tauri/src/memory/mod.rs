pub mod extractor;
pub mod summarizer;

use rusqlite::Connection;
use std::collections::{HashMap, HashSet};

use crate::db::queries::{
    delete_memory_by_id, get_memories_by_category, insert_memory,
    list_all_memories, memory_keywords, search_relevant_memories, update_memory,
    update_memory_entry, MemoryItem,
};

pub fn normalize_memory_category(raw: &str) -> Result<&'static str, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "preference" => Ok("preference"),
        "project" => Ok("project"),
        "habit" => Ok("habit"),
        "personal" => Ok("personal"),
        _ => Err("Invalid memory category. Use preference, project, habit, or personal.".into()),
    }
}

pub(crate) const MAX_PROMPT_MEMORIES: usize = 6;
pub(crate) const MAX_FACT_BYTES: usize = 160;

pub(crate) fn compact_fact(text: &str) -> String {
    let mut result = String::new();
    for word in text.split_whitespace() {
        let word: String = word.chars().filter(|ch| !ch.is_control()).collect();
        if word.is_empty() {
            continue;
        }
        if result.len() + word.len() + 1 > MAX_FACT_BYTES {
            if result.is_empty() {
                result.extend(
                    word.char_indices()
                        .take_while(|(i, ch)| i + ch.len_utf8() <= MAX_FACT_BYTES - 3)
                        .map(|(_, ch)| ch),
                );
            }
            result.push('…');
            break;
        }
        if !result.is_empty() {
            result.push(' ');
        }
        result.push_str(&word);
    }
    result
}

pub fn resolve_memory_aliases(query: &str, aliases: &std::collections::BTreeMap<String, String>) -> String {
    let words = |text: &str| {
        text.split(|ch: char| !ch.is_alphanumeric()).filter(|word| !word.is_empty())
            .map(str::to_lowercase).collect::<Vec<_>>()
    };
    let mut terms = words(query);
    let mut rules = aliases.iter().take(32).filter_map(|(alias, canonical)| {
        let key = words(alias);
        let value = words(canonical);
        (!key.is_empty() && !value.is_empty() && value.len() <= 6).then_some((key, value))
    }).collect::<Vec<_>>();
    rules.sort_by_key(|(key, _)| std::cmp::Reverse(key.len()));
    let mut index = 0;
    while index < terms.len() {
        if let Some((key, value)) = rules.iter().find(|(key, _)| terms[index..].starts_with(key)) {
            terms.splice(index..index + key.len(), value.iter().cloned());
            index += value.len();
        } else {
            index += 1;
        }
    }
    terms.join(" ")
}

pub fn select_relevant_memories(
    conn: &Connection,
    query: &str,
    limit: usize,
) -> Result<Vec<MemoryItem>, String> {
    let limit = limit.min(MAX_PROMPT_MEMORIES);
    let mut selected = Vec::new();
    let mut seen = HashSet::new();
    let scoped = query.replace(" dan ", ";").replace(" and ", ";");
    for clause in scoped.split([';', '?']).take(4) {
        for item in rank_memories_for_clause(conn, clause, limit)? {
            if seen.insert(normalized(&item.content)) {
                selected.push(item);
                if selected.len() == limit { return Ok(selected); }
            }
        }
    }
    Ok(selected)
}

fn rank_memories_for_clause(
    conn: &Connection,
    query: &str,
    limit: usize,
) -> Result<Vec<MemoryItem>, String> {
    let limit = limit.min(MAX_PROMPT_MEMORIES);
    let query_words = memory_keywords(query);
    if limit == 0 || query_words.is_empty() {
        return Ok(Vec::new());
    }

    let mut ranked: Vec<_> = search_relevant_memories(conn, query, 32)?
        .into_iter()
        .filter_map(|item| {
            let words = memory_keywords(&item.content);
            let shared = query_words.iter().filter(|word| words.contains(word)).count();
            (shared > 0).then_some((shared, item))
        })
        .collect();
    // Preserve FTS ordering on ties and exclude weaker matches, such as a
    // shorter project name that shares only part of a more specific name.
    ranked.sort_by_key(|(shared, _)| std::cmp::Reverse(*shared));
    let minimum_matches = ranked.first().map_or(1, |(shared, _)| *shared);
    let mut seen = HashSet::new();
    Ok(ranked
        .into_iter()
        .take_while(|(shared, _)| *shared >= minimum_matches)
        .filter_map(|(_, item)| seen.insert(normalized(&item.content)).then_some(item))
        .take(limit)
        .collect())
}

pub fn format_memories_for_prompt(memories: &[MemoryItem]) -> Option<String> {
    let mut lines = vec!["[Memori Relevan]".to_owned()];
    let mut bytes = 0;
    for memory in memories.iter().take(MAX_PROMPT_MEMORIES) {
        let fact = compact_fact(&memory.content);
        if fact.is_empty() {
            continue;
        }
        let line = format!("- [{}] {}", memory.category, fact);
        if bytes + line.len() + 1 > 720 {
            continue;
        }
        bytes += line.len() + 1;
        lines.push(line);
    }
    (lines.len() > 1).then(|| lines.join("\n"))
}

fn normalized(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn memory_key(item: &MemoryItem) -> (String, String) {
    (item.category.clone(), normalized(&item.content))
}

/// Lexical overlap nominates candidates. Only exact matches can skip classification.
pub(crate) fn overlapping_memories(
    conn: &Connection,
    category: &str,
    content: &str,
) -> Result<Vec<MemoryItem>, String> {
    let key = normalized(content);
    let new_tokens: HashSet<_> = memory_keywords(content).into_iter().collect();
    let mut hits = Vec::new();
    for old in get_memories_by_category(conn, category)? {
        if normalized(&old.content) == key {
            return Ok(vec![old]);
        }
        let old_tokens: HashSet<_> = memory_keywords(&old.content).into_iter().collect();
        let shared = new_tokens.intersection(&old_tokens).count();
        let longest = new_tokens.len().max(old_tokens.len());
        if shared >= 2 || (shared == 1 && longest <= 4) {
            hits.push((
                shared * 100 / (old_tokens.len() + new_tokens.len() - shared),
                old,
            ));
        }
    }
    hits.sort_by(|(a, _), (b, _)| b.cmp(a));
    Ok(hits.into_iter().take(4).map(|(_, item)| item).collect())
}

pub(crate) fn same_fact(a: &str, b: &str) -> bool {
    normalized(a) == normalized(b)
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
        return Err("Memory content cannot be empty.".into());
    }
    if let Some(old) = get_memories_by_category(conn, category)?
        .into_iter()
        .find(|item| same_fact(&item.content, content))
    {
        if old.importance >= importance.clamp(1, 5) {
            return Ok(old);
        }
        return update_memory_entry(conn, &old, &old.content, importance);
    }
    insert_memory(conn, category, content, importance)
}

pub fn edit_memory_entry(
    conn: &Connection,
    id: &str,
    raw_category: &str,
    raw_content: &str,
    importance: u8,
) -> Result<MemoryItem, String> {
    let clean_id = id.trim();
    if clean_id.is_empty() {
        return Err("Invalid memory ID.".to_string());
    }
    let category = normalize_memory_category(raw_category)?;
    let content = raw_content.trim();
    if content.is_empty() {
        return Err("Memory content cannot be empty.".to_string());
    }
    update_memory(conn, clean_id, category, content, importance)
}

pub fn deduplicate_existing_memories(conn: &Connection) -> Result<usize, String> {
    let tx = conn
        .unchecked_transaction()
        .map_err(|err| err.to_string())?;
    let mut kept = HashMap::new();
    let mut removed = 0;
    // Highest importance and most recent row is first. Keep ambiguous facts intact.
    for item in list_all_memories(&tx)? {
        match kept.entry(memory_key(&item)) {
            std::collections::hash_map::Entry::Occupied(_) => {
                delete_memory_by_id(&tx, &item.id)?;
                removed += 1;
            }
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(());
            }
        }
    }
    tx.commit().map_err(|err| err.to_string())?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::queries::delete_memory_by_id;
    use crate::db::run_migrations;

    #[test]
    fn prompt_budget_caps_legacy_rows_and_normalizes_whitespace() {
        let memories: Vec<_> = (0..10)
            .map(|i| MemoryItem {
                id: i.to_string(),
                category: "project".into(),
                content: format!("Line one\n{}", "界".repeat(200)),
                importance: 3,
                created_at: 0,
                updated_at: 0,
            })
            .collect();
        let prompt = format_memories_for_prompt(&memories).unwrap();
        assert!(prompt.starts_with("[Memori Relevan]"));
        assert!(prompt.lines().count() <= 7);
        assert!(prompt
            .lines()
            .skip(1)
            .all(|line| line.starts_with("- [project] Line one")));
        assert!(prompt.len() <= "[Memori Relevan]".len() + 720);
    }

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
            "SEDANG mengembangkan aplikasi desktop Claudia pakai Tauri dan Rust",
            5,
        )
        .expect("deduplicate similar memory");

        assert_eq!(first.id, dup.id);
        assert_eq!(dup.importance, 5);
        assert_eq!(dup.content, first.content);

        let all = list_all_memories(&conn).expect("list memories");
        assert_eq!(all.len(), 1);

        delete_memory_by_id(&conn, &dup.id).expect("delete memory");
        assert!(list_all_memories(&conn)
            .expect("empty after delete")
            .is_empty());
    }

    #[test]
    fn edit_and_deduplicate_existing_memories_work() {
        let conn = Connection::open_in_memory().expect("in-memory db");
        run_migrations(&conn).expect("migrations");

        let m1 =
            insert_memory(&conn, "preference", "Suka main Wuthering Waves malam", 3).expect("m1");
        let _m2 =
            insert_memory(&conn, "preference", "SUKA main Wuthering Waves malam", 5).expect("m2");

        let merged = deduplicate_existing_memories(&conn).expect("dedup");
        assert_eq!(merged, 1);

        let all = list_all_memories(&conn).expect("list");
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].importance, 5);

        let edited = edit_memory_entry(
            &conn,
            &all[0].id,
            "habit",
            "Main Wuthering Waves saat santai malam",
            4,
        )
        .expect("edit");
        assert_eq!(edited.category, "habit");
        assert_eq!(edited.importance, 4);
        assert_ne!(m1.id, "");
    }

    #[test]
    fn longer_project_alias_wins_and_word_boundaries_are_preserved() {
        let aliases = std::collections::BTreeMap::from([
            ("aw".into(), "Atlas".into()),
            ("aw web".into(), "Atlas Web".into()),
        ]);
        assert_eq!(resolve_memory_aliases("AW Web and awesome", &aliases), "atlas web and awesome");
    }

    #[test]
    fn retrieves_distinct_facts_for_both_parts_of_a_question() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();
        let stack = insert_memory(&conn, "project", "Atlas backend runs Rust", 4).unwrap();
        let drink = insert_memory(&conn, "habit", "Drinks jasmine tea", 3).unwrap();
        let selected = select_relevant_memories(&conn, "Atlas backend and tea", 4).unwrap();
        assert_eq!(selected, [stack, drink]);
    }

    #[test]
    fn test_topic_aware_retrieval_ranking() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();
        let topic = insert_memory(&conn, "project", "Claudia uses Rust and SQLite", 3).unwrap();
        let related = insert_memory(&conn, "project", "Claudia tests Rust and SQLite", 2).unwrap();
        let _core = insert_memory(&conn, "personal", "Uses Linux", 5).unwrap();
        insert_memory(&conn, "habit", "Drinks coffee", 3).unwrap();
        assert_eq!(
            select_relevant_memories(&conn, "Rust SQLite", 99)
                .unwrap()
                .into_iter()
                .map(|m| m.id)
                .collect::<Vec<_>>(),
            [topic.id, related.id]
        );
        insert_memory(&conn, "preference", "CLAUDIA uses RUST and SQLite", 5).unwrap();
        insert_memory(&conn, "project", "SQLite backup for another app", 5).unwrap();
        let selected = select_relevant_memories(&conn, "Rust SQLite", 6).unwrap();
        assert_eq!(selected.len(), 2);
        assert!(selected.iter().all(|item| item.content.to_lowercase().contains("rust")));
        assert!(select_relevant_memories(&conn, "halo", 6).unwrap().is_empty());
        assert!(select_relevant_memories(&conn, "Rustic", 6).unwrap().is_empty());
        insert_memory(&conn, "project", "Atlas memakai Rust", 4).unwrap();
        let web = insert_memory(&conn, "project", "Atlas Web memakai Go", 3).unwrap();
        assert_eq!(select_relevant_memories(&conn, "Atlas Web", 6).unwrap(), [web]);
        for n in 0..12 {
            insert_memory(&conn, "project", &format!("Rust project {n}"), 4).unwrap();
        }
        let selected = select_relevant_memories(&conn, "Rust", 99).unwrap();
        assert_eq!(selected.len(), 6);
        assert_eq!(
            selected.iter().map(|m| &m.id).collect::<HashSet<_>>().len(),
            6
        );
    }
}
