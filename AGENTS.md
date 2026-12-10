# AGENTS.md

Aturan kerja Browserin berlaku untuk semua kontribusi. Baca [PROJECTS.md](PROJECTS.md) untuk tujuan dan arsitektur.

## Implementasi dan QA

- Telusuri titik masuk normal dan invariant sebelum mengubah kode. Verifikasi API dan asumsi teknis pada sumber atau runtime yang dipakai.
- Gunakan implementasi terkecil yang merampungkan perilaku. Pertahankan cara kerja pemanggil yang sudah ada dan hindari perubahan lain dalam PR yang sama.
- Tetapkan hasil yang bisa diuji. Tambahkan tes otomatis untuk modul logika yang berubah, jalankan `cargo test` dengan `--locked`, dan selesaikan kegagalan sebelum menyatakan pekerjaan tuntas. Gunakan fixture lokal dan data uji terisolasi.
- Gunakan Ponytail untuk meninjau cakupan perubahan. Gunakan Graphify untuk menelusuri hubungan arsitektur dan verifikasi temuan terhadap sumber. Simpan keluaran Graphify sebagai artefak lokal.

## Lintas OS, data, dan keamanan

- Letakkan kebijakan, validasi, format penyimpanan, dan logika bersama di `roletab_core`. Jaga API OS di adaptor kecil dengan target yang sesuai. Sinkronkan C-ABI di `core/src/ffi.rs` untuk kemampuan yang dipakai melalui ABI tersebut.
- Gunakan Web API standar untuk skrip lintas engine. Jaga pemisahan situs dan UI tepercaya. Validasi pesan terhadap pengirim, tab, navigasi, dan profil. Kembalikan status eksplisit jika engine atau penyimpanan aman tidak tersedia.
- UI harus membaca kondisi aktual dari engine, state aplikasi, atau sistem berkas. Gunakan keadaan kosong yang jujur dengan aksi relevan saat perlu. Simpan data tiruan untuk fixture pengujian dan demo terdokumentasi.
- Pakai bahasa UI fungsional. Tampilkan identitas profil, indikator protokol, status, dan metrik yang membantu tugas pengguna. Simpan detail algoritma dan implementasi untuk dokumentasi pengembang. Panel Info boleh menampilkan versi aplikasi dan runtime.

## Shell dan kontrol

- Susun tab strip kompak di baris pertama. Tab aktif menyatu dengan toolbar. Tab menampilkan favicon, warna profil, judul terpotong, dan kontrol tutup. Tab Baru mengikuti tab terakhir. Pertahankan scroll dan menu overflow, drag-reorder, klik tengah, serta penanda tab tidur sesuai kemampuan shell.
- Susun Kembali, Maju, Muat Ulang atau Stop, profil, omnibox fleksibel dengan status koneksi, lalu Unduhan, Profil dan DevTools. Prioritaskan ruang konten, HiDPI, jendela sempit, fokus terlihat, dan kontras yang dapat dibaca.
- Gunakan ikon vektor lokal dengan ukuran, area klik, dan ketebalan garis yang seragam. Tombol ikon memiliki nama aksesibel dan tooltip. Simbol ASCII, font eksternal, dan CDN tidak dipakai sebagai ikon.
- Label tombol berorientasi tindakan, maksimal tiga kata dan satu baris. Gunakan dropdown langsung untuk satu nilai aktif dan penanda nilai terpilih. Gunakan toggle untuk opsi independen seperti Sync Scroll dan Mobile UA. Gunakan tab untuk berpindah antar panel.
- Gunakan radius hingga 15 px, warna profil solid, pemisah metadata ` | ` atau ` - `, dan tata letak browser yang rapat. Hindari gaya landing page, badge pengisi, dan animasi yang mengalihkan perhatian.
- Gunakan panel untuk alur diagnostik dan formulir kompleks. Dialog ringkas berlaku untuk konfirmasi dan formulir hingga tiga input. Dialog memiliki ikon status vektor, teks terbungkus dengan baris pertama sejajar ikon, serta footer aksi. Pertahankan konfirmasi untuk penghapusan data dan tindakan berdampak.
