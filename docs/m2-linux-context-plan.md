# M2 Linux System Context & Multimodal Plan — Claudia

- **Milestone:** M2 — Konteks Linux Read-Only (MPRIS, Active Window, Telemetri, Clipboard Opt-in) & Multimodal Screenshot
- **Target Aplikasi:** Claudia (`com.anzu.claudia`) — Tauri v2 + Rust + Vanilla TypeScript + Vite
- **Status:** Perencanaan (Menunggu review sebelum eksekusi)

---

## 1. Tujuan Milestone M2

Memberikan Claudia kesadaran konteks desktop Linux secara **read-only**, ringan, dan sadar privasi, serta dukungan input **multimodal screenshot** & **clipboard opt-in**:
1. Membaca konteks ambient Linux saat pengguna mengirim pesan (lagu/video MPRIS, jendela aktif non-Claudia di Hyprland dengan filter privasi, serta statistik RAM & suhu sistem) secara cepat dan non-blocking.
2. Membaca clipboard hanya secara **opt-in / on-demand** lewat tombol eksplisit di composer.
3. Menangkap screenshot area (`slurp` + `grim`) atau layar (`grim`) dengan alur sembunyikan-sebentar jendela Claudia → capture → tampilkan kembali, dikompresi aman, lalu dikirim ke Gemini melalui `inlineData`.
4. Menyediakan kontrol UI minimalis (bar indikator konteks 1-klik toggle + tombol lampiran clipboard & screenshot di composer) dengan tetap mempertahankan palet **Obsidian & Starlight** dan kestabilan WebKitGTK Wayland.

---

## 2. Kondisi Kode & Lingkungan Saat Ini (Baseline)

Berdasarkan inspeksi repositori pasca-M1 dan lingkungan Linux saat ini:
- **Backend Rust:** Sudah memiliki `config.rs`, `secrets.rs`, `profile.rs`, `db/` (`sessions`, `messages`), `llm/` (`LlmProvider`, `GeminiProvider`, `persona.rs`), dan `commands/{window,secrets,chat}.rs`.
- **Dependencies:** `tokio` baru mengaktifkan fitur `["time"]` (belum ada `"process"`), dan belum ada crate `image` maupun `base64` di `src-tauri/Cargo.toml`.
- **Database SQLite:** Tabel `messages` di `~/.local/share/claudia/claudia.db` belum memiliki kolom metadata lampiran (`has_image`, `attachment_note`).
- **CLI Linux Terverifikasi Tersedia:** Seluruh utilitas target (`playerctl`, `hyprctl`, `sensors`, `wl-paste`, `grim`, `slurp`) sudah terpasang di `/usr/bin/`. Meski demikian, seluruh modul tetap wajib menerapkan *graceful fallback* ke `None` bila salah satu tool tidak tersedia di mesin Linux lain.
- **UI & Styling:** Menggunakan palet **Obsidian & Starlight** di `src/styles/{tokens,layout}.css` tanpa `backdrop-filter` pada `.app-shell` demi stabilitas WebKitGTK Wayland.

---

## 3. Struktur Folder Target M2

### Backend (`src-tauri/`)
```text
src-tauri/
  Cargo.toml                  # Update tokio (features = ["time", "process"]);
                              # tambah image (png, jpeg) & base64
  src/
    lib.rs                    # Daftarkan modul context & IPC commands context
    config.rs                 # Tambah ContextConfig ([context]) backward-compatible
    context/
      mod.rs                  # LinuxContextSnapshot, run_cmd_with_timeout,
                              # collect_ambient_context(), format_context_for_prompt()
      mpris.rs                # playerctl metadata + parse_playerctl_output() + unit tests
      window.rs               # hyprctl clients/activewindow + filter privasi + unit tests
      system.rs               # /proc/meminfo + sensors -j / sysfs + optional GPU + unit tests
      clipboard.rs            # wl-paste --no-newline (opt-in, truncate max_clipboard_chars)
      screenshot.rs           # hide -> slurp/grim -> show + resize/JPEG compress + base64
    db/
      mod.rs                  # Migrasi idempoten ALTER TABLE messages (has_image, attachment_note)
      queries.rs              # Perbarui MessageRecord & insert_message untuk metadata lampiran
    llm/
      mod.rs                  # Tambah LlmImageAttachment pada LlmMessage
      persona.rs              # Tambah panduan penggunaan konteks desktop secara natural/tidak dipaksakan
      gemini.rs               # Dukungan inlineData (mimeType + data base64) pada parts user
    commands/
      mod.rs                  # Ekspor modul context
      context.rs              # IPC: get_ambient_context_preview, read_clipboard_text, capture_screenshot
      chat.rs                 # Perluas send_message (ambient context, clipboard opt-in, image)
```

### Frontend (`src/`)
```text
src/
  lib/
    ipc.ts                    # Tambah ContextConfig, AmbientContextPreview, ClipboardPayload,
                              # ScreenshotCapture, dan parameter lampiran pada sendMessage()
  components/
    context-bar.ts            # Bar indikator konteks tipis (toggle 1-klik + ringkasan & refresh)
    composer.ts               # Tambah tombol Clipboard & Screenshot + attachment preview chips
    chat-feed.ts              # Tampilkan thumbnail/badge [Screenshot] & chip [Clipboard] di bubble user
  main.ts                     # Mount context-bar, hubungkan toggle konteks & alur kirim multimodal
  styles/
    layout.css                # Styling tipis context-bar, tombol lampiran, thumbnail preview & chips
```

---

## 4. Rencana Detail Per Area

### A. Konfigurasi Konteks & Privasi (`src-tauri/src/config.rs`)

Tambahkan struct `ContextConfig` pada `AppConfig` sebagai section `[context]` dengan `#[serde(default)]` agar 100% *backward-compatible* dengan `~/.config/claudia/config.toml` dari M0/M1:

```toml
[context]
enabled = true
include_mpris = true
include_active_window = true
include_system_stats = true
blocked_window_keywords = [
  "incognito",
  "private",
  "password",
  "keepass",
  "bitwarden",
  "wallet",
  "vault"
]
max_clipboard_chars = 2000
```

- Semua field memiliki default aman via `impl Default for ContextConfig`.
- Sinkronkan interface `ContextConfig` pada `src/lib/ipc.ts`.

---

### B. Modul Konteks Linux Read-Only (`src-tauri/src/context/`)

**Prinsip Keandalan Umum:**
- Seluruh pemanggilan CLI eksternal menggunakan helper async terpusat `run_cmd_with_timeout(program, args, timeout)` berbasis `tokio::process::Command` dengan `kill_on_drop(true)` dan timeout singkat (`1.5–2.0 detik`).
- Jika binary tidak ada, timeout, atau exit code non-zero → kembalikan `None` dengan rapi (tidak pernah panic, tidak pernah menggagalkan pengiriman chat).
- `collect_ambient_context(&ContextConfig)` menjalankan pembacaan `mpris`, `window`, dan `system` secara paralel memakai `tokio::join!` agar tambahan latensi sangat kecil.

1. **MPRIS (`src-tauri/src/context/mpris.rs`):**
   - Menjalankan `playerctl metadata --format '{{status}}||{{playerName}}||{{artist}}||{{title}}'` (timeout 1.5 detik).
   - Parser murni `parse_playerctl_output(raw: &str) -> Option<MprisContext>`:
     - Memecah 4 field dengan delimiter `||`.
     - Mengembalikan `None` bila status `Stopped` atau `title` kosong.
     - Menyimpan `status` (`Playing`/`Paused`), `player`, `artist`, dan `title`.
2. **Active Window Hyprland & Filter Privasi (`src-tauri/src/context/window.rs`):**
   - **Strategi Akurat di Hyprland:** Saat pengguna mengklik jendela Claudia untuk mengetik, jendela aktif secara teknis berpindah ke Claudia. Oleh karena itu:
     1. Panggil `hyprctl clients -j` (timeout 1.5 detik).
     2. Parse JSON daftar client (`class`, `title`, `initialTitle`, `focusHistoryID`, `mapped`).
     3. Saring keluar jendela Claudia sendiri (pencocokan case-insensitive `class`/`title`/`initialTitle` terhadap `"claudia"` dan `"com.anzu.claudia"`) serta jendela yang `mapped == false`.
     4. Pilih jendela non-Claudia dengan `focusHistoryID` terkecil (`>= 0`, biasanya `1`).
     5. Jika `hyprctl clients -j` gagal/kosong, fallback ke `hyprctl activewindow -j` (tetap menyaring jendela Claudia).
   - **Privacy Filter:** Cocokkan `class` dan `title` secara *case-insensitive* terhadap `config.context.blocked_window_keywords`. Jika cocok, judul & kelas asli **tidak pernah diteruskan**; diganti dengan status teredaksi (`redacted: true`, label `[tersembunyi demi privasi]`).
   - Logika pemilihan & redaksi ditulis sebagai fungsi murni `select_window_from_hyprctl_clients(raw_json, blocked_keywords)` agar mudah diuji unit test.
3. **Telemetri Sistem (`src-tauri/src/context/system.rs`):**
   - **RAM (tanpa subprocess):** Membaca langsung `/proc/meminfo`, mengekstrak `MemTotal` dan `MemAvailable` (fallback `MemFree + Buffers + Cached`), menghitung `used_gib`, `total_gib`, dan `used_percent` melalui fungsi murni `parse_proc_meminfo(raw: &str)`.
   - **Suhu CPU:** Menjalankan `sensors -j` (timeout 1.5 detik), mencari pembacaan suhu CPU (`coretemp`, `k10temp`, `zenpower`, `acpitz`, atau `Package id 0` / `Tctl`). Jika gagal, fallback membaca `/sys/class/thermal/thermal_zone*/temp` (millidegree °C → °C).
   - **GPU (Opsional & Fail-Fast):** Membaca suhu GPU terlebih dahulu dari output `sensors -j` (mis. `amdgpu`, `nouveau`, `i915` — nol subprocess tambahan). Tidak memaksa dGPU NVIDIA bangun dari *runtime power suspend* jika tidak sedang aktif, sehingga tetap hemat baterai dan cepat.
4. **Clipboard Opt-In (`src-tauri/src/context/clipboard.rs`):**
   - **Hanya dipanggil on-demand** melalui IPC `read_clipboard_text()` saat pengguna menekan tombol Clipboard (tidak pernah dibaca diam-diam saat kirim pesan biasa).
   - Menjalankan `wl-paste --no-newline` (timeout 1.5 detik).
   - Memotong teks secara aman di batas karakter UTF-8 hingga maksimal `config.context.max_clipboard_chars` (default `2000`), mengembalikan `{ text, char_count, truncated }`.
   - Jika clipboard kosong atau bukan teks (misal gambar/file), kembalikan pesan error ramah pengguna.
5. **Screenshot Capture (`src-tauri/src/context/screenshot.rs`):**
   - Mendukung `mode`: `"region"` (`slurp` → `grim -g <geom> -`) dan `"screen"` (`grim -` pada layar aktif).
   - **Alur Hide → Capture → Show:**
     1. Periksa apakah jendela `main` sedang terlihat; jika ya, panggil `window.hide()` lalu tunggu `200ms` agar compositor Wayland/Hyprland selesai menyembunyikan overlay.
     2. Gunakan *RAII guard* (`RestoreWindowGuard`) sehingga **di semua jalur keluar** (berhasil, dibatalkan dengan `Esc` di `slurp`, atau error) jendela Claudia dijamin tampil kembali (`window.show()` + `set_focus()`).
     3. Untuk mode `"region"`, jalankan `slurp` (timeout 30 detik agar pengguna leluasa memilih area). Jika pengguna menekan `Esc` (exit code non-zero tanpa error binary), kembalikan `Ok(None)` (batal secara bersih).
     4. Tangkap PNG mentah ke stdout lewat `grim` (in-memory, tidak meninggalkan file sementara di disk).
     5. Proses dengan crate `image`: bila lebar > `1280px`, resize proporsional (`FilterType::Triangle`), lalu encode ke JPEG kualitas `82` (`mime_type: "image/jpeg"`) agar ukuran payload tetap ringan untuk Gemini Free Tier.
     6. Encode ke base64 dan kembalikan `ScreenshotCapture { data_base64, mime_type, width, height, size_bytes }`.
6. **Aggregator & Prompt Formatter (`src-tauri/src/context/mod.rs`):**
   - Struct `LinuxContextSnapshot { mpris, active_window, system }`.
   - `format_context_for_prompt(&LinuxContextSnapshot) -> Option<String>` menghasilkan blok ringkas hemat token (maks 3–4 baris pendek), contoh:
     ```text
     [Konteks Desktop Saat Ini]
     - Media: Playing (chromium) — Artist - Judul Lagu
     - Jendela aktif: code — main.ts - claudia
     - Sistem: RAM 7.4/15.3 GiB (48%), CPU 54°C
     ```
   - Jika seluruh field kosong atau konteks dimatikan, kembalikan `None`.

---

### C. Integrasi Multimodal & Konteks ke LLM (`src-tauri/src/llm/` & `commands/chat.rs`)

1. **Struktur Pesan Multimodal (`src-tauri/src/llm/mod.rs`):**
   - Tambahkan struct `LlmImageAttachment { pub mime_type: String, pub data_base64: String }`.
   - Tambahkan field pada `LlmMessage`:
     - `pub image: Option<LlmImageAttachment>`
     - `pub extra_context: Option<String>` (digabungkan ke teks pesan user terakhir saat dikirim ke API, tanpa mengotori isi pesan asli di SQLite).
2. **Payload Gemini (`src-tauri/src/llm/gemini.rs`):**
   - Pada `build_payload`, susun array `parts` per pesan:
     - Part `text` (menyertakan `[Membalas: "..."]` bila quote-reply dan `extra_context` bila ada).
     - Jika `msg.image` bernilai `Some(img)`, tambahkan part:
       ```json
       {
         "inlineData": {
           "mimeType": "image/jpeg",
           "data": "<base64>"
         }
       }
       ```
3. **Panduan Persona (`src-tauri/src/llm/persona.rs`):**
   - Tambahkan aturan singkat pada `build_claudia_system_prompt`:
     - Jika ada blok `[Konteks Desktop Saat Ini]` (musik/video yang sedang diputar, jendela aktif, atau RAM/suhu), perlakukan sebagai kesadaran latar yang alami.
     - **Hanya singgung konteks tersebut jika relevan dengan topik obrolan atau ditanyakan oleh Anzu** — dilarang memaksakan laporan suhu/RAM/lagu di setiap balasan.
     - Jika Anzu melampirkan screenshot atau potongan clipboard, amati dan tanggapi isinya secara langsung dan natural.
4. **Alur `send_message` (`src-tauri/src/commands/chat.rs`) & Migrasi SQLite (`src-tauri/src/db/`):**
   - **Migrasi DB Aman (Idempoten):** Di `db/mod.rs`, periksa `PRAGMA table_info(messages)`; jika kolom belum ada, jalankan:
     - `ALTER TABLE messages ADD COLUMN has_image INTEGER NOT NULL DEFAULT 0;`
     - `ALTER TABLE messages ADD COLUMN attachment_note TEXT;`
     *(Database M1 yang sudah ada langsung ter-upgrade tanpa menghapus riwayat, dan blob base64 raksasa **tidak** disimpan di SQLite agar DB tetap ringan.)*
   - **Parameter baru `send_message`:**
     - `content: String` (boleh kosong jika ada `image` atau `clipboard_text`; fallback teks internal `"Coba lihat lampiran ini."` saat dikirim ke LLM jika teks kosong).
     - `reply_to_id: Option<String>`
     - `include_ambient_context: Option<bool>`
     - `clipboard_text: Option<String>`
     - `image: Option<ImageAttachmentInput>`
   - Susun `attachment_note` ringkas untuk disimpan di DB (misal `"Screenshot 1280×720"`, `"Clipboard (312 kar)"`, atau gabungan keduanya) + `has_image = image.is_some()`.
   - Jika `include_ambient_context.unwrap_or(config.context.enabled)` bernilai `true`: panggil `collect_ambient_context(&config.context).await` (di luar lock DB), lalu tempelkan `format_context_for_prompt` + `clipboard_text` (bila ada) ke `extra_context` pesan user terakhir, dan `image` ke `LlmMessage.image`.
   - Rollback pesan user saat panggilan LLM gagal tetap dipertahankan seperti M1.

---

### D. IPC Commands Baru (`src-tauri/src/commands/context.rs`)

Didaftarkan di `commands/mod.rs` dan `lib.rs`:
1. `get_ambient_context_preview(config_state) -> Result<AmbientContextPreview, String>`
   - Menjalankan `collect_ambient_context(&config_state.config.context).await`.
   - Mengembalikan ringkasan siap tampil untuk UI bar konteks: `{ enabled, mpris_summary, window_summary, system_summary, snapshot }`.
2. `read_clipboard_text(config_state) -> Result<ClipboardPayload, String>`
   - Membaca clipboard teks on-demand via `wl-paste --no-newline` dengan batas `max_clipboard_chars`.
3. `capture_screenshot(mode: String, app: AppHandle) -> Result<Option<ScreenshotCapture>, String>`
   - Menerima `"region"` atau `"screen"`.
   - Menjalankan alur hide → `slurp`/`grim` → kompresi → show, mengembalikan `Ok(None)` bila dibatalkan lewat `Esc`.

---

### E. UI Minimalis (Tetap Palet Obsidian & Starlight)

Seluruh penambahan UI mengikuti aturan *minimalist*, warna `tokens.css` (**Obsidian & Starlight**), tanpa `backdrop-filter` pada `.app-shell` dan tanpa animasi berat GPU:
1. **Context Bar Tipis (`src/components/context-bar.ts`):**
   - Bar ramping di bawah `sprite-stage` (~28px) berisi:
     - Tombol toggle 1-klik (`Konteks: On/Off`) dengan indikator warna `--accent-online` (aktif) / `--text-muted` (nonaktif).
     - Ringkasan singkat 1 baris (prioritas: judul lagu/media yang sedang diputar, atau jendela aktif + RAM/suhu, dengan tooltip lengkap saat hover).
     - Tombol ikon refresh kecil on-demand (tanpa background polling loop).
2. **Composer Multimodal (`src/components/composer.ts`):**
   - Tambah 2 tombol ikon kecil rapi di bar composer:
     - **Lampirkan Clipboard** → memanggil `readClipboardText()`, menampilkan chip preview di atas textarea (`Clipboard · N kar · "cuplikan..."` + tombol `×`).
     - **Screenshot (Area)** → memanggil `captureScreenshot("region")` (dan `Shift+Klik` untuk `"screen"`, dijelaskan via tooltip), menampilkan thumbnail mini `<img>` + dimensi + ukuran KB + tombol `×`.
   - Tombol `Send` aktif jika teks non-kosong **atau** ada minimal 1 lampiran (clipboard/screenshot).
3. **Chat Feed (`src/components/chat-feed.ts`):**
   - Bubble user yang membawa screenshot menampilkan thumbnail mini (langsung dari lampiran sesi aktif) atau badge rapi beraksen `--accent-gold` (`Screenshot · 1280×720`) saat dimuat ulang dari SQLite.
   - Bubble user yang membawa clipboard menampilkan chip ringkas (`Clipboard · N kar`) di atas konten pesan.

---

## 5. Out of Scope M2

Hal-hal berikut **tidak dikerjakan pada M2** dan ditunda ke milestone berikutnya:
- Tidak ada background daemon / polling berkala / proactive watcher → **M3**.
- Tidak ada eksekusi perintah atau aksi write pada sistem Linux → **M3**.
- Tidak ada ekstraksi memori jangka panjang (Long-Term Memory) atau stiker chibi → **M4**.
- Tidak ada multi-provider switcher UI → **M4**.
- Tidak ada halaman settings diagnostik, Android companion bridge (PWA), atau mode grup multi-karakter → **M5**.
- Tidak ada packaging distro (`.deb`, `.rpm`, AppImage, Flatpak, AUR).

---

## 6. Urutan Implementasi Saat Eksekusi

1. **Dependencies & Config:** Update `src-tauri/Cargo.toml` (`tokio` `process`, `image`, `base64`) dan tambahkan `ContextConfig` (`[context]`) di `src-tauri/src/config.rs`.
2. **Modul Konteks Linux:** Implementasikan `src-tauri/src/context/{mod,mpris,window,system,clipboard,screenshot}.rs` lengkap dengan unit test parser & filter privasi.
3. **Database & LLM Multimodal:** Tambah migrasi kolom `has_image` & `attachment_note` di `db/{mod,queries}.rs`, perbarui `llm/{mod,persona,gemini}.rs` untuk `inlineData` & panduan konteks.
4. **IPC Commands:** Buat `commands/context.rs`, perluas `commands/chat.rs`, dan daftarkan semua handler di `commands/mod.rs` & `lib.rs`.
5. **Frontend UI:** Perbarui `src/lib/ipc.ts`, buat `src/components/context-bar.ts`, perbarui `composer.ts`, `chat-feed.ts`, `main.ts`, dan `src/styles/layout.css`.
6. **Verifikasi Otomatis & Uji Live:** Jalankan gerbang compile, unit test Rust, dan checklist uji live Hyprland/Wayland.

---

## 7. Checklist Verifikasi M2

### Verifikasi Compile & Unit Test (Wajib Lulus)
- [ ] `npx tsc --noEmit` lulus tanpa error (`strict: true`).
- [ ] `npm run build` lulus tanpa error.
- [ ] `cargo check --manifest-path src-tauri/Cargo.toml` lulus tanpa error dan tanpa warning tak perlu.
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml` lulus, mencakup seluruh test M1 ditambah unit test baru M2:
  - Parser `playerctl` (`Playing`/`Paused` lengkap, `Stopped` → `None`, output kosong/malformed → `None`).
  - Selector `hyprctl clients -j` (melewati jendela Claudia, memilih `focusHistoryID` terkecil non-Claudia, dan memblokir/meredaksi jendela yang cocok dengan `blocked_window_keywords`).
  - Parser `/proc/meminfo` (menghitung `used_gib`, `total_gib`, `used_percent` dengan `MemAvailable` maupun fallback).

### Verifikasi Runtime & Fungsionalitas (Uji Live via `npm run tauri dev`)
- [ ] **Config & DB Backward-Compatible:** `~/.config/claudia/config.toml` dan `~/.local/share/claudia/claudia.db` lama dari M1 termuat tanpa error dan tanpa kehilangan riwayat chat; kolom `has_image` & `attachment_note` otomatis ditambahkan.
- [ ] **Konteks Ambient & Toggle:** Bar konteks menampilkan ringkasan lagu/video MPRIS (misal YouTube/pemutar musik), jendela aktif non-Claudia di Hyprland, dan RAM/suhu; klik toggle On/Off langsung mengaktifkan/mematikan penyertaan konteks pada request berikutnya.
- [ ] **Privasi Jendela Sensitif:** Membuka tab/jendela dengan kata kunci terblokir (misal `incognito` / `password` / `keepass`) tampil sebagai `[tersembunyi demi privasi]` dan tidak membocorkan judul jendela ke LLM.
- [ ] **Clipboard Opt-In:** Menekan tombol Clipboard menampilkan chip preview terpotong rapi sesuai `max_clipboard_chars` dan bisa dibatalkan (`×`); clipboard tidak pernah terbaca jika tombol tidak ditekan.
- [ ] **Screenshot Area & Cancel Aman:** Menekan tombol Screenshot menyembunyikan jendela Claudia sementara (~200ms) → memilih area di `slurp` → jendela Claudia muncul kembali dengan thumbnail preview JPEG terkompresi; menekan `Esc` saat `slurp` tetap memunculkan kembali jendela Claudia tanpa error.
- [ ] **Chat Multimodal Gemini:** Mengirim pertanyaan disertai screenshot (atau screenshot saja) menghasilkan balasan Claudia yang akurat membahas isi gambar, tersimpan di SQLite dengan penanda `has_image` & `attachment_note` (tanpa blob base64 di DB).
- [ ] **Graceful Fallback & Disiplin Scope:** Tidak ada polling background/proactive watcher, tidak ada aksi write ke OS, dan chat tetap normal bila salah satu sumber konteks kosong.
