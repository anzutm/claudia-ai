# M4 Memory, Chibi Stickers & Multi-Provider Plan — Claudia

- **Milestone:** M4 — Long-Term Memory (SQLite), Stiker Chibi Ekspresif, & Multi-Provider/Model Switcher UI
- **Target Aplikasi:** Claudia (`com.anzu.claudia`) — Tauri v2 + Rust + Vanilla TypeScript + Vite
- **Status:** Perencanaan (Menunggu review sebelum eksekusi)

---

## 1. Tujuan Milestone M4

Meningkatkan kedalaman personalisasi, ekspresi visual, dan fleksibilitas model Claudia tanpa mengorbankan performa maupun kuota Free Tier:
1. **Long-Term Memory (SQLite):** Menyimpan fakta jangka panjang tentang pengguna (`preference`, `project`, `habit`, `personal`), melakukan retrieval relevan yang hemat token ke system prompt, serta ekstraksi latar belakang berkala dan manajemen memori manual dari UI.
2. **Stiker Chibi Ekspresif:** Menambahkan field `sticker` pada `ClaudiaReply`, menyimpannya di SQLite, dan menampilkannya sebagai bubble stiker khusus di chat feed (dengan fallback ilustrasi chibi SVG inline bergaya anime bila aset gambar belum tersedia).
3. **Multi-Provider & Model Switcher:** Mendukung peralihan langsung antara **Gemini** dan **OpenAI-Compatible / Ollama** dari UI tanpa restart, lengkap dengan penyimpanan konfigurasi aman ke `config.toml` dan `secrets.toml`.

---

## 2. Kondisi Kode Saat Ini (Baseline Pasca-M3)

Berdasarkan inspeksi repositori saat ini:
- **`src-tauri/src/config.rs`:** `ConfigState` sudah menggunakan `RwLock<AppConfig>` beserta path `~/.config/claudia/config.toml` (memiliki `[window]`, `[appearance]`, `[provider]`, `[llm]`, `[context]`, `[proactive]`, `[actions]`), namun belum memiliki section `[memory]`, `[openai_compat]`, maupun helper generik untuk memperbarui dan menyimpan config provider secara aman.
- **`src-tauri/src/secrets.rs`:** Baru menyimpan `gemini_api_key` (env `CLAUDIA_GEMINI_API_KEY` → `~/.config/claudia/secrets.toml` mode `0600`). Belum mendukung `openai_api_key` / `CLAUDIA_OPENAI_API_KEY`.
- **`src-tauri/src/db/`:** Tabel `sessions` dan `messages` sudah memiliki migrasi idempoten (`has_image`, `attachment_note`). Belum ada tabel `memories` dan kolom `sticker` pada `messages`.
- **`src-tauri/src/llm/`:** Trait `LlmProvider` sudah siap, tetapi baru memiliki implementasi `GeminiProvider` dan dipanggil langsung di `commands/chat.rs` serta `proactive/mod.rs`. `ClaudiaReply` belum memiliki field `sticker`.
- **UI Frontend (`src/`):** Sudah memakai layout dua kolom *frosted glass* (sidebar `300px` dengan footer `Model: ...` pasif + kolom chat kanan `760px` + modal API key).

---

## 3. Struktur Folder Target M4

### Backend (`src-tauri/`)
```text
src-tauri/
  src/
    lib.rs                    # Manage MemoryExtractionState, register IPC memory & provider
    config.rs                 # Tambah MemoryConfig ([memory]) & OpenAiCompatConfig ([openai_compat]),
                              # helper ConfigState::update_and_save() + unit test round-trip
    secrets.rs                # Tambah dukungan CLAUDIA_OPENAI_API_KEY & openai_api_key (0600, non-destructive)
    db/
      mod.rs                  # Migrasi tabel memories + ALTER TABLE messages ADD COLUMN sticker + unit test
      queries.rs              # Update MessageRecord (sticker) + CRUD memories
    memory/
      mod.rs                  # MemoryItem, select_relevant_memories(), deduplikasi, format_memories_for_prompt() + unit tests
      extractor.rs            # Counter per N pesan user, background extraction task & extract_memories_now()
    llm/
      mod.rs                  # Tambah sticker pada ClaudiaReply, build_active_provider() factory + unit tests
      gemini.rs               # Tambah field datar sticker (nullable enum) pada responseSchema
      openai_compat.rs        # Implementasi OpenAiCompatibleProvider (POST {base_url}/chat/completions)
      persona.rs              # Injeksi blok memori relevan + panduan penggunaan stiker secara selektif
    commands/
      mod.rs                  # Ekspor modul memory & provider
      memory.rs               # IPC: list_memories, add_memory, delete_memory, extract_memories_now
      provider.rs             # IPC: get_provider_settings, update_provider_settings
      chat.rs                 # Pakai build_active_provider(), injeksi memori, simpan sticker, trigger background extractor
    proactive/
      mod.rs                  # Pakai build_active_provider() agar ikut provider/model aktif
```

### Frontend (`src/`)
```text
public/
  stickers/
    .gitkeep                  # Folder opsional aset /stickers/<id>.png atau .webp
src/
  lib/
    ipc.ts                    # Tambah tipe & wrapper MemoryItem, ProviderSettingsPayload, UpdateProviderRequest,
                              # sticker pada MessageRecord, & IPC memory/provider commands
    stickers.ts               # Katalog stiker chibi (cheer, smug, shy, sleepy, thinking, pat) + SVG anime fallback
  components/
    sidebar.ts                # Footer interaktif: tombol Model Switcher + tombol Memori ringkas
    chat-feed.ts              # Render bubble stiker khusus (cek /stickers/<id>.png|.webp -> fallback SVG inline)
    provider-modal.ts         # Modal switcher Gemini (presets + kustom) & OpenAI-Compatible/Ollama
    memory-modal.ts           # Modal daftar memori per kategori, tambah manual, hapus, & ekstrak sekarang
  main.ts                     # Wiring provider-modal & memory-modal, sinkronisasi label model sidebar
  styles/
    layout.css                # Styling footer sidebar interaktif, bubble stiker chibi, provider-modal & memory-modal
```

---

## 4. Rencana Detail Per Area

### A. Konfigurasi Memory & Multi-Provider (`src-tauri/src/config.rs`, `secrets.rs`)

1. **Section Baru di `~/.config/claudia/config.toml` (Backward-Compatible `#[serde(default)]`):**
   ```toml
   [memory]
   enabled = true
   extract_every_n_user_messages = 6
   max_injected_memories = 10

   [openai_compat]
   base_url = "http://localhost:11434/v1"
   model = "qwen2.5:7b"
   ```
   - Section `[llm]` tetap digunakan dengan `provider = "gemini" | "openai_compat"` (dan nilai `[provider].active` disinkronkan saat penyimpanan agar tetap kompatibel dengan config M0).
2. **Helper Penyimpanan Aman (`ConfigState::update_and_save`):**
   - Mengunci `RwLock<AppConfig>` secara write, menerapkan closure pembaruan, memvalidasi nilai, lalu menulis seluruh `AppConfig` menggunakan `toml::to_string_pretty` ke `self.path` (menjaga seluruh section lain seperti `[window]`, `[actions]`, `[proactive]`, `[context]` tetap utuh).
   - Dilengkapi unit test *round-trip* serialize/deserialize `AppConfig` untuk memastikan pembaruan provider/model tidak merusak section lain.
3. **Kredensial Opsional OpenAI-Compatible (`src-tauri/src/secrets.rs`):**
   - Menambahkan `openai_api_key: String` (`#[serde(default)]`) pada `SecretsFile` di `~/.config/claudia/secrets.toml` (tetap permission `0600`).
   - Prioritas pembacaan: env var `CLAUDIA_OPENAI_API_KEY` → `secrets.toml`.
   - Memastikan `save_gemini_api_key` / `save_openai_api_key` membaca isi `SecretsFile` yang ada terlebih dahulu agar penyimpanan satu key tidak menghapus key lainnya.
   - Tidak pernah mengembalikan raw key ke frontend (hanya `ApiKeyStatus` dengan `masked_preview`).

---

### B. Long-Term Memory SQLite (`src-tauri/src/memory/` & `src-tauri/src/db/`)

1. **Migrasi SQLite Aman (`src-tauri/src/db/mod.rs`):**
   - Membuat tabel `memories` bila belum ada:
     ```sql
     CREATE TABLE IF NOT EXISTS memories (
       id TEXT PRIMARY KEY,
       category TEXT NOT NULL CHECK (category IN ('preference', 'project', 'habit', 'personal')),
       content TEXT NOT NULL,
       importance INTEGER NOT NULL DEFAULT 3 CHECK (importance BETWEEN 1 AND 5),
       created_at INTEGER NOT NULL,
       updated_at INTEGER NOT NULL
     );
     CREATE INDEX IF NOT EXISTS idx_memories_updated ON memories (updated_at DESC);
     ```
   - Migrasi idempoten pada tabel `messages` melalui `PRAGMA table_info(messages)`:
     - `ALTER TABLE messages ADD COLUMN sticker TEXT;` (hanya dijalankan jika kolom `sticker` belum ada).
   - Fungsi `run_migrations` diuji unit test langsung dengan `Connection::open_in_memory()`, termasuk skenario upgrade dari tabel `messages` versi lama (M1–M3).
2. **Retrieval & Deduplikasi Ringan (`src-tauri/src/memory/mod.rs`):**
   - `select_relevant_memories(all_memories, query_text, max_items)`:
     - Tokenisasi kata kunci ringan (lowercase, buang kata umum pendek `< 3` huruf) dari pesan user terbaru.
     - Skor setiap memori = `(jumlah overlap kata kunci * 10) + (importance * 2) + bonus recency`.
     - Mengambil hingga `config.memory.max_injected_memories` (default `10`), lalu memformatnya ke blok ringkas hemat token untuk disisipkan di `build_claudia_system_prompt()` (hanya jika `memory.enabled == true` dan daftar tidak kosong).
   - `upsert_or_deduplicate_memory(conn, category, content, importance)`:
     - Membandingkan normalisasi teks & kemiripan token (Jaccard similarity ≥ `0.65` dalam kategori yang sama atau substring identik) terhadap memori eksisting.
     - Jika serupa sudah ada → update `content`, `importance = max(old, new)`, dan `updated_at` (tanpa menambah baris duplikat).
     - Jika baru → insert dengan UUID v4.
3. **Ekstraksi Memori Hemat Kuota (`src-tauri/src/memory/extractor.rs`):**
   - Menyimpan penghitung pesan user (`MemoryExtractionState` via `AtomicUsize`) di Tauri managed state.
   - Setiap kelipatan `extract_every_n_user_messages` (default `6`) setelah `send_message` sukses, memicu task latar belakang ringan via `tauri::async_runtime::spawn` (non-blocking, tidak memperlambat tampilan balasan chat).
   - Prompt ekstraksi ringkas:
     - Mengirim potongan percakapan terbaru + ringkasan `profile.bio` (agar tidak menduplikasi fakta dasar yang sudah ada di `profile.toml`) + daftar memori eksisting singkat.
     - Meminta output JSON `{"memories": [{"category": "...", "content": "...", "importance": 1..5}]}` berisi **0–3 fakta jangka panjang** yang benar-benar bernilai (abaikan obrolan basa-basi sesaat).
     - Jika API error, offline, atau parse gagal → log ringan di `eprintln!` dan berhenti diam-diam tanpa mengganggu chat utama.
4. **IPC Commands (`src-tauri/src/commands/memory.rs`):**
   - `list_memories() -> Result<Vec<MemoryItem>, String>`
   - `add_memory(category: String, content: String, importance: u8) -> Result<MemoryItem, String>`
   - `delete_memory(id: String) -> Result<(), String>`
   - `extract_memories_now() -> Result<usize, String>` (menjalankan ekstraksi dari pesan terbaru pada sesi aktif dan mengembalikan jumlah memori baru/diperbarui).

---

### C. Stiker Chibi Ekspresif (`src-tauri/src/llm/` & Frontend)

1. **Skema & Parsing (`src-tauri/src/llm/mod.rs` & `gemini.rs`):**
   - Tambahkan field `pub sticker: Option<String>` pada `ClaudiaReply`.
   - Daftar ID stiker valid: `"cheer"`, `"smug"`, `"shy"`, `"sleepy"`, `"thinking"`, `"pat"`.
   - Di `gemini.rs`, tambahkan field datar pada `responseSchema`:
     ```json
     "sticker": {
       "type": "STRING",
       "nullable": true,
       "enum": ["none", "cheer", "smug", "shy", "sleepy", "thinking", "pat"]
     }
     ```
   - Pada `parse_claudia_reply()`: nilai `"none"`, string kosong, atau nilai di luar daftar valid dinormalisasi menjadi `None`.
2. **Aturan Persona (`src-tauri/src/llm/persona.rs`):**
   - Menambahkan panduan jelas: `sticker` default-nya `"none"` / `null`; hanya gunakan salah satu dari 6 stiker tersebut sesekali pada momen emosional, menyemangati, menggoda, atau playful — **jangan** mengirim stiker di setiap pesan atau saat menjawab penjelasan kode/teknis.
3. **Persistensi SQLite (`commands/chat.rs` & `db/queries.rs`):**
   - Saat menyimpan `reply.bubbles` ke SQLite, simpan `sticker` pada bubble **terakhir** dalam satu giliran balasan Claudia (agar stiker tidak berulang di tiap bubble dalam satu balasan).
4. **Renderer Stiker Frontend (`src/lib/stickers.ts` & `src/components/chat-feed.ts`):**
   - `src/lib/stickers.ts` mendefinisikan metadata 6 stiker (`id`, `caption`, dan ilustrasi chibi SVG inline bergaya anime yang bersih sesuai tema warna Claudia: rambut perak-biru, mata ice-blue, aksen soft-gold).
   - Saat `chat-feed.ts` merender pesan Claudia yang memiliki `sticker`:
     - Menampilkan elemen `.sticker-bubble` khusus di bawah teks bubble Claudia.
     - Mencoba memuat `/stickers/<id>.png` → fallback `/stickers/<id>.webp` → fallback mulus ke ilustrasi chibi SVG inline + caption singkat (tidak pernah menampilkan ikon broken image, dan build tetap lulus walau `public/stickers/` kosong).

---

### D. Multi-Provider & Model Switcher (`src-tauri/src/llm/openai_compat.rs` & `commands/provider.rs`)

1. **Implementasi `OpenAiCompatibleProvider` (`src-tauri/src/llm/openai_compat.rs`):**
   - Mengimplementasikan trait `LlmProvider` menggunakan `reqwest::Client` (`connect_timeout` 10s, `timeout` 60s).
   - Endpoint: `{base_url.trim_end_matches('/')}/chat/completions`.
   - Header `Authorization: Bearer <api_key>` dikirim hanya jika `api_key` tersedia (kompatibel penuh dengan Ollama lokal tanpa API key maupun endpoint OpenAI-compatible ber-key seperti OpenRouter/LM Studio/vLLM).
   - Payload: `model`, `temperature`, `messages` (`system`, `user`, `assistant`; mendukung lampiran gambar via format multimodal `image_url` data URI bila ada screenshot), serta parsing balasan teks melalui `parse_claudia_reply()` agar format JSON Claudia + fallback teks biasa tetap stabil di model lokal (mis. `qwen2.5:7b`).
   - Error mapping ramah pengguna (mis. `connection refused` → *"Tidak dapat terhubung ke endpoint lokal. Pastikan server Ollama/OpenAI-compatible sedang berjalan."*).
2. **Dynamic Provider Factory (`src-tauri/src/llm/mod.rs`):**
   - `build_active_provider(config: &AppConfig) -> Result<Box<dyn LlmProvider>, LlmError>` membaca `config.llm.provider` (`"gemini"` atau `"openai_compat"`) secara dinamis di setiap panggilan `send_message`, `proactive`, dan `memory/extractor`.
   - Pergantian provider/model di UI langsung aktif pada pesan berikutnya tanpa perlu restart aplikasi.
3. **IPC Commands (`src-tauri/src/commands/provider.rs`):**
   - `get_provider_settings() -> Result<ProviderSettingsPayload, String>` (mengembalikan provider aktif, model Gemini, `openai_compat` `base_url` & `model`, serta status API key tersamar untuk Gemini & OpenAI-compatible).
   - `update_provider_settings(payload: UpdateProviderRequest) -> Result<ProviderSettingsPayload, String>` (memvalidasi provider `"gemini" | "openai_compat"` & `base_url` `http://`/`https://`, menyimpan ke `config.toml` lewat `ConfigState::update_and_save`, dan memperbarui `openai_api_key` di `secrets.toml` jika disertakan).

---

### E. UI Minimalis M4 (Selaras dengan Layout Dua Kolom & Tema Frosted Glass Terkini)

Tetap mematuhi desain dua kolom *frosted glass*, aksesibilitas tombol ≥ `44×44px` / `:focus-visible`, dan kontras teks yang bersih:
1. **Sidebar Footer (`src/components/sidebar.ts`):**
   - Mengubah footer `Model: ...` menjadi tombol kompak yang bisa diklik untuk membuka **Provider & Model Switcher Modal** (`title="Ganti provider atau model AI"`), disertai tombol ringkas **Memori** di bagian bawah sidebar untuk membuka **Memory Modal**.
2. **Provider & Model Switcher Modal (`src/components/provider-modal.ts`):**
   - Segmented switch: **Gemini** | **OpenAI-Compat / Ollama**.
   - Tab Gemini: tombol preset cepat (`gemini-3.5-flash-lite`, `gemini-3.8-flash`, `gemini-4-hydrogen`) + input nama model kustom + tautan cepat ke modal Gemini API Key.
   - Tab OpenAI-Compatible: input `Base URL` (default `http://localhost:11434/v1`), `Model` (default `qwen2.5:7b`), serta input opsional API Key (ditampilkan status tersamar bila sudah ada, plus opsi hapus).
   - Tombol **Simpan** langsung menerapkan perubahan dan memperbarui label model di sidebar.
3. **Memory Modal (`src/components/memory-modal.ts`):**
   - Daftar memori dikelompokkan/dilabeli per kategori (`preference`, `project`, `habit`, `personal`) dengan skor kepentingan (`★ 1–5`) dan tombol hapus per item.
   - Form tambah memori manual (pilih kategori + input teks + tombol **Tambah**).
   - Tombol **"Ekstrak dari Chat Sekarang"** untuk memicu `extract_memories_now()` secara eksplisit dengan status hasil (*"N memori baru/diperbarui"*).

---

## 5. Out of Scope M4

Hal-hal berikut **tidak dikerjakan pada M4** dan ditunda ke M5:
- Tidak ada Android companion bridge / local LAN / Tailscale HTTP server → **M5**.
- Tidak ada mode grup multi-karakter → **M5**.
- Tidak ada halaman diagnostik sistem menyeluruh → **M5**.
- Tidak ada packaging distro (`.deb`, `.rpm`, AppImage, Flatpak, AUR).

---

## 6. Urutan Implementasi Saat Eksekusi

1. **Config & Secrets:** Perbarui `config.rs` (`[memory]`, `[openai_compat]`, `update_and_save`) & `secrets.rs` (`CLAUDIA_OPENAI_API_KEY` / `openai_api_key`).
2. **SQLite & Memory Engine:** Migrasi `memories` + kolom `sticker` di `db/{mod,queries}.rs`, buat `memory/{mod,extractor}.rs`, dan `commands/memory.rs`.
3. **Multi-Provider & Stiker LLM:** Buat `llm/openai_compat.rs`, perbarui `llm/{mod,gemini,persona}.rs` (`sticker` + `build_active_provider`), buat `commands/provider.rs`, perbarui `commands/chat.rs`, `proactive/mod.rs`, `commands/mod.rs`, & `lib.rs`.
4. **Frontend UI M4:** Siapkan `public/stickers/.gitkeep`, buat `src/lib/stickers.ts`, perbarui `src/lib/ipc.ts`, buat `provider-modal.ts` & `memory-modal.ts`, perbarui `sidebar.ts`, `chat-feed.ts`, `main.ts`, dan `layout.css`.
5. **Verifikasi Otomatis & Uji Live:** Jalankan `tsc`, `vite build`, `cargo check`, `cargo test`, serta checklist uji live.

---

## 7. Checklist Verifikasi M4

### Verifikasi Compile & Unit Test (Wajib Lulus)
- [ ] `npx tsc --noEmit` lulus tanpa error (`strict: true`).
- [ ] `npm run build` lulus tanpa error (termasuk tanpa aset gambar di `public/stickers/`).
- [ ] `cargo check --manifest-path src-tauri/Cargo.toml` lulus tanpa error dan tanpa warning tak perlu.
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml` lulus, mencakup seluruh 24 test M1–M3 ditambah unit test baru M4:
  - Migrasi SQLite in-memory: membuat tabel `memories` dan menambahkan kolom `sticker` pada tabel `messages` eksisting tanpa menghapus data lama.
  - Retrieval & deduplikasi memori (`select_relevant_memories` memilih yang paling relevan sesuai kata kunci + importance; `upsert_or_deduplicate_memory` memperbarui fakta serupa alih-alih menggandakan).
  - Parser `ClaudiaReply` dengan `sticker` valid (`"cheer"`, `"smug"`), `"none"` → `None`, dan nilai tidak valid → `None`.
  - Round-trip simpan `config.toml`: memperbarui provider/model tidak merusak section lain (`[window]`, `[actions]`, `[proactive]`, `[memory]`).

### Verifikasi Runtime & Fungsionalitas (Uji Live via `npm run tauri dev`)
- [ ] **Backward Compatibility:** `~/.config/claudia/config.toml` dan `~/.local/share/claudia/claudia.db` lama dari M3 termuat mulus tanpa error dan seluruh riwayat chat tetap utuh.
- [ ] **Memory Modal & Ekstraksi:** Klik tombol **Memori** di sidebar menampilkan modal memori; tambah memori manual & hapus bekerja normal; klik **"Ekstrak dari Chat Sekarang"** mengekstrak fakta ke SQLite dan fakta tersebut diingat Claudia pada sesi baru (`Reset Session`).
- [ ] **Stiker Chibi:** Pada momen playful/emosional, Claudia dapat mengirim stiker yang muncul rapi di bawah bubble teks (dengan fallback chibi SVG inline yang bersih jika file PNG/WebP belum ada) dan tetap muncul setelah aplikasi direstart.
- [ ] **Provider & Model Switcher:** Klik `Model: ...` di footer sidebar membuka modal switcher; ganti preset model Gemini langsung mengubah label sidebar dan dipakai pada pesan berikutnya tanpa restart; beralih ke **OpenAI-Compatible / Ollama** menyimpan `base_url` + `model` ke `config.toml` dan mengirim request ke `/chat/completions` (serta menampilkan pesan error ramah bila server lokal belum aktif).
- [ ] **Keamanan & Scope:** `secrets.toml` tetap `0600` (menyimpan OpenAI key tidak menghapus Gemini key), raw API key tidak pernah terkirim ke frontend, dan tidak ada fitur M5 yang masuk lebih awal.
