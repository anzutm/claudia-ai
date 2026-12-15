# Claudia — Audit visual dan arah artistik

**Phase 1 · 15 Desember 2026 · Rekomendasi untuk ditinjau**

Pada layar sambutan 360 × 500, Claudia berkata “Halo, aku Claudia.” Di atasnya ada sederet tombol. Di bawahnya ada ruang kosong seluas beberapa ratus piksel. Wajahnya sendiri tidak terlihat. Ketika stiker pertama tiba, tangan kecil, mata terpejam dan dua hati merah muda seketika mengubah suasana.

**Keputusan desain terpenting adalah memberi Claudia tempat tetap di dekat tangan pengguna.** Usulan utama, **Ambang**, menempatkannya di ujung bidang tulis. Ketika jendela disembunyikan, potongan komposisi itu sendiri menjadi Peek. Orang bisa mengenali Claudia bahkan ketika percakapan kosong, suara mati dan gambar tidak bergerak.

## Dasar penilaian

**V · Terlihat** pada tangkapan frontend aktual melalui Vite dan WebKitGTK di luar layar, dengan IPC simulasi dan data dummy. Saya memeriksa sambutan, percakapan, stiker, kutipan, input multibaris, izin, sidebar, pencarian, kunci API, pemilih model serta tiga keadaan Peek. Ukuran utama 420 × 640 dan minimum 360 × 500. Komposit GPU dinonaktifkan untuk inspeksi. Blur desktop, fokus native, posisi lintas monitor, skala fraksional dan konsumsi daya di Hyprland belum teruji. [Pratinjau lama](../assets/claudia-preview.png) berukuran 1366 × 768 hanya menjadi pembanding.

**K · Kode** merujuk pada working tree saat ini, dengan [panduan proyek](../../AGENTS.md) dan [audit global](../global-repository-audit.md) sebagai konteks. **A · Aset** berarti pemeriksaan visual berkas asli. Skor merupakan penilaian desain profesional. Angka dimensi dan durasi di bagian konsep adalah sasaran desain.

## Scorecard kondisi sekarang

| Aspek | /10 | Dasar penilaian |
|---|---:|---|
| Komposisi dan navigasi | 3 | Kontrol penting keluar bidang pada ukuran bawaan |
| Identitas karakter | 5 | Ilustrasi khas, wajah absen pada alur utama |
| Percakapan | 7 | Pengelompokan baik, ruang baca terbuang |
| Composer | 6 | Kutipan jelas, bidang ketik cepat menyempit |
| Floating Peek | 7 | Jangkar stabil secara desain, pilihan bertumpuk saat menjawab |
| Tipografi dan ikon | 6 | Teks isi nyaman, ikon setara meski fungsinya berbeda jauh |
| Material dan kedalaman | 4 | Lapisan depan dan belakang saling terbaca |
| Ekspresi dan gerak | 6 | Enam emosi tersedia, keadaan diam terlalu aktif |
| Aksesibilitas | 5 | Fokus visual dan label tersedia, jalur keyboard belum utuh |

### Sebelas temuan, urut menurut dampak

1. **V/K · Header gagal memuat alatnya.** Menu menimpa kaca pembesar. Tanda minimisasi terpotong di 420 dan menghilang bersama kunci API di 360. [Sembilan aksi](../../src/components/header.ts#L195) saja memerlukan 412 px termasuk celah, sementara ruang dalam header hanya 394 px di 420. Menyembunyikan judul pada ≤520 tidak cukup. Pertahankan sasaran 44 px, kurangi jumlah aksi langsung dan sisakan bidang seret.

2. **V/K · Karakter hilang pada ukuran bawaan.** [Feed](../../src/components/chat-feed.ts#L227) masih menunjuk ke JPG yang terhapus lalu menyembunyikan gambar saat gagal. Sidebar dengan potret 132 px tertutup di bawah 900 px. Label nama dan jam mengambil alih peran wajah. Sediakan satu potret hidup yang selalu terlihat serta monogram saat aset gagal.

3. **V/K · Teks menembus lapisan kerja.** Saat sidebar terbuka, balon pengguna melintas di balik badge suasana. Pada dialog pencarian dan model, kalimat lama masih terbaca. [Permukaan utama](../../src/styles/tokens.css) memakai alfa awal 0,50, sidebar 0,56. [Blur 18 px](../../src/styles/layout.css#L1317) ada pada modal. Beri teks alas hampir opak, batasi transparansi ke tepi, jadikan bayangan penanda lapisan sementara saja.

4. **V/K · Composer menghabiskan lebar sebelum pengguna mengetik.** Di 360, “Message Claudia…” turun dan terpotong. Di 420, draf 77 karakter memakai empat baris. Dua tombol lampiran masing-masing 44 px dan tombol Send sekitar 80 px. Satukan lampiran di +, sediakan pilihan area atau layar penuh secara eksplisit. Pertahankan pratinjau, batal, kutipan dan Enter untuk mengirim.

5. **V/K · Keputusan permanen tampak menarik secara berlebihan.** Pada izin clipboard, “Always Allow” berwarna emas di antara “Allow” dan “Deny”. [Cakupan permanen](../../src/components/chat-feed.ts#L449) dijelaskan lewat tooltip. Tampilkan tujuan data sebelum keputusan, sejajarkan izin sekali dan tolak, lalu pisahkan izin berulang dengan penjelasan jenis tindakan. Emas sebaiknya milik karakter.

6. **V/K · Ritme percakapan sudah kuat, tetapi posisi baca rapuh.** Jarak 4 px dalam kelompok dan 24 px antarkelompok memudahkan pemindaian. Tombol Reply transparan tetap memakan lebar. [Penambahan pesan](../../src/components/chat-feed.ts#L379) menggulir ke bawah tanpa memeriksa posisi pembaca. Pindahkan balas ke baris waktu saat hover atau fokus. Tahan posisi saat membaca riwayat dan tawarkan pintasan ke pesan baru.

7. **V/K · Pengaturan tersebar.** Kunci ada di header, model dan tint di kaki sidebar. Saat konteks mati, “No media”, RAM dan suhu kosong tetap menyita ruang. Dialog model menumpuk tab, preset kapsul, input dan aksi. Kelompokkan model dan kredensial dalam satu tujuan, tampilkan konteks mati dalam satu baris. Samakan bahasa kontrol, termasuk pesan izin yang bercampur Inggris dan Indonesia.

8. **A/V/K · Siluet asli lebih ekspresif daripada bingkai bundar.** [Enam PNG transparan](../../public/avatar) 1254² menampilkan anting emas, poni perak, tangan dan tanda tepi. Lingkaran Peek memangkas sebagian tanda itu. Potret ketujuh, `claudiapp.png`, berlatar ilustrasi penuh. Folder stiker kosong selain penanda. [Enam entri stiker](../../src/lib/stickers.ts) mencoba PNG/WebP, avatar lalu SVG. Cheer, shy dan pat berujung pada wajah happy yang sama. Pertahankan kontur putih dan gunakan gestur yang cocok dengan kalimat.

9. **V/K · Peek punya dua tingkat aksi yang bersaing.** Pada 388 × 190, dua pilihan timer diikuti Reply, Open dan ×. Quick Ask 388 × 104 jauh lebih mudah dipindai. Pertahankan [jangkar kanan bawah](../../src-tauri/src/overlay.rs#L243) dan jeda penutupan saat hover. Utamakan satu tindak lanjut kontekstual, biarkan jawaban membuka percakapan penuh lewat kontrol berlabel.

10. **K · Emosi dan status sistem memakai sinyal serupa.** [Enam emosi dan empat periode](../../src/lib/theme-engine.ts) memberi dasar bagus. Merah annoyed mendekati warna bahaya. [Peek](../../src/peek.ts#L202) selalu mengaktifkan tint meski jendela utama menghormati preferensi. Pusatkan emosi pada gestur, pertahankan warna fokus dan kesalahan di semua keadaan.

11. **K · Diam dan akses keyboard belum konsisten.** [Peek](../../src/styles/peek.css) mengapung dan berdenyut setiap 3,6 detik tanpa henti. Reduced motion mematikan animasinya tetapi menyisakan transisi. Aktivasi avatar memakai pointerup. Dialog punya aria-modal dan Escape, namun pembatasan fokus Tab belum terlihat. Pertahankan label, fokus visual dan pengumuman sopan feed. Sediakan Enter/Spasi, pengembalian fokus dan keadaan diam penuh.

## Tiga arah artistik

### A · Ambang — Duduk di sisi penulis

**Kesan pertama** seperti ditemani seseorang yang sudah duduk di meja saat kita membuka buku. Tenang, dekat, sedikit jenaka. Claudia punya koordinat tetap sementara teks lewat di atasnya.

**Komposisi.** Di 420 × 640, bar atas 52 px memuat cari, ruang seret dengan nama kecil, menu dan minimisasi. Bidang baca 500 px. Di kaki jendela, pita 88 px memuat bidang tulis dan ruang 68 × 68 di kanan. Claudia bertumpu di garis bawah, kedua tangan tepat di atas garis. Kontur rambut bebas dari lingkaran. Klik potret membuka profil dan konteks. Saat input tumbuh, tepi atasnya naik sementara potret tetap di tempat.

**Warna dan huruf.** Arang kebiruan `#11171D`, bidang tulis `#202932`, teks `#EEF3FB`, waktu `#B4C1CD`, fokus `#7CC4FA`, anting `#E8C56E`. Sans sistem 15/23 px, nama semibold 16/20, waktu tabular 12/16. Bidang baca memakai arang pada opasitas 94%, dialog opak. Satu tepi terang setipis rambut memisahkan jendela dari wallpaper. Hindari bayangan pada balon.

**Percakapan dan Peek.** Balasan kiri beralas gelap dengan sudut awal kecil, pesan pengguna kanan berwarna biru baja `#294258`. Baris ketik memuat +, teks dan panah kirim. Gunakan ikon garis 18 px dengan goresan 1,5 px. Sisakan 16 px di tepi feed dan batasi balon pada 84% lebar dalam. Saat berpikir, tangan menyentuh dagu. Tanda tanya tetap utuh. Peek mengambil persis 68 px terakhir dari komposisi bawah. Klik membentangkan bidang tulis ke kiri dalam 160 ms. Satu garis pendek keemasan berakhir tepat di bawah tangan.

**Tiga ciri khas** ialah potret bertumpu pada garis, ujung emas seukuran anting, dan Peek sebagai potongan asli jendela. Kuat untuk penggunaan sepanjang hari dan murah saat diam. Pengorbanannya sekitar 68 px lebar input. Pertukaran PNG perlu menjaga tinggi mata agar kepala tidak meloncat.

### B · Surat Sore — Percakapan sebagai korespondensi pribadi

**Kesan pertama** intim seperti membaca catatan yang sengaja ditinggalkan untuk kita. Jam di margin memberi petunjuk kapan percakapan terhenti dan kapan kedua orang kembali menulis.

**Komposisi.** Halaman grafit hangat `#1D1B19`, tinta gading `#F5EDDF`, catatan `#C4B6A6`, tembaga `#DFA878`, fokus `#91CDED`. Judul tanggal serif sistem 21/26, isi sans 16/25, jam monospace 12/16. Margin kiri 52 px menampung waktu. Pada sumbu yang sama, potret utuh 44 px membubuhkan ekspresi di akhir giliran Claudia. Klik tanggal membuka pencarian riwayat. Pengaturan berada di balik menu halaman.

**Percakapan dan Peek.** Teks Claudia mengalir tanpa balon. Pesan pengguna menjorok 28 px dengan garis tembaga di kanan. Kutipan memakai lekuk ganda. Composer berupa baris terakhir yang digarisbawahi, dengan lampiran di margin dan “Kirim” di ujung. Peek menyerupai pembatas buku gelap dengan poni dan mata di atas lipatan diagonal. Klik membuka secarik catatan ke kiri. Balasan terakhir tetap terbaca saat pengguna memilih untuk menjawab.

**Material dan gerak.** Kertas matte nyaris opak, tanpa tekstur sintetis. Cahaya senja terbatas pada sisi lipatan. Potret muncul sekali setelah paragraf terakhir melalui perubahan opasitas 120 ms. Saat membaca ulang, ekspresi lama tetap sesuai konteksnya.

**Tiga ciri khas** ialah margin waktu, tanda tangan ekspresif dan pembatas buku terlipat. Paling nyaman untuk refleksi panjang. Pesan pendek bolak-balik menyisakan ruang lebih banyak dan kontrol media terasa kurang alami. Komposisi statis ringan, tetapi banyak potret historis berisiko memperberat pengguliran.

### C · Satu Adegan — Percakapan sebagai ruang pertunjukan kecil

**Kesan pertama** seperti berhadapan dengan Claudia tepat sebelum ia bicara. Konsep eksperimental ini memberi satu giliran percakapan seluruh ruang baca. Riwayat menjadi tampilan kedua yang selalu dapat dijangkau.

**Komposisi.** Bidang atas 248 px berisi potret sebatas dada selebar 184 px sedikit ke kanan, menyisakan ruang kiri untuk kalimat pengguna terakhir. Di bawahnya, balasan seperti takarir rata kiri dalam blok 18/27 px. Composer 64 px menambatkan bagian bawah. Tombol “Riwayat” atau gulir ke atas membuka transkrip penuh dengan posisi terakhir tersimpan. Kutipan, kode panjang dan izin langsung memakai tampilan transkrip.

**Warna dan material.** Beludru `#101517`, latar potret `#203330`, teks `#F1F5ED`, pantulan hijau `#9AD8C0`, emas `#E8C56E`. Sans sistem medium untuk takarir, reguler 15/23 untuk transkrip. Satu bidang cahaya statis di belakang rambut memisahkan siluet. Gerak tangan pada aset thinking dan smug mengambil alih fungsi indikator mengetik.

**Percakapan dan Peek.** Balon pertanyaan terakhir berbentuk satu bidang kecil bersudut tegas. Potongan jawaban tanpa bingkai masuk berurutan dan tetap bisa digulir. Menekan “Tampilkan semua” menyelesaikan urutan. Pergantian pose memakai larut silang 140 ms satu kali. Peek menjadi celah horizontal di dalam bidang 68 × 68 yang hanya memperlihatkan mata dan poni. Saat dipanggil, celah membuka ke wajah utuh dan satu baris pertanyaan di kiri.

**Tiga ciri khas** ialah potret setengah panggung, takarir per giliran dan celah mata. Paling ekspresif, sekaligus paling rentan mengganggu fokus. Dua mode baca menambah beban navigasi. Potret besar dan dua gambar selama transisi menaikkan biaya komposit. Pose statis menjaga biaya diam rendah.

## Pilihan akhir

Skala 1–10, semakin tinggi semakin baik. Performa dan kelayakan adalah estimasi relatif untuk WebKitGTK.

| Kriteria | Ambang | Surat Sore | Satu Adegan |
|---|---:|---:|---:|
| Kualitas visual | 9 | 9 | 9 |
| Orisinalitas | 9 | 8 | 10 |
| Identitas karakter | 9 | 8 | 10 |
| Pengalaman emosional | 9 | 8 | 10 |
| Kemudahan pakai | 9 | 8 | 6 |
| Efisiensi | 9 | 9 | 7 |
| Kelayakan teknis | 9 | 8 | 6 |

**Pilih Ambang.** Pada desktop yang juga memuat editor, terminal dan musik, pengguna sering melihat pendamping hanya dari sudut mata. Ambang mempertahankan bentuk yang sama ketika ruang menyusut dari 420 ke 68 px. Surat Sore bergantung pada satu halaman dan Satu Adegan membutuhkan perhatian langsung. Pertahankan satu tata bahasa visual Ambang di kedua jendela.

### Satu percakapan, dari datang hingga kembali diam

1. **Datang.** Saat diam, potret netral 56 px bertumpu di atas garis 1 px. Saat jendela dibuka, sesi baru menyambut dengan happy dan satu kalimat. Sesi lama kembali ke posisi baca tanpa menambah sapaan. Potret netral menggantikan ekspresi yang sudah lewat.
2. **Menulis.** Fokus biru mengitari bidang tulis. Di 360 px, margin 12 px, jarak 8 px dan ruang potret 68 px menyisakan 260 px untuk composer. Dua kontrol 44 px menyisakan 172 px sebelum padding. Gunakan placeholder pendek “Tulis pesan”. Pada tinggi minimum, kutipan cukup satu baris dan draf tumbuh sampai empat baris sebelum menggulir.
3. **Menunggu.** Setelah “Temani aku fokus sebentar”, Claudia menaruh tangan di dagu. Jika respons datang dalam 300 ms, lewati pose perantara. Untuk tunggu panjang, tampilkan status tekstual dekat balasan. Pagi memberi sedikit biru pada garis, senja memberi warna madu. Saat tint dimatikan, garis tetap perak dengan ujung emas. Hindari denyut dan gerak berulang.
4. **Menerima.** “Boleh.” muncul utuh. “Mulai dari judulnya saja?” menyusul. Pertahankan [antrean](../../src/lib/bubble-queue.ts) dengan pesan pertama langsung, persingkat jeda lanjutan dari 750–1.800 ms menjadi sekitar 350–700 ms untuk obrolan ringan. Teks teknis tampil sekaligus. Pose happy cukup sekali. Jika stiker muncul, potret bawah tenang agar ekspresi tidak berlipat.
5. **Kembali bekerja.** Minimisasi menyisakan Peek jika aktif. Pertahankan jangkar pilihan pengguna tanpa animasi melintasi desktop. Jika dekat tepi kiri, utamakan panel tetap utuh di monitor aktif. Quick Ask membuka panel 388 × 104 ke kiri. Balasan menawarkan “Balas” dan “Buka chat”, dengan jeda penutupan selama hover atau fokus keyboard. Hormati mode khusus peristiwa, fokus, bisu dan penekanan Peek saat bermain.

**Uji identitas untuk tahap berikutnya.** Tutup nama aplikasi, matikan tint dan gerak, lalu letakkan tampilan 360 × 500 serta Peek di atas wallpaper terang dan gelap. Targetkan kontras teks isi minimal 4,5:1 pada hasil komposit. Keduanya harus terbaca sebagai Claudia yang sama melalui poni perak, tangan di atas garis dan ujung emas. Jika mata lebih dulu mencari tombol atau latar mengganggu satu baris pun, komposisinya belum selesai.

*Phase 1 berakhir pada rekomendasi ini. Phase 2 menunggu persetujuan. M10 tetap ditunda.*
