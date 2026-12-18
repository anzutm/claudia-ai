# Claudia — Panduan fitur dan checklist pengujian M0–M15

**Mulai dari sini.** Kalau Claudia sudah terbuka, langsung pilih satu contoh di tabel. Tidak perlu menjalankan perintah terminal, mengganti model, atau mencentang semuanya. Kotak kosong berarti belum kamu uji pada sesi ini. Catat **lewat** jika alat atau provider yang dibutuhkan tidak tersedia.

## Mau mencoba apa?

| Kebutuhan | Cara mencoba | Yang perlu diperhatikan |
| --- | --- | --- |
| Mengobrol, membahas kode, atau mengutip pesan | Tulis **Jelaskan fungsi ini secara singkat**, tempel kode contoh, lalu gunakan **Reply** | Jawaban bisa muncul bertahap. **Stop** menghentikan generasi. Lihat [bagian 2](#bagian-2) dan [bagian 15](#bagian-15). |
| Melihat kondisi laptop | Buka panel kiri → **Current context** → **Refresh** | Aplikasi aktif, media, RAM dan suhu bergantung pada sensor dan izin. Lihat [bagian 3](#bagian-3). |
| Membahas gambar atau teks yang disalin | Klik **+** → **Capture area** atau **Clipboard text**, lalu tanyakan **Apa arti error ini?** | Periksa lampiran sebelum mengirim. Gambar memerlukan model yang mendukungnya. Lihat [bagian 3](#bagian-3) dan [bagian 6](#bagian-6). |
| Fokus dan pengingat | **… → Settings → Focus mode** atau kirim **atur timer 5 menit** | Focus Mode meredam sapaan proaktif. Timer memberi pengingat terpisah. Lihat [bagian 4](#bagian-4) dan [bagian 6](#bagian-6). |
| Mengontrol musik dan Pomodoro | Coba **next lagu**, **cek status timer**, atau tombol di kartu media | Memerlukan pemutar MPRIS atau Lucid sesuai aksinya. Lihat [bagian 6](#bagian-6) dan [bagian 11](#bagian-11). |
| Membuka aplikasi atau situs | Coba **buka Firefox** atau **buka https://example.com** lewat chat biasa | Aplikasi harus terpasang. Menutup jendela punya syarat tambahan. Lihat [bagian 8](#bagian-8). |
| Membuat catatan atau menyalin hasil | Minta **buat catatan uji-claudia-01.md berisi rapat Jumat** atau **salin teks UJI-123 ke clipboard** | Periksa nama file dan teks karena isinya bisa tertimpa. Lihat [bagian 4](#bagian-4). |
| Mencari informasi di web | Tulis **Cari di web catatan rilis Tauri v2** | Pencarian mengirim kueri ke DuckDuckGo, termasuk saat memakai Ollama. Lihat [bagian 6](#bagian-6). |
| Mengingat preferensi atau menemukan chat lama | **… → Memory inspector** untuk fakta dan ringkasan. **Ctrl+F** untuk pesan di sesi aktif | Ekstraksi dan ringkasan dijalankan manual. Lihat [bagian 7](#bagian-7) dan [bagian 12](#bagian-12). |
| Menggunakan Claudia tanpa membuka jendela utama | Klik avatar **Floating Peek** → **Quick Ask** | Riwayat menyatu dengan chat utama. Lihat [bagian 10](#bagian-10). |
| Mengurangi gangguan atau beban GPU | **… → Settings → Gaming mode** | Resource Guard dapat menyembunyikan Peek dan melepas model lokal yang dikelola Claudia. Lihat [bagian 9](#bagian-9). |
| Menyimpan video YouTube | Kirim **unduh** diikuti tautan satu video yang boleh disimpan | Periksa pilihan kualitas dan ukuran sebelum menyetujui. Lihat [bagian 14](#bagian-14). |
| Menyelidiki dugaan | [Gunakan /investigate](#investigasi) di chat utama | Maksimal satu pemeriksaan. Kamu bisa berhenti setelah melihat buktinya. |
| Mengajarkan rutinitas | [Gunakan /teach, /skills dan /run](#rutinitas) di chat utama | Satu hingga empat langkah tetap, termasuk membuka aplikasi. Menyimpan dan menjalankan perlu persetujuan terpisah. |

**Tiga contoh yang aman untuk mulai.** Ketik `/skills` untuk melihat daftar lokal. Tekan `Ctrl+F` untuk mencari pesan di sesi aktif. Buka **… → Settings → Provider & model** untuk melihat model yang dipilih, lalu tutup tanpa menyimpan. Ketiganya tidak memulai inferensi.

**Privasi dan izin.** Pakai data contoh. Gemini memproses permintaan melalui API, sedangkan Ollama lokal menjalankan model di perangkat. Menonaktifkan **Desktop context** menghentikan penyertaan konteks otomatis. Lampiran yang kamu pilih tetap bisa dikirim. Periksa izin yang sudah tersimpan sebelum menguji tindakan karena beberapa tindakan bisa langsung berjalan. Pilih **Deny** atau **Cancel** jika hanya ingin melihat pratinjau.

---

## 0. Persiapan & Automated Checks

Bagian ini khusus pengembangan. Untuk menjalankan Claudia dari folder proyek, gunakan `npm run dev:linux`. Tujuh pemeriksaan berikut dipakai saat memverifikasi perubahan kode.

- [ ] `npx tsc --noEmit` — bebas error TypeScript.
- [ ] `npm test` — tes antarmuka dan logika TypeScript lulus.
- [ ] `npm run build` — bundle Vite sukses (`dist/`).
- [ ] `cargo check --manifest-path src-tauri/Cargo.toml` — bebas warning & error.
- [ ] `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` — lint Rust bersih.
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml` — cek hasil tes dan catat tes yang dilewati.
- [ ] `git diff --check` — cek whitespace.

---

## 1. Window, System Tray & Konfigurasi (M0)

- [ ] **Window Start Mode:** Jika Claudia mulai dalam keadaan tersembunyi, buka dari tray. Jendela muncul sebagai jendela floating yang bersih (bukan fullscreen paksa) dengan efek frosted-glass netral gelap.
- [ ] **Drag Region:** Geser jendela dengan men-drag area header atau profil sidebar kiri.
- [ ] **Minimize & Close-to-Tray:** Klik tombol minimize (`-`) di pojok kanan atas atau tombol close window → jendela bersembunyi ke System Tray tanpa mematikan aplikasi.
- [ ] **Tray Menu:** Klik kanan ikon tray Claudia → uji **Show / Hide Claudia**, **Toggle Peek Companion**, **Toggle Focus Mode**, dan terakhir **Quit**.
- [ ] **File Konfigurasi Lokal:** Pastikan `~/.config/claudia/config.toml`, `~/.config/claudia/profile.toml`, dan `~/.local/share/claudia/claudia.db` dibuat saat startup. Setelah menyimpan API key, cek `~/.config/claudia/secrets.toml` berizin `0600`.

---

<a id="bagian-2"></a>

## 2. Core Chat, Persona, Multi-Bubble & Audio SFX (M1 / M4.5)

- [ ] **API Key Setup:** Buka **Settings → Gemini API key** → masukkan Gemini API Key → simpan → pastikan dot peringatan kuning hilang dan key tidak pernah tampil utuh (hanya masked preview).
- [ ] **Welcome Greeting & Persona:** Sesi kosong menampilkan sambutan natural sesuai jam lokal dan panggilan (`Anzu`), tanpa frasa klise asisten CS.
- [ ] **Multi-Bubble & Typing Delay:** Kirim `"hi"` atau obrolan santai → satu balasan singkat sudah cukup. Jika ada beberapa bubble, urutannya benar dan gulir otomatis tidak mengganggu saat membaca pesan lama.
- [ ] **Web Audio SFX & Mute Toggle:** Setiap bubble Claudia memicu bunyi chime lembut dengan pitch dinamis sesuai urutan & emosi. Gunakan **Settings → Notification sound** untuk mute/unmute (status tersimpan di `localStorage` setelah restart).
- [ ] **Quote-Reply:** Hover/klik **Reply** pada salah satu bubble → bar preview kutipan muncul di atas composer → kirim balasan → bubble baru menampilkan kutipan ringkas. Batal reply dengan klik `×`.
- [ ] **Code Rendering & Keyboard:** Minta contoh kode (mis. Python/Rust) → inline code dan code block ter-render rapi dan aman. Uji `Enter` untuk kirim dan `Shift+Enter` untuk baris baru.
- [ ] **New Chat:** Pilih **New Chat** dari menu header → sesi baru bersih terbuat dan tersimpan di SQLite.

---

<a id="bagian-3"></a>

## 3. Konteks Sistem Linux & Multimodal Screenshot (M2)

- [ ] **Sidebar Context Cards:**
  - Putar lagu/video di browser atau pemutar media (`playerctl`) → kartu **Now playing** di sidebar menampilkan judul & artis/channel.
  - Buka jendela lain lalu kembali ke Claudia → kartu **App** menampilkan aplikasi terakhir sebelum Claudia (bukan `claudia` sendiri), disertai **RAM %** (progress bar) dan **Temp (°C)**.
  - Uji tombol **Refresh** di bagian *Current context* dan klik label *Current context* untuk toggle On/Off.
- [ ] **Privacy Window Filter:** Buka tab/jendela mengandung kata sensitif (mis. `incognito`, `keepass`, `vault`) → status App harus ter-redact (`[private]`).
- [ ] **Clipboard Attachment (Manual):** Copy teks error/kode → pilih **+ → Clipboard text** dari menu lampiran → chip preview muncul → kirim pesan dan pastikan Claudia membacanya.
- [ ] **Screenshot Multimodal:** Pilih **+ → Capture area** di kotak input → pilih area dengan `slurp` → jendela Claudia sempat tersembunyi lalu muncul kembali dengan thumbnail preview.
  - Uji tekan `Esc` saat `slurp` → batal dengan aman tanpa error fatal.
  - Coba **Full screen** hanya pada layar berisi data contoh. Periksa thumbnail dan hapus bila perlu. Kirim gambar dengan model yang mendukung penglihatan. Profil lokal `qwen2.5:3b` yang diuji hanya untuk teks.
- [ ] **Tempel dan seret.** Tempel gambar dari clipboard atau seret gambar maupun berkas teks kecil ke kotak pesan. Periksa pratinjau, lalu hapus lampiran sebelum mengirim jika isinya salah.

---

<a id="bagian-4"></a>

## 4. Proactive Watcher, Focus Mode & Konfirmasi Aksi (M3)

- [ ] **Focus Mode:**
  - Pilih **… → Settings → Focus mode** untuk memulai sesi 25 menit. Periksa tanda waktu tersisa.
  - Klik lagi untuk mematikan Focus Mode. Dari keadaan mati, gunakan `Shift+Click` untuk mengaktifkannya tanpa batas waktu. Klik lagi untuk mematikannya.
- [ ] **Pengingat proaktif.** Jika aktif, Claudia dapat mengingatkan saat suhu atau RAM tinggi, saat larut malam, atau setelah lama tidak berinteraksi. Pesan memakai templat lokal dengan jeda antarperingatan. Amati saat penggunaan normal tanpa sengaja memanaskan laptop. Mode fokus dan layar penuh menahan sapaan.
- [ ] **Kartu persetujuan.** Gunakan tipe aksi yang belum diberi izin tetap.
  - Kirim `"next lagu"` → periksa target pada kartu, lalu pilih **Allow once** atau **Deny**.
  - Uji **Deny** → status kartu berubah *Denied* dan lagu tidak berpindah.
  - Ulangi lalu klik **Allow once** → lagu berpindah 1x.
  - Buka **Always allow this action type…** untuk membaca dampaknya. **Always Allow** menyimpan izin untuk seluruh tipe aksi. Hindari mengaktifkannya sekadar untuk uji. Unduhan dan penutupan aplikasi tidak menawarkan izin tetap.
- [ ] **Multi-Repeat Media & Create Note / Open URL:**
  - Kirim `"skip 2 lagu"` → lagu berpindah 2 kali.
  - Kirim `"buka https://example.com"` → konfirmasi **Open URL** membuka browser.
  - Gunakan nama baru untuk catatan uji. Periksa hasil **Create Note** di folder catatan yang dikonfigurasi, secara bawaan `~/.local/share/claudia/notes/`.
  - Uji **salin teks UJI-123 ke clipboard** hanya jika isi clipboard boleh diganti. Setelah disetujui, tempel di editor dan cocokkan teksnya.

---

## 5. Multi-Provider, Ollama Lifecycle & Stiker Chibi (M4 / M4.5)

- [ ] **Provider Switcher & Dynamic Model List:**
  - Klik tombol `Model: ...` di pojok kiri bawah sidebar.
  - Jika ingin menguji provider lain, pilih sendiri **OpenAI-Compatible / Ollama** → pastikan daftar model lokal (`ollama`) terbaca dari sistem (tanpa perlu mengetik manual).
  - Jika memilih Ollama lokal dan Claudia memulai server sendiri, periksa pengaturan hemat VRAM (`OLLAMA_FLASH_ATTENTION=1`, `OLLAMA_KV_CACHE_TYPE=q8_0`, `OLLAMA_CONTEXT_LENGTH=4096`).
- [ ] **Streaming Bubble Ollama:** Kirim chat memakai model Ollama lokal → pastikan bubble tampil progresif. Putuskan stream pada provider uji sebelum penanda akhir, lalu pastikan UI kembali siap untuk pesan berikutnya.
- [ ] **Pindah ke Gemini bila diinginkan.** Jika kamu memilih sendiri **Gemini** → pastikan proses `ollama serve` yang di-spawn Claudia otomatis berhenti dan VRAM dilepas (cek `nvidia-smi` / `ollama ps`).
- [ ] **Chibi Stickers:** Ajak ngobrol santai/emosional atau minta semangat → saat Claudia memilih stiker (`cheer`, `smug`, `shy`, `sleepy`, `thinking`, `pat`), kartu stiker SVG chibi tampil rapi di bawah bubble.

---

<a id="bagian-6"></a>

## 6. Desktop Tools M5 (Lucid Timer/Pomodoro, On-Demand Clipboard & Web Search)

- [ ] **Lucid Timer / Pomodoro (`qs ipc`):**
  - Pastikan Quickshell/Lucid aktif, lalu minta `"pasang timer 5 menit belajar"` atau `"mulai pomodoro"` / `"cek status timer"`.
  - Bandingkan status dengan Lucid. Coba **tambah waktu Pomodoro 5 menit**, **lewati fase Pomodoro**, atau **hentikan Pomodoro** hanya pada sesi uji.
  - Jika Lucid tidak tersedia, timer biasa di chat dapat memakai pengingat lokal selama Claudia tetap berjalan. Pomodoro memerlukan Lucid.
- [ ] **On-Demand `read_clipboard`:** Copy sebuah teks/error baru tanpa menekan tombol clipboard, lalu ketik `"tolong baca error yang baru aku copy"` → tanpa izin baca clipboard tersimpan, periksa kartu dan pilih **Deny** terlebih dahulu. Ulangi dengan teks contoh dan pilih **Allow once**. Hasil bacaan dapat dikirim ke provider aktif.
- [ ] **Lightweight `web_search`:** Tanyakan berita/rilis terbaru yang tidak ada di knowledge statis (mis. `"cari info rilis terbaru Tauri v2"`) → indikator *"Claudia is searching..."* muncul lalu Claudia merangkum hasil pencarian DuckDuckGo.

---

<a id="bagian-7"></a>

## 7. Memory Inspector, Rolling Summary & Chat Search (M6)

- [ ] **Memory Inspector & Editor:** Pilih **… → Memory inspector** untuk membuka **Memory & Summary**.
  - Tambah fakta baru manual (kategori `preference`/`project`/`habit`/`personal`) → klik **Add** → muncul di daftar.
  - Klik **Edit** pada salah satu memori → ubah teks/importance → simpan.
  - Uji dengan fakta contoh seperti **Proyek latihanku bernama Anggrek**. Klik **Extract Now** untuk memproses satu kelompok pesan. Periksa apakah fakta yang tersimpan sesuai, lalu koreksi bila perlu.
  - Uji **Clean Duplicates** pada data uji karena tombol ini dapat menghapus duplikat.
  - Filter memori lewat kolom pencarian di dalam modal, dan uji hapus memori (`×`).
- [ ] **Ringkasan sesi manual.** Di **Rolling Session Summary**, pilih **Summarize Now**. Jika ada cukup pesan lama yang belum dicakup, periksa ringkasan dan keputusan penting. Jika belum cukup, periksa informasi yang tampil. Satu klik memproses satu kelompok pesan.
  - Biarkan Claudia diam. Tidak ada ekstraksi atau peringkasan otomatis. **Reset Summary** menghapus ringkasan sesi. Uji hanya pada sesi latihan.
- [ ] **Chat History Search (`Ctrl+F`):**
  - Tekan `Ctrl+F` atau klik ikon kaca pembesar di header.
  - Ketik kata kunci dari pesan lama di sesi aktif → daftar snippet + timestamp muncul → klik salah satu hasil → feed chat otomatis memuat & menyorot (*highlight*) bubble target.

---

<a id="bagian-8"></a>

## 8. Buka aplikasi dan tutup jendela terverifikasi (M6.5 / M11)

Gunakan perintah langsung di chat biasa. Hanya sebut satu aplikasi per pesan. Untuk rangkaian yang disimpan, lihat [rutinitas](#rutinitas).

- [ ] **Aplikasi Desktop Sistem:** Minta `"buka kitty"` atau `"buka Visual Studio Code"` sesuai aplikasi yang terpasang → kartu konfirmasi menampilkan `"Launch kitty (kitty.desktop)"` / `"Launch Visual Studio Code (code.desktop)"` → klik **Allow once** → Claudia mengirim permintaan buka lewat GIO.
- [ ] **PWA Terpasang:** Minta `"buka youtube"` → kartu konfirmasi menampilkan `"Launch YouTube (chrome-...desktop)"` → klik **Allow once** → periksa aplikasi yang menerima permintaan. Jika PWA belum terpasang, gunakan tautan situs.
- [ ] **Situs Web Non-App:** Minta buka `https://github.com` sebagai tautan → setujui kartu `open_url` → situs terbuka lewat `xdg-open`.
- [ ] **Blocked Apps Guard:** Uji konfigurasi `blocked_apps` (default: `gparted`, `timeshift`, `passwd`, `pkexec`) — permintaan untuk membuka aplikasi terblokir harus ditolak.

- [ ] **Tutup jendela terverifikasi.** Di sesi Hyprland uji, buka satu jendela native dari Claudia lalu minta **tutup kitty** jika aplikasi yang dibuka adalah kitty. Gunakan jendela kosong tanpa pekerjaan aktif. Kartu hanya menyediakan izin sekali. Setelah disetujui, status menunjukkan permintaan dikirim. Periksa dialog simpan bila aplikasi memiliki perubahan.
- [ ] **Sesi yang sudah aktif.** Gunakan profil browser sementara dan minta Claudia membuka lalu menutup aplikasi yang meneruskan permintaan ke sesi lama. Sesi itu tetap terbuka. Jika target ambigu, XWayland, atau X11, tutup manual.
- [ ] **Konfirmasi dan perintah.** Uji perintah buka/tutup yang terbalik, negasi, izin permanen lama, penolakan, dan klik ganda. Pastikan penutupan hanya dapat berjalan sekali setelah konfirmasi yang sah.

---

<a id="bagian-9"></a>

## 9. Smart Resource Guard & Dynamic Frosted-Glass Aesthetics (M7)

- [ ] **Gaming Mode Manual Toggle & Soft VRAM Unload:**
  - Buka **… → Settings → Gaming mode**. Saat memakai Ollama lokal, kirim 1 pesan lalu jalankan `ollama ps` di terminal untuk memastikan model termuat di VRAM.
  - Aktifkan Gaming Mode saat server yang dimulai Claudia sedang idle. Periksa model yang dilepas lewat `ollama ps`. Ulangi saat inferensi aktif atau server dijalankan di luar Claudia untuk memastikan pelepasan dilewati.
  - `Shift+Click` ikon gamepad → masuk mode `manual_off` (bypass auto-detect sementara). Klik lagi untuk kembali ke `Auto`.
- [ ] **Auto-Detect Proses Berat & Debounce (10s Masuk / 25s Keluar):**
  - Kembalikan ke mode **Auto**. Jalankan proses yang ada di `heavy_processes` (mis. `blender`, `obs`, `ffmpeg`, `gamescope`, `wine`).
  - Sebelum 10 detik: status tetap idle (anti-flicker). Setelah >= 10 detik: otomatis masuk Gaming Mode dan menahan notifikasi proaktif. Saat idle, inferensi latar tetap nol dalam semua mode.
  - Tutup proses tersebut: tetap bertahan ~25 detik sebelum keluar ke idle (anti-flicker saat alt-tab).
- [ ] **Fullscreen Exception:**
  - Fullscreen browser (`firefox`/`zen`/`chromium`) atau `mpv` → **tidak** memicu Gaming Mode.
  - Fullscreen aplikasi lain/game di luar `fullscreen_ignore_classes` selama >= 10 detik → memicu Gaming Mode.
- [ ] **Dynamic Frosted-Glass Tint & Avatar Expression:**
  - Kirim pesan dengan nada ceria (`happy`), mikir teknis (`thinking`), menggoda (`smug`), atau khawatir (`worried`) → perhatikan perubahan subtil pada ambient radial glow di `.app-shell`, warna border ring avatar, mikro-animasi pulse avatar, dan badge mood.
  - Klik ikon **Sparkle** di footer sidebar (kanan tombol `Model: ...`) untuk beralih antara **Dynamic Tint** dan **Static Mode**, lalu verifikasi perubahan tersimpan di `config.toml` (`appearance.dynamic_tint`).

---

<a id="bagian-10"></a>

## 10. Floating Peek (M8)

- [ ] Di Wayland/Hyprland, pill idle berukuran 68×68. Area desktop di luar pill tetap menerima klik. Quick Ask dan balon mengembang ke kiri dengan avatar tetap di tempat.
- [ ] Klik avatar dan kirim Quick Ask lewat provider aktif. Seret avatar untuk memindahkan Peek. Cek balon balasan, **Reply**, buka Main Window, dan pastikan pertanyaan serta balasan ada di riwayat yang sama.
- [ ] Toggle **Floating Peek** dari Settings. Pastikan Resource Guard menyembunyikan Peek dan memulihkannya saat mode berakhir.

<a id="bagian-11"></a>

## 11. Kontrol Desktop Langsung (M9)

- [ ] Dengan pemutar MPRIS aktif, uji **Previous**, **Play / Pause**, dan **Next**. Status kartu mengikuti player. Dengan media paused, konteks live media tidak disertakan.
- [ ] Dengan Lucid aktif, uji timer/Pomodoro, termasuk **+5m**, **Skip**, dan **Stop** pada Pomodoro. Lucid hanya mengekspos penghentian Pomodoro lewat IPC. Jika countdown biasa tetap berjalan, kartu menampilkan status aktif.
- [ ] Setelah timer selesai, uji chip **Start 5m Break** di Peek. Pastikan kontrol langsung berjalan tanpa giliran chat tambahan.
- [ ] Matikan konteks desktop, kirim chat, dan pastikan snapshot desktop serta status live media/timer tidak masuk ke prompt.

<a id="bagian-12"></a>

## 12. Memori relevan dan efisiensi inferensi (M10 / M13)

- [ ] Uji migrasi pada salinan database lama. Pastikan chat dan memori tetap ada, dan indeks pencarian mengikuti insert, edit, serta delete.
- [ ] Simpan fakta inti dan banyak fakta lain. Ajukan pertanyaan bertopik spesifik. Pastikan hanya fakta dengan kecocokan kata terkuat yang masuk konteks, maksimal enam item. Uji sapaan dan topik tanpa kecocokan untuk memastikan fakta yang tidak terkait tidak ikut masuk.
- [ ] Ulangi fakta, koreksi preferensi dengan penanda eksplisit seperti “sekarang”, dan tambahkan preferensi yang berbeda. Periksa Memory Inspector untuk deduplikasi, pembaruan pada ID yang sama, dan perlindungan fakta lama jika keputusan ambigu.
- [ ] Uji `qwen2.5:3b` pada konteks 4096 dengan riwayat panjang, termasuk teks campuran dan lampiran yang didukung model. Periksa bahwa pesan terbaru, kutipan, dan lampiran eksplisit tetap utuh ketika blok opsional dan riwayat lama perlu dikurangi. Uji sapaan dan tindak lanjut pendek untuk memeriksa satu bubble yang berisi teks.
- [ ] **Satu giliran aktif.** Ketika jawaban masih dibuat, coba permintaan lain lewat Peek. Percakapan tidak boleh bercampur. Tunggu selesai atau gunakan **Stop**.
- [ ] **Batas lokal.** Ollama memakai konteks bawaan 4.096 token dan satu slot inferensi. Target VRAM untuk AI sekitar 2 GB agar GPU 4 GB tetap punya ruang bagi desktop. Amati lewat `ollama ps` dan `nvidia-smi` bila tersedia. Model yang masih termuat saat idle belum tentu sedang melakukan inferensi.
- [ ] **Batas Gemini.** Saat Gemini dipilih, batas konteks 4K, suhu GPU, VRAM dan slot Ollama tidak menghalangi API. Coba **Extract Now** atau **Summarize Now** pada sesi contoh saat Gaming Mode aktif. Perintah Gemini tetap tunduk pada giliran aktif, jaringan dan kuota API. Resource Guard dapat menahan operasi memori Ollama lokal.
- [ ] **Pilihan manual.** Jika model lokal belum memenuhi profil atau provider gagal, periksa pesan kendala. Claudia tidak mengganti model atau meneruskan percakapan ke provider lain secara otomatis.

## 13. UI Responsif & Aksesibilitas (Ambang)

- [ ] Uji lebar jendela 360 px dan 420 px → sidebar terlipat dan bisa dibuka-tutup lewat tombol menu (`☰`) di header serta klik backdrop / tekan `Esc`.
- [ ] Tekan `Esc` saat modal terbuka. Jika dialog API key terbuka di atas provider, fokus kembali ke provider dan isian provider tetap tersedia.
- [ ] Uji navigasi `Tab` keyboard → fokus outline terlihat jelas di tombol header, sidebar, input, dan modal.

<a id="bagian-14"></a>

## 14. Unduh video YouTube (M11)

Gunakan video yang boleh kamu simpan. Ganti `VIDEO_ID` dengan ID video asli. Fitur ini membutuhkan jaringan dan alat unduh seperti `yt-dlp`, `ffmpeg` dan `ffprobe`.

- [ ] Periksa pilihan **Up to 720p · 512 MiB** dan **Best available up to 4K · 2 GiB**. Itu batas maksimum. Resolusi akhir tergantung video yang tersedia. Pilih 720p untuk uji ringan atau **Deny** untuk membatalkan.

- [ ] Kirim `unduh https://youtu.be/VIDEO_ID` memakai video publik yang boleh disimpan. Periksa URL, kualitas, dan tujuan pada kartu. Pilih **Allow once**, lalu pastikan **Downloads** menampilkan progres dan berakhir dengan **Saved**.
- [ ] Uji **Deny**, klik ganda, tautan selain YouTube, dan playlist saja. Tidak ada file yang dibuat tanpa konfirmasi sah. Untuk URL video yang memuat parameter playlist, hanya satu video yang diproses.
- [ ] Batalkan satu job uji dan ulangi tautan untuk file yang sudah ada. Pastikan status akhir benar, direktori staging job dibersihkan, dan file yang sudah selesai tetap tersedia.
- [ ] Sembunyikan Claudia ke tray selama job aktif, buka kembali, lalu cek status. Gunakan **Show in folder** dan cek bahwa file hasil berisi video serta audio.

<a id="bagian-15"></a>

## 15. Jawaban bertahap, Stop dan pemulihan (M12–M13)

- [ ] **Streaming.** Minta **Jelaskan tiga cara menghemat baterai laptop**. Saat provider mengirim beberapa bagian, pastikan teks terbaca berurutan dan tidak muncul dua kali saat jawaban selesai. Jawaban pendek bisa selesai dalam satu bubble.
- [ ] **Stop di chat utama.** Saat jawaban masih dibuat, klik **Stop** atau tekan `Esc` ketika tidak ada dialog terbuka. Indikator berhenti, kotak pesan aktif kembali, dan kamu bisa mengirim pertanyaan berikutnya. Ulangi lewat tombol **Stop** di Quick Ask.
- [ ] **Batas pembatalan.** Menghentikan jawaban tidak mengembalikan perubahan yang sudah dilakukan. Gunakan **Cancel** di panel **Downloads** untuk membatalkan unduhan aktif.
- [ ] **Jika pembacaan berhasil tetapi jawaban gagal**, buka **View tool result** pada kartu yang tersedia. **Retry answer only** mencoba menyusun ulang jawaban dari hasil yang sudah dibaca. Periksa tidak ada permintaan baca baru.
- [ ] **Pintasan lokal.** Jika belum ada izin tetap untuk tipe aksi tersebut, kirim satu pesan teks tanpa lampiran atau kutipan, misalnya `atur timer 5 menit`, `next lagu`, `lagu sebelumnya` atau `toggle playback`. Kartu konfirmasi dapat dibuat tanpa inferensi. Pilih **Deny** untuk menguji tanpa mengubah desktop.

<a id="investigasi"></a>

## 16. Menyelidiki pertanyaan dengan satu bukti (M14)

**[M14 selesai](m14-intelligent-investigation-plan.md).** Uji ulang Gemini dengan bukti sintetis telah lulus. Gunakan `/investigate` di **chat utama** dengan teks saja. Claudia bisa menjawab langsung, meminta penjelasan, atau mengusulkan satu pemeriksaan. Pemeriksaan yang tersedia hanya status Lucid dan pencarian web publik.

- [ ] **Status lokal.** Jika Lucid aktif, coba `/investigate Pomodoro masih menunjukkan waktu kerja padahal seharusnya sudah istirahat. Apakah tampilannya terlambat?` Periksa apakah Claudia menjelaskan apa yang bisa dibedakan dari status saat ini. Tidak ada perintah mengubah timer.
- [ ] **Persetujuan baca.** Jika ada usulan, pilih **Decline** untuk berhenti tanpa membaca. Pada percobaan berikutnya, **Allow once** mengizinkan satu pembacaan. Periksa sumber, waktu, dan hasil yang ditampilkan.
- [ ] **Keputusan setelah melihat bukti.** Pilih **Done** untuk selesai tanpa mengirim hasil ke model. Jika ingin interpretasi, pilih **Analyze** setelah memeriksa hasil dan provider yang ditampilkan. Jawaban seharusnya memakai bahasa pertanyaan dan menyebutkan apa yang belum bisa dipastikan. Status saat ini tidak membuktikan riwayat notifikasi.
- [ ] **Klaim publik.** Coba `/investigate Apakah Tauri 2 sudah dirilis stabil atau masih beta?` Jika muncul usulan pencarian, cek kata kuncinya sebelum menyetujui. Kueri keluar ke DuckDuckGo walau modelnya lokal. Cuplikan hasil pencarian belum membuktikan seluruh isi halaman.
- [ ] **Batas mode.** Coba `/investigate` tanpa pertanyaan. Harus muncul petunjuk. Mode ini tidak menerima lampiran, kutipan, Quick Ask, pembacaan clipboard, atau aksi tulis.

<a id="rutinitas"></a>

## 17. Mengajarkan rutinitas sekali, menjalankannya lagi (M15)

**[M15 selesai, termasuk perluasan empat langkah](m15-teach-me-once-plan.md).** Uji langsung Gemini dan eksekusi offline setelah restart telah lulus di sesi terisolasi. Gunakan **chat utama**. Satu skill berisi **satu hingga empat langkah tetap**. Pilih nama yang belum dipakai. Awali dengan huruf Latin, lalu gunakan huruf, angka, `_` atau `-`, maksimal 32 karakter.

| Langkah yang tersedia | Contoh instruksi | Batas |
| --- | --- | --- |
| Buka aplikasi terpasang | `buka Firefox` | Nama persis, ID desktop atau alias yang tepat. Tiap aplikasi hanya sekali. |
| Aktifkan Focus Mode | `aktifkan mode fokus 25 menit` | 1–240 menit |
| Mulai timer biasa | `pasang timer 25 menit` | 1–240 menit, tanpa label khusus |
| Mulai Lucid Pomodoro | `mulai Pomodoro` | Mengikuti pengaturan Lucid |

Boleh membuka beberapa aplikasi berbeda. Gunakan Focus Mode maksimal sekali dan pilih paling banyak satu timer biasa atau satu Pomodoro. Claudia mengirim perintah berikutnya tanpa menunggu durasi fokus habis.

### Coba tanpa menyalakan timer

1. [ ] Ketik `/skills`. Daftar lokal menampilkan rutinitas dan urutan langkahnya. Jika kosong, lihat contoh penggunaan.
2. [ ] Ketik `/teach belajar_uji aktifkan mode fokus 25 menit lalu pasang timer 25 menit`. Sebelum mengirim, lihat model yang tertera. Mengajar memakai maksimal satu permintaan ke model pilihanmu. Jika Gemini aktif, instruksi fokus dan timer dikirim ke API. Perintah membuka aplikasi diproses lokal.
3. [ ] Cocokkan draf dengan instruksi. Jika urutan, durasi, atau langkahnya salah, pilih **Discard** dan tulis ulang. Jika sesuai, klik **Save skill**. Tidak ada timer yang dimulai saat menyimpan.
4. [ ] Kirim `/run belajar_uji`. Pastikan kedua langkah terlihat, lalu pilih **Cancel**. Mode fokus dan timer tidak berubah.
5. [ ] Ketik `/run belajar_uji 45`. Claudia harus memberi petunjuk penggunaan karena nilai tersimpan tetap. Untuk variasi, ajarkan nama baru.

### Coba eksekusi hanya jika timer aktif boleh diganti

- [ ] Kirim `/run belajar_uji` lagi dan pilih **Run once**. Periksa Focus Mode, timer, dan laporan per langkah. Bila proses Lucid tidak bisa dimulai, timer biasa dapat memakai pengingat lokal. Biarkan Claudia berjalan untuk menerima pengingat itu.
- [ ] Jika hasil timer tidak pasti, periksa Lucid sebelum mengulang. Langkah yang sudah berhasil tetap berlaku. Tidak ada pengulangan atau pembatalan otomatis.
- [ ] Setelah membuka sesi baru atau menjalankan ulang Claudia, cek `/skills`. Menampilkan daftar, menjalankan langkah tersimpan, dan menghapus skill tidak membutuhkan inferensi atau koneksi API.
- [ ] Untuk membersihkan contoh, pilih **Delete → Confirm delete** pada `belajar_uji`. Menghapus definisi tidak menghentikan timer yang sudah berjalan.

### Coba empat langkah dengan aplikasi

1. [ ] Pilih dua aplikasi yang terpasang. Contoh di bawah mengasumsikan Visual Studio Code dan Firefox. Pisahkan setiap langkah dengan `lalu`, `then`, atau baris baru.
2. [ ] Ketik `/teach kerja_uji buka Visual Studio Code lalu buka Firefox lalu aktifkan mode fokus 25 menit lalu pasang timer 25 menit`. Periksa urutan, nama, ID desktop dan durasi. Pilih **Save skill** hanya jika sesuai. Belum ada aplikasi yang dibuka.
3. [ ] Ketik `/run kerja_uji`. Tekan **Open once** pada satu aplikasi. **Run once** tetap nonaktif. Coba **Undo**, kemudian **Cancel**. Tidak ada aksi yang berjalan.
4. [ ] Jika siap menjalankan semuanya, minta pratinjau baru dan pilih **Open once** untuk tiap aplikasi, lalu **Run once**. Periksa laporan berurutan. Permintaan buka dapat diteruskan ke aplikasi yang sudah berjalan. Aplikasi itu sendiri bisa mengakses jaringan.
5. [ ] **Persetujuan baru.** Ulangi `/run kerja_uji`. Pastikan semua pilihan **Open once** kembali kosong dan **Run once** nonaktif. Pilih **Cancel**.
6. [ ] **Peluncuran aman.** Coba `/teach ganda buka Firefox lalu buka Firefox`, `/teach opsi buka Firefox --help` dan `/teach jalur buka /usr/bin/firefox`. Semuanya harus ditolak. Jika peluncur berubah setelah disimpan, Claudia harus menghentikan rutinitas sebelum langkah pertama. Periksa aplikasi lalu ajarkan ulang.
7. [ ] **Batas empat langkah.** Coba `/teach lima buka A lalu buka B lalu buka C lalu buka D lalu buka E`. Pesan harus menjelaskan batas empat langkah. Tidak ada langkah yang disimpan atau dijalankan.

### Jalankan lagi secara offline

- [ ] Saat offline, tutup Claudia sepenuhnya lalu buka kembali tanpa mengganti provider. Pastikan `/skills` masih menampilkan keempat langkah `kerja_uji`.
- [ ] Jika timer boleh diganti, jalankan `/run kerja_uji`. Setujui setiap aplikasi lalu pilih **Run once**. Periksa urutan hasil dan pastikan Claudia tidak meminta koneksi API atau memuat model. Jika ingin menghindari perubahan timer, gunakan rutinitas khusus aplikasi yang sudah disimpan.
- [ ] Hapus rutinitas uji melalui **Delete → Confirm delete** di `/skills`.

Rutinitas yang hanya membuka aplikasi tidak memanggil model, termasuk saat diajarkan. Rutinitas campuran memakai maksimal satu permintaan saat diajarkan. Rutinitas lama tetap tersedia. [Perluasan M15](m15-teach-me-once-plan.md#four-step-extension) belum mencakup perpindahan workspace Hyprland, penutupan aplikasi, skrip, jadwal, parameter saat dijalankan, atau pemanggilan skill lain.

## 18. Jika hasilnya berbeda

| Gejala | Periksa dulu |
| --- | --- |
| Model tidak menjawab atau menolak gambar | Periksa **Provider & model**, dukungan gambar, koneksi atau status kunci Gemini, atau profil lokal Ollama. |
| Kartu aksi tidak muncul | Pastikan aksi lokal diaktifkan, perintah cukup jelas dan izin tetap belum mengizinkan eksekusi langsung. Gunakan teks tanpa kutipan untuk pintasan. |
| Status media, timer, atau suhu kosong | Pastikan pemutar mendukung MPRIS, Lucid tersedia, atau sensor bisa dibaca. Data yang tidak tersedia tidak sama dengan nilai nol. |
| Ringkasan belum berubah | Cek apakah ada cukup pesan yang belum diringkas. Jalankan **Summarize Now** ketika tidak ada giliran lain yang aktif. |
| Persetujuan skill ditolak | Tinjauan berlaku sekali selama 10 menit. Minta pratinjau baru jika sesi, model, izin, atau definisi berubah. |

Untuk melaporkan kendala, catat **fitur**, **contoh perintah tanpa data pribadi**, **provider dan model**, **hasil yang diharapkan**, serta **hasil aktual**. Jangan sertakan API key, isi clipboard pribadi, atau tangkapan layar sensitif.
