# M11 — Unduh Video YouTube dari Claudia

**Status · MVP diimplementasikan dan diuji di Linux**

M11 memungkinkan pengguna meminta Claudia mengunduh satu video YouTube dari chat untuk konten yang memang boleh mereka simpan. Analisis awal memakai kode lokal Xidown dan Claudia serta dokumentasi yt-dlp. Hasil implementasi dan verifikasi tercatat di bawah.

## Temuan dari Xidown

| Bagian Xidown | Cara kerja | Adaptasi untuk Claudia |
| --- | --- | --- |
| Pemeriksaan alat di `xidown/core/utils.py` | Mencari `yt-dlp` dan `ffmpeg` di folder aplikasi atau `PATH` | Gunakan dependensi lokal yang dikelola pengguna. Periksa saat fitur pertama dipakai |
| Pemindaian di `xidown/core/scanner.py` | Membaca metadata JSON dari yt-dlp untuk daftar hasil | Jadikan pemindaian terpisah opsional untuk MVP. Kartu dapat menampilkan ID video dan URL kanonis sebelum konfirmasi |
| Unduhan di `xidown/core/downloader.py` | Menjalankan yt-dlp dengan daftar argumen, memakai lokasi sementara, memilih format, dan melaporkan progres dari keluaran proses | Pertahankan pola worker dan direktori sementara. Gunakan event progres terstruktur dan validasi file akhir |
| Orkestrasi di `xidown/app.py` | Menjalankan unduhan di luar alur UI dan mengirim pembaruan ke tampilan | Jalankan job Rust secara asinkron. Chat dan Peek tetap dapat dipakai selama unduhan |

Desain ini bisa diterapkan karena Claudia sudah memiliki antrean konfirmasi satu kali, eksekutor aksi lokal di Rust, dan IPC bertipe. Xidown menjadi referensi alur. Implementasi baru memakai Tauri v2 dan Vanilla TypeScript sehingga Claudia dapat dijalankan tanpa menginstal Xidown atau memuat UI Python-nya.

## Pengalaman pengguna yang diusulkan

1. Pengguna mengirim perintah eksplisit seperti `unduh video https://www.youtube.com/watch?v=VIDEO_ID`.
2. Claudia menampilkan kartu **Download YouTube video** berisi URL kanonis, batas kualitas, dan folder tujuan. Jika permintaan berasal dari Quick Ask, kartu tersedia di chat utama.
3. Pengguna memilih **Allow once** atau **Deny**. Konfirmasi mengikat URL dan tujuan yang ditampilkan. Pekerjaan jaringan dan penulisan berkas baru dimulai setelah persetujuan.
4. Kartu menampilkan **Queued**, **Downloading**, atau **Merging**, dengan persentase bila tersedia dan tombol **Cancel**. Pengguna dapat menutup jendela ke tray selama unduhan.
5. Setelah file akhir diverifikasi, kartu menampilkan **Saved** dan **Show in folder**. Kegagalan atau pembatalan punya status terpisah. Aksi tidak dicoba ulang secara otomatis setelah mencapai status akhir.

### Batas MVP

- Satu video publik per permintaan, dari URL `youtube.com/watch`, `youtube.com/shorts/…`, atau `youtu.be/…` dan subdomain YouTube yang diizinkan secara eksplisit. Unduhan berurutan dengan maksimal satu job aktif.
- Mode standar mengunduh MP4 sampai 720p dengan audio. Kartu konfirmasi juga menawarkan pilihan kualitas hingga 4K (2160p). Pilihan 4K mengambil resolusi tertinggi yang tersedia dalam batas itu dan memakai codec yang bisa digabungkan ke MP4, termasuk AV1 dan VP9. Jika format yang sesuai tidak tersedia, tampilkan pesan yang jelas. Default tujuan mengikuti folder Downloads pengguna dari XDG dengan subfolder `Claudia`. Jika folder Downloads tidak dapat ditentukan, minta pengguna menetapkan folder lewat konfigurasi lokal sebelum melanjutkan.
- Scope ini mengecualikan playlist, batch, live stream, MP3, subtitle, pemotongan video, login YouTube, cookie browser, proxy yang disetel lewat chat, dan pemasangan atau pembaruan otomatis alat. Konten yang memerlukan login, akses khusus, atau pembatasan akses tetap ditolak.

## Pekerjaan implementasi setelah disetujui

### 1. Parse lokal dan konfirmasi

- [ ] Tangani perintah unduhan eksplisit dengan satu URL dari teks yang pengguna kirim. Gunakan jalur lokal sebelum provider dipanggil untuk permintaan unduh yang dikenali. Prompt penyedia, kutipan, clipboard, dan konteks desktop tidak memberi otorisasi tindakan.
- [ ] Parse URL dengan parser URL, wajib HTTPS dan hostname yang cocok utuh. Tolak userinfo, port eksplisit yang tidak standar, ID tidak valid, beberapa URL, playlist saja, dan tautan pengalih. Untuk URL video dengan parameter daftar putar, susun ulang URL kanonis yang hanya membawa ID video. Tetap aktifkan mode satu video di yt-dlp.
- [ ] Tambahkan aksi bertipe `download_youtube` ke store konfirmasi yang sudah ada. Cek pengaturan aksi lokal saat usulan dan eksekusi. Backend menolak izin permanen untuk unduhan, termasuk nilai lama atau permintaan dari frontend. Kartu menampilkan tujuan dari konfigurasi lokal. Jika tujuan berubah sebelum konfirmasi, batalkan dan tampilkan permintaan baru.

### 2. Worker unduhan Rust

- [ ] Buat modul unduhan di `src-tauri/src/actions/` dan pengelola job dengan ID khusus. Jalankan `yt-dlp` lewat `tokio::process::Command` dengan executable yang ditemukan secara lokal dan daftar argumen yang ditetapkan oleh aplikasi. Batasi ke ekstraktor YouTube yang diperlukan. Abaikan konfigurasi dan plugin eksternal yt-dlp, pisahkan posisi URL dari opsi, dan pertahankan timeout serta percobaan jaringan yang terbatas. Rujukan opsi ada di [dokumentasi yt-dlp](https://github.com/yt-dlp/yt-dlp#usage-and-options).
- [ ] Periksa `yt-dlp`, `ffmpeg`, `ffprobe`, dan kesiapan runtime JavaScript yang didukung beserta komponen EJS. Pilih satu kombinasi untuk didokumentasikan dan diuji pada Linux. Beri pesan pemulihan jika ada yang kurang. Aplikasi tidak mengunduh runtime, updater, atau skrip jarak jauh untuk melengkapi instalasi. Ketersediaan EJS bergantung pada cara yt-dlp dipasang. [Panduan EJS yt-dlp](https://github.com/yt-dlp/yt-dlp/wiki/EJS)
- [ ] Tulis ke direktori staging privat yang unik per job di bawah tujuan terverifikasi. Gunakan nama berkas yang dikendalikan backend berdasarkan ID video dan ekstensi pilihan tetap. Pastikan file hasil merupakan berkas reguler, berada di staging, dan sesuai format video dengan audio. Publikasikan secara atomik dengan aturan tanpa timpa. File bentrok dilaporkan ke pengguna. Jangan mengambil path output dari judul, prompt, atau argumen frontend.
- [ ] Gunakan format progres bertanda dan path akhir dari fase `after_move` sebagai input verifikasi. Selesai berarti proses keluar sukses, tidak sedang dibatalkan, dan satu file akhir benar-benar tersimpan. Progres 100% dapat mendahului penggabungan. Baca stdout dan stderr tanpa memblokir pembatalan, dan batasi ukuran serta laju pembaruan progres. [Keluaran dan template yt-dlp](https://github.com/yt-dlp/yt-dlp#output-template)
- [ ] Terapkan batas durasi job, kuota staging, dan pemeriksaan ruang disk. Cancel dan Quit menghentikan grup proses yang dibuat untuk job itu, termasuk ffmpeg, lalu membersihkan staging setelah anak proses berhenti. Pembatalan tidak menghapus file yang sudah tersimpan. Batasi pembersihan setelah crash ke staging milik aplikasi. MVP tidak menawarkan resume.
- [ ] Klasifikasikan alat hilang, video tidak tersedia atau dibatasi, jaringan putus, ruang disk habis, format tidak tersedia, dan benturan file. Tampilkan pesan UI dalam bahasa Inggris. Jangan tampilkan stderr mentah, metadata jaringan, atau path sementara di chat.

### 3. IPC dan kartu progres

- [ ] Sambungkan konfirmasi ke respons **Queued** atau **Failed** dan ID job. Tambahkan IPC Rust dan wrapper TypeScript di `src/lib/ipc.ts` untuk snapshot, cancel, dan **Show in folder**. Tindakan membuka folder menerima ID job dan memakai tujuan yang diketahui backend.
- [ ] Sinkronkan kartu menggunakan status job berurutan agar event lama tidak mengubah status akhir. Snapshot backend dipakai saat jendela dibuka kembali. Satu job tetap bisa dilacak bila pengguna berganti sesi chat selama aplikasi berjalan. Simpan status akhir secara terbatas dalam memori pada MVP. File yang sudah selesai tetap berada di folder pengguna setelah restart.
- [ ] Gunakan komponen kartu yang sudah ada dan token Graphite. Peek hanya mengarahkan pengguna ke chat utama untuk persetujuan. Jangan menambah izin shell atau filesystem umum ke WebView. Dokumentasikan dependensi dan batas MVP setelah verifikasi.

## Verifikasi setelah implementasi

| Kasus | Hasil yang diharapkan |
| --- | --- |
| URL valid, hostname mirip, ID salah, beberapa tautan, negasi, dan URL hanya muncul dalam kutipan | Hanya permintaan eksplisit yang valid menghasilkan kartu. Uji tanpa jaringan |
| Deny, konfirmasi kedaluwarsa, klik ganda, izin permanen lama, aksi dinonaktifkan | Sebelum persetujuan sah tidak ada unduhan. Satu persetujuan hanya dapat memulai satu job |
| yt-dlp tiruan mengirim progres, selesai tanpa file, mengirim path di luar staging, atau keluar gagal | Hanya hasil reguler yang terverifikasi dapat dipublikasikan. Status akhir tidak berubah karena event terlambat |
| Cancel saat stderr sunyi, cancel saat merge, Quit, benturan file, dan disk penuh | Grup proses job berhenti, staging bersih, dan berkas pengguna tetap utuh |
| Satu video uji yang boleh diunduh dengan instalasi yt-dlp yang didukung | MP4 dengan video dan audio tersimpan, **Show in folder** berfungsi, chat tetap responsif. Ulangi pembukaan kartu dari Peek tanpa unduhan tambahan |

- [ ] Jalankan `npx tsc --noEmit`, `npm run build`, `cargo check --manifest-path src-tauri/Cargo.toml`, `cargo test --manifest-path src-tauri/Cargo.toml`, dan `git diff --check`.
- [ ] Jalankan satu uji live Linux, laporkan versi alat, hasil, dan keterbatasan. Pengujian lain memakai fixture dan executable tiruan supaya cepat dan tidak memakai kuota model.

## Hasil implementasi

- Perintah unduh eksplisit diproses di Rust sebelum provider dipanggil. Kartu memakai izin sekali dan panel **Downloads** mengikuti status backend. Aksi **Show in folder** bekerja dari ID job yang sudah selesai.
- Kombinasi yang diuji adalah yt-dlp 2026.12.12, Deno 2.9.9, dan FFmpeg/ffprobe n9.1. Aplikasi memakai instalasi lokal. Tidak ada binary baru yang dipasang.
- Pengujian live di Hyprland mengunduh [Big Buck Bunny](https://www.youtube.com/watch?v=YE7VzlLtp-4) dari Blender Foundation dan memvalidasi file MP4 berisi video dan audio hingga 720p. [Lisensi proyek Blender](https://peach.blender.org/about/)
- Uji live dengan proses tiruan memeriksa alur chat, penolakan, izin permanen yang diblokir, pembatalan proses diam, buka folder melalui stub, dan file yang tidak boleh tertimpa.
- Publikasi file tanpa timpa memakai hard link di dalam filesystem tujuan. Gunakan lokasi yang mendukung hard link. Status disimpan selama Claudia berjalan. Uji jaringan luar hanya mencakup satu video publik.
