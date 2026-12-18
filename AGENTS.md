# AGENTS.md — Claudia Project Guidelines

Dokumen ini adalah panduan kerja resmi untuk seluruh pengembangan proyek desktop Linux **Claudia** (`com.anzu.claudia`). Setiap kontributor dan agent wajib mematuhi aturan arsitektur, desain, keamanan, dan workflow di bawah ini.

---

## 1. Gambaran Proyek & Arsitektur

- **Nama Aplikasi:** Claudia (`com.anzu.claudia`)
- **Stack:** Tauri v2 + Rust (backend) + Vanilla TypeScript + Vite (frontend)
- **Target Utama:** Linux Desktop (Wayland-first, tetap kompatibel dengan X11)
- **Provider AI:** Claudia mendukung Ollama untuk inferensi lokal dan Google Gemini API untuk inferensi jarak jauh. Pengguna memilih provider dan model di Settings. Claudia tidak berpindah provider atau model secara otomatis.
- **Mode Pengembangan:** Dijalankan **live** selama pengembangan (`npm run dev:linux` / `tauri dev`). **Tidak ada packaging distro** (`.deb`, `.rpm`, AppImage, Flatpak, AUR) dalam workflow pengembangan saat ini.
- **Prinsip Arsitektur:**
  - **Rust backend tipis & modular:** Fokus pada integrasi OS (window, tray, config, SQLite, system context, IPC commands), dipisah per domain di `src-tauri/src/` (`config.rs`, `tray.rs`, `commands/`, dst.).
  - **Frontend Vanilla TypeScript modular:** Tanpa framework berat; UI disusun dari modul komponen terpisah di `src/components/`, styling berbasis CSS tokens di `src/styles/`, dan wrapper IPC terpusat di `src/lib/ipc.ts`.
  - **Kontrak IPC eksplisit:** Semua panggilan `invoke` frontend harus melewati `src/lib/ipc.ts` dengan tipe TypeScript yang sinkron dengan struct/command Rust (`serde`).

---

## 2. Milestone M0–M15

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
- **M12 — Gemini Streaming & Generation Cancellation.** Streaming SSE multi-bubble untuk Gemini (`:streamGenerateContent?alt=sse`, filter `thought: true`), pembatalan generasi kooperatif lintas provider (`cancel_chat_generation`), dan tombol **Stop** di main composer serta Quick Ask Peek.

- **M13 — Intelligence & Inference Reliability.** Pengendalian inferensi Ollama sesuai kapasitas perangkat, pemilihan model manual, anggaran konteks, cakupan ringkasan, recall SQLite, dan keandalan tool. [Rencana dan hasil M13](docs/m13-intelligence-reliability-plan.md) mencatat pekerjaan yang sudah selesai dan keterbatasan hasil uji.

- **[M14 — Intelligent Investigation](docs/m14-intelligent-investigation-plan.md) (selesai).** Di chat utama, `/investigate` dapat mengusulkan satu pembacaan status Lucid atau pencarian web publik. **Allow once** mengizinkan satu pemeriksaan. Hasil baru dikirim ke model pilihan pengguna jika pengguna memilih **Analyze**. Investigasi tidak menjalankan aksi tulis.
- **[M15 — Teach Me Once](docs/m15-teach-me-once-plan.md) (selesai, termasuk perluasan empat langkah).** `/teach` menyusun 1–4 langkah tetap dan berurutan dari peluncuran aplikasi, Focus Mode, timer atau Pomodoro. **Save skill** menyimpan rutinitas lokal tanpa eksekusi. `/skills` dan `/run` tetap berfungsi offline tanpa inferensi.
  - Cocokkan aplikasi secara persis dengan entri desktop lokal. Periksa ulang peluncur dan izin sebelum eksekusi. Setiap kali menjalankan rutinitas, minta **Open once** untuk setiap aplikasi, lalu **Run once** untuk seluruh rutinitas. Perpindahan workspace Hyprland tetap ditunda.

Gunakan [rencana milestone](docs/) untuk scope tiap tahap dan [checklist M0–M15](docs/testing-checklist.md) untuk pengujian ulang.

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
- **Privasi lintas provider:** Riwayat, memori, dan ringkasan dikelola di SQLite lokal. Saat pengguna memilih Gemini, kirim hanya data yang diperlukan untuk permintaan yang diminta, sesuai pengaturan konteks dan persetujuan untuk sumber seperti clipboard dan screenshot. Jangan mengalihkan prompt, lampiran, atau hasil tool dari Ollama ke Gemini secara otomatis.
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

---

## 6. Efficient Intelligence over Maximum Intelligence

Batas berikut wajib untuk desain dan perubahan AI Claudia. Prioritaskan laptop yang tetap dingin dan responsif selama penggunaan sehari-hari.

- **Ollama lokal:** Targetkan sekitar 2 GB VRAM untuk AI. Sisakan ruang untuk Hyprland dan aplikasi lain serta jangan sengaja memenuhi VRAM 4 GB. Gunakan konteks 4.096 token (4K) sebagai default dan satu slot inferensi lokal. Untuk mempertimbangkan konteks yang lebih besar, buktikan manfaatnya pada tugas pengguna dan ukur penggunaan model, total VRAM perangkat, serta suhu.
- **Google Gemini API:** Gunakan batas konteks dan kemampuan model API yang dipilih pengguna. Anggaran VRAM, pemeriksaan termal GPU, batas 4K, dan slot inferensi Ollama mengatur penggunaan perangkat lokal. Untuk Gemini, kelola ukuran prompt, jumlah panggilan, latensi, biaya, dan kuota API sesuai kebutuhan tugas. Aturan giliran chat bersama tetap berlaku.
- **Pemicu inferensi:** Jalankan inferensi saat pengguna memintanya. Saat idle, jangan mulai inferensi latar melalui provider mana pun. Peringkasan dan ekstraksi memori berjalan atas permintaan. Notifikasi proaktif memakai template lokal.
- **Pemilihan model:** Pengguna memilih provider dan model secara manual. Terima keterbatasan wajar Qwen 2.5 3B untuk tugas lokal.
- **Syarat perubahan:** Setiap peningkatan harus menunjukkan manfaat nyata bagi pengguna dan sepadan dengan biaya VRAM, suhu, latensi, dan jumlah panggilan model. Hindari optimasi, kompleksitas, dan panggilan model tambahan yang tidak memenuhi syarat itu. Akurasi yang sudah cukup untuk tugas pengguna tidak perlu dikejar lebih jauh.
