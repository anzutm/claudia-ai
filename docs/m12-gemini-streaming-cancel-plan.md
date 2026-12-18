# M12 — Gemini Streaming, Chat UX, Settings, Sessions, Hotkey, Audio & Stickers

Dokumen rencana teknis untuk **Milestone 12 (M12)** proyek desktop Linux **Claudia** (`com.anzu.claudia`).

---

## 1. Cakupan M12 (#1–#7)

1. **[Selesai] Gemini SSE Streaming & Stop Generation (#1):**
   - Streaming `:streamGenerateContent?alt=sse` di `GeminiProvider` (filter `thought: true`), pembatalan kooperatif (`LlmError::Cancelled`, `ActiveChatCancel`, `cancel_chat_generation`), serta tombol **Stop** di main composer & Quick Ask Peek.

2. **[Aktif] Pengalaman Baca & Input Chat (#2):**
   - Tombol **Copy** satu-klik pada blok kode `.msg-code-block`.
   - Markdown aman berbasis DOM (`**bold**`, `*italic*`, bullet list `- ` / `* `, dan link `https://` / `http://` tervalidasi) di `src/lib/safe-render.ts`.
   - Paste gambar (`Ctrl+V`) serta drag-and-drop gambar atau file teks ringan ke composer (`src/components/composer.ts`).

3. **Settings UI Lengkap (#3):**
   - Slider *opacity* live di Settings untuk `appearance.opacity`.
   - Daftar & pencabutan izin aksi permanen (`always_allowed_actions`).
   - Editor profil (`profile.toml`: `call_name`, `bio`, `style_notes`).

4. **Multi-Session Switcher (#4):**
   - Pemilih & pembuat sesi percakapan (memanfaatkan tabel `sessions` dan `summary` SQLite yang sudah ada).

5. **Global Hotkey Hyprland via IPC Socket (#5):**
   - Trigger CLI ringan (`--toggle` / `--quick-ask`) lewat Unix socket di `$XDG_RUNTIME_DIR/claudia.sock` untuk keybind Hyprland.

6. **Opsi Audio Only di YouTube Downloader (#6):**
   - Pilihan kualitas ke-3 (**Audio only · M4A/Opus**) di kartu konfirmasi download `actions/download.rs` + `chat-feed.ts`.

7. **Ekspresi Stiker Unik (`shy`, `sleepy`, `pat`) (#7):**
   - Menambahkan slot aset WebP 256px terpisah untuk `shy`, `sleepy`, dan `pat` (serta memperkaya fallback SVG) saat aset gambar khusus tersedia.

---

## 2. Verifikasi Wajib Tiap Tahap

1. `npx tsc --noEmit`
2. `npm test`
3. `npm run build`
4. `cargo check --manifest-path src-tauri/Cargo.toml`
5. `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`
6. `cargo test --manifest-path src-tauri/Cargo.toml`
7. `git diff --check`
