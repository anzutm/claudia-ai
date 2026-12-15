# M8 — Floating "Peek" Companion Overlay Plan

Dokumen ini adalah rencana teknis untuk **Milestone 8 (M8)** proyek desktop Linux **Claudia** (`com.anzu.claudia`): menghadirkan jendela sekunder ringan **Floating "Peek" Companion** di pojok kanan bawah layar yang menyatu dengan estetika kapsul *dark frosted-glass* Lucid, mendukung 3 state interaktif (*Idle Pill*, *Peek Speech Bubble*, *Quick Ask Bar*), bebas click-blocking di Wayland, tersinkronisasi penuh dengan jendela utama, serta otomatis bersembunyi saat Gaming Mode M7 aktif.

---

## 1. Ringkasan Hasil Audit Read-Only

### A. Tauri v2, Capabilities & Multi-Window State
- **`src-tauri/tauri.conf.json`:** Saat ini hanya mendefinisikan 1 window `main` (`transparent: true`, `decorations: false`, `alwaysOnTop: true`, `skipTaskbar: true`).
- **`src-tauri/capabilities/default.json`:** Terikat khusus pada `"windows": ["main"]` dengan permission `core:default`, `opener:default`, `core:window:allow-start-dragging`, `allow-hide`, `allow-show`, `allow-is-visible`, `allow-set-focus`. Window `peek` wajib memiliki capability file terpisah (`peek.json`) dengan prinsip *least privilege*.
- **State Backend Terkelola (`src-tauri/src/lib.rs`):** Sudah memiliki `ConfigState`, `DbState`, `FocusState`, `PendingActionStore`, `MemoryExtractionState`, `SummarizationState`, `OllamaProcessManager`, `AmbientContextCache`, dan `ResourceGuardState` (M7).

### B. Vite Multi-Entry Readiness (`vite.config.ts` & `tsconfig.json`)
- `vite.config.ts` saat ini belum mendefinisikan `build.rollupOptions.input`, sehingga hanya mem-bundle `index.html`.
- Dengan menambahkan multi-entry (`main: "index.html"`, `peek: "peek.html"`), jendela `peek` hanya memuat `src/peek.ts` + `src/styles/tokens.css` + `src/styles/peek.css` (tanpa feed chat penuh, modal, renderer markdown kompleks, maupun stiker).

### C. Environment Hyprland & Monitor User
- **Versi Hyprland:** `Hyprland 0.57.2` (Hyprlang `0.6.8`, Aquamarine `0.16.0`).
- **Format Konfigurasi User:** Menggunakan **HyprLua** (`~/.config/hypr/hyprland.lua`) yang memuat `~/.config/hypr/modules/user.lua` paling akhir (file user khusus yang tidak pernah ditimpa Lucid).
- **Geometri Monitor (`hyprctl monitors -j`):**
  - `eDP-1`: `1920×1080` (`scale: 1`, `reserved: [0, 51, 0, 0]`)
  - `HDMI-A-1`: `1920×1080` (`scale: 1`, `reserved: [0, 90, 0, 90]`)
- **Lucid Timer (`qs ipc call timer status`):** Mengembalikan status teks (`idle` saat tidak berjalan, atau status aktif saat timer/Pomodoro berjalan), sehingga transisi selesai sesi timer dapat dipantau ringan di watcher yang sudah ada.

### D. Event Backend yang Sudah Ada untuk Pemicu Peek
- `claudia://proactive-message` (`proactive/mod.rs` & fallback timer internal di `actions/mod.rs`)
- `claudia://resource-guard-changed` (`resource_guard/mod.rs` — transisi masuk & keluar Gaming Mode M7)
- `claudia://stream-bubble` & `claudia://tool-status` (`commands/chat.rs`)
- `claudia://focus-changed` (`focus.rs`)

---

## 2. Desain Teknis — Window Sekunder `peek` & Anti Click-Blocking Wayland

### 2.1 Definisi Window `peek` (`src-tauri/tauri.conf.json` & `src-tauri/capabilities/peek.json`)
Tambahkan window kedua di `src-tauri/tauri.conf.json`:
```json
{
  "label": "peek",
  "title": "Claudia Peek",
  "url": "peek.html",
  "width": 68,
  "height": 68,
  "decorations": false,
  "transparent": true,
  "alwaysOnTop": true,
  "resizable": true,
  "skipTaskbar": true,
  "focus": false,
  "visible": false
}
```
> Window `peek` dimulai dalam keadaan `visible: false` lalu ditampilkan oleh Rust saat `setup` hanya jika `config.overlay.enabled == true`, `config.overlay.mode == "pill"`, dan Gaming Mode M7 sedang tidak aktif (mencegah flicker saat startup).

Tambahkan capability minimal baru **`src-tauri/capabilities/peek.json`**:
```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "peek-overlay",
  "description": "Least-privilege capability for the floating Peek companion window",
  "windows": ["peek"],
  "permissions": [
    "core:default",
    "core:window:allow-start-dragging",
    "core:window:allow-set-focus"
  ]
}
```

### 2.2 Strategi Anti Click-Blocking di Wayland + Hyprland
Di Wayland + WebKitGTK, CSS `pointer-events: none` **tidak** meneruskan klik mouse ke jendela desktop di belakangnya. Jika window `peek` dibuat permanen selebar `388px` hanya untuk menampung avatar `56×56px` di sisi kanan, maka area `320px` transparan di sebelah kirinya akan memblokir klik mouse pada aplikasi/desktop di belakangnya.

**Solusi yang Dipilih: Dynamic LogicalSize Resizing + Right-Bottom Anchor Atomic Repositioning (`hyprctl --batch`):**
1. **Ukuran Jendela Mengikuti State Secara Ketat:**
   - **Idle Pill:** `68 × 68 px` (avatar pill `56×56` + margin `6px` untuk ring glow M7 — **0 px dead-zone di sebelah kiri**).
   - **Peek Speech Bubble:** `388 × 148 px` (atau tinggi adaptif `112..210 px` mengikuti panjang pesan) — ekspansi ke arah kiri dari avatar.
   - **Quick Ask Bar (input):** `388 × 88 px` — input 1 baris `"Ask Claudia..."` tepat di sebelah kiri avatar.
   - **Quick Ask Reply / Loading:** `388 × 168 px` — menampilkan status mengetik/tool lalu ringkasan balasan Claudia + tombol `Reply`, `Open`, `×`.
2. **Ekspansi ke Kiri Tanpa Menggeser Avatar (Right-Bottom Anchor):**
   - Di Wayland, `xdg_toplevel` tidak mengizinkan klien memindahkan koordinat absolutnya sendiri via `set_position`. Jika hanya memanggil `set_size`, sudut kiri-atas tetap diam sehingga jendela melebar ke **kanan** (keluar layar).
   - Untuk menjaga sudut kanan-bawah tetap terkunci tepat pada pixelnya (termasuk jika user sebelumnya sempat men-drag avatar pill secara manual):
     - Sebelum transisi ukuran di Rust (`commands/overlay.rs` → `set_peek_geometry`), baca posisi & ukuran `Claudia Peek` saat ini dari `hyprctl clients -j` (atau gunakan fallback anchor pojok kanan bawah monitor aktif: `right = monitor_x + monitor_w - 16`, `bottom = monitor_y + monitor_h - reserved_bottom.max(16) - 16`).
     - Hitung `new_x = right_anchor - target_w` dan `new_y = bottom_anchor - target_h` (di-clamp aman dalam batas monitor).
     - Panggil `peek_win.set_size(LogicalSize::new(target_w, target_h))` dan eksekusi satu panggilan atomik:
       ```bash
       hyprctl --batch "dispatch resizewindowpixel exact <w> <h>,title:^Claudia Peek$; dispatch movewindowpixel exact <x> <y>,title:^Claudia Peek$"
       ```
     - Saat kembali ke **Idle Pill**, ukuran mengecil kembali ke `68×68` dan `new_x` bergeser kembali ke `right_anchor - 68`, langsung membebaskan 100% area klik di sebelah kiri avatar.
   - **Fallback Non-Hyprland / X11:** Jika `hyprctl` tidak tersedia, fallback ke `peek_win.set_size(...)` + `peek_win.set_position(...)` (bekerja normal di X11 dan aman/non-fatal di compositor lain).

### 2.3 Snippet Konfigurasi Hyprland `0.57.2` Siap Pakai

#### A. Untuk Konfigurasi HyprLua User (`~/.config/hypr/modules/user.lua`)
```lua
hl.window_rule({
    name             = "claudia-peek-overlay",
    match            = { class = "^(claudia|com\\.anzu\\.claudia)$", title = "^Claudia Peek$" },
    float            = true,
    pin              = true,
    no_initial_focus = true,
    border_size      = 0,
    decorate         = false,
    no_blur          = true,
    no_shadow        = true,
    no_anim          = true,
    rounding         = 0,
    move             = "monitor_w-window_w-16 monitor_h-window_h-16",
})
```

#### B. Alternatif Sintaks Native `hyprland.conf` (Hyprland `>= 0.53` / `0.57.2`)
```ini
windowrule {
    name = claudia-peek-overlay
    match:class = ^(claudia|com\.anzu\.claudia)$
    match:title = ^Claudia Peek$
    float = yes
    pin = yes
    no_initial_focus = yes
    border_size = 0
    no_blur = on
    no_shadow = on
    rounding = 0
    move = monitor_w-window_w-16 monitor_h-window_h-16
}
```
> Catatan: Window `Claudia` utama (`title = ^Claudia$`) tidak terkena rule ini karena pencocokan menarget `title = ^Claudia Peek$`.

---

## 3. Desain Teknis — 3 State Interaktif, Sinkronisasi & Event-Driven Peek

### 3.1 Desain Visual & Layout (`peek.html`, `src/peek.ts`, `src/styles/peek.css`)
- Memakai ulang variabel warna netral *dark frosted-glass* dari `src/styles/tokens.css` (plus variabel `--avatar-ring-color` / `--avatar-glow-color` dari `src/lib/theme-engine.ts`).
- Flex row (`flex-direction: row; justify-content: flex-end; align-items: flex-end; gap: 10px; padding: 6px;`):
  - **Kanan (tetap):** Tombol avatar bulat `56×56px` (`/avatar/claudia-<emotion>` → fallback `/avatar/claudia.jpg`), hairline border tipis + ring glow mood M7, atribut `data-tauri-drag-region` untuk drag manual (bedakan *click* vs *drag* lewat threshold perpindahan `> 4px` agar drag tidak membuka Quick Ask secara tidak sengaja).
  - **Kiri — Peek Speech Bubble:** Kapsul frosted-glass gelap (`border-radius: 16px`, border `var(--border-input)`), teks balasan singkat Claudia (maks ~3–4 baris dengan scroll ringan bila panjang), dan bar aksi ringkas berbahasa Inggris:
    - `Reply` → beralih ke **Quick Ask Bar** dan fokus ke input.
    - `Open` → memunculkan & memfokuskan jendela `main`, lalu menutup balon Peek.
    - `×` → langsung menutup balon kembali ke **Idle Pill** (atau menyembunyikan window jika `overlay.mode == "events_only"`).
    - **Auto-dismiss:** Timer ~10 detik (sesuai `config.overlay.auto_hide_bubble_secs`), otomatis dijeda saat `mouseenter` di area balon/avatar dan dilanjutkan saat `mouseleave`.
  - **Kiri — Quick Ask Bar:** Kapsul 1 baris dengan input placeholder `"Ask Claudia..."` + tombol kirim kecil (`Send` / `Enter`) + `Esc` untuk tutup cepat. Saat request berjalan, tampilkan status ringan (`"Claudia is typing..."` atau label `claudia://tool-status` seperti `"Reading clipboard..."` / `"Claudia is searching..."`).

### 3.2 Protokol Event & Sinkronisasi Antar-Window (`main` ↔ Backend ↔ `peek`)
1. **`claudia://peek-bubble` (Backend → `peek`):**
   ```ts
   export interface PeekBubbleEvent {
     session_id: string;
     text: string;
     emotion: string;
     trigger_kind: "proactive" | "timer_done" | "gaming_exit" | "quick_reply";
     auto_hide_secs: number;
   }
   ```
   - **Suppression saat `main` aktif:** Sebelum memunculkan balon proaktif/timer/gaming-exit di `peek`, Rust memeriksa `main_win.is_visible() && main_win.is_focused()`. Jika jendela utama sedang terbuka & terfokus, balon `peek` **tidak** dimunculkan agar tidak terjadi duplikasi spam.
2. **`claudia://emotion-changed` (Backend → `main` & `peek`):**
   - Dipancarkan saat balasan chat (`send_message`) atau pesan proaktif selesai, sehingga ring mood dan avatar `peek` langsung sinkron dengan `main` (0 beban LLM).
3. **`claudia://chat-synced` (Backend → `main`):**
   - Saat Quick Ask di `peek` memanggil command `send_message` (dengan flag opsional `source: Some("peek")`), pesan tetap masuk ke pipeline penuh (SQLite, memori, rolling summary, seluruh tool M5).
   - Setelah selesai, backend memancarkan `claudia://chat-synced` berisi `{ session_id, user_message, assistant_messages, emotion, pending_action, auto_executed_action }` agar feed jendela `main` langsung menampilkannya secara real-time.
   - Jika balasan Quick Ask menghasilkan `pending_action` yang butuh konfirmasi tombol `Allow/Deny`, balon Peek menampilkan ringkasan singkat + tombol `Open` untuk meninjau & mengonfirmasi aksi di jendela utama.
4. **Audio SFX (`src/lib/sfx.ts`):**
   - `peek.ts` memakai `ChatSfxController` yang membaca key `localStorage` yang sama (`claudia.sfx.muted`) sehingga menghormati status mute user (dan jika `main` sudah memutar SFX, hanya `peek` yang memutar chime saat `main` tidak terfokus).

### 3.3 Pemicu Event Otomatis Peek
1. **Proactive Check-In (`proactive/mod.rs`):** Ketika `dispatch_proactive_trigger` selesai dan `main` tidak terfokus, emit `claudia://peek-bubble` (dan jika `overlay.enabled`, tampilkan balon Peek alih-alih hanya `notify-send` pasif).
2. **Akhir Sesi Timer / Pomodoro:**
   - Fallback internal timer (`actions/mod.rs`) sudah memancarkan `claudia://proactive-message` → ikut memicu `claudia://peek-bubble` (`trigger_kind: "timer_done"`).
   - **Lucid Timer Watcher Ringan:** Di loop watcher yang sudah ada (`proactive/mod.rs`), pantau `qs ipc call timer status` **hanya** jika Claudia pernah mendeteksi/memulai timer Lucid aktif (flag boolean in-memory agar 0 overhead saat tidak ada timer!). Saat status berubah dari aktif → `idle`, pancarkan sapaan lokal ringan (`"Timer's up! Ready for a quick break?"` / bahasa Claudia) ke `claudia://peek-bubble` (0 kuota LLM!).
3. **Selesai Gaming Mode M7 (`resource_guard/mod.rs`):**
   - Catat `entered_at_ms` saat Smart Resource Guard masuk ke `active = true`.
   - Saat keluar (`active: true -> false`), pulihkan jendela `peek` terlebih dahulu; jika durasi sesi berat `>= 5 menit` (300 detik) dan `main` tidak terfokus, tampilkan satu balon sapaan lokal ringan (0 kuota LLM, mis. `"Seru mainnya? Aku udah balik standby nih kalau butuh apa-apa."`). Sesi pendek < 5 menit tidak memicu sapaan agar tidak mengganggu.

---

## 4. Konfigurasi, Toggle UI & Auto-Suppress Gaming Mode (M7)

### 4.1 Section `[overlay]` di `src-tauri/src/config.rs` (`#[serde(default)]`)
```toml
[overlay]
enabled = true
mode = "pill"              # "pill" (idle avatar selalu ada) | "events_only" (muncul hanya saat event/shortcut)
auto_hide_bubble_secs = 10
```
- Backward-compatible penuh dengan `config.toml` M0–M7.

### 4.2 State & IPC Overlay (`src-tauri/src/overlay.rs` & `src-tauri/src/commands/overlay.rs`)
- `OverlayState` (managed state di `lib.rs`): melacak `ui_state` (`"idle" | "bubble" | "quick_ask"`), `suppressed_by_guard: bool`, `last_emotion: String`, dan `last_anchor: Option<(i32, i32)>`.
- IPC Commands:
  - `get_overlay_state() -> Result<OverlayStateSnapshot, String>`
  - `set_overlay_enabled(enabled: bool, mode: Option<String>) -> Result<OverlayStateSnapshot, String>` (simpan ke `config.toml` dan langsung show/hide window `peek`)
  - `set_peek_ui_state(state: String, height_hint: Option<u32>) -> Result<(), String>` (menjalankan resize + atomic Hyprland right-bottom anchor repositioning)
  - `open_main_from_peek() -> Result<(), String>` (munculkan & fokuskan `main`, kembalikan `peek` ke state `idle`)
  - `toggle_peek_quick_ask() -> Result<(), String>` (bisa dipanggil dari shortcut/tray atau klik avatar)
- Sertakan `overlay_state` di `BootstrapAppStatePayload` (`commands/bootstrap.rs`).

### 4.3 Integrasi Auto-Suppress Gaming Mode (M7)
- Di `resource_guard::apply_guard_transition_effects`:
  - Saat `snapshot.active == true` (masuk Gaming Mode / Fullscreen): panggil `overlay::set_suppressed_by_guard(app, true)` → langsung `peek_win.hide()` (tidak ada overlay mengambang di atas game/fullscreen).
  - Saat `snapshot.active == false` (keluar Gaming Mode): panggil `overlay::set_suppressed_by_guard(app, false)` → jika `config.overlay.enabled && config.overlay.mode == "pill"`, tampilkan kembali `peek_win` di state `idle` (dan tampilkan sapaan ringan bila sesi berat `>= 5 menit`).
- **Header Jendela Utama (`src/components/header.ts`):** Tambah tombol toggle ringkas **Peek Mode** (ikon pip/overlay 44×44px, tooltip: `"Peek Companion: On (click to hide)"` / `"Peek Companion: Off (click to show)"`), dan tambahkan menu **Toggle Peek Companion** di System Tray (`src-tauri/src/tray.rs`).

---

## 5. Rencana File yang Akan Dibuat / Diubah (Saat Eksekusi)

### Backend (`src-tauri/`)
- **Baru:** `src-tauri/capabilities/peek.json` — capability minimal khusus window `peek`.
- **Baru:** `src-tauri/src/overlay.rs` — state machine `OverlayState`, kalkulasi anchor kanan-bawah & dimensi per state, fungsi `apply_peek_visibility`, `reposition_peek_window` (`hyprctl --batch` + fallback), dan unit tests.
- **Baru:** `src-tauri/src/commands/overlay.rs` — IPC commands `get_overlay_state`, `set_overlay_enabled`, `set_peek_ui_state`, `open_main_from_peek`, `toggle_peek_quick_ask`.
- **Ubah:** `src-tauri/tauri.conf.json` — deklarasi window sekunder `peek`.
- **Ubah:** `src-tauri/src/config.rs` — tambah `OverlayConfig` (`enabled`, `mode`, `auto_hide_bubble_secs`) + unit test backward compatibility.
- **Ubah:** `src-tauri/src/resource_guard/mod.rs` — catat durasi sesi aktif, auto-hide/restore `peek` saat transisi Gaming Mode, dan emit sapaan ringan pasca-sesi `>= 5 menit`.
- **Ubah:** `src-tauri/src/proactive/mod.rs` — emit `claudia://peek-bubble` saat proactive check-in (bila `main` tidak fokus) & pantau akhir timer Lucid bila pernah aktif.
- **Ubah:** `src-tauri/src/commands/chat.rs` — parameter opsional `source: Option<String>`, emit `claudia://emotion-changed` dan `claudia://chat-synced` agar `main` & `peek` selalu sinkron.
- **Ubah:** `src-tauri/src/commands/bootstrap.rs`, `commands/mod.rs`, `tray.rs`, `lib.rs` — registrasi `OverlayState`, commands overlay, startup visibility `peek`, dan menu tray.

### Frontend (`/` & `src/`)
- **Baru:** `peek.html` — HTML entry point ringan khusus window `peek`.
- **Baru:** `src/peek.ts` — logika 3 state (Idle Pill, Peek Speech Bubble dengan pause-on-hover auto-dismiss, Quick Ask Bar), sinkronisasi emotion/SFX, dan click-vs-drag guard.
- **Baru:** `src/styles/peek.css` — styling *dark frosted-glass* kapsul Lucid khusus `peek` (ring mood M7, animasi ekspansi ke kiri ringan).
- **Ubah:** `vite.config.ts` — konfigurasi multi-entry Rollup (`index.html` + `peek.html`).
- **Ubah:** `src/lib/ipc.ts` — tipe `OverlayConfig`, `OverlayStateSnapshot`, `PeekBubbleEvent`, `ChatSyncedEvent`, dan wrapper invoke overlay.
- **Ubah:** `src/components/header.ts` & `src/main.ts` — tombol toggle **Peek Mode** di header + listener `claudia://chat-synced` & `claudia://overlay-changed`.

---

## 6. Checklist Verifikasi M8

### A. Gerbang Compile & Automated Tests (Wajib Lulus)
1. `npx tsc --noEmit`
2. `npm run build` — pastikan `dist/index.html` dan `dist/peek.html` beserta bundle JS/CSS masing-masing ter-generate bersih tanpa memuat chat feed ke bundle `peek`.
3. `cargo check --manifest-path src-tauri/Cargo.toml` — 0 error, 0 warning.
4. `cargo test --manifest-path src-tauri/Cargo.toml` — mencakup unit test baru:
   - **Overlay Config Backward Compatibility (`config::tests`):** TOML lama tanpa `[overlay]` ter-load dengan `enabled = true`, `mode = "pill"`, `auto_hide_bubble_secs = 10`.
   - **Overlay Geometry & Right-Anchor Math (`overlay::tests`):** Perhitungan `new_x = right_anchor - target_w` dan clamping batas monitor saat ekspansi `68 -> 388` dan collapse `388 -> 68`.
   - **Suppression Logic (`overlay::tests`):** Visibilitas `peek` bernilai `false` saat `suppressed_by_guard == true` atau `enabled == false`, dan hanya memunculkan balon event saat `main` tidak terfokus.
   - **Post-Gaming Greeting Threshold:** Transisi keluar Gaming Mode hanya memicu sapaan jika durasi sesi >= 5 menit.

### B. Panduan Uji Live di Hyprland
1. **Pasang Rule HyprLua:** Tambahkan snippet `hl.window_rule` ke `~/.config/hypr/modules/user.lua` lalu reload Hyprland (`hyprctl reload`).
2. **Uji Posisi & Anti Click-Blocking:** Jalankan `npm run tauri dev` → pastikan pill avatar Claudia muncul di pojok kanan bawah (`68×68`), dan klik area desktop/aplikasi tepat di sebelah kiri avatar (`~20px` ke kiri) untuk memastikan klik **tidak terhalang**.
3. **Uji Drag & Quick Ask:**
   - Klik avatar → Quick Ask Bar mengembang **ke kiri** tanpa menggeser avatar ke kanan.
   - Ketik pertanyaan singkat (mis. `"jam berapa"` atau `"cek status timer"`) → tekan `Enter` → balasan muncul di balon Peek, lalu buka jendela utama Claudia untuk memastikan pesan tersinkronisasi di feed SQLite.
4. **Uji Peek Speech Bubble & Auto-Dismiss:**
   - Minimize/unfocus jendela utama lalu picu proactive test (`trigger_proactive_test`) → balon Peek muncul ke kiri, tahan kursor di atas balon > 10 detik (tidak hilang), geser kursor keluar → otomatis menutup kembali ke Idle Pill setelah ~10 detik.
   - Uji tombol `Reply`, `Open`, dan `×`.
5. **Uji Toggle Peek & Auto-Suppress Gaming Mode:**
   - Klik tombol **Peek Mode** di header jendela utama → pill langsung sembunyi/muncul.
   - Aktifkan **Gaming Mode** di header (atau buka aplikasi berat/fullscreen > 10 detik) → pill `peek` otomatis menghilang; matikan Gaming Mode → pill otomatis kembali muncul.
