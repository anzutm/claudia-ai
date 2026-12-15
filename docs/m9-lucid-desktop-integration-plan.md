# M9 — Real-Time Lucid & Media Integration + Interactive Live Cards Plan

Dokumen ini adalah rencana teknis untuk **Milestone 9 (M9)** proyek desktop Linux **Claudia** (`com.anzu.claudia`). Fokus M9 adalah menyuntikkan konteks real-time media & timer Lucid secara sangat hemat token (`< 40` token, di luar `system_prompt`), memperluas kontrol aksi cepat tanpa LLM lewat *Interactive Live Cards* di chat feed, serta menambahkan *action chips* kontekstual di balon **Peek**.

> **Aturan Wajib:**
> - Seluruh label UI, tombol, kartu, tooltip, dan pesan status wajib dalam **Bahasa Inggris**.
> - `build_claudia_system_prompt` di `src-tauri/src/llm/persona.rs` tetap statis (tidak diubah isinya per turn) agar KV cache `qwen2.5:3b` dan batas 4096 token terjaga.

---

## 1. Ringkasan Hasil Audit Read-Only

### A. Hasil `qs ipc show` (Lucid / Quickshell)
- **`target timer`:**
  - `start(seconds: int): void`
  - `pomodoro(): void`
  - `pomodoroStop(): void`
  - `pomodoroSkip(): void`
  - `pomodoroAdd(minutes: int): void`
  - `stopwatch(): void`
  - `status(): string` (mengembalikan `"idle"` saat tidak aktif, atau teks status aktif saat berjalan)
  - *Catatan:* Lucid `timer` tidak mengekspos `pause()`/`resume()` terpisah pada IPC handler-nya — `pomodoroStop()` menghentikan sesi aktif, sementara pause/resume tersedia pada kontrol media (`playerctl`).
- **`target media`:**
  - `playPause()`, `next()`, `previous()`, `open()`, `close()`, `toggle()`, `identify()`, `lyrics()`.

### B. Hasil `playerctl`
- `playerctl status`: `Playing`
- `playerctl metadata --format '{{status}}||{{playerName}}||{{artist}}||{{title}}'`:
  `Playing||firefox||Saint House||vyr - I Like It (Leira + vyr) [Official Lyric Visualizer]`

### C. Arsitektur Backend & Frontend Saat Ini
- **`src-tauri/src/llm/persona.rs`:** `build_dynamic_turn_context(memories, session_summary)` sudah menjadi tempat tunggal untuk menyuntikkan konteks dinamis per turn tanpa merusak cache `system_prompt`.
- **`src-tauri/src/actions/validator.rs` & `actions/mod.rs`:** Sudah mendukung `MediaControl` (`PlayPause`, `Next`, `Previous` via `playerctl`), `SetTimer`, dan `PomodoroControl` (`Start`, `Stop`, `Skip`, `Add`, `Status` via `qs ipc call timer`).
- **`src/components/chat-feed.ts`:** Sudah memiliki `appendActionCard` dan `appendAutoActionNotice` setelah respons `send_message`.
- **`src/peek.ts`:** Sudah menampilkan `.peek-bubble-actions` (`Reply`, `Open`, `×`) yang bisa ditambah 1–2 *action chips* kontekstual.

---

## 2. Desain Teknis M9

### 2.1 Real-Time Media & Timer Context (`< 40` Token, On-Demand)
1. **Probe Ringan Paralel (`src-tauri/src/context/mod.rs` atau `live_status.rs`):**
   - `read_live_media_and_timer_line() -> Option<String>`:
     - Jalankan secara paralel (`tokio::join!`) dengan timeout ketat:
       - `playerctl metadata --format '{{status}}||{{artist}}||{{title}}'` dengan **timeout `150ms`**. Hanya dipakai jika `status == "Playing"`.
       - `qs ipc call timer status` dengan **timeout `150ms`**. Hanya dipakai jika output bukan `"idle"` dan tidak kosong.
   - **Budget Token (< 40 token):**
     - Jika keduanya tidak aktif (`Paused`/`Stopped` dan `idle`), return `None` (**0 token**!).
     - Jika salah satu/keduanya aktif, format maksimal 1 baris ringkas (judul dipotong maks 48 karakter):
       `[Live: Playing "vyr - I Like It..." by Saint House | Lucid Timer: 18:24]`
2. **Injeksi di `build_dynamic_turn_context` (`persona.rs` & `commands/chat.rs`):**
   - Tambahkan parameter `live_line: Option<&str>` ke `build_dynamic_turn_context(memories, session_summary, live_line)`.
   - `build_claudia_system_prompt` tetap 100% statis (0 perubahan).

### 2.2 Perluasan Tool Aksi & Direct IPC Controls (Tanpa Memanggil LLM)
1. **Perluasan `PomodoroControl` (`actions/validator.rs` & `actions/mod.rs`):**
   - Pastikan varian `Stop` menerima alias `"stop" | "pause" | "cancel" | "end"` (memanggil `qs ipc call timer pomodoroStop`), dan tambahkan varian `Stopwatch` (`"stopwatch"`) yang memanggil `qs ipc call timer stopwatch` sesuai `qs ipc show`.
2. **Direct Control Commands (`src-tauri/src/commands/actions.rs`):**
   - Tambahkan 2 Tauri commands ringan agar tombol di *Live Cards* dan *Peek Chips* dapat mengeksekusi aksi **langsung tanpa melewati LLM**:
     - `run_direct_media_control(command: "play_pause" | "next" | "previous") -> Result<DirectControlStatus, String>` (menjalankan `playerctl` lalu mengembalikan status/track terbaru).
     - `run_direct_timer_control(command: "start_5m_break" | "pomodoro" | "stop" | "skip" | "add_5m" | "status") -> Result<DirectControlStatus, String>` (menjalankan `qs ipc call timer ...` lalu mengembalikan status timer terbaru).

### 2.3 Interactive Live Cards di Chat Feed (`src/components/chat-feed.ts` & `src/styles/layout.css`)
- Saat `send_message` mengeksekusi aksi (atau mengembalikan hasil konfirmasi `Allow` pada aksi) bertipe `media_control`, `set_timer`, atau `pomodoro_control`:
  - Render **Live Control Card** berestetika *dark frosted-glass* di bawah bubble/notifikasi terkait (`"Now Playing"` atau `"Lucid Timer"`):
    - **Media Live Card:** Judul/status ringkas + 3 tombol ikon/label Bahasa Inggris: `Prev`, `Play / Pause`, `Next`.
    - **Timer Live Card:** Label durasi/status + 3 tombol ringkas Bahasa Inggris: `+5m`, `Skip`, `Stop` (semua memanggil `run_direct_timer_control` langsung tanpa LLM dan memperbarui status teks di kartu).
- Sertakan dalam `SendMessagePayload` / `claudia://chat-synced` informasi ringkas `live_card_hint: Option<LiveCardHint>` (`kind: "media" | "timer"`, `title`, `subtitle`) agar kartu langsung tampil dengan data asli.

### 2.4 Contextual Action Chips di Balon Peek (`src/peek.ts` & `src/styles/peek.css`)
- Perluas `PeekBubbleEvent` dengan field opsional `chips: Vec<PeekActionChip>` (`{ id, label, action_kind, command }`):
  - Saat `trigger_kind == "timer_done"` (sesi timer/Pomodoro selesai): tampilkan chip **`Start 5m Break`** (`run_direct_timer_control("start_5m_break")`) di samping `Reply`, `Open`, `×`.
  - Saat `trigger_kind == "gaming_exit"` atau balasan Quick Ask terkait media (`media_control`): tampilkan chip **`Play / Pause`** (`run_direct_media_control("play_pause")`) atau **`Next Track`**.
- Saat chip diklik di `peek.ts`, eksekusi command langsung (0 kuota LLM), tampilkan status singkat pada balon (mis. `"5m break timer started."`), lalu auto-dismiss seperti biasa.

---

## 3. Rencana File yang Akan Dibuat / Diubah (Saat Eksekusi)

- **Ubah:** `src-tauri/src/context/mod.rs` — `read_live_media_and_timer_line()` (timeout `<= 150ms`) + unit test formatter `< 40` token.
- **Ubah:** `src-tauri/src/llm/persona.rs` — tambah parameter `live_line: Option<&str>` pada `build_dynamic_turn_context` + unit test.
- **Ubah:** `src-tauri/src/actions/validator.rs` & `actions/mod.rs` — tambah `PomodoroCommand::Stopwatch` & dukung `"pause"`/`"stop"` konsisten dalam Bahasa Inggris.
- **Ubah:** `src-tauri/src/commands/actions.rs` & `lib.rs` — tambah `run_direct_media_control` & `run_direct_timer_control`.
- **Ubah:** `src-tauri/src/commands/chat.rs` — suntikkan `live_line` ke `build_dynamic_turn_context` dan sertakan `live_card_hint` di `SendMessagePayload`.
- **Ubah:** `src-tauri/src/overlay.rs`, `proactive/mod.rs`, `actions/mod.rs` — tambah `chips` opsional di `PeekBubbleEvent` (mis. `Start 5m Break` pada `timer_done`).
- **Ubah:** `src/lib/ipc.ts`, `src/components/chat-feed.ts`, `src/main.ts`, `src/peek.ts`, `src/styles/layout.css`, `src/styles/peek.css` — render Interactive Live Cards & Peek Action Chips dalam Bahasa Inggris.

---

## 4. Checklist Verifikasi M9

1. `npx tsc --noEmit`
2. `npm run build` (memastikan `index.html` dan `peek.html` ter-bundle bersih)
3. `cargo check --manifest-path src-tauri/Cargo.toml`
4. `cargo test --manifest-path src-tauri/Cargo.toml` — mencakup unit test baru:
   - Formatter `format_live_media_timer_line` (mengembalikan `None` saat `Paused`/`idle`, dan `< 160` karakter / `< 40` token saat aktif).
   - Injeksi `live_line` pada `build_dynamic_turn_context` tanpa mengubah `build_claudia_system_prompt`.
   - Validasi `PomodoroCommand::Stopwatch` dan direct control command mapping.
