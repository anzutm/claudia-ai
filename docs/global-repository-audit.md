# Audit Global Repositori Claudia

Audit statis ini menggunakan kode dan riwayat Git hingga commit `7a3bb76` beserta working tree saat inspeksi. Implementasi terlihat hingga M9. Status kelulusan kriteria penerimaan belum diverifikasi karena audit dilakukan secara read-only, tanpa menjalankan aplikasi, build, tes, atau migrasi. Konfigurasi, kredensial, dan database pribadi tidak diperiksa.

## Progres milestone

| Milestone | Implementasi yang ditemukan |
| --- | --- |
| M0 | Overlay transparan, system tray, close-to-tray, dan konfigurasi lokal |
| M1 | Chat provider-agnostic, persona Claudia, riwayat SQLite, quote reply, dan multi-bubble ala LINE |
| M2 | Konteks desktop Linux, clipboard opt-in, dan lampiran screenshot |
| M3 | Proactive watcher, focus mode, serta validasi dan konfirmasi aksi lokal |
| M4 | Memori jangka panjang, stiker, dan pemilihan provider/model |
| M4.5 | Optimasi latensi dan pengelolaan siklus hidup Ollama |
| M5 | Lucid Timer/Pomodoro, pembacaan clipboard sesuai permintaan, dan web search |
| M6 | Memory Inspector, rolling summary, dan pencarian chat dengan SQLite FTS5 |
| M6.5 | Peluncur aplikasi dinamis berdasarkan entri XDG `.desktop` |
| M7 | Resource Guard dan tema ambient berdasarkan emosi serta waktu |
| M8 | Floating Peek Companion dengan Quick Ask |
| M9 | Konteks live media dan Lucid Timer, kartu kontrol interaktif, dan action chips di Peek |

[README](../README.md) masih mencatat M0–M4 selesai dengan M5 berikutnya. [AGENTS.md](../AGENTS.md) memuat roadmap awal, dengan definisi M5 yang berbeda dari [rencana M5 aktual](m5-desktop-tools-plan.md). Beberapa rencana lama masih tertulis menunggu persetujuan. [Checklist manual](testing-checklist.md) mencakup M0–M7 dan memiliki 45 item yang belum dicentang saat audit.

[Rencana M10](m10-smart-memory-upgrade-plan.md) ditemukan sebagai file untracked. Rencana itu mencakup peningkatan pemilihan dan konsolidasi memori, target injeksi 5–6 item untuk konteks 4.096 token pada `qwen2.5:3b`, serta pemisahan system prompt dari konteks dinamis.

## Struktur aplikasi

Claudia (`com.anzu.claudia`, versi `0.1.0`) menggunakan Tauri v2, Rust edition 2024, Vanilla TypeScript 6, dan Vite 8. Targetnya Linux Wayland-first dengan kompatibilitas X11. Vite membangun dua entry point, `index.html` untuk jendela utama 420 × 640 dan `peek.html` untuk Floating Peek.

| Lokasi | Tanggung jawab |
| --- | --- |
| `src/main.ts`, `src/peek.ts` | Orkestrasi UI utama dan Peek |
| `src/components/` | Header, sidebar, composer, chat feed, serta modal provider, API key, memori, dan pencarian |
| `src/lib/` | Wrapper IPC, render aman, antrean bubble, stiker, efek suara, dan tema dinamis |
| `src/styles/` | CSS tokens, layout utama, dan styling Peek |
| `src-tauri/src/lib.rs` | Bootstrap Tauri, shared state, tray, watcher, dan registrasi command |
| `src-tauri/src/commands/` | IPC per domain, termasuk chat, memori, provider, konteks, aksi, dan overlay |
| `src-tauri/src/db/`, `memory/`, `llm/` | SQLite, retrieval dan ekstraksi memori, rolling summary, persona, serta adapter Gemini dan Ollama |
| `src-tauri/src/context/`, `actions/` | Snapshot desktop, validasi dan eksekusi aksi, pencarian web, dan indeks XDG |
| `src-tauri/src/proactive/`, `resource_guard/` | Watcher proaktif dan pengaturan mode berdasarkan beban sistem |

## Alur chat

1. Composer utama atau Peek Quick Ask memanggil `sendMessage` melalui `src/lib/ipc.ts`. Command Rust `send_message` memvalidasi input, menyimpan pesan pengguna, dan memuat riwayat terbaru.
2. `build_claudia_system_prompt` menyusun persona dari profil pengguna. `build_dynamic_turn_context` merangkai waktu lokal, media/timer live, rolling summary, dan memori terpilih. Command menaruh konteks dinamis pada `extra_context` pesan terakhir, menambahkan snapshot desktop dan clipboard sesuai input, serta meneruskan gambar sebagai lampiran multimodal.
3. Backend memilih Gemini atau endpoint OpenAI-compatible. Ollama lokal memakai lifecycle manager dan mendukung streaming bubble ke jendela asal. Default umum memuat 24 pesan dan 10 memori. Jalur Ollama lokal membatasi keduanya hingga 12 pesan dan 5 memori.
4. Parser menormalisasi `emotion`, `bubbles`, `sticker`, dan `tool_request`. Parser dapat membaca JSON dalam Markdown code fence dan umumnya menyediakan fallback teks biasa. Jalur OpenAI-compatible melaporkan error bila output terpotong dan JSON tidak valid. Streaming Ollama dapat mengirim bubble yang sudah lengkap sebelum seluruh JSON selesai.
5. Validator memeriksa `tool_request`. Tool baca yang diizinkan dapat dijalankan otomatis dan hasilnya dapat dikirim ke LLM untuk menyusun jawaban. Konfigurasi default mengaktifkan `auto_allow_read_tools`. Opsi `Always Allow` menyimpan izin untuk jenis aksi tersebut. Aksi lain masuk antrean konfirmasi.
6. Backend menyimpan bubble balasan ke SQLite. Ekstraksi memori dan rolling summary dapat berjalan di latar belakang setelah giliran selesai.

Snapshot ambient mencakup MPRIS melalui `playerctl`, jendela Hyprland melalui `hyprctl`, RAM dari `/proc/meminfo`, dan temperatur dari `sensors`. Clipboard memakai `wl-paste` dan screenshot memakai `grim` serta `slurp`. Jalur chat membaca media live dan status timer Lucid melalui `playerctl` dan IPC Quickshell (`qs`) di luar kondisi `include_ambient_context`.

## SQLite dan memori

Database default berada di `~/.local/share/claudia/claudia.db`. Backend memakai `rusqlite` bundled dengan koneksi bersama dalam mutex, foreign keys aktif, dan WAL.

| Tabel | Isi |
| --- | --- |
| `sessions` | ID, judul, timestamp, rolling summary, `summarized_until_rowid`, dan waktu pembaruan ringkasan |
| `messages` | Sesi, role, karakter, isi, emosi, referensi quote, timestamp, stiker, dan metadata lampiran |
| `memories` | Kategori, isi, importance 1–5, dan timestamp. Memori berlaku lintas sesi |
| `messages_fts` | Indeks FTS5 untuk pencarian riwayat, disinkronkan lewat trigger insert, update, dan delete |

Jalur penyimpanan pesan mencatat metadata seperti dimensi screenshot dan panjang clipboard. Konten lampiran diteruskan dalam request LLM.

- **Riwayat terbaru.** Pesan terbaru dimuat dari `messages` sesuai batas provider.
- **Rolling summary.** Pesan lama di luar jendela riwayat dirangkum per sesi. Default-nya 18 pesan overflow dan maksimal 1.200 karakter. Batas batch 28 baris. Untuk Ollama lokal, pekerjaan menunggu idle 35 detik dan menerapkan cooldown 8 menit setelah kegagalan.
- **Memori jangka panjang.** Kategori yang didukung adalah `preference`, `project`, `habit`, dan `personal`. Retrieval membaca seluruh memori dan mengurutkan dengan skor `10 × overlap keyword + 2 × importance`. Timestamp pembaruan memecahkan skor seri. Memori tanpa keyword yang sama masih bisa terpilih. Implementasi saat audit menggunakan pencocokan leksikal dan belum memiliki penanganan konflik fakta khusus.
- **Ekstraksi dan deduplikasi.** Secara default LLM mengekstrak hingga tiga entri setiap enam pesan pengguna. Ollama lokal menunggu idle 30 detik dengan batas tunggu 180 detik. Deduplikasi dalam kategori yang sama memakai kesamaan teks, substring, atau Jaccard minimal 0,65, lalu mempertahankan konten lebih panjang dan importance tertinggi.
- **Memory Inspector.** UI dan command IPC mendukung daftar, tambah, edit, hapus, dan deduplikasi memori, serta inspeksi/hapus ringkasan dan ekstraksi manual.

## Konvensi dan verifikasi

- Label, tombol, tooltip, badge, dan pesan status UI menggunakan Bahasa Inggris. Persona default berbicara dalam Bahasa Indonesia santai ala LINE. Sebagian pesan error Rust masih dalam Bahasa Indonesia. Visibilitas error tersebut belum diperiksa saat runtime.
- Tema memakai dark frosted glass, CSS tokens, layout overlay ringkas, animasi ringan, dan fallback aset. Palet aktual lebih netral daripada ice-blue dan soft-gold di panduan awal. `theme-engine.ts` menambahkan tint berdasarkan emosi dan waktu.
- Pertahankan TypeScript `strict`, pemisahan modul per domain, dan kontrak TypeScript–Serde yang sinkron. Semua `invoke` melalui `src/lib/ipc.ts`. Gunakan penanganan error Rust yang eksplisit pada jalur runtime yang bisa gagal.
- Simpan konfigurasi dan profil di luar repo pada `~/.config/claudia/`. README mendokumentasikan `secrets.toml` dengan mode `0600` atau environment variable untuk API key. Terapkan least privilege pada capabilities Tauri dan konfirmasi eksplisit untuk aksi tulis atau destruktif sesuai panduan.
- Review dan persetujuan rencana diperlukan sebelum implementasi milestone. Batasi perubahan pada milestone aktif dan verifikasi kriteria penerimaan sebelum menandai milestone selesai.

Pengembangan live memakai `npm run dev:linux` atau `npm run tauri dev`. Panduan proyek mengecualikan packaging distro pada M0–M5.

```bash
npx tsc --noEmit
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
```

README juga mencantumkan `cargo test --manifest-path src-tauri/Cargo.toml` sebagai verifikasi tambahan.

## Working tree saat audit

Perubahan lokal yang sudah ada mencakup modifikasi `src/components/sidebar.ts`, `src/lib/stickers.ts`, dan `src/peek.ts`, penghapusan `public/avatar/claudia.jpg`, serta file untracked berupa rencana M10, enam PNG avatar berdasarkan emosi, dan `public/avatar/claudiapp.png`.
