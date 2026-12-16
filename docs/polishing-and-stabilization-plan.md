# Claudia — Polishing & Stabilization M0–M10

**Disetujui · Pemeliharaan tahap 5 diterapkan · Verifikasi lintas tahap masih terbuka**

Tahap pemeliharaan lintas M0–M10 ini tidak membuka M11. Tujuannya menjaga sesi pengguna, mengurangi beban harian, memperbaiki konsistensi model lokal yang sama, dan merapikan interaksi yang sudah tersedia.

Daftar awal berasal dari rekomendasi pengguna. Catatan kode di bawah merujuk pada working tree saat penyusunan, termasuk perubahan lokal yang belum di-commit. Catatan awal tersebut bukan hasil audit runtime. Hasil pelaksanaan dicatat per tahap.

## Urutan kerja

| Urutan | Prioritas | Sasaran | Syarat untuk melanjutkan |
| --- | --- | --- | --- |
| 1 | Tinggi | Reliability — App Launcher, lalu stabilitas chat dan IPC | Aksi berisiko ditolak dengan aman dan alur gagal dapat dipulihkan |
| 2 | Tinggi | Efficiency — performa dan latensi Ollama | Ada perbandingan sebelum dan sesudah pada beban yang sama |
| 3 | Tinggi untuk Ollama, sedang untuk memori dan persona | Intelligence — kualitas jawaban model 3B | Perbaikan terukur tanpa penurunan keamanan aksi atau relevansi |
| 4 | Sedang | Polish — Graphite, Floating Peek, pesan kesalahan | Alur utama dan Peek lolos pemeriksaan visual dan interaksi |
| 5 | Rendah | Kualitas kode dan dokumentasi | Perubahan dapat ditelusuri ke bukti dan checklist regresi |

Kerjakan satu kelompok perubahan per review. Catat revisi Git, perubahan lokal terkait, lingkungan, langkah reproduksi, hasil yang diharapkan dan hasil aktual sebelum mengubah area tersebut. Jika dugaan masalah tidak terbukti, catat hasil pemeriksaan dan hindari perubahan spekulatif.

**Batas lingkup.** Pertahankan Tauri v2, Rust modular, Vanilla TypeScript strict, IPC melalui `src/lib/ipc.ts`, izin minimum dan persetujuan clipboard terpisah. Gunakan mode live Linux, Wayland sebagai target utama dan X11 untuk kompatibilitas. Tidak ada fitur, provider, model, layanan latar, izin sistem, telemetri, atau paket distro baru. Gunakan data sintetis dan profil uji terisolasi. Jangan mencatat kredensial, isi clipboard, atau percakapan pribadi.

## 1. Reliability

### 1.1 Pengaman pertama — `close_app`

Titik tinjau awal ada di [eksekutor](../src-tauri/src/actions/mod.rs), [validator](../src-tauri/src/actions/validator.rs), [konfirmasi](../src-tauri/src/commands/actions.rs) dan [alur chat](../src-tauri/src/commands/chat.rs).

Sebelum tahap 1, peluncur mencatat PID baru berdasarkan nama executable sebelum dan sesudah peluncuran. Saat menutup, eksekutor mengambil entri terakhir untuk desktop ID, memeriksa waktu mulai dan nama executable, lalu mengirim `SIGTERM`. Proses baru bisa berupa helper browser atau hasil peluncuran bersamaan oleh pengguna. Keberhasilan pengiriman sinyal juga belum membuktikan aplikasi sudah tertutup. Risiko ini perlu diuji tanpa menyentuh sesi pribadi.

- [x] Telusuri perintah dari teks pengguna, keluaran provider, validasi, kartu konfirmasi hingga eksekutor. Pertahankan pemisahan `launch_app` dan `close_app`. Jangan menukar aksi sebagai fallback ketika resolusi target gagal.
- [x] Pertahankan konfirmasi setiap kali menutup, termasuk bila ada izin lama atau izin membuka aplikasi. Ikat persetujuan ke aksi dan target yang ditampilkan. Periksa kembali target saat eksekusi dan cegah persetujuan ganda.
- [x] Syarat penutupan adalah bukti bahwa target spesifik dibuka Claudia dan dapat ditutup secara normal tanpa memengaruhi sesi lain. Nama proses, selisih PID, dan urutan waktu saja tidak cukup. Tolak bila bukti tidak memadai, termasuk pada Wayland.
- [x] Utamakan permintaan tutup normal yang menghormati dialog simpan. Jika tidak tersedia, arahkan pengguna untuk menutup secara manual. Jangan gunakan penghentian proses sebagai fallback, menutup seluruh grup, atau mengubah profil dan berkas sesi.
- [ ] Bedakan permintaan terkirim, penutupan terverifikasi, pembatalan, dan kegagalan. Jangan menyatakan aplikasi sudah tertutup selama hasil belum diketahui.

**Matriks penerimaan minimum.** Mulai dengan pengujian validator dan eksekutor tiruan. Lanjutkan hanya di sesi desktop uji dengan profil sementara setelah pengaman tersedia.

| Skenario | Hasil wajib |
| --- | --- |
| “Buka Chrome”, “tutup Chrome”, “jangan tutup Chrome”, pertanyaan tentang cara menutup | Hanya perintah eksplisit menghasilkan usulan aksi yang sesuai. Negasi dan pertanyaan tidak memicu aksi |
| Chrome sudah aktif, lalu peluncuran membuka tab atau helper baru | Tidak ada proses atau jendela sesi lama yang ditutup |
| Chrome dan PWA berbagi executable, beberapa profil, atau pengguna membuka aplikasi bersamaan | Target ambigu ditolak. Tidak memilih PID terbaru sebagai jalan pintas |
| Aplikasi uji independen dibuka Claudia, target terbukti dan pengguna menyetujui | Hanya target itu menerima permintaan tutup normal. Dialog simpan dan pembatalan dihormati |
| PID dipakai ulang, aplikasi keluar, Claudia restart, atau identitas berubah saat konfirmasi | Tidak ada tindakan terhadap proses pengganti |
| Konfirmasi ditolak, kedaluwarsa, diklik dua kali, atau ada izin permanen lama | Tanpa persetujuan valid tidak ada eksekusi. Satu persetujuan berlaku paling banyak sekali |

**Penghambat kelulusan** mencakup satu saja aksi terbalik, penutupan tanpa izin, sesi lain terdampak, atau laporan sukses palsu. Hentikan pengujian langsung bila ada dampak tak terduga. Pertahankan penolakan aman sampai penyebabnya teratasi.

### 1.2 Stabilitas chat, streaming dan IPC

- [ ] Tinjau kepemilikan request, listener, timer, task Rust, dan antrean bubble pada jendela utama serta Peek. Reproduksi pengiriman berdekatan, perpindahan jendela, hide/show berulang, dan respons terlambat.
- [ ] Simulasikan stream terputus di tengah jawaban, provider offline, timeout, IPC gagal, dan penyimpanan SQLite gagal. Periksa pemulihan pada pesan berikutnya tanpa restart.
- [ ] Pastikan tiap permintaan mencapai satu status akhir. Indikator sibuk berhenti, jawaban parsial tidak dianggap lengkap, riwayat tidak ganda, dan event lama tidak menimpa giliran baru. Jangan mengulang aksi sistem otomatis setelah kegagalan.
- [ ] Bandingkan jumlah task dan listener setelah siklus berulang dengan kondisi awal. Selidiki pertumbuhan yang menetap setelah kembali idle.

### Catatan pelaksanaan tahap 1 · 16 Desember 2026

- **Peluncur.** [Modul peluncur](../src-tauri/src/actions/launcher.rs) menggunakan notifikasi peluncuran GIO untuk mengikat proses langsung ke satu jendela Wayland native di Hyprland. Saat konfirmasi, Claudia memeriksa kembali PID, waktu mulai, executable dan ID stabil jendela. Compositor memeriksa target sekali lagi sebelum meminta tutup normal. Status `requested` hanya berarti permintaan terkirim. Aplikasi tetap menangani dialog simpan dan keputusan pengguna.
- **Batas dukungan.** Tanpa bukti yang cukup, termasuk pada X11, XWayland, compositor tanpa dukungan ini, peluncur perantara, atau penyerahan ke sesi lama, pengguna perlu menutup jendela sendiri. Perintah langsung bahasa Indonesia dan Inggris diperiksa terhadap nama target dari provider. Variasi kalimat yang tidak dikenali dapat ditolak.
- **Chat dan IPC.** Main dan Peek berbagi satu giliran aktif. Reset membersihkan konfirmasi serta data baca sementara. Event tanpa ID aktif diabaikan. Stream yang putus sebelum penanda akhir ditolak. Aksi tulis otomatis menunggu penyimpanan jawaban berhasil.
- **Bukti.** Pengujian otomatis mencakup perintah terbalik, negasi, target ambigu, izin lama, konfirmasi ganda dan kedaluwarsa, identitas proses berubah, stream terputus dan kegagalan SQLite. [Tes desktop](../src-tauri/src/actions/launcher/tests.rs) dijalankan terpisah pada Hyprland dan D-Bus terisolasi, dengan dua jendela Zenity serta profil Chromium sementara. Sesi Chromium yang sudah aktif tetap terbuka. Hanya jendela Zenity yang disetujui yang menerima permintaan tutup.
- **Verifikasi tersisa.** Periksa dialog simpan dan pembatalan pada editor, Google Chrome dengan beberapa profil dan PWA nyata, X11, provider offline dan timeout dari UI, serta pertumbuhan task dan listener setelah siklus panjang Main dan Peek. Mode live berhasil memetakan jendela, namun GTK melaporkan peringatan titlebar dan kegagalan pemeriksaan skala widget pada desktop uji. Penyebab belum diisolasi.
- **Pemulihan.** Jika identifikasi target bermasalah, tolak permintaan tutup dan gunakan penutupan manual. Jangan pulihkan penghentian proses berdasarkan nama atau PID. Pisahkan pengembalian perubahan chat dari pengaman peluncur.

## 2. Efficiency

### Protokol pengukuran sebelum dan sesudah

Gunakan mesin, sesi desktop, mode live, versi model, konfigurasi, dan data uji yang sama. Pisahkan biaya Claudia dan proses anak WebKitGTK dari Ollama serta proses pengembangan. Catat variasi antarulangan sebelum menentukan target numerik per temuan.

| Beban uji yang diusulkan | Ukuran | Keputusan |
| --- | --- | --- |
| Setelah pemanasan, masing-masing 10 menit di tray, overlay diam, dan Peek diam | CPU rata-rata, memori PSS atau RSS dengan metode konsisten, jumlah proses dan frekuensi polling | Identifikasi pekerjaan yang tetap berjalan saat tidak dibutuhkan |
| 30 siklus buka/sembunyi dan chat, lalu kembali idle | Memori awal, puncak, akhir, jumlah task dan proses tersisa | Bedakan cache stabil dari pertumbuhan terus-menerus |
| Ollama dengan model belum dimuat dan sudah aktif, masing-masing diukur terpisah | Waktu ke token pertama, durasi total, token input/output, frekuensi pemuatan ulang | Pisahkan biaya pemuatan model dari penyusunan konteks dan inferensi |
| Satu sesi kerja panjang dengan periode aktif dan idle | Tren CPU, memori, responsivitas dan kegagalan | Pastikan efisiensi bertahan selama pemakaian harian |

- [ ] Tinjau polling konteks, Resource Guard, watcher proaktif, media, timer Peek dan cache. Kurangi hanya pekerjaan berulang yang terbukti sia-sia. Pastikan pengingat, Focus Mode, Lucid, kontrol media dan tray tetap berfungsi.
- [ ] Tinjau [pengelola Ollama](../src-tauri/src/llm/ollama_manager.rs) dan [adapter streaming](../src-tauri/src/llm/openai_compat.rs). Periksa benturan pemanasan, pelepasan model saat idle, ekstraksi memori, dan chat aktif. Hormati kepemilikan proses Ollama eksternal.
- [ ] Ulangi pengukuran minimal tiga kali per skenario pendek, laporkan median dan rentang. Terima optimasi bila perbaikannya melampaui variasi awal tanpa regresi fungsi atau penurunan berarti pada metrik lain. Dokumentasikan kompromi RAM dan latensi bila ada.

### Catatan pelaksanaan tahap 2 · 16 Desember 2026

- Watcher proaktif hanya mengambil status jendela dan statistik sistem yang dipakai aturan. Pembacaan media tetap tersedia untuk chat. Pemeriksaan Resource Guard menormalkan pola nama proses satu kali per pemindaian, dan pekerjaan memori tidur sampai batas idle berikutnya.
- Chat menyiapkan konteks bersamaan dengan pemeriksaan kesiapan Ollama. Resource Guard melewati pelepasan model ketika inferensi lokal aktif atau Claudia tidak memiliki proses server. Pelepasan yang dilewati baru dapat dicoba pada transisi Resource Guard berikutnya. Ini mengutamakan kelangsungan chat, dengan kemungkinan VRAM bertahan lebih lama.
- Pengukuran desktop memakai tiga jendela pengamatan 65 detik per mode pada Hyprland bersarang dan profil sementara. Tiga mode berjalan secara paralel pada kedua versi. CPU dilaporkan sebagai persentase satu inti dan PSS sebagai MiB untuk Claudia beserta proses anak. Model Ollama dan proses pengembangan dikeluarkan dari pengukuran desktop. Ini merupakan pengukuran pendek, sehingga variasi penjadwalan dan cache masih terlihat.

| Mode | CPU sebelum → sesudah, median (rentang) | PSS sebelum → sesudah, median (rentang) |
| --- | --- | --- |
| Tray | 0,169% (0,154–0,169) → 0,200% (0,169–0,246) | 168,8 (70,7–169,2) → 126,5 (55,4–153,4) MiB |
| Jendela utama | 1,919% (1,581–1,965) → 1,382% (1,244–1,687) | 208,9 (100,4–212,7) → 163,4 (79,6–212,5) MiB |
| Peek | 1,198% (0,307–3,071) → 1,397% (1,074–1,981) | 177,0 (100,7–186,7) → 144,8 (63,6–169,0) MiB |

Setiap mode tetap memiliki empat proses yang teramati. Panggilan `playerctl` turun dari satu ke nol per sampel di seluruh mode. Rentang PSS tumpang tindih dan CPU bercampur, sehingga pengurangan polling adalah perbaikan yang terkonfirmasi. Peringatan skala widget GTK masih terlihat selama uji desktop.

#### Ollama lokal

Tiga pasangan dingin dan hangat memakai prompt sintetis `qwen2.5:3b`, konteks 4.096 token dan alur IPC chat. Token pertama diukur pada SSE provider. Durasi IPC mencakup persiapan konteks, inferensi dan penyimpanan jawaban.

| Kondisi | Token pertama sebelum → sesudah, median (rentang) | Total IPC sebelum → sesudah, median (rentang) |
| --- | --- | --- |
| Dingin | 17,51 (16,69–17,79) → 37,87 (29,33–47,19) dtk | 18,69 (17,88–18,92) → 44,22 (34,82–56,10) dtk |
| Hangat | 0,34 (0,33–0,56) → 1,39 (1,31–2,21) dtk | 1,55 (1,53–1,84) → 8,72 (7,40–9,95) dtk |

Input 2.181 → 2.182 token, output 31 token. Sebelum perubahan Ollama menempatkan 30 dari 37 lapisan di GPU. Sesudah perubahan angka itu turun ke 5, 0, dan 0. Perbedaan ini membuat perbandingan latensi belum bisa dipakai untuk menyimpulkan dampak kode. Uji singkat melalui IPC menyelesaikan 30 siklus tampil, chat, dan sembunyi pada versi awal serta 5 siklus pada versi baru. Durasi uji berbeda, sehingga angka RAM kedua rangkaian tidak dipakai untuk menilai kebocoran. Pengukuran desktop 10 menit dan sesi kerja panjang masih terbuka. TypeScript, build Vite, Cargo check, 86 tes Rust reguler, dan diff check lulus.

## 3. Intelligence

Gunakan [batas M10](m10-smart-memory-upgrade-plan.md) untuk profil uji `qwen2.5:3b` dengan jendela 4.096 token. Pertahankan system prompt statis, konteks dinamis terpisah, dan maksimal 6 item memori. Jangan mengisi kuota dengan fakta yang tidak relevan.

- [ ] **Ollama.** Ukur kontribusi persona, riwayat, ringkasan, memori dan konteks desktop terhadap token input. Sisakan ruang jawaban. Pastikan instruksi terbaru, kutipan relevan dan batas keamanan tetap terbaca saat riwayat panjang.
- [ ] **Smart Memory.** Uji fakta duplikat, koreksi preferensi, dua entitas bernama mirip, perubahan topik dan percakapan tanpa fakta relevan. Bandingkan hasil pencarian, fakta yang benar-benar disisipkan, dan keadaan setelah konsolidasi. Fakta berbeda tidak boleh tergabung.
- [ ] **Persona.** Nilai pengulangan sapaan, kesesuaian emosi, panjang jawaban dan kesinambungan antar-bubble. Pertahankan karakter Claudia dan bahasa percakapan pengguna. Perubahan redaksi persona tetap statis.
- [ ] Gunakan kumpulan percakapan sintetis yang sama sebelum dan sesudah, minimal tiga pengulangan per kasus dengan parameter tetap. Catat jumlah jawaban tepat, aksi salah, fakta usang atau tidak relevan, duplikasi dan pengulangan frasa. Sertakan contoh singkat untuk penilaian naturalitas.

**Kriteria lulus.** Metrik yang ditargetkan membaik pada kasus yang sebelumnya gagal, kasus kontrol tetap benar, batas konteks dipatuhi dan seluruh matriks keamanan aksi tetap lulus. Periksa kompatibilitas jalur Gemini dan OpenAI-compatible bila kode bersama berubah.

### Catatan pelaksanaan tahap 3

- Untuk Ollama `qwen2.5:3b`, gunakan estimasi anggaran konteks sebelum menyisipkan blok opsional. Utamakan pesan terbaru, kutipan, lampiran eksplisit, dan memori yang cocok. Ringkasan dan konteks desktop yang terlalu besar dilewati. System prompt tetap statis. Anggaran memakai estimasi berbasis byte dan belum mengukur tokenizer model secara langsung.
- Smart Memory mengurutkan hasil FTS menurut jumlah kata yang cocok utuh dan hanya mengambil tingkat kecocokan terkuat. Fakta prioritas tinggi tetap harus cocok dengan topik. Duplikat antar-kategori hanya muncul sekali dalam prompt. Koreksi ambigu ditahan bila fakta lain memiliki kecocokan setara atau lebih kuat.
- Pengujian singkat mencakup konteks terlalu besar, fakta lama atau tidak relevan, duplikat, dan koreksi antara proyek dengan nama serupa. Satu chat sintetis melalui IPC dengan Ollama 3B menjawab Go untuk Atlas Web dan tidak mengusulkan aksi. Ollama mencatat 2.201 token input serta 56 token output. Model menambahkan komentar generik meski diminta singkat. Evaluasi persona, perbandingan kualitas sebelum dan sesudah, serta pengulangan lintas provider masih terbuka. TypeScript, build Vite, Cargo check, 88 tes Rust reguler, dan diff check lulus.

#### Persona Ollama 3B

Prompt persona dipadatkan. Sapaan dan pertanyaan sederhana diarahkan ke satu bubble, sementara penjelasan teknis dapat mengikuti kebutuhan pengguna. Arahan mengurangi sapaan ulang, pembuka generik, dan pertanyaan penutup yang tidak perlu. Chat lokal `qwen2.5:3b` memakai skema yang mewajibkan bubble berisi teks, setelah pengujian menemukan balasan `{}`. Riwayat balasan dikirim dalam bentuk JSON yang sama.

Percakapan sintetis tiga giliran memakai sapaan, laporan bug yang sudah ditemukan, dan pamit rehat. Semua respons akhir berisi satu bubble dan tidak memicu aksi. Model masih mengajukan pertanyaan generik setelah laporan bug dan memberi saran tambahan saat pengguna hendak rehat. Pengujian ini cukup untuk memeriksa format dan panjang, dengan hasil naturalitas yang masih campuran. Lima pemeriksaan proyek lulus, termasuk 89 tes Rust reguler.

## 4. Polish

| Area | Pemeriksaan | Kriteria lulus |
| --- | --- | --- |
| UI Graphite | [Tokens](../src/styles/tokens.css), [layout](../src/styles/layout.css), tipografi, jarak, dropdown, scrollbar, fokus keyboard dan seluruh modal | Pada 420 × 640 dan skala desktop berbeda, teks panjang terbaca, kontrol terjangkau, fokus terlihat, tidak ada menu terpotong |
| Floating Peek | [Logika Peek](../src/peek.ts) dan [CSS Peek](../src/styles/peek.css), transisi, drag, Quick Ask, pergantian monitor dan perubahan skala | Avatar tidak melompat atau keluar area kerja, posisi stabil saat hide/show, input responsif dan chat tetap sinkron |
| Error handling | Kegagalan provider, IPC, aksi ditolak, target ambigu dan stream putus | Pesan UI berbahasa Inggris menyebut dampak dan langkah pemulihan yang aman, tanpa data sensitif, stack trace atau klaim sukses palsu |

- [ ] Bandingkan tampilan sebelum dan sesudah pada Wayland dan X11. Uji fallback sprite yang hilang. Gunakan token yang ada, pertahankan karakter visual Claudia dan hindari efek GPU berat.
- [ ] Uji keyboard dan pointer pada setiap modal. Pastikan pengguna dapat keluar dari kondisi gagal tanpa kehilangan input yang masih dapat dipertahankan.

### Catatan pelaksanaan tahap 4

- Dialog Graphite memakai dialog native untuk batas fokus, Escape, dan pengembalian fokus. API key dapat dibuka di atas pengaturan provider tanpa membuang isian yang belum disimpan. Panel memakai batas tinggi sesuai area yang tersedia, dengan scrollbar, fokus keyboard, dan dropdown yang konsisten.
- Floating Peek mempertahankan posisi pilihan pengguna saat panel sementara harus digeser agar muat dalam area kerja Hyprland. Perubahan ukuran dijalankan berurutan. Quick Ask menerima mode target yang eksplisit, dan tampilan dapat terbuka ketika WebKit menunda frame animasi saat jendela baru muncul.
- Uji singkat Tauri/WebKitGTK pada Hyprland terisolasi memakai viewport 424 × 500 dan 420 × 641. Dialog provider muat tanpa scroll horizontal. Menutup dialog API key mengembalikan fokus ke provider. Input Quick Ask menerima fokus, ukuran panel pulih setelah Hyprland memetakan jendela, dan Peek mode events-only menutup dengan benar. Tes Rust mencakup ukuran panel pada monitor kecil dan pemulihan posisi setelah panel mengecil. Pengujian drag fisik, beberapa monitor dan skala, X11, serta peninjauan pesan error lintas aplikasi masih terbuka.

## 5. Kualitas kode dan dokumentasi

- [x] Hapus dead code, logika ganda dan dependensi hanya setelah memeriksa pemakaian di Rust, registrasi command Tauri, kedua entry point Vite dan jalur fallback. Pisahkan pembersihan dari perbaikan perilaku.
- [x] Cocokkan README dan [checklist M0–M10](testing-checklist.md) dengan perilaku terverifikasi, termasuk batas penutupan aplikasi. Pertahankan rencana milestone lama sebagai catatan historis.

### Catatan pelaksanaan tahap 5

- Hapus API kontrol modal yang sudah tidak dipanggil. Gunakan satu handler untuk klik backdrop dan pembatalan dialog native.
- Lepas plugin opener dan izin yang menyertainya. Kedua entry point tidak membuat tautan yang ditangani plugin. Aksi URL chat tetap memakai validasi dan eksekutor Rust melalui `xdg-open`.
- Selaraskan README dan checklist dengan batas App Launcher, kepemilikan server Ollama, pemilihan memori, dan fokus dialog. Hasil pengujian per tahap tetap dicatat di bagian masing-masing. Uji live tahap 5 pada Hyprland terisolasi lulus untuk dialog bertumpuk dan Quick Ask. Viewport utama 420 × 640 dan Quick Ask 388 × 104.

## Verifikasi akhir setelah persetujuan

Untuk setiap perubahan kode, jalankan seluruh gerbang proyek dari root repositori.

- [ ] `npx tsc --noEmit`
- [ ] `npm run build`
- [ ] `cargo check --manifest-path src-tauri/Cargo.toml`
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml`
- [ ] `git diff --check`
- [ ] Jalankan `npm run dev:linux` atau `npm run tauri dev` dan verifikasi checklist M0–M10 beserta skenario di dokumen ini.
- [ ] Laporkan tiap temuan dengan bukti awal, perubahan, hasil uji, perbandingan metrik, risiko tersisa dan cara membatalkan perubahan secara terisolasi. Untuk regresi keamanan, tetap tolak aksi berisiko selama pemulihan.
- [ ] Tandai hasil sebagai lulus, gagal, atau belum diuji. Tahap selesai setelah seluruh kriteria terverifikasi dan tidak ada kegagalan terbuka.
