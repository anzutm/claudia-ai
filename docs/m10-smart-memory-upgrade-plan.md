# M10: Smart Memory Upgrade Plan

## Mandatory Constraints
- **English UI & Status:** All user-facing UI labels, badges, and status messages must remain in English.
- **Static System Prompt:** Keep `build_claudia_system_prompt` in `src-tauri/src/llm/persona.rs` completely static (no dynamic memory injection into the system message).
- **Strict Token Budget:** Memory injection inside `build_dynamic_turn_context` must remain strictly capped at **5–6 items maximum** to fit within the 4096-token budget of `qwen2.5:3b` without context bloat.

---

## Phase 1: Database & Query Layer (`src-tauri/src/db/`)

### 1.1 Schema & Indexing (`src-tauri/src/db/mod.rs`)
- Inspect and ensure `memories` table includes: `id`, `category`, `content`, `importance` (INTEGER 1–5), `created_at`, and `updated_at`.
- Add an FTS5 virtual table `memories_fts` (`content`, `category`, `content='memories', `content_rowid='id'`) or lightweight normalized token index, plus SQLite triggers (`AFTER INSERT`, `AFTER UPDATE`, `AFTER DELETE` on `memories`) to keep `memories_fts` synchronized automatically.
- Backfill existing rows in `memories` into `memories_fts` inside the migration step (`INSERT INTO memories_fts(memories_fts) VALUES('rebuild')`).

### 1.2 Retrieval & Update Queries (`src-tauri/src/db/queries.rs`)
- **`search_relevant_memories(conn, query_text, limit)`:**
  - Sanitize user input into safe FTS5 prefix/OR search tokens (stripping punctuation and stop words).
  - Query `memories_fts` joined with `memories`, ranking by combined relevance: `bm25(memories_fts)` + `importance` weight + recency tie-breaker (`updated_at DESC`).
  - Fallback to `LIKE` keyword matching if FTS5 returns zero hits or if the input has no searchable keywords.
- **`get_core_memories(conn, min_importance, limit)`:**
  - Fetch top 1–2 pinned/core facts where `importance >= 4`, ordered by `importance DESC, updated_at DESC`.
- **`get_memories_by_category(conn, category)`:**
  - Fetch existing memories under the same `category` for consolidation comparison.
- **`update_memory_entry(conn, id, new_content, new_importance)`:**
  - Update `content`, `importance`, and `updated_at = CURRENT_TIMESTAMP` in-place rather than inserting a duplicate row.

---

## Phase 2: Smart Memory Consolidation (`src-tauri/src/memory/mod.rs`)

### 2.1 Anti-Conflict & Anti-Stale Pipeline
- Before executing `INSERT` for a newly extracted memory fact `(category, content, importance)`:
  1. Load existing memories in the same `category` via `get_memories_by_category`.
  2. Check for semantic/lexical overlap or superseding state:
     - **Fast Heuristic Pass:** Token Jaccard similarity / shared key entities (e.g., project names, OS/desktop environment, theme preferences, hardware specs, active habits).
     - **LLM Consolidation Check (when candidate overlap exists):** Ask the lightweight extractor prompt to classify against matching existing item(s) as `KEEP_SEPARATE`, `UPDATE:<id>:<merged_or_updated_content>`, or `DUPLICATE`.
  3. **Execution:**
     - `DUPLICATE` -> Skip write (optionally bump `updated_at` / `importance` if reinforced).
     - `UPDATE:<id>:...` -> Call `update_memory_entry` to overwrite the stale fact cleanly.
     - `KEEP_SEPARATE` -> Proceed with standard `INSERT`.

---

## Phase 3: Topic-Aware Context Assembly (`src-tauri/src/llm/persona.rs`)

### 3.1 `build_dynamic_turn_context` Upgrade
- Replace the old "fetch latest N memories" call with a two-tier budget selector (total cap: **5–6 items**):
  1. **Core Anchor Slot (max 2 items):** Always include top `importance >= 4` memories (identity, core hardware/OS preferences) so Claudia never forgets foundational context.
  2. **Topic-Relevant Slot (max 3–4 items):** Query `search_relevant_memories` using the current user turn text, deduplicating any IDs already selected in the Core Anchor Slot.
- Format selected memories concisely (`- [category] content`) inside `[Memori Relevan]` so prompt overhead stays minimal.

---

## Phase 4: Verification & Testing

1. **Unit Tests (`cargo test`):**
   - `test_topic_aware_retrieval_ranking`: Verify keyword/FTS5 relevance + `importance` weighting surfaces topic-matching memories over unrelated recent ones, while capping total output at `<= 6`.
   - `test_memory_consolidation_updates_existing`: Verify updating an existing preference/state in the same category executes an in-place `UPDATE` instead of creating duplicate conflicting rows.
   - `test_fts_sync_triggers`: Verify insert/update/delete on `memories` stays synchronized with `memories_fts`.
2. **Build & Type Checks:**
   - `cargo check`
   - `cargo test`
   - `npx tsc --noEmit`
   - `npm run build`
