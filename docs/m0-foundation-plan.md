# M0 Foundation Plan — Claudia

- **Milestone:** M0 — Foundation (Overlay Window, System Tray, Local Config, Frosted Glass UI Shell)
- **Target Aplikasi:** Claudia (`com.anzu.claudia`) — Tauri v2 + Rust + Vanilla TypeScript + Vite
- **Status:** Perencanaan (Menunggu review sebelum eksekusi)

---

## 1. Tujuan Milestone M0

Membangun fondasi aplikasi desktop Linux (Wayland-first) yang solid, ringan, dan modular sebelum masuk ke integrasi LLM dan SQLite pada M1:
1. Jendela overlay frameless, transparan, selalu di atas (*always-on-top*), dan tidak memenuhi taskbar.
2. Integrasi System Tray Linux beserta perilaku *close-to-tray*.
3. Sistem konfigurasi lokal otomatis di `~/.config/claudia/config.toml` (tanpa API key) yang terekspos lewat Tauri IPC.
4. UI Shell bertema *dark frosted glass minimalist* (Claudia / Dia Viekone) dengan simulasi chat ala LINE secara lokal.

---

## 2. Kondisi Proyek Saat Ini (Baseline)

Berdasarkan inspeksi repositori saat ini:
- `package.json`: Template dasar Tauri v2 (`@tauri-apps/api ^2`, `@tauri-apps/cli ^2`, `vite ^8.0.16`, `typescript ~6.0.3`), belum memiliki script `dev:linux`.
- `src/`: Masih berisi template default (`src/main.ts`, `src/styles.css`, `src/assets/*.svg`) dan `index.html` dengan form `greet`. Belum ada `public/sprites/`.
- `src-tauri/Cargo.toml`: Rust edition `2024`, `tauri = { version = "2", features = [] }`, `serde`, `serde_json`, `tauri-plugin-opener`. Belum mengaktifkan `tray-icon`/`image-png` serta belum memiliki crate `toml` dan `dirs`.
- `src-tauri/tauri.conf.json`: Identifier sudah `com.anzu.claudia`, tetapi jendela masih default `800×600` non-transparan dengan dekorasi OS standar.
- `src-tauri/capabilities/default.json`: Baru mencakup `core:default` dan `opener:default` untuk jendela `main`.
- `src-tauri/src/lib.rs`: Baru berisi command contoh `greet`.

---

## 3. Struktur Folder Target M0

### Frontend
```text
index.html
public/
  sprites/
    .gitkeep                  # Folder siap pakai; neutral.png bersifat opsional
src/
  main.ts                     # Entry point: bootstrap IPC config + mount 4 komponen UI
  lib/
    ipc.ts                    # Wrapper typed invoke() untuk semua IPC commands M0
  styles/
    tokens.css                # Design tokens (warna, radius, tipografi, glassmorphism)
    layout.css                # Layout overlay window, komponen, bubble chat, scrollbar
  components/
    header.ts                 # Draggable header, nama Claudia, online dot, tombol hide-to-tray
    sprite-stage.ts           # Stage kompak /sprites/neutral.png + fallback elegan + badge ekspresi
    chat-feed.ts              # Daftar bubble ala LINE (Claudia & User), timestamp, auto-scroll
    composer.ts               # Textarea input (Enter kirim, Shift+Enter newline) + tombol kirim
```
*Catatan:* File template bawaan `src/styles.css` dan `src/assets/{tauri,typescript,vite}.svg` akan dibersihkan/diganti saat eksekusi M0 agar proyek tetap rapi.

### Backend (`src-tauri/`)
```text
src-tauri/
  Cargo.toml                  # Tambah features tray-icon, image-png; deps toml & dirs
  tauri.conf.json             # Konfigurasi overlay window Claudia
  capabilities/
    default.json              # Permission window minimal untuk main window
  src/
    main.rs                   # Tetap tipis, memanggil claudia_lib::run()
    lib.rs                    # Wiring config init, managed state, tray, window events, invoke_handler
    config.rs                 # Struct AppConfig, load/auto-create ~/.config/claudia/config.toml
    tray.rs                   # Setup TrayIconBuilder, menu Show/Hide & Quit, klik kiri toggle
    commands/
      mod.rs                  # Re-export command handlers & registrasi modul commands
      window.rs               # Command toggle_window & hide_window (plus helper show/hide)
```

---

## 4. Rencana Detail Per Komponen

### 4.1 Konfigurasi Jendela Overlay (`src-tauri/tauri.conf.json`)
Perbarui `app.windows[0]` dengan konfigurasi berikut:
- `label`: `"main"` (eksplisit agar cocok dengan `capabilities/default.json` dan `get_webview_window("main")`)
- `title`: `"Claudia"`
- `width`: `420`
- `height`: `640`
- `minWidth`: `360`
- `minHeight`: `500`
- `decorations`: `false`
- `transparent`: `true`
- `alwaysOnTop`: `true`
- `resizable`: `true`
- `skipTaskbar`: `true`

Catatan transparansi WebKitGTK Linux:
- `html`, `body` harus menggunakan `background: transparent;` dan `margin: 0; overflow: hidden;` agar sudut melengkung (`border-radius`) shell utama terlihat bersih tanpa latar kotak solid.

### 4.2 Capabilities Tauri v2 (`src-tauri/capabilities/default.json`)
Tetap menerapkan *least privilege* khusus untuk `windows: ["main"]`:
```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "default",
  "description": "Capability for the main window",
  "windows": ["main"],
  "permissions": [
    "core:default",
    "opener:default",
    "core:window:allow-start-dragging",
    "core:window:allow-hide",
    "core:window:allow-show",
    "core:window:allow-is-visible",
    "core:window:allow-set-focus"
  ]
}
```

### 4.3 System Tray & Close-to-Tray (`src-tauri/Cargo.toml`, `src-tauri/src/tray.rs`, `src-tauri/src/lib.rs`)
1. **Dependencies (`src-tauri/Cargo.toml`):**
   - `tauri = { version = "2", features = ["tray-icon", "image-png"] }`
   - Tambah `toml = "0.8"` (atau versi stabil terbaru yang kompatibel dengan Rust edition 2024) dan `dirs = "6"` (atau `"5"`).
2. **Tray Setup (`src-tauri/src/tray.rs`):**
   - Muat ikon tray dari `app.default_window_icon()` (fallback decode `icons/32x32.png` dengan `tauri::image::Image` jika diperlukan) agar tidak pernah panic.
   - Buat menu tray dengan dua item:
     - `toggle` — `"Show / Hide Claudia"` → memanggil helper toggle visibility jendela `main` (jika tersembunyi → `show()` + `unminimize()` + `set_focus()`; jika terlihat → `hide()`).
     - `quit` — `"Quit"` → memanggil `app.exit(0)` agar aplikasi keluar bersih.
   - Konfigurasi klik kiri tray:
     - `show_menu_on_left_click(false)` + handler `on_tray_icon_event` untuk `TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }` memanggil helper toggle yang sama.
     - *Catatan Linux Wayland:* Beberapa implementasi SNI/AppIndicator membuka menu saat klik kiri; karena menu tetap memiliki `"Show / Hide Claudia"`, fungsionalitas toggle dijamin selalu tersedia di semua compositor Wayland/X11.
3. **Close-to-Tray (`src-tauri/src/lib.rs`):**
   - Pasang `.on_window_event(...)` pada `tauri::Builder`:
     - Saat menerima `WindowEvent::CloseRequested { api, .. }` pada jendela `main`: panggil `api.prevent_close()` dan `let _ = window.hide();`.
     - Proses aplikasi tetap hidup di tray hingga pengguna memilih `Quit` dari menu tray.

### 4.4 Config Lokal & IPC (`src-tauri/src/config.rs`, `src-tauri/src/commands/`)
1. **Lokasi File:**
   - Menggunakan `dirs::config_dir()` → `<config_dir>/claudia/config.toml` (pada Linux standar: `~/.config/claudia/config.toml`).
   - Saat startup (`setup`), jika direktori `~/.config/claudia/` atau file `config.toml` belum ada, buat direktori (`fs::create_dir_all`) dan tulis file default secara otomatis.
   - Jika file sudah ada, parse dengan `toml::from_str`; field yang hilang akan diisi oleh `#[serde(default)]` agar aman terhadap evolusi skema di milestone berikutnya.
2. **Skema Awal `config.toml` (Tanpa API Key):**
   ```toml
   [window]
   width = 420
   height = 640
   always_on_top = true
   start_hidden = false

   [appearance]
   theme = "claudia-frost"
   opacity = 0.86

   [provider]
   active = "gemini"
   model = "gemini-2.5-flash"
   ```
   - Tidak ada field `api_key` atau rahasia apa pun pada skema maupun nilai default M0.
3. **State & IPC Commands:**
   - `AppConfig` dan `config_path: PathBuf` disimpan sebagai state terkelola (`app.manage(...)`) di Tauri.
   - Daftar IPC commands yang didaftarkan di `tauri::generate_handler!`:
     - `get_config` (`config.rs` atau di-re-export lewat `commands/mod.rs`) → mengembalikan `AppConfig` terserialisasi JSON ke frontend.
     - `get_config_path` → mengembalikan `String` path absolut ke `config.toml`.
     - `toggle_window` (`commands/window.rs`) → mengubah status tampil/sembunyi jendela `main` dan mengembalikan `Result<bool, String>` (status visibility baru).
     - `hide_window` (`commands/window.rs`) → menyembunyikan jendela `main` ke tray (`Result<(), String>`).
   - Command contoh `greet` dari template dihapus.
4. **Frontend IPC Wrapper (`src/lib/ipc.ts`):**
   - Mendefinisikan interface TypeScript `AppConfig`, `WindowConfig`, `AppearanceConfig`, `ProviderConfig`.
   - Mengekspor fungsi async typed: `getConfig()`, `getConfigPath()`, `toggleWindow()`, `hideWindow()`.

### 4.5 UI Shell Frosted Glass (Dummy LINE Chat)
1. **Design Tokens (`src/styles/tokens.css`):**
   - Palet Claudia (Dia Viekone):
     - `--bg-glass`: `rgba(14, 18, 28, var(--window-opacity, 0.86))` (nilai `--window-opacity` disinkronkan dari `config.appearance.opacity` saat startup, di-clamp aman ke rentang `0.65..0.98`).
     - `--bg-surface`: `rgba(24, 31, 46, 0.62)`
     - `--border-subtle`: `rgba(238, 243, 251, 0.12)`
     - `--text-primary`: `#eef3fb`
     - `--text-muted`: `rgba(238, 243, 251, 0.64)`
     - `--accent-ice`: `#7cc4fa`
     - `--accent-gold`: `#e8c56e`
   - Efek glassmorphism ringan (`backdrop-filter: blur(18px) saturate(130%)`) tanpa animasi blur/partikel berat GPU.
2. **Layout Shell (`src/styles/layout.css` & `index.html`):**
   - Root container full-viewport (`100vw × 100vh`) dengan `border-radius: 16px`, border tipis, layout flex vertikal 4 bagian tetap:
     1. **Header** (`src/components/header.ts`):
        - Area drag penuh memakai `data-tauri-drag-region`.
        - Kiri: indikator online (*ice-blue* dot), nama **Claudia**, serta subtitle status halus yang menampilkan konfirmasi pemuatan `config.toml` lewat IPC (misal `Online · config ready` dengan tooltip berisi path `config.toml`, atau fallback status jelas jika IPC gagal).
        - Kanan: tombol *hide-to-tray* (ikon minimal `—` / chevron) yang memanggil `hideWindow()` via `src/lib/ipc.ts` (tidak ikut memicu drag saat diklik).
     2. **Sprite Stage** (`src/components/sprite-stage.ts`):
        - Area kompak di bawah header dengan bingkai halus.
        - Mencoba memuat `/sprites/neutral.png` pada elemen `<img>`.
        - Jika `/sprites/neutral.png` belum tersedia (event `error`), otomatis beralih dengan rapi ke placeholder visual monogram/siluet elegan bertema *ice-blue* & *soft-gold* (tidak menampilkan broken image, tidak membuat `vite build` gagal).
        - Badge ekspresi kecil beraksen *soft-gold* (`#e8c56e`) bertuliskan `neutral`.
     3. **Chat Feed** (`src/components/chat-feed.ts`):
        - Area scrollable dengan scrollbar tipis minimalis.
        - Diisi 3 pesan dummy awal ala LINE (percakapan singkat Claudia & User) lengkap dengan alignment kiri (Claudia) / kanan (User), bubble frosted berbeda tipis, dan timestamp lokal (`HH:MM`).
        - Menyediakan method `appendMessage(sender, text)` yang otomatis scroll mulus ke pesan terbaru.
     4. **Composer** (`src/components/composer.ts`):
        - `<textarea>` auto-grow (maksimal ~4 baris) + tombol kirim beraksen *ice-blue*.
        - Shortcut keyboard: `Enter` mengirim pesan (jika teks non-kosong setelah trim), `Shift+Enter` menyisipkan baris baru.
        - Saat dikirim, pesan langsung ditambahkan sebagai bubble User lokal ke `chat-feed` (tanpa panggilan API/network apa pun).

### 4.6 Helper Script Wayland (`package.json`)
Tambahkan script pada `package.json`:
```json
"dev:linux": "WEBKIT_DISABLE_DMABUF_RENDERER=1 tauri dev"
```
Script ini menjaga pengembangan live di Linux Wayland (termasuk kombinasi WebKitGTK + GPU tertentu) tetap stabil tanpa layar blank.

---

## 5. Out of Scope M0

Hal-hal berikut **secara eksplisit tidak dikerjakan pada M0** dan ditunda ke milestone berikutnya:
- Tidak ada integrasi atau panggilan LLM API (Gemini maupun provider lain) → M1.
- Tidak ada database SQLite atau persistensi riwayat chat → M1.
- Tidak ada pembacaan konteks sistem Linux (clipboard, RAM/suhu/sensors, MPRIS, active window, screenshot) → M2.
- Tidak ada proactive watcher, mode fokus, atau eksekusi aksi lokal → M3.
- Tidak ada memori jangka panjang, switcher ekspresi otomatis/stiker chibi, atau multi-provider switcher → M4.
- Tidak ada halaman settings kompleks, Android companion bridge, atau packaging distro (`.deb`/`.rpm`/AppImage/Flatpak) → M5 / pasca-M5.

---

## 6. Urutan Implementasi Saat Eksekusi

1. **Konfigurasi Proyek & Tauri:** Update `package.json` (`dev:linux`), `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, dan `src-tauri/capabilities/default.json`.
2. **Backend Rust:** Buat `src-tauri/src/config.rs`, `src-tauri/src/commands/window.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/src/tray.rs`, dan wiring di `src-tauri/src/lib.rs`.
3. **Frontend Assets & Styles:** Siapkan `public/sprites/.gitkeep`, update `index.html`, buat `src/styles/tokens.css` dan `src/styles/layout.css`, bersihkan aset template default.
4. **Frontend IPC & Komponen:** Buat `src/lib/ipc.ts`, `src/components/{header,sprite-stage,chat-feed,composer}.ts`, dan sambungkan seluruh alur di `src/main.ts`.
5. **Verifikasi Otomatis & Manual:** Jalankan seluruh gerbang kompilasi dan uji checklist runtime Linux/Wayland.

---

## 7. Daftar Verifikasi M0

M0 dianggap selesai apabila seluruh poin berikut terpenuhi:

### Verifikasi Build & Typecheck (Wajib Lulus)
- [ ] `npx tsc --noEmit` lulus tanpa error (termasuk `strict: true`).
- [ ] `npm run build` lulus tanpa error meskipun `public/sprites/neutral.png` belum ada.
- [ ] `cargo check` di dalam `src-tauri/` lulus tanpa error dan tanpa warning yang tidak perlu.

### Verifikasi Runtime & Fungsionalitas (Linux Wayland via `npm run dev:linux`)
- [ ] Jendela muncul dengan ukuran awal `420×640` (min `360×500`), judul `Claudia`, frameless (`decorations: false`), transparan frosted glass, *always-on-top*, resizable, dan tidak muncul di taskbar (`skipTaskbar: true`).
- [ ] Header dapat didrag untuk memindahkan jendela; tombol *hide-to-tray* di header menyembunyikan jendela ke tray tanpa mematikan proses.
- [ ] Menutup jendela melalui shortcut WM/OS (`CloseRequested`) menyembunyikan jendela ke tray alih-alih keluar.
- [ ] Ikon muncul di System Tray; klik kiri tray dan menu `Show / Hide Claudia` dapat menampilkan/menyembunyikan jendela; menu `Quit` menutup proses aplikasi secara bersih.
- [ ] File `~/.config/claudia/config.toml` otomatis dibuat saat pertama kali dijalankan, berisi default valid tanpa API key, dan terbaca lewat IPC (`get_config` & `get_config_path`) dengan indikator halus di UI.
- [ ] Sprite stage menampilkan `/sprites/neutral.png` jika tersedia, atau placeholder visual rapi + badge `neutral` jika file belum ada (tanpa broken image).
- [ ] Chat feed menampilkan 2–3 pesan dummy ala LINE dengan timestamp; mengetik pesan lalu menekan `Enter` menambahkan bubble User lokal dan auto-scroll ke bawah, sedangkan `Shift+Enter` membuat baris baru.
- [ ] Tidak ada panggilan jaringan eksternal, API key hardcoded, atau perubahan di luar scope M0.
