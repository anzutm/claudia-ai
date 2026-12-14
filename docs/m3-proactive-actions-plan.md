# M3 Proactive Companion, Focus Mode & Local Actions Plan — Claudia

- **Milestone:** M3 — Proactive Watcher, Mode Fokus, & Aksi Lokal dengan Konfirmasi Eksplisit
- **Target Aplikasi:** Claudia (`com.anzu.claudia`) — Tauri v2 + Rust + Vanilla TypeScript + Vite
- **Status:** Perencanaan (Menunggu review sebelum eksekusi)

---

## 1. Tujuan Milestone M3

Menjadikan Claudia pendamping desktop yang **proaktif secara bijak** (hemat kuota API, menghormati fokus & mode fullscreen) sekaligus mampu menawarkan **aksi lokal yang aman** dengan prinsip ketat *Human-in-the-Loop*:
1. Konfigurasi `[proactive]` dan `[actions]` di `~/.config/claudia/config.toml` (*backward-compatible* dengan M0–M2).
2. **Mode Fokus** (runtime state + timer opsional) yang tersinkronisasi antara System Tray, Header UI, dan Proactive Watcher.
3. **Proactive Background Watcher** ringan yang mengevaluasi kondisi **100% secara lokal** terlebih dahulu (thermal/RAM, begadang, sapaan ringan) sebelum memanggil LLM, dengan fallback lokal bila offline/gagal, penyimpanan SQLite, event real-time ke frontend, dan notifikasi desktop via `notify-send`.
4. **Aksi Lokal Tervalidasi (Allowlist Ketat)** lewat `tool_request` terstruktur yang **tidak pernah dieksekusi otomatis** tanpa konfirmasi eksplisit pengguna melalui kartu konfirmasi di chat feed.

---

## 2. Kondisi Kode & Lingkungan Saat Ini (Baseline)

Berdasarkan inspeksi repositori pasca-M2 & pembaruan UI dua kolom:
- **Backend Rust:** Sudah memiliki `config.rs`, `secrets.rs`, `profile.rs`, `tray.rs`, `context/` (`mpris`, `window`, `system`, `clipboard`, `screenshot`), `db/` (`sessions`, `messages`), `llm/` (`LlmProvider`, `GeminiProvider`, `persona.rs`), dan `commands/{window,secrets,chat,context}.rs`.
- **LLM `tool_request`:** Saat ini masih placeholder `Option<Value>` dan diset `"tool_request": { "type": "STRING", "nullable": true }` di `gemini.rs`. Pada M3 akan diaktifkan menjadi struct datar `ToolRequest` dengan skema `OBJECT` yang kompatibel penuh dengan Gemini `responseSchema`.
- **UI Frontend:** Menggunakan layout dua kolom (`sidebar.ts` 300px + `header.ts` 64px + `chat-feed.ts` + `composer.ts`) dengan variabel tema di `src/styles/tokens.css` (aksen utama `--accent: #a9b8ff`, status online `--online-text: #6fe3c8`, aksen emas/mood `--mood-text: #f2c66d` / `--mood-bg: #342b18`, serta tombol ikon aksesibel `44×44px`).
- **CLI Linux Terverifikasi Tersedia:** `notify-send`, `xdg-open`, `wl-copy`, `playerctl`, dan `hyprctl` semuanya terpasang di `/usr/bin/`. Seluruh pemanggilan CLI tetap memakai timeout singkat dan *graceful fallback*.

---

## 3. Struktur Folder Target M3

### Backend (`src-tauri/`)
```text
src-tauri/
  src/
    lib.rs                    # Manage FocusState, PendingActionStore; spawn watcher; register IPC M3
    config.rs                 # Tambah ProactiveConfig ([proactive]) & ActionsConfig ([actions])
    focus.rs                  # FocusState runtime (enabled, until_timestamp, timer check) + unit tests
    tray.rs                   # Tambah item menu "Toggle Focus Mode" tersinkron dengan FocusState
    proactive/
      mod.rs                  # Background loop (tauri::async_runtime::spawn), LLM/fallback,
                              # SQLite insert, emit claudia://proactive-message, notify-send
      rules.rs                # Evaluasi murni cooldown, fullscreen parser, 3 trigger + unit tests
    actions/
      mod.rs                  # PendingActionStore (UUID, expiry 10m, single-use) & eksekutor aksi
      validator.rs            # Allowlist ketat, validasi URL, sanitasi path note + unit tests
    db/
      queries.rs              # Tambah helper get_last_message_timestamp() untuk gentle_checkin
    llm/
      mod.rs                  # Struct ToolRequest datar, update ClaudiaReply & parser + unit tests
      gemini.rs               # Update responseSchema tool_request (OBJECT datar, tanpa oneOf/anyOf)
      persona.rs              # Panduan penggunaan tool_request konservatif & prompt pemicu proaktif
    commands/
      mod.rs                  # Ekspor modul focus, proactive, actions
      focus.rs                # IPC: get_focus_state, set_focus_mode
      proactive.rs            # IPC: trigger_proactive_test(kind)
      actions.rs              # IPC: confirm_local_action, reject_local_action
      chat.rs                 # Kembalikan pending_action pada SendMessagePayload bila ada tool_request valid
```

### Frontend (`src/`)
```text
src/
  lib/
    ipc.ts                    # Tipe & wrapper FocusState, PendingAction, ActionExecutionResult,
                              # ProactiveMessageEvent, confirm/reject/focus/proactive-test commands
  components/
    header.ts                 # Tambah tombol ikon Mode Fokus (44×44px, aksen emas saat aktif + tooltip timer)
    chat-feed.ts              # Render Action Confirmation Card kompak (Izinkan / Tolak + state akhir)
  main.ts                     # Listen event claudia://proactive-message & claudia://focus-changed,
                              # sinkron state fokus & alur konfirmasi aksi lokal
  styles/
    layout.css                # Styling tombol Mode Fokus aktif & Action Confirmation Card
```

---

## 4. Rencana Detail Per Area

### A. Konfigurasi Proactive, Focus Mode & Action Allowlist (`src-tauri/src/config.rs`)

Tambahkan dua section baru pada `AppConfig` dengan `#[serde(default)]` (*backward-compatible* penuh dengan `~/.config/claudia/config.toml` dari M0–M2):

```toml
[proactive]
enabled = true
poll_interval_secs = 60
global_cooldown_mins = 45
cpu_temp_threshold_c = 86.0
ram_percent_threshold = 90.0
late_night_start_hour = 23
late_night_end_hour = 4
pause_on_fullscreen = true
desktop_notifications = true

[actions]
enabled = true
allowed_apps = ["brave", "firefox", "kitty", "alacritty"]
# notes_dir = "/home/user/.local/share/claudia/notes" (opsional; default dirs::data_local_dir()/claudia/notes)
```

- Nilai `poll_interval_secs` di-clamp aman minimal `15` detik saat runtime agar tidak memboroskan CPU.
- Sinkronkan interface `ProactiveConfig` & `ActionsConfig` ke `src/lib/ipc.ts`.

---

### B. Mode Fokus & State Runtime (`src-tauri/src/focus.rs`, `tray.rs`, `commands/focus.rs`)

1. **State Runtime (`FocusState`):**
   - Dikelola lewat `app.manage(FocusState::default())` menggunakan `Mutex<FocusRuntime>`:
     - `enabled: bool`
     - `until_timestamp: Option<i64>` (Unix epoch milidetik; `None` berarti aktif tanpa batas waktu)
   - DTO `FocusSnapshot { enabled: bool, until_timestamp: Option<i64>, remaining_secs: Option<u64> }`.
   - Metode `check_expired(now_ms)`: jika `enabled == true` dan `until_timestamp <= Some(now_ms)`, otomatis menonaktifkan Mode Fokus dan mengembalikan `true` agar watcher bisa memancarkan event `claudia://focus-changed` serta mengirim satu notifikasi lembut bahwa sesi fokus telah selesai.
2. **Integrasi System Tray (`src-tauri/src/tray.rs`):**
   - Menambahkan item menu `"Toggle Focus Mode"` di antara `"Show / Hide Claudia"` dan `"Quit"`.
   - Saat diklik di tray, membalik status Mode Fokus (toggle on/off tanpa timer) dan memancarkan event `claudia://focus-changed` agar tombol di header UI ikut tersinkronisasi secara real-time.
3. **IPC Commands (`src-tauri/src/commands/focus.rs`):**
   - `get_focus_state() -> Result<FocusSnapshot, String>`
   - `set_focus_mode(enabled: bool, duration_mins: Option<u32>) -> Result<FocusSnapshot, String>` (memperbarui state + emit `claudia://focus-changed`).

---

### C. Proactive Background Watcher (`src-tauri/src/proactive/`)

1. **Siklus Evaluasi 100% Lokal Dulu (`rules.rs` & `mod.rs`):**
   - Dijalankan sebagai task async ringan via `tauri::async_runtime::spawn` pada `setup()` di `lib.rs`.
   - Setiap `poll_interval_secs` (default `60` detik):
     1. Cek apakah timer Mode Fokus baru selesai (`check_expired`); jika ya, emit `claudia://focus-changed` dan kirim satu notifikasi lembut (`notify-send` / event) tanpa memanggil LLM.
     2. Cek gerbang utama: `proactive.enabled == true`, Mode Fokus tidak aktif, dan `global_cooldown_mins` (default `45` menit) sudah terlewati.
     3. Cek `pause_on_fullscreen`: jalankan `hyprctl activewindow -j` (timeout 1.5s), parse field `"fullscreen"` (mendukung integer `0 | 1 | 2` pada Hyprland modern maupun boolean `true | false`). Jika fullscreen aktif → langsung skip siklus ini.
     4. Evaluasi 3 pemicu berprioritas (maksimal 1 pemicu aktif per siklus):
        - **Prioritas 1 — `high_thermal_or_ram`:**
          - Suhu CPU `>= cpu_temp_threshold_c` (`86.0°C`) selama **minimal 2 siklus berturut-turut** (`consecutive_high_cpu >= 2`, untuk menghindari false positive dari lonjakan sesaat), **atau** pemakaian RAM `>= ram_percent_threshold` (`90.0%`).
          - Cooldown per-pemicu: `60` menit.
        - **Prioritas 2 — `late_night_care`:**
          - Jam lokal berada pada rentang jam begadang (`late_night_start_hour..=23` atau `0..=late_night_end_hour`, menangani wrap-around tengah malam `23..4`) dan pengguna masih aktif (ada jendela non-kosong/aktivitas desktop).
          - Maksimal **1 kali per malam** (dilacak via kunci malam lokal `night_key` sehingga tidak berulang antara pukul 23:00–04:59 di malam yang sama).
        - **Prioritas 3 — `gentle_checkin`:**
          - Selisih waktu sejak pesan terakhir di SQLite `> 3 jam` (query ringan `get_last_message_timestamp`), berada di luar jam begadang/tidur, dengan cooldown per-pemicu `240` menit (4 jam).
2. **Eksekusi Ketika Pemicu Lolos:**
   - Susun konteks pemicu ringkas + muat `profile.toml`, lalu panggil `LlmProvider` (`GeminiProvider`) agar Claudia menyapa secara natural sesuai karakter (tanpa klise CS).
   - **Graceful Local Fallback:** Jika API key belum diatur, jaringan offline, atau Gemini error/timeout → gunakan pesan singkat lokal berbahasa Indonesia sesuai `profile.call_name` dan jenis pemicu (tidak pernah crash).
   - Simpan bubble balasan proaktif ke SQLite pada sesi aktif (`role = "assistant"`, `character_id = Some("claudia")`, `emotion`).
   - Emit Tauri event `claudia://proactive-message` dengan payload `{ session_id, messages, emotion, trigger_kind }`.
   - Jika jendela `main` sedang tersembunyi di tray (`!is_visible()`) dan `proactive.desktop_notifications == true`, jalankan `notify-send -a Claudia -t 5000 "Claudia" "<ringkasan pesan>"` dengan timeout 2 detik (gagal diam-diam bila `notify-send` tidak tersedia).
3. **IPC Diagnostik & Uji Cepat (`commands/proactive.rs`):**
   - `trigger_proactive_test(kind: String) -> Result<ProactiveMessageEvent, String>`
   - Menerima `"high_thermal_or_ram" | "late_night_care" | "gentle_checkin"`. Melewati cooldown agar pengguna dapat menguji seluruh alur watcher (generasi pesan → SQLite → event UI → notifikasi desktop bila tersembunyi) kapan saja.

---

### D. Aksi Lokal Aman dengan Konfirmasi Eksplisit (`src-tauri/src/actions/`)

1. **Kontrak `ToolRequest` Datar (Stabil untuk Gemini `responseSchema`):**
   - Pada `src-tauri/src/llm/mod.rs`:
     ```rust
     #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
     pub struct ToolRequest {
         pub action: String,
         pub target: Option<String>,
         pub value: Option<String>,
         pub reason: String,
     }
     ```
   - Pada `src-tauri/src/llm/gemini.rs`, `responseSchema` untuk `tool_request` memakai struct datar (`type: "OBJECT"`, `nullable: true`) **tanpa `oneOf`/`anyOf`**:
     - `action`: `STRING` dengan `enum`: `["open_url", "media_control", "copy_to_clipboard", "set_focus_mode", "create_note", "launch_app"]`
     - `target`: `STRING`, `nullable: true`
     - `value`: `STRING`, `nullable: true`
     - `reason`: `STRING`
     - `required`: `["action", "reason"]`
   - Pada `parse_claudia_reply`: bila `tool_request` bernilai `null` atau tidak lengkap/tidak valid, normalisasi aman menjadi `None` tanpa merusak `bubbles` atau `emotion`.
2. **Allowlist Ketat & Validasi (`src-tauri/src/actions/validator.rs`):**
   - **Dilarang keras** memanggil `sh -c`, `bash -c`, atau shell arbitrer apa pun.
   - Aturan validasi setiap aksi:
     | Aksi | Validasi Ketat | Eksekusi (hanya setelah dikonfirmasi) |
     |---|---|---|
     | `open_url` | `target` wajib diawali `http://` atau `https://`, tanpa whitespace/control chars, host non-kosong | `xdg-open <url>` (spawn detached) |
     | `media_control` | `target` wajib persis `"play_pause"`, `"next"`, atau `"previous"` | `playerctl play-pause` / `next` / `previous` (timeout 2s) |
     | `copy_to_clipboard` | `value` wajib non-kosong (maks 16.000 karakter) | `wl-copy` lewat `stdin` pipe (timeout 2s) |
     | `set_focus_mode` | `target` `"on"` / `"off"` (default `"on"`); `value` opsional durasi menit `1..=240` | Update `FocusState` + emit `claudia://focus-changed` |
     | `create_note` | Sanitasi `target`: tolak path separator (`/`, `\`), `..`, null/control chars; hanya `[a-zA-Z0-9_-]`, wajib ekstensi `.md`, pastikan path akhir berada di dalam `notes_dir` (`~/.local/share/claudia/notes/`) | Tulis isi Markdown (`value`) ke file catatan baru |
     | `launch_app` | `target` wajib **exact match** dengan entri di `config.actions.allowed_apps` (tanpa path/spasi/argumen) | `Command::new(allowed_executable).spawn()` |
3. **Alur Human-in-the-Loop (`PendingActionStore` & `commands/actions.rs`):**
   - Saat `send_message` menerima `ClaudiaReply` dengan `tool_request: Some(req)` dan `config.actions.enabled == true`:
     - Jalankan validasi awal (`validate_tool_request(&req, &config.actions)`). Jika tidak lolos validasi allowlist, abaikan secara aman (jangan tawarkan aksi berbahaya ke UI).
     - Jika lolos validasi, simpan ke `PendingActionStore` (in-memory `HashMap<String, StoredPendingAction>` dengan `id` UUID v4 + expiry `10 menit`, auto-prune entri kedaluwarsa) dan kembalikan `pending_action: Option<PendingActionPayload>` di `SendMessagePayload`.
   - IPC Commands:
     - `confirm_local_action(action_id: String) -> Result<ActionExecutionResult, String>` — mengambil & menghapus aksi dari store (*single-use*, anti double-exec), memvalidasi expiry & allowlist, mengeksekusi aksi, lalu mengembalikan `{ action_id, status: "executed" | "failed", message }`.
     - `reject_local_action(action_id: String) -> Result<ActionExecutionResult, String>` — menghapus aksi dari store dan mengembalikan `{ action_id, status: "rejected", message }`.
4. **Pembaruan Persona (`src-tauri/src/llm/persona.rs`):**
   - Menjelaskan daftar 6 aksi yang tersedia beserta aturan ketat: **hanya** isi `tool_request` ketika pengguna memang meminta atau sangat jelas membutuhkan aksi tersebut (misal *"buka link ini"*, *"skip lagunya"*, *"nyalain mode fokus 25 menit"*, *"catetin ide ini"*); untuk semua obrolan biasa wajib tetap `tool_request: null`.

---

### E. UI Minimalis M3 (Selaras dengan Layout Dua Kolom & Tema Terkini)

Tetap mempertahankan estetika bersih layout dua kolom, variabel tema di `src/styles/tokens.css`, tombol ikon aksesibel `44×44px`, dan `:focus-visible`:
1. **Header Chat (`src/components/header.ts`):**
   - Tambah tombol ikon **Mode Fokus** (`44×44px`) di sebelah kiri tombol muat ulang sesi (punya `title` dan `aria-label`).
   - Saat aktif: tombol berubah memakai aksen emas (`color: var(--mood-text)`, `background: var(--mood-bg)`) dan menampilkan indikator/tooltip sisa waktu jika menggunakan timer (klik normal: aktifkan fokus 25 menit / matikan jika sudah aktif; `Shift+Klik`: fokus tanpa batas waktu).
   - Tersinkronisasi real-time lewat event `claudia://focus-changed`.
2. **Proactive Listener (`src/main.ts`):**
   - Memasang `listen<ProactiveMessageEvent>("claudia://proactive-message", ...)` dari `@tauri-apps/api/event`.
   - Ketika event masuk (dan sesi cocok), langsung memutar pesan melalui `BubbleQueue` serta memperbarui `Mood` di `sidebar.ts`.
3. **Action Confirmation Card (`src/components/chat-feed.ts`):**
   - Kartu konfirmasi kompak muncul tepat di bawah bubble Claudia bila `send_message` mengembalikan `pending_action`.
   - Menampilkan:
     - Badge jenis aksi (mis. `Buka Tautan`, `Kontrol Media`, `Salin Clipboard`, `Mode Fokus`, `Buat Catatan`, `Buka Aplikasi`).
     - Target / ringkasan isi aksi (di-render aman via `textContent`, bebas XSS).
     - Alasan singkat dari Claudia (`reason`).
     - Dua tombol: **Izinkan** (`pill-btn-accent`) dan **Tolak** (`pill-btn`).
   - Begitu diklik, kedua tombol langsung dinonaktifkan (*anti double-click*), memanggil `confirmLocalAction` / `rejectLocalAction`, lalu kartu berubah status menjadi **Dijalankan**, **Dibatalkan**, atau **Gagal** disertai pesan singkat hasilnya.

---

## 5. Out of Scope M3

Hal-hal berikut **tidak dikerjakan pada M3** dan tetap berada di milestone selanjutnya:
- Tidak ada eksekusi perintah bash/shell bebas atau modifikasi file sistem di luar `notes_dir` (aturan keamanan permanen).
- Tidak ada Long-Term Memory extraction otomatis → **M4**.
- Tidak ada stiker chibi atau multi-provider switcher UI → **M4**.
- Tidak ada halaman settings diagnostik lengkap, Android companion bridge (PWA via LAN/Tailscale), atau mode grup multi-karakter → **M5**.
- Tidak ada packaging distro (`.deb`, `.rpm`, AppImage, Flatpak, AUR).

---

## 6. Urutan Implementasi Saat Eksekusi

1. **Config & Focus Mode:** Tambah `[proactive]` dan `[actions]` di `config.rs`, buat `focus.rs`, `commands/focus.rs`, dan tambah menu toggle Focus Mode di `tray.rs`.
2. **Actions & Validasi:** Buat `actions/{validator.rs,mod.rs}` & `commands/actions.rs` lengkap dengan unit test allowlist, URL validation, dan anti path-traversal.
3. **LLM `ToolRequest` & Chat Wiring:** Perbarui `llm/{mod.rs,gemini.rs,persona.rs}` dan `commands/chat.rs` untuk `pending_action`.
4. **Proactive Watcher:** Tambah `get_last_message_timestamp` di `db/queries.rs`, buat `proactive/{rules.rs,mod.rs}` + `commands/proactive.rs`, dan spawn watcher di `lib.rs`.
5. **Frontend UI M3:** Perbarui `src/lib/ipc.ts`, tambah tombol Mode Fokus di `header.ts`, tambah Action Confirmation Card di `chat-feed.ts`, pasang event listeners di `main.ts`, dan tambah styling minimal di `layout.css`.
6. **Verifikasi Otomatis & Uji Live:** Jalankan `tsc`, `vite build`, `cargo check`, `cargo test`, dan checklist uji live.

---

## 7. Checklist Verifikasi M3

### Verifikasi Compile & Unit Test (Wajib Lulus)
- [ ] `npx tsc --noEmit` lulus tanpa error (`strict: true`).
- [ ] `npm run build` lulus tanpa error.
- [ ] `cargo check --manifest-path src-tauri/Cargo.toml` lulus tanpa error dan tanpa warning tak perlu.
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml` lulus, mencakup seluruh 12 test M1–M2 ditambah unit test baru M3:
  - Validasi allowlist `launch_app` (app di allowlist lolos; app asing, path `/usr/bin/...`, atau argumen shell ditolak).
  - Sanitasi path `create_note` (`../evil.md`, `/etc/passwd`, `sub/note.md` ditolak/disanitasi aman; hanya file `.md` di dalam `notes_dir`).
  - Validasi skema `open_url` (`https://` & `http://` lolos; `file://`, `javascript:`, string kosong ditolak).
  - Validasi `media_control` (hanya `play_pause`, `next`, `previous`).
  - Logika `proactive/rules.rs`: evaluasi global cooldown, per-trigger cooldown, 2 siklus berturut-turut untuk `high_thermal_or_ram`, rentang jam `late_night_care` (wrap-around `23..4`, 1x per malam), dan parser `fullscreen` Hyprland (integer `0/1/2` & boolean).
  - Parser `ClaudiaReply` dengan `tool_request` objek valid vs `null` vs objek invalid.

### Verifikasi Runtime & Fungsionalitas (Uji Live via `npm run tauri dev`)
- [ ] **Config Backward-Compatible:** `~/.config/claudia/config.toml` lama dari M0–M2 tetap termuat tanpa error dengan default `[proactive]` & `[actions]`.
- [ ] **Mode Fokus & Tray:** Klik tombol Mode Fokus di header mengubah warna tombol ke aksen emas + menampilkan sisa waktu; toggle via System Tray langsung menyinkronkan tombol header; saat Mode Fokus aktif, watcher menahan ping proaktif.
- [ ] **Proactive Watcher & Test Command:** Memanggil `trigger_proactive_test("high_thermal_or_ram" | "late_night_care" | "gentle_checkin")` menampilkan bubble proaktif Claudia secara real-time di chat feed, menyimpannya ke SQLite, dan mengirim notifikasi `notify-send` saat jendela tersembunyi di tray.
- [ ] **Aksi Lokal + Konfirmasi Eksplisit:** Meminta Claudia melakukan aksi yang diizinkan (mis. *"skip lagunya"*, *"salin teks ini ke clipboard"*, *"buatin catatan ide proyek"*, atau *"nyalain mode fokus 25 menit"*) memunculkan kartu konfirmasi **Izinkan / Tolak** di bawah bubble tanpa mengeksekusi otomatis.
- [ ] **Eksekusi & Penolakan:** Klik **Izinkan** mengeksekusi aksi (mis. file `.md` muncul di `~/.local/share/claudia/notes/`, atau clipboard terisi) dan mengubah kartu ke status **Dijalankan** (tidak bisa diklik ulang); klik **Tolak** membatalkan aksi dan mengubah status ke **Dibatalkan**.
- [ ] **Disiplin Keamanan & Scope:** Tidak ada eksekusi shell arbitrer, tidak ada fitur M4–M5 yang masuk lebih awal.
