# Claudia — Manual Feature Testing Checklist (M0–M11)

Gunakan daftar ini untuk menguji seluruh fitur **Claudia** secara mandiri setelah build atau saat menjalankan mode live development.

---

## 0. Persiapan & Automated Checks

Jalankan dari root proyek (`/home/anzu/Documents/Coding Project/claudia`):

- [ ] `npx tsc --noEmit` — bebas error TypeScript.
- [ ] `npm run build` — bundle Vite sukses (`dist/`).
- [ ] `cargo check --manifest-path src-tauri/Cargo.toml` — bebas warning & error.
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml` — seluruh tes lulus.
- [ ] `git diff --check` — cek whitespace.
- [ ] Jalankan aplikasi live: `npm run tauri dev` (atau `npm run dev:linux`).

---

## 1. Window, System Tray & Konfigurasi (M0)

- [ ] **Window Start Mode:** Jendela pertama kali muncul sebagai jendela floating yang bersih (bukan fullscreen paksa) dengan efek frosted-glass netral gelap.
- [ ] **Drag Region:** Geser jendela dengan men-drag area header atau profil sidebar kiri.
- [ ] **Minimize & Close-to-Tray:** Klik tombol minimize (`-`) di pojok kanan atas atau tombol close window → jendela bersembunyi ke System Tray tanpa mematikan aplikasi.
- [ ] **Tray Menu:** Klik kanan ikon tray Claudia → uji **Show / Hide Claudia**, **Toggle Focus Mode**, dan **Quit**.
- [ ] **File Konfigurasi Lokal:** Pastikan `~/.config/claudia/config.toml`, `~/.config/claudia/profile.toml`, dan `~/.local/share/claudia/claudia.db` dibuat saat startup. Setelah menyimpan API key, cek `~/.config/claudia/secrets.toml` berizin `0600`.

---

## 2. Core Chat, Persona, Multi-Bubble & Audio SFX (M1 / M4.5)

- [ ] **API Key Setup:** Buka **Settings → Gemini API key** → masukkan Gemini API Key → simpan → pastikan dot peringatan kuning hilang dan key tidak pernah tampil utuh (hanya masked preview).
- [ ] **Welcome Greeting & Persona:** Sesi kosong menampilkan sambutan natural sesuai jam lokal dan panggilan (`Anzu`), tanpa frasa klise asisten CS.
- [ ] **Multi-Bubble & Typing Delay:** Kirim `"hi"` atau obrolan santai → bubble ke-1 muncul langsung, lalu indikator *"Claudia is typing..."* muncul sejenak sebelum bubble ke-2/3 tampil berurutan dengan auto-scroll ke bawah.
- [ ] **Web Audio SFX & Mute Toggle:** Setiap bubble Claudia memicu bunyi chime lembut dengan pitch dinamis sesuai urutan & emosi. Gunakan **Settings → Notification sound** untuk mute/unmute (status tersimpan di `localStorage` setelah restart).
- [ ] **Quote-Reply:** Hover/klik **Reply** pada salah satu bubble → bar preview kutipan muncul di atas composer → kirim balasan → bubble baru menampilkan kutipan ringkas. Batal reply dengan klik `×`.
- [ ] **Code Rendering & Keyboard:** Minta contoh kode (mis. Python/Rust) → inline code dan code block ter-render rapi dan aman. Uji `Enter` untuk kirim dan `Shift+Enter` untuk baris baru.
- [ ] **New Chat:** Pilih **New Chat** dari menu header → sesi baru bersih terbuat dan tersimpan di SQLite.

---

## 3. Konteks Sistem Linux & Multimodal Screenshot (M2)

- [ ] **Sidebar Context Cards:**
  - Putar lagu/video di browser atau pemutar media (`playerctl`) → kartu **Now playing** di sidebar menampilkan judul & artis/channel.
  - Buka jendela lain lalu kembali ke Claudia → kartu **App** menampilkan aplikasi terakhir sebelum Claudia (bukan `claudia` sendiri), disertai **RAM %** (progress bar) dan **Temp (°C)**.
  - Uji tombol **Refresh** di bagian *Current context* dan klik label *Current context* untuk toggle On/Off.
- [ ] **Privacy Window Filter:** Buka tab/jendela mengandung kata sensitif (mis. `incognito`, `keepass`, `vault`) → status App harus ter-redact (`[private]`).
- [ ] **Clipboard Attachment (Manual):** Copy teks error/kode → pilih **Clipboard** dari menu lampiran → chip preview muncul → kirim pesan dan pastikan Claudia membacanya.
- [ ] **Screenshot Multimodal:** Klik ikon **Camera / Screenshot** di kotak input → pilih area dengan `slurp` → jendela Claudia sempat tersembunyi lalu muncul kembali dengan thumbnail preview.
  - Uji tekan `Esc` saat `slurp` → batal dengan aman tanpa error fatal.
  - Kirim screenshot bersama pertanyaan singkat → pastikan model multimodal membacanya.

---

## 4. Proactive Watcher, Focus Mode & Konfirmasi Aksi (M3)

- [ ] **Focus Mode:**
  - Klik ikon bulan di header → badge timer `25m` muncul (mode fokus 25 menit).
  - `Shift+Click` ikon bulan → aktif indefinite tanpa timer.
  - Klik lagi untuk mematikan Focus Mode.
- [ ] **Action Confirmation Card & `Always Allow`:**
  - Kirim `"next lagu"` → kartu **Media Control — Next Track** muncul dengan tombol **Allow**, **Always Allow**, dan **Deny**.
  - Uji **Deny** → status kartu berubah *Denied* dan lagu tidak berpindah.
  - Ulangi lalu klik **Allow** → lagu berpindah 1x.
  - Uji **Always Allow** → permintaan berikutnya untuk tipe aksi yang sama langsung berjalan otomatis (*auto-executed notice*).
- [ ] **Multi-Repeat Media & Create Note / Open URL:**
  - Kirim `"skip 2 lagu"` → lagu berpindah 2 kali.
  - Kirim `"buka https://example.com"` → konfirmasi **Open URL** membuka browser.
  - Kirim `"buat catatan ide-m7.md isi daftar tes"` → konfirmasi **Create Note** menyimpan file Markdown ke `~/.local/share/claudia/notes/`.

---

## 5. Multi-Provider, Ollama Lifecycle & Stiker Chibi (M4 / M4.5)

- [ ] **Provider Switcher & Dynamic Model List:**
  - Klik tombol `Model: ...` di pojok kiri bawah sidebar.
  - Pindah ke **OpenAI-Compatible / Ollama** → pastikan daftar model lokal (`ollama`) terbaca dari sistem (tanpa perlu mengetik manual).
  - Simpan → `ollama serve` otomatis menyala (jika belum berjalan) dengan env hemat VRAM (`OLLAMA_FLASH_ATTENTION=1`, `OLLAMA_KV_CACHE_TYPE=q8_0`, `OLLAMA_CONTEXT_LENGTH=4096`).
- [ ] **Streaming Bubble Ollama:** Kirim chat memakai model Ollama lokal → pastikan bubble tampil progresif. Putuskan stream pada provider uji sebelum penanda akhir, lalu pastikan UI kembali siap untuk pesan berikutnya.
- [ ] **Pindah Kembali ke Gemini & Auto-Unload:** Switch kembali ke **Gemini** → pastikan proses `ollama serve` yang di-spawn Claudia otomatis berhenti dan VRAM dilepas (cek `nvidia-smi` / `ollama ps`).
- [ ] **Chibi Stickers:** Ajak ngobrol santai/emosional atau minta semangat → saat Claudia memilih stiker (`cheer`, `smug`, `shy`, `sleepy`, `thinking`, `pat`), kartu stiker SVG chibi tampil rapi di bawah bubble.

---

## 6. Desktop Tools M5 (Lucid Timer/Pomodoro, On-Demand Clipboard & Web Search)

- [ ] **Lucid Timer / Pomodoro (`qs ipc`):**
  - Pastikan Quickshell/Lucid aktif, lalu minta `"pasang timer 5 menit belajar"` atau `"mulai pomodoro"` / `"cek status timer"`.
  - Pastikan indikator status *"Setting Lucid timer..."* muncul saat eksekusi dan `"status"` melaporkan kondisi timer di balasan Turn 2.
  - Uji saat `qs` tidak berjalan → Claudia memberi fallback timer internal + notifikasi desktop (`notify-send`).
- [ ] **On-Demand `read_clipboard`:** Copy sebuah teks/error baru tanpa menekan tombol clipboard, lalu ketik `"tolong baca error yang baru aku copy"` → indikator *"Reading clipboard..."* muncul lalu Claudia membahas isi clipboard tersebut.
- [ ] **Lightweight `web_search`:** Tanyakan berita/rilis terbaru yang tidak ada di knowledge statis (mis. `"cari info rilis terbaru Tauri v2"`) → indikator *"Claudia is searching..."* muncul lalu Claudia merangkum hasil pencarian DuckDuckGo.

---

## 7. Memory Inspector, Rolling Summary & Chat Search (M6)

- [ ] **Memory Inspector & Editor:** Pilih **Memory Inspector** dari menu header atau sidebar.
  - Tambah fakta baru manual (kategori `preference`/`project`/`habit`/`personal`) → klik **Add** → muncul di daftar.
  - Klik **Edit** pada salah satu memori → ubah teks/importance → simpan.
  - Klik **Extract Now** → mengekstrak fakta baru dari percakapan terakhir.
  - Klik **Clean Duplicates** → menghapus duplikat yang mirip.
  - Filter memori lewat kolom pencarian di dalam modal, dan uji hapus memori (`×`).
- [ ] **Rolling Auto-Summarization:**
  - Di dalam Memory Modal, periksa kartu **Rolling Session Summary**.
  - Setelah percakapan panjang melampaui jendela aktif (> 24 + 18 pesan), ringkasan otomatis muncul di kartu ini dan tetap disuntikkan ke konteks chat. Uji tombol **Reset Summary**.
- [ ] **Chat History Search (`Ctrl+F`):**
  - Tekan `Ctrl+F` atau klik ikon kaca pembesar di header.
  - Ketik kata kunci dari chat lama → daftar snippet + timestamp muncul → klik salah satu hasil → feed chat otomatis memuat & menyorot (*highlight*) bubble target.

---

## 8. Dynamic XDG App Launcher (M6.5)

- [ ] **Aplikasi Desktop Sistem:** Minta `"buka kitty"` atau `"buka vscode"` → kartu konfirmasi menampilkan `"Launch kitty (kitty.desktop)"` / `"Launch Visual Studio Code (code.desktop)"` → klik **Allow once** → Claudia mengirim permintaan buka lewat GIO.
- [ ] **PWA Terpasang:** Minta `"buka youtube"` → kartu konfirmasi menampilkan `"Launch YouTube (chrome-...desktop)"` → klik **Allow** → PWA YouTube terbuka.
- [ ] **Situs Web Non-App:** Minta buka `https://github.com` sebagai tautan → setujui kartu `open_url` → situs terbuka lewat `xdg-open`.
- [ ] **Blocked Apps Guard:** Uji konfigurasi `blocked_apps` (default: `gparted`, `timeshift`, `passwd`, `pkexec`) — permintaan untuk membuka aplikasi terblokir harus ditolak.

- [ ] **Tutup jendela terverifikasi.** Di sesi Hyprland uji, buka satu jendela native dari Claudia lalu minta menutupnya. Kartu hanya menyediakan izin sekali. Setelah disetujui, status menunjukkan permintaan dikirim. Periksa dialog simpan bila aplikasi memiliki perubahan.
- [ ] **Sesi yang sudah aktif.** Gunakan profil browser sementara dan minta Claudia membuka lalu menutup aplikasi yang meneruskan permintaan ke sesi lama. Sesi itu tetap terbuka. Jika target ambigu, XWayland, atau X11, tutup manual.
- [ ] **Konfirmasi dan perintah.** Uji perintah buka/tutup yang terbalik, negasi, izin permanen lama, penolakan, dan klik ganda. Pastikan penutupan hanya dapat berjalan sekali setelah konfirmasi yang sah.

---

## 9. Smart Resource Guard & Dynamic Frosted-Glass Aesthetics (M7)

- [ ] **Gaming Mode Manual Toggle & Soft VRAM Unload:**
  - Saat memakai Ollama lokal, kirim 1 pesan lalu jalankan `ollama ps` di terminal untuk memastikan model termuat di VRAM.
  - Aktifkan Gaming Mode saat server yang dimulai Claudia sedang idle. Periksa model yang dilepas lewat `ollama ps`. Ulangi saat inferensi aktif atau server dijalankan di luar Claudia untuk memastikan pelepasan dilewati.
  - `Shift+Click` ikon gamepad → masuk mode `manual_off` (bypass auto-detect sementara). Klik lagi untuk kembali ke `Auto`.
- [ ] **Auto-Detect Proses Berat & Debounce (10s Masuk / 25s Keluar):**
  - Kembalikan ke mode **Auto**. Jalankan proses yang ada di `heavy_processes` (mis. `blender`, `obs`, `ffmpeg`, `gamescope`, `wine`).
  - Sebelum 10 detik: status tetap idle (anti-flicker). Setelah >= 10 detik: otomatis masuk Gaming Mode dan jeda proactive/background LLM jobs.
  - Tutup proses tersebut: tetap bertahan ~25 detik sebelum keluar ke idle (anti-flicker saat alt-tab).
- [ ] **Fullscreen Exception:**
  - Fullscreen browser (`firefox`/`zen`/`chromium`) atau `mpv` → **tidak** memicu Gaming Mode.
  - Fullscreen aplikasi lain/game di luar `fullscreen_ignore_classes` selama >= 10 detik → memicu Gaming Mode.
- [ ] **Dynamic Frosted-Glass Tint & Avatar Expression:**
  - Kirim pesan dengan nada ceria (`happy`), mikir teknis (`thinking`), menggoda (`smug`), atau khawatir (`worried`) → perhatikan perubahan subtil pada ambient radial glow di `.app-shell`, warna border ring avatar, mikro-animasi pulse avatar, dan badge mood.
  - Klik ikon **Sparkle** di footer sidebar (kanan tombol `Model: ...`) untuk beralih antara **Dynamic Tint** dan **Static Mode**, lalu verifikasi perubahan tersimpan di `config.toml` (`appearance.dynamic_tint`).

---

## 10. Floating Peek (M8)

- [ ] Di Wayland/Hyprland, pill idle berukuran 68×68. Area desktop di luar pill tetap menerima klik. Quick Ask dan balon mengembang ke kiri dengan avatar tetap di tempat.
- [ ] Kirim Quick Ask lewat Ollama. Cek balon balasan, **Reply**, buka Main Window, dan pastikan pertanyaan serta balasan ada di riwayat yang sama.
- [ ] Toggle **Floating Peek** dari Settings. Pastikan Resource Guard menyembunyikan Peek dan memulihkannya saat mode berakhir.

## 11. Kontrol Desktop Langsung (M9)

- [ ] Dengan pemutar MPRIS aktif, uji **Previous**, **Play / Pause**, dan **Next**. Status kartu mengikuti player. Dengan media paused, konteks live media tidak disertakan.
- [ ] Dengan Lucid aktif, uji timer/Pomodoro, termasuk **+5m**, **Skip**, dan **Stop** pada Pomodoro. Lucid hanya mengekspos penghentian Pomodoro lewat IPC. Jika countdown biasa tetap berjalan, kartu menampilkan status aktif.
- [ ] Setelah timer selesai, uji chip **Start 5m Break** di Peek. Pastikan kontrol langsung berjalan tanpa giliran chat tambahan.
- [ ] Matikan konteks desktop, kirim chat, dan pastikan snapshot desktop serta status live media/timer tidak masuk ke prompt.

## 12. Smart Memory & Penjadwalan Ollama (M10 / M4.5)

- [ ] Uji migrasi pada salinan database lama. Pastikan chat dan memori tetap ada, dan indeks pencarian mengikuti insert, edit, serta delete.
- [ ] Simpan fakta inti dan banyak fakta lain. Ajukan pertanyaan bertopik spesifik. Pastikan hanya fakta dengan kecocokan kata terkuat yang masuk konteks, maksimal enam item. Uji sapaan dan topik tanpa kecocokan untuk memastikan fakta yang tidak terkait tidak ikut masuk.
- [ ] Ulangi fakta, koreksi preferensi dengan penanda eksplisit seperti “sekarang”, dan tambahkan preferensi yang berbeda. Periksa Memory Inspector untuk deduplikasi, pembaruan pada ID yang sama, dan perlindungan fakta lama jika keputusan ambigu.
- [ ] Uji `qwen2.5:3b` pada konteks 4096 dengan riwayat panjang, termasuk teks campuran dan lampiran yang didukung model. Periksa bahwa pesan terbaru, kutipan, dan lampiran eksplisit tetap utuh ketika blok opsional dan riwayat lama perlu dikurangi. Uji sapaan dan tindak lanjut pendek untuk memeriksa satu bubble yang berisi teks.
- [ ] Pertahankan aktivitas chat sampai batas tunggu job latar lewat. Pastikan ekstraksi dan ringkasan Ollama batal saat masih sibuk. Saat idle, pastikan kedua job tidak berjalan bersamaan.

## 13. UI Responsif & Aksesibilitas (Ambang)

- [ ] Uji lebar jendela 360 px dan 420 px → sidebar terlipat dan bisa dibuka-tutup lewat tombol menu (`☰`) di header serta klik backdrop / tekan `Esc`.
- [ ] Tekan `Esc` saat modal terbuka. Jika dialog API key terbuka di atas provider, fokus kembali ke provider dan isian provider tetap tersedia.
- [ ] Uji navigasi `Tab` keyboard → fokus outline terlihat jelas di tombol header, sidebar, input, dan modal.

## 14. Unduh video YouTube (M11)

- [ ] Kirim `unduh https://youtu.be/VIDEO_ID` memakai video publik yang boleh disimpan. Periksa URL, batas MP4 720p, dan tujuan pada kartu. Pilih **Allow once**, lalu pastikan **Downloads** menampilkan progres dan berakhir dengan **Saved**.
- [ ] Uji **Deny**, klik ganda, tautan selain YouTube, dan playlist saja. Tidak ada file yang dibuat tanpa konfirmasi sah. Untuk URL video yang memuat parameter playlist, hanya satu video yang diproses.
- [ ] Batalkan satu job uji dan ulangi tautan untuk file yang sudah ada. Pastikan status akhir benar, direktori staging job dibersihkan, dan file yang sudah selesai tetap tersedia.
- [ ] Sembunyikan Claudia ke tray selama job aktif, buka kembali, lalu cek status. Gunakan **Show in folder** dan cek bahwa file hasil berisi video serta audio.
