# Milestone 5 — Desktop Tools: Lucid Timer/Pomodoro, On-Demand Clipboard & Lightweight Web Search (`docs/m5-desktop-tools-plan.md`)

Dokumen ini berisi hasil **audit read-only** lingkungan Linux/Lucid serta rencana teknis implementasi **M5 — Desktop Tools** untuk **Claudia** (`com.anzu.claudia`).

> **Status:** Perencanaan (Menunggu Review & Persetujuan sebelum mengubah kode di `src/` atau `src-tauri/`).

---

## 1. Hasil Audit Read-Only

### A. Arsitektur Tool-Calling Claudia Saat Ini
- **Kontrak JSON & Parser ([llm/mod.rs](file:///home/anzu/Documents/Coding%20Project/claudia/src-tauri/src/llm/mod.rs)):** `ClaudiaReply` memakai struct datar `ToolRequest { action: String, target: Option<String>, value: Option<String>, reason: String }` dengan normalisasi aman (menerima string/angka/bool untuk `target` & `value`).
- **Gemini Schema ([llm/gemini.rs](file:///home/anzu/Documents/Coding%20Project/claudia/src-tauri/src/llm/gemini.rs#L104-L133)):** Menggunakan `OBJECT` datar dengan `enum` daftar aksi agar stabil di `gemini-3.5-flash-lite` dan `gemini-3.8-flash`.
- **Validator & Executor ([actions/validator.rs](file:///home/anzu/Documents/Coding%20Project/claudia/src-tauri/src/actions/validator.rs), [actions/mod.rs](file:///home/anzu/Documents/Coding%20Project/claudia/src-tauri/src/actions/mod.rs)):** Semua aksi lokal melewati allowlist ketat dan dieksekusi dengan `Command::new(...)` tanpa shell arbitrer, dengan alur konfirmasi eksplisit (**Izinkan** / **Selalu Izinkan** / **Tolak**).
- **Perbedaan Pola Eksekusi yang Dibutuhkan di M5:**
  - Aksi M3 (`media_control`, `open_url`, `set_timer`, `launch_app`, dll.) adalah *one-shot side-effect actions* (dijalankan setelah balasan Claudia).
  - Tool M5 baru `read_clipboard` dan `web_search` adalah **read-only information-gathering tools** yang memerlukan **siklus 2-langkah** (*Turn 1: pilih tool → Backend eksekusi tool → Turn 2: LLM merangkum jawaban natural berdasarkan hasil tool*).

### B. Audit Lucid (Quickshell) via `qs list` & `qs ipc show`
- **Instance Aktif:** `qs list` mendeteksi instance Lucid berjalan (`/home/anzu/.config/quickshell/shell.qml`, Wayland `wayland-1`).
- **Target IPC `timer` Sudah Tersedia Secara Native di Lucid!** Tidak perlu memodifikasi konfigurasi QML / menambah `IpcHandler` baru di Lucid:
  ```text
  target timer
    function pomodoro(): void
    function pomodoroSkip(): void
    function status(): string
    function pomodoroAdd(minutes: int): void
    function stopwatch(): void
    function start(seconds: int): void
    function pomodoroStop(): void
  ```
- **Uji Baca Status:** `qs ipc call timer status` merespons langsung dengan `idle` (<10 ms).
- **Catatan Penting Parameter:** `timer start` menerima **`seconds: int` (detik)**, sedangkan `timer pomodoroAdd` menerima **`minutes: int` (menit)**. Backend Rust wajib mengonversi input menit user ke detik (`minutes * 60`) saat memanggil `qs ipc call timer start`.

### C. Audit `wl-paste` (Wayland Clipboard)
- **Tersedia:** `/usr/bin/wl-paste` (`wl-clipboard 2.3.0`).
- **Modul Siap Pakai:** [context/clipboard.rs](file:///home/anzu/Documents/Coding%20Project/claudia/src-tauri/src/context/clipboard.rs) sudah memiliki `read_wl_clipboard(max_chars)` dengan `wl-paste --no-newline`, timeout 1.5 detik, penanganan clipboard kosong/non-teks, dan pemotongan karakter `truncate_chars`.

---

## 2. Ruang Lingkup & Desain Teknis M5

### Bagian 1 — Lucid Timer & Pomodoro Tool (Opsi A)
1. **Upgrade Aksi `set_timer` (Sudah Ada di Validator):**
   - Schema: `action = "set_timer"`, `target = "<label singkat>"`, `value = "<angka menit>"` (1–240 menit).
   - **Eksekusi Utama (Lucid IPC):** Jalankan `qs ipc call timer start <duration_mins * 60>` via `tokio::process::Command` dengan timeout 2 detik.
   - **Graceful Fallback:** Jika binary `qs` tidak ada atau `qs ipc call` gagal (misal Lucid sedang tidak berjalan), otomatis fallback ke timer internal Claudia (`tokio::time::sleep` + `notify-send` + pesan proaktif saat selesai) sehingga fitur tetap berfungsi di compositor Linux lain.
2. **Aksi Baru `pomodoro_control`:**
   - Schema datar:
     - `action = "pomodoro_control"`
     - `target`: `"start" | "stop" | "skip" | "add" | "status"` (dengan normalisasi alias aman misal `"resume"` → `"start"`, `"pause"` → `"stop"`).
     - `value`: angka menit (1–60) khusus untuk `target = "add"`, `null` untuk lainnya.
   - **Pemetaan ke Lucid IPC (`qs ipc call timer ...`):**
     - `start` → `qs ipc call timer pomodoro`
     - `stop` → `qs ipc call timer pomodoroStop`
     - `skip` → `qs ipc call timer pomodoroSkip`
     - `add` → `qs ipc call timer pomodoroAdd <minutes>`
     - `status` → `qs ipc call timer status` (mengembalikan status saat ini).
   - **Fallback:** Jika Lucid tidak aktif, kembalikan pesan ramah bahwa kontrol Pomodoro membutuhkan Lucid (Quickshell) berjalan, dan sarankan memakai Mode Fokus/Timer Claudia.
   - **Keamanan:** Tetap melalui alur konfirmasi eksplisit / `always_allowed_actions` (`AGENTS.md` least privilege), tanpa shell arbitrer.

### Bagian 2 — On-Demand Clipboard Reader Tool (`read_clipboard`)
1. **Schema Tool:**
   - `action = "read_clipboard"`, `target = null`, `value = null`, `reason = "<alasan singkat>"`.
2. **Aturan Privasi & Trigger:**
   - **Tidak pernah** membaca clipboard secara otomatis pada obrolan biasa.
   - HANYA dipicu oleh LLM ketika user secara eksplisit merujuk ke teks/error/link yang baru di-copy (contoh: *"cek error yang barusan aku copy"*, *"rapikan teks di clipboard"*).
   - Mendukung opsi konfigurasi `[actions].auto_allow_read_tools` (default `true` untuk tool read-only seperti `read_clipboard` & `web_search` karena tidak mengubah state sistem, namun tetap menampilkan status transparan di UI saat berjalan; bisa diset `false` di `config.toml` jika user ingin konfirmasi manual).
3. **Eksekusi & Batas Konteks:**
   - Memanggil `crate::context::clipboard::read_wl_clipboard(max_chars)` dengan batas efektif `min(config.context.max_clipboard_chars, 2500)` (naikkan default `max_clipboard_chars` ke `2500` atau gunakan cap `2500` khusus tool ini) agar aman untuk *context window* 4096 token `qwen2.5:3b`.
   - Bila clipboard kosong, berisi gambar/non-teks, atau timeout: kembalikan catatan gagal yang rapi ke LLM Turn 2 agar Claudia memberi tahu user dengan santai tanpa error crash.

### Bagian 3 — Lightweight Web Search Tool (`web_search`)
1. **Modul Baru:** `src-tauri/src/actions/web_search.rs` (diekspor lewat `actions/mod.rs`).
2. **Schema Tool:**
   - `action = "web_search"`, `target = "<query pencarian>"` (maks 200 karakter, disanitasi dari karakter kontrol), `value = null`, `reason = "<alasan singkat>"`.
3. **Fetch & Parsing Ringan (Tanpa API Key Berbayar):**
   - Menggunakan `shared_llm_client()` (`reqwest::Client` bersama dari M4.5) dengan per-request timeout **8 detik** dan header `User-Agent` browser desktop standar.
   - Endpoint utama: **DuckDuckGo HTML** (`https://html.duckduckgo.com/html/?q=<url_encoded_query>`), dengan fallback ke **DuckDuckGo Lite** (`https://lite.duckduckgo.com/lite/?q=<url_encoded_query>`).
   - **Parser HTML Ringan (Zero Heavy Crates):**
     - Ekstrak **3–5 hasil teratas**: `title`, `url` (decode parameter redirect `uddg=` bila ada), dan `snippet`.
     - Strip seluruh tag HTML (`<...>`), normalisasi whitespace, dan decode entitas HTML umum (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&#39;`, `&#x27;`, `&nbsp;`).
     - Batasi total output hasil pencarian maksimal **1800 karakter** (~450 token) agar tetap cepat dan tidak memenuhi konteks `qwen2.5:3b` maupun `gemini-3.5-flash-lite`.
   - **Resiliensi:** Jika jaringan offline, timeout, hasil kosong, atau terkena halaman blokir/anti-bot, kembalikan pesan kegagalan netral ke Turn 2 (TIDAK mencoba bypass anti-bot/CAPTCHA) sehingga Claudia menjawab jujur bahwa pencarian sedang tidak tersedia.

### Bagian 4 — Alur 2-Langkah (*Tool-Use Synthesis*), Prompt Budget & Indikator UI
1. **Siklus Eksekusi di `src-tauri/src/commands/chat.rs`:**
   - **Turn 1:** Panggil LLM seperti biasa.
   - Cek apakah `reply.tool_request` adalah *read-only synthesis tool* (`read_clipboard` atau `web_search`):
     - Jika **ya**:
       1. Emit event Tauri `claudia://tool-status` ke frontend (`{ stream_id, label }` — misal `"Membaca clipboard..."` atau `"Claudia sedang mencari info..."`).
       2. Eksekusi tool secara asinkron di backend.
       3. Bangun pesan internal Turn 2 berisi `[Hasil Tool: <nama>]\n<ringkasan hasil>` + instruksi tegas bahwa `tool_request` WAJIB `null` (maksimal **1 putaran tool per pesan user** → mustahil *infinite loop*).
       4. Panggil LLM Turn 2 (tetap mendukung SSE streaming untuk Ollama lokal) dan simpan hanya bubble jawaban akhir Turn 2 ke SQLite.
     - Jika **bukan** (aksi side-effect seperti `set_timer`, `pomodoro_control`, `media_control`, dll.):
       - Jika `always_allowed_actions` aktif, emit `claudia://tool-status` (`"Menyetel timer Lucid..."`), eksekusi aksi, lalu kembalikan `auto_executed_action`; jika belum diizinkan permanen, kembalikan `pending_action` untuk kartu konfirmasi seperti M3.
2. **Prompt Budget & Reliabilitas `qwen2.5:3b` ([llm/persona.rs](file:///home/anzu/Documents/Coding%20Project/claudia/src-tauri/src/llm/persona.rs) & [llm/gemini.rs](file:///home/anzu/Documents/Coding%20Project/claudia/src-tauri/src/llm/gemini.rs)):**
   - Perbarui `enum` `action` di `gemini.rs` `responseSchema` menambahkan `"pomodoro_control"`, `"read_clipboard"`, dan `"web_search"`.
   - Padatkan daftar tool di `persona.rs` menjadi **1 baris sangat ringkas per tool** (hemat token, tetap 100% statis demi KV cache Ollama) dan tambahkan aturan tegas:
     - `read_clipboard` hanya jika user menyebut teks/error yang baru di-copy.
     - `web_search` hanya jika butuh info terbaru/fakta eksternal yang tidak diketahui pasti.
     - `pomodoro_control` untuk kontrol Pomodoro Lucid; `set_timer` untuk timer durasi menit.
3. **Indikator Status Real-Time di Frontend (`src/components/chat-feed.ts`, `src/main.ts`, `src/lib/ipc.ts`):**
   - Perluas `chatFeedController.showTyping(label?: string)` agar teks indikator mengetik bisa berubah dinamis (default: `"Claudia sedang mengetik"`, berubah ke `"Claudia sedang mencari info"`, `"Membaca clipboard"`, atau `"Menyetel timer Lucid"` saat menerima event `claudia://tool-status`, dan otomatis kembali ke default saat selesai).
   - Jika Turn 1 pada Ollama lokal sempat men-stream bubble pengantar sementara lalu masuk ke `claudia://tool-status`, bersihkan placeholder sementara Turn 1 agar jawaban akhir Turn 2 tampil bersih tanpa duplikasi.

---

## 3. Out of Scope M5 (Fase Ini)

- Tidak memodifikasi file konfigurasi Lucid (`/home/anzu/.config/quickshell/`).
- Tidak menambahkan eksekusi perintah shell bebas atau pembacaan clipboard otomatis di latar belakang.
- Belum mencakup Android companion bridge (LAN/Tailscale), mode grup multi-karakter, maupun packaging distro (`.deb`/AppImage/AUR).

---

## 4. Checklist Verifikasi M5

### A. Gerbang Compile & Unit Test Wajib
1. `npx tsc --noEmit` — 0 error.
2. `npm run build` — bundle Vite bersih.
3. `cargo check --manifest-path src-tauri/Cargo.toml` — 0 error, 0 warning.
4. `cargo test --manifest-path src-tauri/Cargo.toml` — semua 43 test lama tetap lulus + unit test baru untuk:
   - Validator `pomodoro_control` (`start`, `stop`, `skip`, `add` dengan/tanpa menit, `status`, dan penolakan target ilegal), `read_clipboard`, serta `web_search` (query kosong/terlalu panjang/karakter kontrol).
   - Konversi durasi menit → detik untuk argumen `qs ipc call timer start`.
   - Parser HTML DuckDuckGo (`web_search.rs`): ekstraksi title/url/snippet, strip HTML tag, decode entitas HTML, decode redirect `uddg=`, dan batas total output <= 1800 karakter.
   - Pemotongan clipboard 2500 karakter (`truncate_chars`).

### B. Panduan Uji Live
1. **Lucid Timer & Pomodoro:**
   - Kirim *"set timer 5 menit buat istirahat"* → verifikasi timer 5 menit langsung berjalan di Lucid (`qs ipc call timer status` bukan `idle`).
   - Kirim *"mulai pomodoro"* lalu *"stop pomodoro"* → verifikasi Lucid Pomodoro menyala dan berhenti.
2. **On-Demand Clipboard:**
   - Copy potongan error Rust/TypeScript, lalu kirim *"coba bedah error yang barusan aku copy"* → verifikasi indikator *"Membaca clipboard..."* muncul singkat dan Claudia membedah isi clipboard.
3. **Lightweight Web Search:**
   - Kirim *"cariin info terbaru soal rilis Hyprland terbaru"* → verifikasi indikator *"Claudia sedang mencari info..."* muncul, lalu Claudia menjawab ringkas berdasarkan hasil pencarian (diuji pada `qwen2.5:3b` dan `gemini-3.5-flash-lite`).
