# AGENTS.md — Claudia Project Guidelines

Dokumen ini adalah panduan kerja resmi untuk seluruh pengembangan proyek desktop Linux **Claudia** (`com.anzu.claudia`). Setiap kontributor dan agent wajib mematuhi aturan arsitektur, desain, keamanan, dan workflow di bawah ini.

---

## 1. Gambaran Proyek & Arsitektur

- **Nama Aplikasi:** Claudia (`com.anzu.claudia`)
- **Stack:** Tauri v2 + Rust (backend) + Vanilla TypeScript + Vite (frontend)
- **Target Utama:** Linux Desktop (Wayland-first, tetap kompatibel dengan X11)
- **Mode Pengembangan:** Dijalankan **live** selama pengembangan (`npm run dev:linux` / `tauri dev`). **Tidak ada packaging distro** (`.deb`, `.rpm`, AppImage, Flatpak, AUR) dalam workflow pengembangan saat ini.
- **Prinsip Arsitektur:**
  - **Rust backend tipis & modular:** Fokus pada integrasi OS (window, tray, config, SQLite, system context, IPC commands), dipisah per domain di `src-tauri/src/` (`config.rs`, `tray.rs`, `commands/`, dst.).
  - **Frontend Vanilla TypeScript modular:** Tanpa framework berat; UI disusun dari modul komponen terpisah di `src/components/`, styling berbasis CSS tokens di `src/styles/`, dan wrapper IPC terpusat di `src/lib/ipc.ts`.
  - **Kontrak IPC eksplisit:** Semua panggilan `invoke` frontend harus melewati `src/lib/ipc.ts` dengan tipe TypeScript yang sinkron dengan struct/command Rust (`serde`).

---

## 2. Milestone M0–M11

- **M0 — Foundation.** Overlay, system tray, close-to-tray, dan konfigurasi lokal.
- **M1 — Chat Engine.** Persona, Gemini, riwayat SQLite, quote reply, dan multi-bubble.
- **M2 — Linux System Context & Multimodal.** Konteks desktop read-only, privasi, opt-in clipboard, dan screenshot.
- **M3 — Proactive Actions.** Proactive watcher, Focus Mode, serta validasi dan konfirmasi aksi lokal.
- **M4 — Memory, Stickers & Providers.** Memori jangka panjang, stiker, dan pemilihan Gemini atau OpenAI-compatible/Ollama.
- **M4.5 — Performance.** Cache konteks, koneksi bersama, SQLite batch writes, dan penjadwalan Ollama saat idle.
- **M5 — Desktop Tools.** Lucid Timer/Pomodoro, pembacaan clipboard atas permintaan, dan web search.
- **M6 — Memory Control.** Memory Inspector, rolling summary, dan pencarian riwayat.
- **M6.5 — Dynamic App Launcher.** Indeks XDG untuk aplikasi dan PWA yang terpasang.
- **M7 — Resource Guard.** Penjagaan beban sistem dan tint ambient.
- **M8 — Floating Peek.** Overlay pendamping, Quick Ask, dan sinkronisasi chat.
- **M9 — Live Desktop Integration.** Status dan kontrol langsung Lucid serta media dari chat dan Peek.
- **M10 — Smart Memory.** Ranking berbasis FTS5, konsolidasi fakta, dan batas konteks memori. System prompt persona tetap statis.
- **M11 — YouTube Downloads & Native Lifecycle.** Pengunduhan MP4 YouTube terverifikasi (`yt-dlp` + `ffprobe` hingga 4K dengan pembatalan & panel Downloads) serta `close_app` tervalidasi pada jendela native Hyprland yang diluncurkan Claudia.

Gunakan [rencana milestone](docs/) untuk scope historis dan [checklist M0–M11](docs/testing-checklist.md) untuk verifikasi saat ini.

---

## 3. Aturan Desain UI (Tema Claudia / Dia Viekone)

- **Gaya Visual:** Ambang, *dark frosted glass minimalist* — jendela mengambang yang bersih, tenang, elegan, dan tidak mengganggu alur kerja desktop.
- **Palet Warna Inti:**
  - Latar utama: gelap semi-transparan dengan efek kaca buram (`backdrop-filter: blur(...)`) dan border tipis bercahaya lembut.
  - Teks utama: putih-perak (`#eef3fb`), dengan teks sekunder beropasitas lembut.
  - Aksen primer: *ice-blue* (`#7cc4fa`) — indikator aktif, sorotan fokus, elemen interaktif utama.
  - Aksen sekunder: *soft-gold* (`#e8c56e`) — detail karakter, badge ekspresi, aksen halus.
- **Tipografi & Tata Letak:**
  - Tipografi sans-serif sistem yang bersih, hierarki jelas, spasi lega namun tetap kompak untuk jendela overlay `420×640`.
  - Komponen modular dan terisolasi per tanggung jawab (`header`, `sprite-stage`, `chat-feed`, `composer`).
  - Wajib mendukung *graceful fallback* untuk aset visual (misalnya sprite karakter belum tersedia tidak boleh merusak tampilan atau menggagalkan build).
- **Batasan Visual & Performa:**
  - Dilarang menambahkan dekorasi UI generik berlebihan (gradient neon mencolok, shadow berat bertumpuk, dashboard clutter).
  - Hindari animasi berat GPU (blur beranimasi, partikel, filter kompleks berulang) demi efisiensi baterai dan stabilitas WebKitGTK di Linux Wayland.

---

## 4. Aturan Keamanan & Kualitas Kode

- **Rahasia & API Key:**
  - **Dilarang keras** menaruh API key, token, atau kredensial apa pun secara hardcoded di dalam repositori (kode, config contoh, atau log).
  - File konfigurasi lokal pengguna berada di `~/.config/claudia/config.toml` (di luar repo); kredensial di `~/.config/claudia/secrets.toml` (izin `0600`) atau variabel lingkungan.
- **Prinsip Least Privilege (Tauri v2):**
  - Hanya deklarasikan permission yang benar-benar diperlukan pada `src-tauri/capabilities/*.json`.
  - Aksi sistem write memerlukan konfirmasi eksplisit atau izin yang disimpan pengguna untuk tipe aksi tersebut. Clipboard tetap memiliki persetujuan tersendiri.
- **Standar Kode:**
  - TypeScript wajib memenuhi `strict: true` tanpa `any` yang tidak perlu.
  - Rust wajib bersih dari warning yang tidak beralasan, menghindari `.unwrap()` pada path runtime yang bisa gagal (gunakan `Result` dan error message yang jelas).
- **Gerbang Verifikasi Wajib:** Setiap perubahan kode harus lulus seluruh pemeriksaan berikut sebelum dianggap selesai:
  1. `npx tsc --noEmit`
  2. `npm test`
  3. `npm run build`
  4. `cargo check --manifest-path src-tauri/Cargo.toml`
  5. `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`
  6. `cargo test --manifest-path src-tauri/Cargo.toml`
  7. `git diff --check`

---

## 5. Aturan Workflow & Scope Milestone

- **Dokumen Rencana per Milestone:** Setiap milestone memiliki dokumen perencanaan tersendiri di `docs/m<n>-<nama>-plan.md` (contoh: `docs/m0-foundation-plan.md`).
- **Disiplin Scope:**
  - Eksekusi kode **hanya boleh** dilakukan setelah dokumen rencana milestone terkait selesai direview/disetujui.
  - Setiap implementasi hanya boleh menyentuh item yang termasuk dalam scope milestone aktif. Jangan menambahkan fitur milestone berikutnya lebih awal (*no scope creep*).
- **Verifikasi Sebelum Selesai:** Setiap milestone baru dianggap selesai jika semua item dalam daftar verifikasi pada dokumen rencananya telah dipenuhi dan dilaporkan dengan jelas.
