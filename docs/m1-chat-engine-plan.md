# M1 Chat Engine Plan — Claudia

- **Milestone:** M1 — Core Chat Engine, SQLite, Persona Claudia & LINE-Style UI
- **Target Aplikasi:** Claudia (`com.anzu.claudia`) — Tauri v2 + Rust + Vanilla TypeScript + Vite
- **Status:** Perencanaan (Menunggu review sebelum eksekusi)

---

## 1. Tujuan Milestone M1

Mengubah shell UI dummy dari M0 menjadi mesin percakapan nyata yang aman, persisten, dan terasa seperti chat LINE bersama **Claudia (Dia Viekone)**:
1. Penyimpanan Gemini API key secara aman di luar repositori dan terpisah dari `config.toml`, tanpa pernah membocorkan raw key ke frontend.
2. Persistensi riwayat percakapan dan sesi lokal berbasis SQLite (`rusqlite` bundled) yang siap berkembang ke multi-karakter pada M5.
3. Layer LLM *provider-agnostic* (default Gemini API Free Tier) dengan persona Claudia berbahasa Indonesia, output JSON terstruktur (`emotion`, `bubbles`, `tool_request`), retry ringan, dan *graceful parser fallback*.
4. Pengalaman chat ala LINE di frontend: antrean *multi-bubble* dengan indikator mengetik, ekspresi sprite dinamis, *quote-reply*, rendering kode aman (bebas XSS), error/retry inline, serta drawer/modal pengaturan API key.

---

## 2. Kondisi Kode M0 Saat Ini (Baseline)

Berdasarkan inspeksi repositori pasca-M0:
- `src-tauri/Cargo.toml`: `tauri` (`tray-icon`, `image-png`), `tauri-plugin-opener`, `serde`, `serde_json`, `toml`, `dirs`. Belum ada `rusqlite`, `reqwest`, `uuid`, `tokio`, atau `async-trait`.
- `src-tauri/src/config.rs`: Sudah mengelola `~/.config/claudia/config.toml` dengan section `[window]`, `[appearance]`, dan `[provider]` (`active`, `model`) memakai `#[serde(default)]`.
- `src-tauri/src/commands/`: Baru memiliki `window.rs` (`toggle_window`, `hide_window`, `show_window`).
- `src/`: Memiliki `lib/ipc.ts`, `components/{header,sprite-stage,chat-feed,composer}.ts`, `styles/{tokens,layout}.css`, dan `main.ts` dengan 3 pesan dummy lokal.
- Catatan kompatibilitas Linux/Wayland dari uji live M0: hindari `backdrop-filter` pada `.app-shell` dan animasi berat GPU agar WebKitGTK 2.54.4 tetap stabil di Hyprland/Wayland.

---

## 3. Struktur Folder Target M1

### Backend (`src-tauri/`)
```text
src-tauri/
  Cargo.toml                  # Tambah rusqlite (bundled), reqwest (json, rustls-tls),
                              # uuid (v4), tokio (time), async-trait
  src/
    lib.rs                    # Wiring ConfigState, SecretsState, DbState, & IPC commands M1
    config.rs                 # Tambah LlmConfig ([llm]) backward-compatible dengan M0
    secrets.rs                # Env CLAUDIA_GEMINI_API_KEY -> ~/.config/claudia/secrets.toml (0600)
    db/
      mod.rs                  # Init SQLite (~/.local/share/claudia/claudia.db), migrasi, DbState
      queries.rs              # CRUD sessions & messages, load riwayat + reply preview
    llm/
      mod.rs                  # Trait LlmProvider, Emotion, LlmMessage, ClaudiaReply, LlmError,
                              # & parse_claudia_reply() + unit tests
      persona.rs              # System prompt Claudia (Dia Viekone) & aturan JSON multi-bubble
      gemini.rs               # Client REST Gemini generateContent + responseSchema + retry 429/503
    commands/
      mod.rs                  # Ekspor modul window, secrets, chat
      window.rs               # Tetap dari M0
      secrets.rs              # IPC: get_api_key_status, set_api_key, clear_api_key
      chat.rs                 # IPC: load_chat_history, send_message, reset_chat_session
```

### Frontend (`src/`)
```text
src/
  main.ts                     # Bootstrap config + API key status + loadChatHistory + wiring alur chat
  lib/
    ipc.ts                    # Tambah tipe & invoke wrapper untuk secrets & chat commands
    bubble-queue.ts           # Antrean multi-bubble (typing indicator, jeda 450–900ms, cancelable)
    safe-render.ts            # Renderer DOM aman (text, inline code, fenced code block — tanpa innerHTML)
  components/
    header.ts                 # Tambah tombol ikon API Key (dengan badge status) & tombol Reset Session
    sprite-stage.ts           # Fallback 3 tahap: /sprites/<emotion>.png -> /sprites/neutral.png -> monogram
    chat-feed.ts              # Quote-reply trigger & preview, safe-render, typing indicator, error/retry banner
    composer.ts               # Preview quote-reply + tombol batal, lock saat busy, Enter/Shift+Enter
    api-key-modal.ts          # Modal/drawer ringkas untuk cek status, simpan, dan hapus Gemini API key
  styles/
    tokens.css                # Token tambahan untuk code block, banner error, & modal
    layout.css                # Styling typing indicator, quote-reply, code block, modal API key
```

---

## 4. Rencana Detail Per Area

### A. Penyimpanan API Key Aman & Konfigurasi LLM (`secrets.rs`, `config.rs`, `commands/secrets.rs`)

1. **Prioritas Pembacaan API Key (`src-tauri/src/secrets.rs`):**
   - **Prioritas 1:** Environment variable `CLAUDIA_GEMINI_API_KEY` (jika ada dan non-kosong setelah trim → `source = "env"`).
   - **Prioritas 2:** File lokal `~/.config/claudia/secrets.toml` (via `dirs::config_dir()/claudia/secrets.toml` → `source = "file"`).
   - Jika belum ada saat `set_api_key` (atau inisialisasi aman), buat direktori `~/.config/claudia/` dan tulis `secrets.toml` dengan permission **`0600`** di Linux/Unix (`std::os::unix::fs::PermissionsExt::from_mode(0o600)`).
   - Skema `secrets.toml`:
     ```toml
     gemini_api_key = ""
     ```
2. **Keamanan Data Rahasia:**
   - API key tidak pernah di-hardcode di repo, tidak pernah ditulis ke `config.toml`, tidak pernah dicetak ke log/error, dan **tidak pernah dikirim mentah ke frontend**.
   - Frontend hanya menerima struct `ApiKeyStatus`:
     ```rust
     pub struct ApiKeyStatus {
         pub has_api_key: bool,
         pub source: String,                 // "env" | "file" | "none"
         pub masked_preview: Option<String>, // misal "AIza••••9xQ2"
     }
     ```
3. **Konfigurasi LLM di `config.toml` (Backward-Compatible dengan M0):**
   - Tambahkan section `[llm]` pada `AppConfig` di `src-tauri/src/config.rs` dengan `#[serde(default)]` sambil tetap mempertahankan `provider: ProviderConfig` agar file `config.toml` eksisting dari M0 tetap valid tanpa error parsing:
     ```toml
     [llm]
     provider = "gemini"
     model = "gemini-3.8-flash"
     temperature = 0.75
     max_history_messages = 24
     ```
   - Nilai `model` dibaca dinamis dari `config.llm.model` saat memanggil endpoint Gemini sehingga pengguna dapat menggantinya lewat `config.toml` tanpa mengubah kode.
4. **IPC Commands (`src-tauri/src/commands/secrets.rs`):**
   - `get_api_key_status() -> Result<ApiKeyStatus, String>`
   - `set_api_key(api_key: String) -> Result<ApiKeyStatus, String>` (validasi non-kosong setelah trim, simpan ke `secrets.toml` dengan mode `0600`, lalu kembalikan status terbaru)
   - `clear_api_key() -> Result<ApiKeyStatus, String>` (kosongkan key di `secrets.toml` dengan mode `0600`, kembalikan status terbaru; jika env var masih aktif, `source` tetap `"env"` dan UI memberi keterangan jelas)

---

### B. Database SQLite Lokal (`src-tauri/src/db/`)

1. **Lokasi & Inisialisasi (`src-tauri/src/db/mod.rs`):**
   - Menggunakan `rusqlite` dengan fitur `bundled` (tanpa ketergantungan versi `libsqlite3` sistem).
   - Lokasi database: `dirs::data_local_dir()` → `~/.local/share/claudia/claudia.db` (auto-create direktori `~/.local/share/claudia/` jika belum ada).
   - Aktifkan `PRAGMA foreign_keys = ON;` dan `PRAGMA journal_mode = WAL;`.
   - Kelola koneksi melalui `DbState(Mutex<Connection>)` yang didaftarkan ke `app.manage(...)`. **Penting:** lock `Mutex` hanya dipegang saat query singkat (tidak pernah ditahan melewati `await` panggilan HTTP LLM).
2. **Skema Tabel (Siap Ekspansi M5 Multi-Karakter):**
   ```sql
   CREATE TABLE IF NOT EXISTS sessions (
     id TEXT PRIMARY KEY,
     title TEXT NOT NULL,
     created_at INTEGER NOT NULL,
     updated_at INTEGER NOT NULL
   );

   CREATE TABLE IF NOT EXISTS messages (
     id TEXT PRIMARY KEY,
     session_id TEXT NOT NULL,
     role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
     character_id TEXT,
     content TEXT NOT NULL,
     emotion TEXT,
     reply_to_id TEXT,
     created_at INTEGER NOT NULL,
     FOREIGN KEY (session_id) REFERENCES sessions(id) ON DELETE CASCADE
   );

   CREATE INDEX IF NOT EXISTS idx_messages_session_created
     ON messages (session_id, created_at);
   ```
   - `role`: `"user"` (`character_id = NULL`) atau `"assistant"` (`character_id = "claudia"`).
   - `created_at` / `updated_at`: Unix epoch dalam milidetik (`i64`).
   - ID `sessions` dan `messages`: UUID v4 (`uuid` crate).
3. **Operasi Utama (`src-tauri/src/db/queries.rs`):**
   - `ensure_default_session(conn)` → jika tabel `sessions` kosong, otomatis buat 1 sesi awal (`"Obrolan Utama"`).
   - `get_active_session(conn)` → mengembalikan sesi terbaru berdasarkan `updated_at DESC LIMIT 1`.
   - `load_recent_messages(conn, session_id, limit)` → mengambil `limit` pesan terbaru lalu mengurutkannya kronologis (`ASC`), lengkap dengan `LEFT JOIN` ke `messages` untuk mengambil cuplikan pesan target bila `reply_to_id` terisi.
   - `insert_message(conn, ...)` → menyisipkan pesan baru dan memperbarui `sessions.updated_at`.
   - `delete_message_by_id(conn, id)` → dipakai untuk rollback bersih bila request LLM gagal sebelum mendapat balasan (mencegah pesan user ganda saat pengguna klik Retry).
   - `create_session(conn, title)` → membuat sesi baru bersih dan langsung menjadi sesi aktif.

---

### C. Provider-Agnostic LLM Layer & Persona Claudia (`src-tauri/src/llm/`)

1. **Abstraksi & Kontrak (`src-tauri/src/llm/mod.rs`):**
   - Enum `Emotion`:
     `Neutral`, `Happy`, `Thinking`, `Smug`, `Worried`, `Annoyed` (`#[serde(rename_all = "lowercase")]`).
   - Struct `LlmMessage`:
     `role: MessageRole` (`User | Assistant`), `content: String`, `reply_to_snippet: Option<String>`.
   - Struct `LlmRequest`:
     `system_prompt: String`, `messages: Vec<LlmMessage>`, `temperature: f32`.
   - Struct `ClaudiaReply`:
     `emotion: Emotion`, `bubbles: Vec<String>`, `tool_request: Option<serde_json::Value>`.
   - Trait `LlmProvider` (`#[async_trait]`):
     ```rust
     #[async_trait]
     pub trait LlmProvider: Send + Sync {
         async fn generate(&self, request: &LlmRequest) -> Result<ClaudiaReply, LlmError>;
     }
     ```
   - Enum `LlmError`: `MissingApiKey`, `InvalidApiKey`, `RateLimited`, `ServiceUnavailable`, `Timeout`, `Network(String)`, `ProviderError(String)` — lengkap dengan helper `.to_user_message()` berbahasa Indonesia yang ramah dan tidak membocorkan secret.
2. **Graceful JSON Parser (`parse_claudia_reply` di `src-tauri/src/llm/mod.rs`):**
   - Langkah parsing tahan banting:
     1. Trim whitespace; jika teks dibungkus code fence (` ```json ... ``` ` atau ` ``` ... ``` `), kupas fence tersebut.
     2. Parse JSON ke struct perantara dengan `emotion: Option<String>`, `bubbles: Option<Vec<String>>`, `tool_request: Option<serde_json::Value>`.
     3. Jika gagal, cari blok `{ ... }` terluar lalu coba parse ulang.
     4. Normalisasi `emotion` (case-insensitive; nilai tak dikenal → `Emotion::Neutral`), bersihkan bubble kosong; jika array `bubbles` kosong namun teks mentah ada, isi `bubbles` dengan `[raw_cleaned]`.
     5. Jika semua parsing gagal, fallback aman ke:
        `ClaudiaReply { emotion: Emotion::Neutral, bubbles: vec![raw_trimmed], tool_request: None }`.
   - Dilengkapi **unit test Rust** untuk: JSON valid, JSON dibungkus markdown code fence, teks non-JSON mentah, emosi tak dikenal, dan array bubble kosong.
3. **Persona Claudia (`src-tauri/src/llm/persona.rs`):**
   - System prompt **Claudia (Dia Viekone)** dalam bahasa Indonesia yang natural: lembut, cerdas, penuh rasa ingin tahu soal teknis/kode, perhatian terhadap pengguna, sesekali *playful* tanpa berlebihan.
   - Aturan ketat format balasan:
     - Wajib mengembalikan JSON valid: `{ "emotion": "...", "bubbles": ["..."], "tool_request": null }`.
     - Nilai `emotion` hanya dari 6 pilihan: `neutral`, `happy`, `thinking`, `smug`, `worried`, `annoyed`.
     - Untuk obrolan santai: pecah menjadi 1–3 bubble pendek ala LINE yang ritmis dan alami.
     - Untuk penjelasan kode/teknis: cukup 1 bubble pengantar singkat + 1 bubble penjelasan rapi (boleh memakai inline code / fenced code block).
     - `tool_request` selalu `null` pada M1.
4. **Gemini Client (`src-tauri/src/llm/gemini.rs`):**
   - Menggunakan `reqwest::Client` (`rustls-tls`, `json`) dengan timeout **30 detik**.
   - Endpoint: `https://generativelanguage.googleapis.com/v1beta/models/{config.llm.model}:generateContent`.
   - Mengirim API key lewat HTTP header `x-goog-api-key` (bukan di query string URL agar tidak bocor di log/error).
   - Payload:
     - `system_instruction` berisi prompt dari `persona.rs`.
     - `contents`: konversi riwayat pesan (`user` → `"user"`, `assistant` → `"model"`). Jika sebuah pesan punya `reply_to_snippet`, sisipkan prefiks konteks singkat `[Membalas: "<snippet>"]\n` agar model memahami pesan mana yang di-quote.
     - `generationConfig`: `temperature`, `responseMimeType: "application/json"`, serta `responseSchema` terstruktur untuk `emotion` (enum 6 nilai), `bubbles` (array of string), dan `tool_request` (nullable).
   - **Retry ringan:** Jika menerima HTTP `429` atau `503`, lakukan maksimal **2x retry** dengan backoff (`~800ms`, lalu `~1800ms`).
   - **Error mapping ramah pengguna:**
     - API key belum diset → arahkan pengguna membuka pengaturan kunci di header.
     - HTTP `400`/`401`/`403` (key invalid/ditolak) → pesan jelas untuk memeriksa Gemini API key.
     - HTTP `429` → pesan rate limit Gemini Free Tier.
     - HTTP `503` → pesan server Gemini sedang sibuk.
     - Timeout / offline → pesan koneksi terputus atau timeout 30 detik.

---

### D. IPC Chat Commands (`src-tauri/src/commands/chat.rs`)

Semua command terdaftar di `tauri::generate_handler!` pada `src-tauri/src/lib.rs`:
1. `load_chat_history(limit: Option<usize>) -> Result<ChatHistoryPayload, String>`
   - Default `limit = 50` (dibatasi aman misal `1..=200`).
   - Mengembalikan `{ session_id, title, messages }` di mana setiap pesan memuat `id`, `session_id`, `role`, `character_id`, `content`, `emotion`, `reply_to_id`, `reply_to_preview` (`{ id, sender, snippet } | null`), dan `created_at`.
2. `send_message(content: String, reply_to_id: Option<String>) -> Result<SendMessagePayload, String>`
   - Trim & validasi `content` tidak kosong.
   - Ambil API key dari `secrets.rs`; jika belum ada, langsung kembalikan error terstruktur/ramah tanpa menulis ke DB.
   - Simpan pesan user ke SQLite (`role = "user"`, `character_id = None`, `reply_to_id`).
   - Ambil jendela riwayat terakhir sesuai `config.llm.max_history_messages` (default `24`), termasuk konteks `reply_to_preview`.
   - Lepaskan lock DB → panggil `GeminiProvider::generate(...)` secara async.
   - Jika panggilan LLM gagal: hapus pesan user sementara tersebut (rollback ringan agar tombol Retry di UI tidak menghasilkan duplikasi pesan user) lalu kembalikan pesan error ramah pengguna.
   - Jika sukses: simpan setiap item dalam `reply.bubbles` ke SQLite sebagai pesan `assistant` (`character_id = Some("claudia")`, `emotion = Some(reply.emotion)`), lalu kembalikan `{ session_id, user_message, assistant_messages, emotion }`.
3. `reset_chat_session() -> Result<ChatHistoryPayload, String>`
   - Membuat sesi baru di SQLite dan mengembalikan payload sesi baru dengan `messages: []`.

---

### E. Frontend LINE-Style Chat & UX (`src/`)

1. **Startup & Riwayat Nyata (`src/main.ts`, `src/lib/ipc.ts`):**
   - Menghapus `DUMMY_MESSAGES` M0.
   - Saat startup: panggil `getConfig()`, `getConfigPath()`, `getApiKeyStatus()`, dan `loadChatHistory()`.
   - Jika `messages` kosong pada sesi baru, tampilkan pesan sambutan awal ringan dari Claudia di feed (bersifat visual sambutan sesi kosong, bukan data duplikat di DB).
   - Jika `has_api_key === false`, buka modal setup API key secara otomatis (bisa ditutup kapan saja).
2. **Multi-Bubble Queue (`src/lib/bubble-queue.ts`):**
   - Mengelola animasi pengiriman balasan Claudia satu per satu:
     1. Tampilkan indikator *"Claudia sedang mengetik..."* di bawah chat feed.
     2. Hitung jeda dinamis per bubble berdasarkan panjang teks: `clamp(450 + text.length * 9, 450, 900)` ms.
     3. Setelah jeda, tampilkan bubble pertama, sembunyikan sementara/pertahankan indikator mengetik selama masih ada bubble tersisa, auto-scroll mulus, dan perbarui ekspresi `sprite-stage.ts`.
     4. Setelah bubble terakhir tampil, sembunyikan indikator mengetik.
   - Menyediakan `cancel()` agar antrean berhenti bersih saat pengguna menekan **Reset Session**.
3. **Sprite Stage Dinamis (`src/components/sprite-stage.ts`):**
   - Fallback berantai 3 tahap tanpa broken image:
     1. `/sprites/<emotion>.png`
     2. Jika gagal dan `<emotion> !== "neutral"`, otomatis coba `/sprites/neutral.png`.
     3. Jika `/sprites/neutral.png` juga belum ada, tampilkan monogram `CD` / `Dia Viekone`.
   - Badge ekspresi beraksen *soft-gold* (`#e8c56e`) selalu diperbarui mengikuti `emotion` balasan terbaru.
4. **Chat Feed ala LINE (`src/components/chat-feed.ts`, `src/lib/safe-render.ts`):**
   - **Quote-Reply:** Tombol **Reply** ringkas muncul saat hover/fokus pada bubble. Mengklik Reply mengisi target *quote-reply* di composer. Bubble yang memiliki `reply_to_preview` menampilkan blok kutipan kecil (`Claudia` / `You` + cuplikan ringkas) di atas isi pesan.
   - **Safe Text & Code Rendering (`safe-render.ts`):**
     - Menggunakan DOM API murni (`document.createTextNode`, `<pre><code>`, `<code>`) — **dilarang memakai `innerHTML` mentah** untuk konten pesan agar 100% bebas XSS.
     - Mendukung teks biasa dengan newline, inline code (`` `kode` ``), dan fenced code block (```` ```lang ... ``` ````) dengan tampilan monospace kompak & scroll horizontal aman di lebar `420px`.
   - **Typing Indicator & Inline Error Banner:**
     - Indikator *"Claudia sedang mengetik..."* dengan animasi ringan.
     - Banner error inline di bagian bawah feed saat request gagal, lengkap dengan tombol **Coba Lagi** (mengirim ulang pesan terakhir & `reply_to_id` yang sama) serta tombol pintas **Atur API Key** bila error terkait API key.
5. **Composer (`src/components/composer.ts`):**
   - Bar preview *quote-reply* di atas input (nama pengirim target + potongan pesan + tombol batal `×`).
   - State `setBusy(true/false)` mengunci textarea dan tombol kirim selama request & animasi balasan berlangsung.
   - Tetap mendukung `Enter` untuk kirim dan `Shift+Enter` untuk baris baru.
6. **Header & API Key Modal (`src/components/header.ts`, `src/components/api-key-modal.ts`):**
   - Header menambah 2 tombol ikon kecil (dengan `mousedown.stopPropagation()` agar tidak memicu drag):
     - Ikon **Reset Session** (sesi baru bersih).
     - Ikon **API Key** (kunci) dengan titik indikator kecil bila API key belum diset.
   - Modal/drawer API key bergaya *dark frosted glass minimalist*:
     - Menampilkan status (`Aktif via env`, `Tersimpan di secrets.toml`, atau `Belum diatur`) dan `masked_preview`.
     - Input `type="password"` untuk menempelkan Gemini API key + tombol **Simpan**, **Hapus**, dan **Tutup**.

---

## 5. Out of Scope M1

Hal-hal berikut **tidak dikerjakan pada M1** dan tetap berada di milestone selanjutnya:
- Tidak ada pembacaan sistem Linux (`wl-paste`, `sensors`, `playerctl`, `hyprctl`, RAM/CPU) → M2.
- Tidak ada input multimodal / screenshot → M2.
- Tidak ada proactive background watcher, mode fokus, atau eksekusi aksi lokal → M3.
- Tidak ada ekstraksi memori jangka panjang, stiker chibi, atau multi-provider switcher UI → M4.
- Tidak ada halaman settings diagnostik lengkap, Android companion bridge, atau mode grup multi-karakter → M5.
- Tidak ada packaging distro (`.deb`, `.rpm`, AppImage, Flatpak, AUR).

---

## 6. Urutan Implementasi Saat Eksekusi

1. **Dependencies & Config/Secrets Backend:** Perbarui `src-tauri/Cargo.toml`, perluas `config.rs` (`[llm]` backward-compatible), buat `secrets.rs` & `commands/secrets.rs`.
2. **Database SQLite:** Buat `src-tauri/src/db/{mod.rs,queries.rs}` dengan migrasi tabel `sessions` & `messages` serta inisialisasi di `lib.rs`.
3. **LLM Layer & Persona:** Buat `src-tauri/src/llm/{mod.rs,persona.rs,gemini.rs}` termasuk `parse_claudia_reply` + unit test Rust.
4. **Chat IPC Commands:** Buat `src-tauri/src/commands/chat.rs`, update `commands/mod.rs` dan `lib.rs`.
5. **Frontend Libs & Komponen:** Update `src/lib/ipc.ts`, buat `bubble-queue.ts`, `safe-render.ts`, `api-key-modal.ts`, perbarui `header.ts`, `sprite-stage.ts`, `chat-feed.ts`, `composer.ts`, `main.ts`, serta `tokens.css` & `layout.css`.
6. **Verifikasi Otomatis & Uji Live:** Jalankan seluruh gerbang compile, unit test Rust, dan checklist uji live.

---

## 7. Checklist Verifikasi M1

### Verifikasi Compile & Unit Test (Wajib Lulus)
- [ ] `npx tsc --noEmit` lulus tanpa error (`strict: true`).
- [ ] `npm run build` lulus tanpa error (termasuk tanpa file sprite di `public/sprites/`).
- [ ] `cargo check --manifest-path src-tauri/Cargo.toml` lulus tanpa error dan tanpa warning tak perlu.
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml` lulus, minimal mencakup unit test untuk `parse_claudia_reply` (JSON valid, JSON dalam code fence, teks non-JSON mentah, emosi tak dikenal, dan bubbles kosong).

### Verifikasi Runtime & Fungsionalitas (Uji Live via `npm run tauri dev` / `npm run dev:linux`)
- [ ] **API Key Aman:** Saat API key belum diset, modal API key muncul otomatis; menyimpan key membuat `~/.config/claudia/secrets.toml` dengan permission `0600` (`stat -c "%a" ~/.config/claudia/secrets.toml` → `600`); frontend hanya menampilkan status & preview tersamar, tidak pernah raw key; env var `CLAUDIA_GEMINI_API_KEY` mengungguli `secrets.toml`.
- [ ] **Config Backward-Compatible:** `~/.config/claudia/config.toml` lama dari M0 tetap dimuat tanpa error, dengan default `llm.provider = "gemini"`, `llm.model = "gemini-3.8-flash"`, `llm.temperature = 0.75`, `llm.max_history_messages = 24`.
- [ ] **Persistensi SQLite:** File `~/.local/share/claudia/claudia.db` terbuat otomatis beserta session default; pesan user & balasan Claudia tersimpan dan muncul kembali setelah aplikasi ditutup (`Quit`) lalu dijalankan ulang.
- [ ] **Chat Gemini & Persona LINE:** Mengirim obrolan santai menghasilkan 1–3 bubble pendek berbahasa Indonesia dengan persona Claudia, muncul bertahap melalui indikator *"Claudia sedang mengetik..."* (jeda ~450–900 ms) dan auto-scroll.
- [ ] **Ekspresi Sprite:** Badge ekspresi & sprite stage diperbarui sesuai `emotion` balasan dengan fallback rapi (`/sprites/<emotion>.png` → `/sprites/neutral.png` → monogram).
- [ ] **Quote-Reply & Safe Code Rendering:** Klik Reply pada bubble menampilkan preview di composer dan kutipan ringkas di bubble terkirim; balasan berisi inline code / fenced code block ter-render rapi dan teks berisi tag HTML (misal `<script>alert(1)</script>`) tampil sebagai teks literal (bebas XSS).
- [ ] **Error Handling & Reset Session:** Key invalid / offline menampilkan banner error ramah pengguna dengan tombol Retry tanpa membuat pesan user ganda; tombol Reset Session membuat sesi baru bersih.
- [ ] **Disiplin Scope:** Tidak ada API key di repo dan tidak ada fitur M2–M5 yang masuk lebih awal.
