# Milestone 6 — Memory Inspector, Rolling Auto-Summarization & Chat History Search (`docs/m6-memory-control-plan.md`)

Dokumen ini berisi hasil **audit read-only** skema SQLite, sistem injeksi memori/konteks, serta UI frontend **Claudia** (`com.anzu.claudia`), diikuti rencana implementasi detail untuk **M6 — Memory Control, Rolling Auto-Summarization, & Chat Search**.

> **Status:** Perencanaan (Menunggu Review & Persetujuan sebelum mengubah kode di `src/` atau `src-tauri/`).

---

## 1. Hasil Audit Read-Only

### A. Skema SQLite & Fungsi CRUD Saat Ini ([db/mod.rs](file:///home/anzu/Documents/Coding%20Project/claudia/src-tauri/src/db/mod.rs), [db/queries.rs](file:///home/anzu/Documents/Coding%20Project/claudia/src-tauri/src/db/queries.rs))
- **Tabel `sessions`:**
  - Kolom: `id TEXT PRIMARY KEY`, `title TEXT NOT NULL`, `created_at INTEGER NOT NULL`, `updated_at INTEGER NOT NULL`.
  - Belum memiliki kolom penyimpanan *rolling summary* maupun penanda posisi pesan yang sudah diringkas (`summary`, `summarized_until_created_at`, `summarized_message_count`).
- **Tabel `messages`:**
  - Kolom: `id`, `session_id`, `role`, `character_id`, `content`, `emotion`, `reply_to_id`, `created_at`, `has_image`, `attachment_note`, `sticker`.
  - Indeks: `idx_messages_session_created ON messages (session_id, created_at)`.
  - Belum memiliki tabel **FTS5** (`messages_fts`) untuk pencarian teks cepat. (`rusqlite` `bundled` sudah menyertakan `ENABLE_FTS5`.)
- **Tabel `memories`:**
  - Kolom: `id`, `category ('preference'|'project'|'habit'|'personal')`, `content`, `importance (1..5)`, `created_at`, `updated_at`.
  - Indeks: `idx_memories_updated ON memories (updated_at DESC)`.
- **IPC Memori ([commands/memory.rs](file:///home/anzu/Documents/Coding%20Project/claudia/src-tauri/src/commands/memory.rs)):**
  - Sudah ada: `list_memories`, `add_memory`, `delete_memory`, `extract_memories_now`.
  - **Celah:** `update_memory` sudah ada di `db/queries.rs` tetapi **belum diekspos** sebagai Tauri command (dan belum mendukung ubah `category`), serta belum ada command deduplikasi manual.

### B. Sliding Window & Anggaran Konteks 4096 Token ([commands/chat.rs](file:///home/anzu/Documents/Coding%20Project/claudia/src-tauri/src/commands/chat.rs), [persona.rs](file:///home/anzu/Documents/Coding%20Project/claudia/src-tauri/src/llm/persona.rs))
- Saat ini `send_message` menggunakan `system_prompt` **100% statis** (~650–750 token, agar KV cache Ollama selalu *hit*) dan menyisipkan konteks dinamis ke `extra_context` pesan user terakhir lewat `build_dynamic_turn_context`.
- **Jendela Sliding Window:**
  - **Ollama Lokal (`is_local_ollama == true`):** `effective_history_limit = min(max_history_messages, 12)` (~600–1200 token) dan `effective_memory_limit = min(max_injected_memories, 5)` (~180 token). Total prefill saat ini berada di kisaran ~1500–2200 token dari batas `4096` (`OLLAMA_CONTEXT_LENGTH=4096`, `max_tokens=1024`).
  - **Gemini:** `24` pesan dan `10` memori.
- **Implikasi untuk M6:** *Rolling summary* harus disimpan dalam anggaran ketat **maks ~150–220 kata / ≤ 1200 karakter (~300–350 token)** dan disuntikkan ke `build_dynamic_turn_context` (bukan ke `system_prompt` statis!) agar total prompt + output tetap aman di bawah `4096` token dan KV cache Ollama tidak gugur.

### C. Struktur UI Frontend & Tokens ([memory-modal.ts](file:///home/anzu/Documents/Coding%20Project/claudia/src/components/memory-modal.ts), [header.ts](file:///home/anzu/Documents/Coding%20Project/claudia/src/components/header.ts), [chat-feed.ts](file:///home/anzu/Documents/Coding%20Project/claudia/src/components/chat-feed.ts), [tokens.css](file:///home/anzu/Documents/Coding%20Project/claudia/src/styles/tokens.css))
- `createMemoryModal` sudah ada dengan desain *frosted glass* (`--bg-card`, `--border-input`, `--accent: #a9b8ff`, `--mood-text: #f2c66d`) namun masih **terbatas**: item tidak bisa diedit inline, belum ada tampilan/kontrol *rolling summary*, dan pemicunya hanya di footer sidebar.
- `chat-feed.ts` memuat `50` pesan terakhir saat startup. Jika user mencari pesan lama (misal pesan ke-80 yang lalu) dan mengkliknya, UI perlu memuat riwayat hingga mencakup pesan tersebut sebelum melakukan scroll & highlight.

---

## 2. Rencana Implementasi M6

### A. Migrasi SQLite Aman & Skema FTS5 (`src-tauri/src/db/`)
1. **Migrasi Kolom Rolling Summary pada `sessions` (`db/mod.rs`):**
   - Gunakan pemeriksaan `PRAGMA table_info(sessions)` (idempoten, aman 100% untuk `claudia.db` yang sudah ada) untuk menambah:
     - `summary TEXT`
     - `summarized_until_created_at INTEGER NOT NULL DEFAULT 0`
     - `unsummarized_count_offset INTEGER` *(atau hitung langsung dari `COUNT(*) WHERE session_id = ? AND created_at > summarized_until_created_at` — lebih akurat dan bebas *drift*)*.
2. **Indeks Pencarian FTS5 (`db/mod.rs`):**
   - Buat virtual table `messages_fts USING fts5(content, message_id UNINDEXED, session_id UNINDEXED, tokenize='unicode61')`.
   - Sinkronisasi otomatis lewat **SQLite triggers** (`AFTER INSERT`, `AFTER DELETE`, `AFTER UPDATE OF content` pada `messages`) + *one-time backfill* saat migrasi bila `messages_fts` baru dibuat dan `messages` sudah berisi data lama.
   - *(Fallback aman: jika query FTS5 gagal karena karakter sintaks khusus seperti `"`, `*`, `-`, lakukan escape/quote token FTS5 atau fallback ke `LIKE '%...%'` agar pencarian tidak pernah error.)*

### B. Memory Inspector & Editor (Backend IPC + UI)
1. **Backend (`src-tauri/src/db/queries.rs`, `src-tauri/src/memory/mod.rs`, `src-tauri/src/commands/memory.rs`):**
   - Perluas `update_memory(conn, id, category, content, importance)` agar user bisa mengedit isi fakta, kategori (`preference | project | habit | personal`), dan tingkat kepentingan (`1..5`).
   - Tambahkan command baru di `commands/memory.rs` dan daftarkan di `lib.rs`:
     - `list_memories` *(sudah ada — pertahankan kompatibilitas)*
     - `add_memory(category, content, importance)` *(sudah ada)*
     - `update_memory(id, category, content, importance)` *(baru)*
     - `delete_memory(id)` *(sudah ada)*
     - `deduplicate_memories()` *(baru, opsional/ringkas: gabungkan memori dengan kategori sama & kemiripan Jaccard >= 0.65 / substring, mengembalikan jumlah duplikat yang dibersihkan)*
     - `get_session_summary()` & `clear_session_summary()` *(baru, untuk menampilkan/reset ringkasan percakapan aktif di Memory Inspector)*.
2. **Frontend (`src/components/memory-modal.ts`, `src/components/header.ts`, `src/lib/ipc.ts`):**
   - Tambahkan tombol pintas **Memori** yang ringkas di `header.ts` *(atau tetap sinkron dengan tombol `Memori` di sidebar)* agar mudah dibuka bahkan saat sidebar dilipat di layar <900px.
   - Perbarui `createMemoryModal` (tetap menggunakan token CSS *frosted glass* di `tokens.css`):
     - **Bagian Ringkasan Sesi (Collapsible / Kartu Ringkas di atas daftar memori):** menampilkan teks *rolling summary* sesi aktif (atau `"Belum ada ringkasan percakapan lama"`), timestamp pembaruan, serta tombol **"Reset Ringkasan"** (`clear_session_summary`).
     - **Toolbar Memori:** tombol **"Ekstrak Sekarang"** + tombol **"Bersihkan Duplikat"** + filter/pencarian cepat client-side atas daftar memori.
     - **Inline Editor per Item Memori:** tombol **Edit** di setiap kartu memori yang mengubah teks menjadi `<input>` + `<select>` kategori + pemilih importance (`1..5`) dengan tombol **Simpan** & **Batal**, plus tombol **Hapus** (`×`) dan tampilan waktu (`updated_at`).

### C. Rolling Auto-Summarization (`src-tauri/src/memory/summarizer.rs` + `config.rs` + `commands/chat.rs`)
1. **Konfigurasi di `config.rs` (`[memory]` dengan `#[serde(default)]`):**
   - `enable_rolling_summary` (bool, default `true`)
   - `summarize_every_n_overflow_messages` (usize, default `18` — memicu ketika jumlah pesan yang keluar dari sliding window mencapai >= 18 pesan baru).
   - `max_summary_chars` (usize, default `1200` — setara ~150–220 kata / ~300–350 token).
2. **Logika Batch & Proteksi Rate Limit / VRAM (`src-tauri/src/memory/summarizer.rs`):**
   - **Hanya meringkas pesan yang SUDAH keluar dari sliding window aktif:**
     - Misal total pesan di sesi = `N`, jendela aktif saat ini = `W` (`12` untuk Ollama lokal, `24` untuk Gemini).
     - Pesan yang berada di luar jendela adalah pesan dengan urutan `<= N - W` dan `created_at > session.summarized_until_created_at`.
     - Pemicuan hanya terjadi jika jumlah pesan *overflow* baru tersebut **`>= 18`** (`summarize_every_n_overflow_messages`). Tidak pernah dijalankan di setiap pesan!
   - **Idle Deferral & Single-Flight Guard:**
     - Memakai state atomik (`SummarizationState`: `summarization_running: AtomicBool`, plus cek `extraction_state.is_idle_for(35_000)` untuk Ollama lokal) agar:
       1. Tidak bentrok dengan ekstraksi fakta memori atau chat aktif user di GTX 1650 4GB (mencegah *KV cache eviction*).
       2. Jika sebelumnya gagal (offline / HTTP `429` / `503`), lewati diam-diam tanpa error ke UI; karena `summarized_until_created_at` tidak maju, batch berikutnya otomatis mencobanya kembali.
   - **Batas Ketat Output:**
     - Prompt summarizer meminta ringkasan padat Bahasa Indonesia **150–200 kata** (topik utama, keputusan teknis, konteks yang belum selesai) yang menggabungkan `previous_summary` + potongan `overflow_messages` (dipotong aman per pesan <= 300 karakter), lalu dipotong keras (`truncate_chars(..., max_summary_chars)`) sebelum disimpan ke tabel `sessions`.
3. **Injeksi ke Prompt Chat (`commands/chat.rs` & `llm/persona.rs`):**
   - `load_active_session_summary` dibaca bersama riwayat chat dari SQLite.
   - Disisipkan melalui `build_dynamic_turn_context(&injected_memories, session_summary.as_deref())` sebagai blok `[Ringkasan Percakapan Sebelumnya]` di pesan user terakhir (`extra_context`) — **tidak** mengubah `system_prompt` statis.

### D. Pencarian Riwayat Chat (`search_messages` + UI Search Bar & `Ctrl+F`)
1. **Backend (`src-tauri/src/db/queries.rs` & `src-tauri/src/commands/chat.rs`):**
   - Struct `SearchMessageHit { id, session_id, role, content_snippet, emotion, created_at }` (dengan cuplikan bersih sekitar kata kunci menggunakan fungsi `snippet(messages_fts, ...)` atau formatter Rust yang aman dari XSS).
   - Command `search_messages(query: String, limit: Option<usize>) -> Result<Vec<SearchMessageHit>, String>`:
     - Sanitasi query FTS5 (bungkus tiap kata dalam tanda kutip ganda agar operator `-`, `:`, `*` aman), urutkan berdasarkan `created_at DESC` / relevansi FTS5, batasi default `25` hasil (maks `50`).
     - Cari lintas sesi atau prioritas sesi aktif (sertakan `session_id` agar jelas).
   - Command pendukung lompat pesan: `load_chat_history_including(message_id: String, padding?: usize)`:
     - Memuat riwayat sesi aktif yang mencakup `message_id` (beserta konteks sekitar / pesan terbaru sampai ke bawah, dibatasi aman maks `200`–`400` pesan) apabila pesan hasil pencarian berada di luar `50` pesan awal yang ter-render di DOM!
2. **Frontend (`src/components/search-modal.ts` atau bar pencarian header, `src/components/header.ts`, `src/components/chat-feed.ts`, `src/main.ts`):**
   - Tambah tombol ikon kaca pembesar (`Cari di riwayat (Ctrl+F)`) di `header.ts` + listener keyboard global `Ctrl+F` (`event.preventDefault()`) yang membuka/memfokuskan panel pencarian ringkas bergaya *frosted glass*.
   - Input pencarian dengan *debounce* (~220 ms) memanggil `searchMessages(query, 25)` dan menampilkan daftar hasil berisi pengirim (`Claudia` / `You`), timestamp, dan cuplikan teks (rendered aman dengan `textContent` + `<mark>` sorotan kata kunci tanpa `innerHTML` mentah).
   - **Jump & Highlight:** Saat user mengklik salah satu hasil:
     1. Jika `[data-message-id="<id>"]` belum ada di DOM `chat-feed`, panggil `loadChatHistoryIncluding(id)` untuk me-render rentang pesan tersebut.
     2. Panggil `chatFeedController.focusMessage(id)` yang melakukan `scrollIntoView({ behavior: "smooth", block: "center" })` dan menyalakan kelas `.is-search-highlight` (border aksen `--accent` lembut selama ~2 detik).

---

## 3. Out of Scope M6

- Tidak ada vector database eksternal (`qdrant`, embedding lokal berat) — pencarian memakai SQLite **FTS5** bawaan yang ringan & instan.
- Tidak mengubah layout dua kolom maupun palet warna di `src/styles/tokens.css`.
- Belum termasuk Android companion bridge / multi-character group mode.

---

## 4. Checklist Verifikasi M6

### A. Gerbang Compile & Unit Test Wajib
1. `npx tsc --noEmit` — 0 error.
2. `npm run build` — bundle Vite bersih.
3. `cargo check --manifest-path src-tauri/Cargo.toml` — 0 error, 0 warning.
4. `cargo test --manifest-path src-tauri/Cargo.toml` — semua 46 test lama lulus + unit test baru untuk:
   - Update penuh memori (`category`, `content`, `importance`) & pembersihan duplikat (`deduplicate_memories`).
   - Migrasi kolom `summary` pada `sessions` dan penyimpanan/reset `rolling summary`.
   - Pemilihan pesan *overflow* di luar sliding window dan batas panjang ringkasan `<= max_summary_chars`.
   - Migrasi FTS5 + trigger sinkronisasi `INSERT`/`DELETE`/`UPDATE` + `search_messages` (termasuk karakter spesial aman dari syntax error FTS5).

### B. Panduan Uji Live
1. **Memory Inspector & Editor:**
   - Buka modal **Memori**, edit teks/kategori salah satu fakta secara inline, simpan, tutup & buka ulang untuk memastikan tersimpan di SQLite; uji tombol **Bersihkan Duplikat** dan **Reset Ringkasan**.
2. **Rolling Auto-Summarization:**
   - Lakukan percakapan > 30 bubble (atau turunkan sementara `summarize_every_n_overflow_messages` di `config.toml`), diamkan ~35 detik, cek di modal **Memori** bahwa *rolling summary* terbentuk dan tetap di bawah ~1200 karakter tanpa memperlambat balasan chat.
3. **Chat History Search (`Ctrl+F`):**
   - Tekan `Ctrl+F` (atau klik ikon cari di header), ketik kata kunci dari chat lama, klik hasil pencarian, dan pastikan tampilan feed chat otomatis melompat dan menyorot bubble target.
