# M7 — Smart Resource Guard & Dynamic Frosted-Glass Aesthetics Plan

Dokumen ini adalah rencana teknis untuk **Milestone 7 (M7)** proyek desktop Linux **Claudia** (`com.anzu.claudia`). Fokus M7 adalah menjaga performa sistem/VRAM GPU 4GB secara otomatis saat pengguna bermain game atau menjalankan beban kerja berat (*Smart Resource Guard*), sekaligus menghidupkan nuansa visual *dark frosted glass* secara subtil melalui *dynamic emotion/time tint* dan sinkronisasi ekspresi avatar.

---

## 1. Ringkasan Hasil Audit Read-Only

### A. Backend Pemantauan Desktop, Lifecycle Ollama & Background LLM Jobs
- **Hyprland Window & Fullscreen (`src-tauri/src/context/window.rs`):**
  - `read_hyprland_window_bundle` sudah memanggil `hyprctl clients -j` (dengan fallback `hyprctl activewindow -j`) dan mengembalikan `HyprlandWindowBundle { active_window, is_fullscreen }`.
  - Saat ini `is_fullscreen` hanya berupa `bool` tanpa menyimpan `class` dari jendela yang sedang fullscreen (sehingga belum bisa mengecualikan browser/media player ringan seperti `firefox` atau `mpv`).
- **System Telemetry (`src-tauri/src/context/system.rs`):**
  - RAM dibaca langsung dari `/proc/meminfo` dan suhu CPU/GPU dari `/sys/class/hwmon` (tanpa subprocess tambahan).
- **Ollama Lifecycle (`src-tauri/src/llm/ollama_manager.rs`):**
  - `OllamaProcessManager` mengelola proses `ollama serve` dengan `OLLAMA_FLASH_ATTENTION=1`, `OLLAMA_KV_CACHE_TYPE=q8_0`, `OLLAMA_CONTEXT_LENGTH=4096`, `OLLAMA_KEEP_ALIVE=15m`, dan cache health 15 detik.
  - Saat ini hanya tersedia `stop()` / `stop_blocking()` untuk mematikan proses server, belum ada fungsi *soft VRAM unload* (`GET /api/ps` → `POST /api/generate` dengan `keep_alive: 0`) untuk mengosongkan VRAM tanpa mematikan Claudia maupun server Ollama.
- **Background LLM Jobs (3 titik yang perlu dijeda saat Resource Guard aktif):**
  1. `proactive::spawn_proactive_watcher` (`src-tauri/src/proactive/mod.rs`) — loop periodik setiap `proactive.poll_interval_secs` (default 60s).
  2. `memory::extractor::spawn_background_memory_extraction` (`src-tauri/src/memory/extractor.rs`) — dipicu dari `commands/chat.rs` setiap N pesan user.
  3. `memory::summarizer::spawn_background_rolling_summary_if_needed` (`src-tauri/src/memory/summarizer.rs`) — dipicu dari `commands/chat.rs` saat pesan overflow >= 18.

### B. Frontend `emotion`, Avatar & Aset Visual
- **Enum Emosi (`src-tauri/src/llm/mod.rs`):** 6 varian resmi: `neutral`, `happy`, `thinking`, `smug`, `worried`, `annoyed`.
- **Alur Emosi (`src/main.ts` & `src/components/sidebar.ts`):**
  - Seluruh perubahan emosi (startup history, `send_message`, `bubbleQueue.onEmotionChange`, `claudia://stream-bubble`, `claudia://proactive-message`) bermuara di `sidebarController.setExpression(emotion)`.
  - Saat ini `setExpression` hanya memperbarui teks `moodBadge.textContent = "Mood: <emotion>"`.
- **Audit Aset (`public/`):**
  - `public/avatar/claudia.jpg` tersedia (18 KB).
  - `public/sprites/` dan `public/stickers/` belum memiliki file gambar ekspresi (hanya `.gitkeep`).
  - Artinya sistem avatar ekspresif harus menyiapkan konvensi file per emosi **sekaligus fallback visual elegan** (ring glow + badge + mikro-animasi CSS) tanpa menimbulkan spam request 404 berulang.

### C. CSS Frosted-Glass Tokens (`src/styles/tokens.css` & `src/styles/layout.css`)
- Seluruh warna di `layout.css` sudah 100% menggunakan CSS custom properties dari `tokens.css` (0 warna hardcoded).
- `.app-shell` memakai `background: transparent` dengan `.app-sidebar` (`rgba(26, 26, 34, 0.86)`) dan `.chat-pane` (`rgba(19, 19, 24, 0.86)`), sehingga aman menambahkan lapisan tint ambient subtil berbasis CSS variables tanpa mengorbankan keterbacaan teks maupun memicu repaint berat WebKitGTK.

---

## 2. Desain Teknis — Bagian 1: Auto Gaming / Heavy-Workload Mode (`Smart Resource Guard`)

### 2.1 Konfigurasi Baru (`src-tauri/src/config.rs`)
Tambahkan section `[resource_guard]` pada `AppConfig` dengan `#[serde(default)]` agar 100% *backward-compatible* dengan `~/.config/claudia/config.toml` lama:

```toml
[resource_guard]
enabled = true
check_interval_secs = 5
enter_debounce_secs = 10
exit_debounce_secs = 25
detect_fullscreen = true
fullscreen_ignore_classes = [
  "firefox",
  "brave",
  "chromium",
  "google-chrome",
  "zen",
  "mpv",
  "vlc",
  "celluloid"
]
heavy_processes = [
  "gamescope",
  "wine",
  "wineserver",
  "proton",
  "steam_app_",
  "blender",
  "ffmpeg",
  "obs",
  "kdenlive",
  "resolve",
  "lutris",
  "heroic",
  "godot",
  "unity"
]
unload_ollama_vram = true
pause_background_llm = true
```

### 2.2 Modul `src-tauri/src/resource_guard/`
1. **`detector.rs` (Deteksi Ringan & Aman):**
   - **Process Matching via `/proc` (Zero Subprocess):**
     - `scan_heavy_process_in_proc(patterns: &[String]) -> Option<String>`: membaca `/proc/<pid>/comm` langsung lewat `std::fs::read_dir("/proc")` (~0.3–0.8 ms, tidak spawn `ps`/`pgrep`).
     - Fungsi murni `match_heavy_process(proc_names: &[&str], patterns: &[String]) -> Option<String>` untuk pencocokan *case-insensitive* (cocok persis atau substring untuk pola seperti `steam_app_`, `wine`, `ffmpeg`, `blender`).
   - **Hyprland Fullscreen Detection:**
     - Perluas `HyprlandWindowBundle` di `context/window.rs` dengan `pub fullscreen_class: Option<String>` (atau gunakan `hyprctl activewindow -j` langsung saat tick ringan).
     - Fungsi murni `is_heavy_fullscreen(is_fullscreen: bool, window_class: Option<&str>, ignore_classes: &[String]) -> bool`: bernilai `true` hanya jika fullscreen aktif **dan** `window_class` tidak masuk daftar `fullscreen_ignore_classes`.
     - **Fallback non-Hyprland:** Jika binary `hyprctl` tidak ditemukan (`ErrorKind::NotFound`), tandai flag internal agar tidak terus-menerus mencoba spawn `hyprctl` di setiap tick, lalu andalkan deteksi proses `/proc` saja.

2. **`state_machine.rs` (Debounce State Machine Deterministik):**
   - Struct `ResourceGuardTracker`:
     - `auto_active: bool`
     - `manual_override: Option<bool>` (`None` = Auto, `Some(true)` = Paksa Aktif, `Some(false)` = Paksa Nonaktif)
     - `detected_since_ms: Option<i64>`
     - `clear_since_ms: Option<i64>`
     - `active_reason: Option<String>` (mis. `"Fullscreen: steam_app_123"` atau `"Process: blender"`)
   - Transisi:
     - **Masuk (`false -> true`):** Hanya jika sinyal deteksi bertahan terus-menerus selama `>= enter_debounce_secs` (default 10 detik). Alt-tab singkat atau splash screen < 10 detik tidak memicu mode.
     - **Keluar (`true -> false`):** Hanya jika sinyal bersih terus-menerus selama `>= exit_debounce_secs` (default 25 detik). Alt-tab sebentar dari game ke desktop tidak langsung memicu reload/background job.
     - **Manual Override:** Override `Some(true)` langsung mengaktifkan mode (alasan `"Manual Gaming Mode"`); `Some(false)` langsung menonaktifkan; `None` mengembalikan ke evaluasi otomatis.

3. **`mod.rs` (State Terkelola & Event Emitter):**
   - `ResourceGuardState` didaftarkan via `app.manage(...)` di `src-tauri/src/lib.rs`.
   - Menyediakan `is_active() -> bool` (murah, O(1) read lock) untuk dicek oleh background jobs.
   - `ResourceGuardSnapshot`:
     ```rust
     pub struct ResourceGuardSnapshot {
         pub active: bool,
         pub mode: String, // "auto" | "manual_on" | "manual_off"
         pub reason: Option<String>,
         pub vram_unloaded: bool,
         pub updated_at_ms: i64,
     }
     ```
   - Emit Tauri event `claudia://resource-guard-changed` setiap kali status `active`, `mode`, atau `vram_unloaded` berubah.

### 2.3 Soft VRAM Unload di `src-tauri/src/llm/ollama_manager.rs`
Tambahkan method `pub async fn unload_loaded_models(&self) -> Result<Vec<String>, String>`:
1. Panggil `GET http://127.0.0.1:11434/api/ps` dengan timeout singkat (1.5 detik).
   - Jika server Ollama tidak sedang berjalan atau daftar `models` kosong, langsung kembalikan `Ok(vec![])` **tanpa** menjalankan `ollama serve`.
2. Untuk setiap model yang sedang termuat di `models`, kirim `POST http://127.0.0.1:11434/api/generate` dengan payload:
   ```json
   { "model": "<model_name>", "keep_alive": 0 }
   ```
   (timeout 5 detik) agar Ollama langsung melepas tensor model dari VRAM GPU sambil tetap menjaga Claudia tetap hidup.
3. Dipanggil **hanya pada transisi** `active: false -> true` (baik dari deteksi otomatis setelah debounce maupun saat user klik toggle manual ke ON).

### 2.4 Penyatuan Loop Watcher & Penjedaan Background LLM Jobs
- **Single Unified Watcher (`src-tauri/src/proactive/mod.rs`):**
  - Alih-alih membuat thread/loop poller kedua, gunakan ulang loop `spawn_proactive_watcher` dengan tick interval `resource_guard.check_interval_secs` (default 5s, min 3s).
  - Setiap tick (5s): jalankan pengecekan ringan Resource Guard (`/proc` + `hyprctl` ringan) dan cek expired Focus Mode.
  - Setiap `proactive.poll_interval_secs` (60s, dihitung lewat `Instant::elapsed()`): jalankan evaluasi proactive check-in lengkap **hanya jika** `!resource_guard.is_active()` dan `!focus_enabled`.
- **Memory Extraction (`src-tauri/src/memory/extractor.rs`):**
  - Di `spawn_background_memory_extraction`, cek `resource_guard.is_active()` sebelum memanggil `extract_memories_from_recent_chat` (dan saat loop idle wait). Jika aktif, batalkan siklus ekstraksi secara diam-diam.
- **Rolling Summarizer (`src-tauri/src/memory/summarizer.rs`):**
  - Di `spawn_background_rolling_summary_if_needed`, cek `resource_guard.is_active()` baik sebelum spawn maupun sebelum memanggil `run_rolling_summarization`. Jika aktif, lewati siklus tanpa menandai failure cooldown.
- **Chat Manual Tetap Berjalan:** Jika pengguna secara eksplisit membuka Claudia dan mengirim pesan manual saat Gaming Mode aktif, `send_message` tetap diizinkan agar pengguna tidak terkunci.

### 2.5 IPC Commands & Frontend UI (Bahasa Inggris, Konsisten dengan M6)
- **IPC Commands baru (`src-tauri/src/commands/resource_guard.rs`):**
  - `get_resource_guard_state() -> Result<ResourceGuardSnapshot, String>`
  - `set_resource_guard_mode(mode: String) -> Result<ResourceGuardSnapshot, String>` (`"auto" | "manual_on" | "manual_off"`)
  - Sertakan `resource_guard_state` di `BootstrapAppStatePayload` (`src-tauri/src/commands/bootstrap.rs`).
- **Frontend UI:**
  - **Header (`src/components/header.ts`):** Tombol ikon gamepad/shield ringkas (44×44px, tooltip dinamis menunjukkan status & alasan, mis. `"Gaming Mode: Auto (idle)"` / `"VRAM Free · Gaming Mode active (Process: blender)"`). Klik toggle antara `manual_on` ↔ `auto` (dan `Shift+Click` untuk `manual_off` jika ingin bypass sementara).
  - **Sidebar (`src/components/sidebar.ts`):** Badge ringkas (`VRAM Free · Gaming Mode`) di area `.sidebar-badges` yang hanya muncul saat `resource_guard.active === true`.

---

## 3. Desain Teknis — Bagian 2: Dynamic Frosted-Glass Tint & Avatar Expression

### 3.1 Konfigurasi Appearance (`src-tauri/src/config.rs`)
Perluas `AppearanceConfig` secara *backward-compatible*:
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    pub theme: String,
    pub opacity: f64,
    #[serde(default = "default_true")]
    pub dynamic_tint: bool,
}
```
Tambahkan IPC command ringan `set_dynamic_tint(enabled: bool) -> Result<AppConfig, String>` yang menyimpan ke `config.toml` via `ConfigState::update_and_save`, sehingga bisa di-toggle langsung dari UI (tombol ikon sparkle/palette kecil di footer sidebar di samping tombol `Model: ...`) maupun diedit manual di `config.toml`.

### 3.2 Modul Theme Engine (`src/lib/theme-engine.ts`)
Menghitung token tint ambient secara murni (`resolveAmbientTheme(emotion, hour, enabled)`):

1. **Pemetaan Emosi → Accent / Glow Tint (intensitas sangat subtil, 4%–8%):**
   - `neutral`: soft ice-lavender (`#a9b8ff`, glow 5%)
   - `happy`: warm starlight-mint/gold (`#7de2c7` / `#f2c66d`, glow 7%)
   - `thinking`: cool sapphire-blue (`#7aa7ff`, glow 6%)
   - `smug`: soft champagne-gold (`#f2c66d`, glow 7%)
   - `worried`: muted dusk-indigo (`#8e94d9`, glow 6%)
   - `annoyed`: muted rose-amber (`#e88b8b`, glow 6%)

2. **Pemetaan Waktu Lokal → Nuansa Latar Sekunder (3%–5%):**
   - `morning` (05:00–10:59): cool mist-sky (`rgba(145, 195, 255, 0.045)`)
   - `afternoon` (11:00–15:59): crisp clear-neutral (`rgba(170, 188, 255, 0.035)`)
   - `dusk` (16:00–19:59): soft warm-amber (`rgba(242, 186, 120, 0.045)`)
   - `night` (20:00–04:59): deep obsidian-indigo (`rgba(118, 124, 215, 0.05)`)

3. **Static Mode (`dynamic_tint = false`):**
   - Set atribut `data-dynamic-tint="off"` pada `#app`, mengembalikan seluruh variabel ambient tint ke `transparent` dan border ke `--border-divider` / `--accent` standar.
4. **Refresh Waktu Ringan:**
   - Cek pergantian periode waktu dengan `setInterval` setiap 15 menit (tanpa polling cepat atau `requestAnimationFrame`).

### 3.3 Implementasi CSS Hemat GPU (`src/styles/tokens.css` & `src/styles/layout.css`)
- Tambahkan token default baru di `tokens.css`:
  - `--ambient-tint-primary: transparent;`
  - `--ambient-tint-secondary: transparent;`
  - `--ambient-border-tint: var(--border-divider);`
  - `--avatar-ring-color: var(--accent);`
  - `--avatar-glow-color: color-mix(in srgb, var(--accent) 20%, transparent);`
  - `--transition-ambient: 680ms ease;`
- Pada `.app-shell`:
  - Gunakan satu lapisan pseudo-element `.app-shell::before` (`position: absolute; inset: 0; pointer-events: none; z-index: 0;`) dengan gradien radial tipis di sudut kiri-atas (dekat avatar) dan kanan-bawah, menggunakan `transition: opacity var(--transition-ambient)`.
  - Transisi `border-color var(--transition-ambient)` pada `.app-shell` dan `.sidebar-avatar-frame`.
  - **Larangan performa:** Tidak ada animasi `backdrop-filter`, tidak ada animasi `blur(...)`, dan tidak ada partikel/canvas.

### 3.4 Sinkronisasi Ekspresi Avatar (`src/components/sidebar.ts`)
- **Konvensi Nama File Aset Ekspresi:**
  - Saat `setExpression(emotion)` dipanggil, cari urutan:
    1. `/avatar/claudia-<emotion>.webp`
    2. `/avatar/claudia-<emotion>.png`
    3. `/avatar/claudia-<emotion>.jpg`
    4. Fallback default: `/avatar/claudia.jpg` → fallback monogram `CD`.
  - Gunakan `Set<string>` in-memory (`missingAvatarUrls`) + pre-check ringan via `Image()` sebelum mengganti `avatarImg.src` agar gambar tidak pernah berkedip (*flicker*) dan URL yang sudah diketahui tidak ada tidak di-request ulang.
- **Fallback Visual Elegan (saat hanya `claudia.jpg` yang tersedia):**
  - Warna ring border `.sidebar-avatar-frame` dan halo tipis `box-shadow: 0 0 0 3px var(--avatar-glow-color), 0 6px 20px var(--shadow-soft)` berubah halus mengikuti emosi aktif.
  - `.status-pill-mood` diberi atribut `data-mood="<emotion>"` untuk aksen warna badge yang harmonis.
  - Mikro-animasi CSS sekali jalan (`@keyframes avatar-mood-pulse`, 320ms `transform: scale(1.03)` → `scale(1)`) hanya saat emosi berubah dari nilai sebelumnya (kompositor GPU murni).

---

## 4. Budget Resource & Batasan Scope

| Komponen M7 | Frekuensi | Biaya Estimasi | Mitigasi |
| :--- | :--- | :--- | :--- |
| Scan `/proc/<pid>/comm` | 5 detik | < 0.8 ms CPU, 0 subprocess | Pure `std::fs::read_dir`, stop saat match pertama |
| Cek fullscreen `hyprctl` | 5 detik | < 5 ms IPC | Timeout 1.5s; auto-disable jika `hyprctl` tidak ada |
| Proactive full check | 60 detik | Tetap (tidak berubah) | Berbagi loop yang sama; di-skip saat Guard aktif |
| Ollama `/api/ps` + `keep_alive: 0` | Event-driven | 0 saat idle | Hanya dipanggil sekali saat transisi masuk Guard |
| Dynamic Tint & Avatar FX | Saat emosi berubah / 15 mnt | < 1 ms | Transisi CSS statis 680ms, tanpa blur animasi |

### Out of Scope M7
- Tidak ada *custom asset generator* atau pengunduhan gambar otomatis dari internet.
- Tidak ada kontrol kipas/undervolt/overclock GPU (`nvidia-smi` / `ryzenadj` write operations).
- Tidak ada Android companion bridge maupun multi-character group mode.

---

## 5. Rencana File yang Akan Dibuat / Diubah (Saat Eksekusi)

### Backend (`src-tauri/src/`)
- **Baru:** `src-tauri/src/resource_guard/mod.rs` — `ResourceGuardState`, snapshot, event emitter.
- **Baru:** `src-tauri/src/resource_guard/detector.rs` — `/proc` heavy process matcher + Hyprland fullscreen probe.
- **Baru:** `src-tauri/src/resource_guard/state_machine.rs` — debounce state machine (10s enter / 25s exit / manual override) + unit tests.
- **Baru:** `src-tauri/src/commands/resource_guard.rs` — `get_resource_guard_state`, `set_resource_guard_mode`, `set_dynamic_tint`.
- **Ubah:** `src-tauri/src/config.rs` — tambah `ResourceGuardConfig` & `AppearanceConfig.dynamic_tint` + unit test backward compatibility.
- **Ubah:** `src-tauri/src/llm/ollama_manager.rs` — tambah `unload_loaded_models()` via `/api/ps` + `keep_alive: 0`.
- **Ubah:** `src-tauri/src/context/window.rs` — ekspos `fullscreen_class` pada `HyprlandWindowBundle`.
- **Ubah:** `src-tauri/src/proactive/mod.rs` — satukan tick Resource Guard & skip proactive check-in saat Guard aktif.
- **Ubah:** `src-tauri/src/memory/extractor.rs` & `summarizer.rs` — skip background LLM job saat Guard aktif.
- **Ubah:** `src-tauri/src/commands/bootstrap.rs`, `commands/mod.rs`, `lib.rs` — registrasi state & commands baru.

### Frontend (`src/`)
- **Baru:** `src/lib/theme-engine.ts` — pemetaan `emotion` + waktu lokal ke CSS custom properties & static mode.
- **Ubah:** `src/lib/ipc.ts` — tipe `ResourceGuardSnapshot`, `getResourceGuardState`, `setResourceGuardMode`, `setDynamicTint`, serta field `dynamic_tint` di `AppConfig`.
- **Ubah:** `src/components/header.ts` — tombol toggle manual Gaming / Resource Guard Mode.
- **Ubah:** `src/components/sidebar.ts` — badge `VRAM Free · Gaming Mode`, sinkronisasi ekspresi avatar + fallback ring glow, tombol toggle `Dynamic Tint` di footer.
- **Ubah:** `src/main.ts` — listener `claudia://resource-guard-changed`, integrasi `theme-engine.ts` pada perubahan emosi & refresh waktu 15 menit.
- **Ubah:** `src/styles/tokens.css` & `src/styles/layout.css` — token ambient tint, pseudo-element glow subtil, gaya badge/tombol Gaming Mode, dan mikro-animasi avatar.

---

## 6. Checklist Verifikasi M7

### A. Gerbang Compile & Automated Tests (Wajib Lulus)
1. `npx tsc --noEmit`
2. `npm run build`
3. `cargo check --manifest-path src-tauri/Cargo.toml`
4. `cargo test --manifest-path src-tauri/Cargo.toml` — mencakup unit test baru:
   - **State Machine Debounce (`resource_guard::state_machine::tests`):**
     - Tidak masuk mode jika deteksi < 10 detik (anti-flicker).
     - Masuk mode setelah deteksi stabil >= 10 detik.
     - Tidak keluar mode saat alt-tab singkat < 25 detik.
     - Keluar mode setelah bersih >= 25 detik.
     - Override manual (`manual_on`, `manual_off`, kembali ke `auto`).
   - **Detector (`resource_guard::detector::tests`):**
     - Matching proses berat (`gamescope`, `wine`, `ffmpeg`, `steam_app_*`) *case-insensitive* dan mengabaikan proses normal.
     - Parsing `hyprctl` fullscreen + pengecualian `fullscreen_ignore_classes` (`firefox`, `mpv` tidak memicu; `steam_app_123` memicu).
   - **Config Backward Compatibility (`config::tests`):**
     - Config TOML lama tanpa `[resource_guard]` dan tanpa `dynamic_tint` tetap ter-load dengan nilai default aman.
   - **Emotion-to-Theme Mapping:**
     - Validasi pemetaan 6 emosi (`neutral`, `happy`, `thinking`, `smug`, `worried`, `annoyed`) + fallback unknown + 4 periode waktu + static mode (`enabled = false`).

### B. Panduan Uji Live (Manual)
1. **Uji VRAM Unload & Manual Toggle:**
   - Kirim 1 chat memakai Ollama lokal (`qwen2.5:3b`) lalu jalankan `ollama ps` di terminal untuk memastikan model termuat di VRAM.
   - Klik tombol **Gaming Mode** di header Claudia → pastikan badge `VRAM Free · Gaming Mode` muncul di sidebar dan jalankan `ollama ps` lagi untuk memastikan model langsung hilang dari VRAM.
2. **Uji Auto-Detect Proses & Debounce:**
   - Kembalikan tombol ke mode **Auto**. Jalankan proses berat simulasi singkat (`ffmpeg` atau buka aplikasi di `heavy_processes`) selama > 10 detik → pastikan mode otomatis aktif. Tutup proses tersebut → pastikan mode tetap tahan selama ~25 detik sebelum kembali idle.
3. **Uji Fullscreen Exception:**
   - Fullscreen browser (`firefox`/`zen`) atau `mpv` → pastikan **tidak** memicu Gaming Mode. Fullscreen aplikasi lain → pastikan memicu setelah ~10 detik.
4. **Uji Dynamic Tint & Avatar Expression:**
   - Kirim chat dengan suasana berbeda (sapaan ceria vs pertanyaan teknis) → amati pergeseran halus ambient glow, warna ring avatar, dan badge mood tanpa mengganggu keterbacaan teks.
   - Klik toggle **Static / Dynamic Tint** → pastikan efek tint langsung mati/menyala dengan mulus dan tersimpan di `~/.config/claudia/config.toml`.
