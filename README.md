# Claudia

Pendamping desktop Linux (*frosted glass*) berbasis **Tauri v2 + Rust + Vanilla TypeScript + Vite** dengan gaya percakapan ala LINE, konteks desktop Linux read-only, proactive companion, memori jangka panjang lokal, stiker ekspresif, dan multi-provider LLM.

> **Status:** Pengembangan aktif (Milestone M0–M4 selesai; M5 dalam tahap berikutnya).

![Claudia Preview](docs/assets/claudia-preview.png)

---

## Fitur Utama Saat Ini (M0–M4)

- **Overlay & System Tray (M0):** Jendela frameless transparan dengan integrasi System Tray (`Show / Hide Claudia`, `Toggle Focus Mode`, `Quit`) dan *close-to-tray*.
- **Chat Engine & Persona (M1):** Mesin chat *provider-agnostic* (default Gemini API Free Tier), riwayat persisten di SQLite (`~/.local/share/claudia/claudia.db`), multi-bubble ala LINE, *quote-reply*, serta rendering markdown/kode aman.
- **Konteks Linux Read-Only & Multimodal (M2):** Pembacaan status media MPRIS (`playerctl`), jendela aktif Hyprland (`hyprctl` dengan filter privasi kata kunci sensitif), statistik RAM/suhu (`/proc/meminfo` & `sensors`), lampiran clipboard opt-in (`wl-paste`), dan screenshot area/layar (`slurp` + `grim`).
- **Proactive Watcher, Focus Mode & Aksi Lokal (M3):** Evaluasi lokal hemat kuota (suhu/RAM tinggi, pengingat begadang, sapaan ringan), Mode Fokus dengan timer opsional, serta eksekusi aksi lokal aman (*open URL*, *media control*, *clipboard*, *focus mode*, *timer*, *create note*, *launch allowlisted app*) dengan konfirmasi eksplisit (**Izinkan** / **Selalu Izinkan** / **Tolak**).
- **Memori, Stiker & Multi-Provider (M4):** Long-Term Memory di SQLite (`memories` + ekstraksi berkala & modal kelola memori), stiker chibi ekspresif, serta switcher UI antara **Gemini** dan **OpenAI-Compatible / Ollama** lokal.

---

## Menjalankan Secara Live (Development)

Pastikan dependensi sistem Tauri v2 & utilitas Linux Wayland (`playerctl`, `hyprctl`, `wl-clipboard`, `grim`, `slurp`, `libnotify`, `lm_sensors`) sudah terpasang.

```bash
npm install
npm run tauri dev
```

Jika environment Wayland/GPU tertentu mengalami kendala DMA-BUF pada WebKitGTK:

```bash
npm run dev:linux
```

---

## Konfigurasi Lokal (Di Luar Repositori)

- **Konfigurasi:** `~/.config/claudia/config.toml` (auto-create saat startup)
- **Profil Persona:** `~/.config/claudia/profile.toml` (nama panggilan, bio, gaya bicara)
- **API Key / Secrets:** `~/.config/claudia/secrets.toml` (permission `0600`, atau via env `CLAUDIA_GEMINI_API_KEY` / `CLAUDIA_OPENAI_API_KEY`)
- **Database & Catatan:** `~/.local/share/claudia/claudia.db` dan `~/.local/share/claudia/notes/`

---

## Verifikasi Kode

```bash
npx tsc --noEmit
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```
