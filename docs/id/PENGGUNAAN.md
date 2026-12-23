# Panduan pengguna

[English](../USER_GUIDE.md) | [Dukungan platform](PLATFORM.md)

## Memulai & Isolasi Profil

Unduh paket sesuai sistem operasi Anda dari halaman [rilis resmi](https://github.com/insansimple/browserin/releases) (periksa kecocokan nilai SHA-256 pada manifest rilis):
- **Windows x64:** Installer per pengguna (`.exe`) atau arsip portabel `.zip`.
- **Ubuntu 22.04 / 24.04 x64:** Pasang dengan `sudo apt install ./Browserin-linux-x64.deb`, lalu jalankan lewat `browserin`.
- **macOS 14+ Apple Silicon:** Buka `Browserin-macos-arm64.dmg` dan salin `Browserin.app` ke folder `Applications`.

**Cek Pembaruan** memeriksa versi, asal paket untuk OS Anda, dan keberadaan SHA-256. Di Linux dan macOS, **Buka Rilis** menampilkan halaman resmi. Di Windows, **Unduh Pembaruan** memverifikasi berkas lalu membuka halaman rilis tanpa menjalankan installer. Cocokkan nilai di `SHA256SUMS.txt` dan periksa tanda tangan penerbit sebelum memasang. Jika verifikasi gagal, pertahankan versi saat ini.

Buat satu profil untuk tiap peran/akun di sidebar **Profil Peran** (misal `Admin` dan `User`). Setiap profil memisahkan cookies, penyimpanan situs, riwayat, dan brankas sandinya sendiri, sementara tab **Ephemeral** (`Ctrl+Shift+N`) memberi sesi anonim sekali pakai yang terhapus otomatis saat ditutup.

Jika sebelumnya memakai Browserin `v1.1.x` (`com.browserin.browser`), peluncuran pertama secara otomatis menyalin profil, bookmark, riwayat, preferensi, dan kata sandi ke ruang data baru secara aman sambil mempertahankan folder `v1.1.x` dan cadangan `backups/v1-pre-cef` untuk rollback.

## Navigasi Harian & Produktivitas

- **Tab Strip & Omnibox:** Kelola banyak tab dengan badge warna profil, cari tab terbuka (`Ctrl+Shift+A`), buka kembali tab tertutup (`Ctrl+Shift+T`), atau fokus ke kolom alamat (`Ctrl+L`). Pilih mesin pencari (Google, DuckDuckGo, atau Brave Search) serta bahasa antarmuka (**Indonesia** / **English**) di **Monitor & Setelan -> Pengaturan**.
- **Bookmark (`Ctrl+Shift+B` / `Ctrl+D`):** Buka sidebar kiri **Bookmark** dari tombol pojok kiri atas, saring antara **Profil Aktif** dan **Semua**, ikat bookmark ke profil tertentu, atau impor/ekspor `bookmarks.html` Chrome/Edge.
- **Workspace & Pemulihan Sesi:** Simpan kumpulan tab role beserta URL ke preset 1-klik di **Workspace**, dan aktifkan **Pulihkan Sesi** bila ingin tab web reguler kembali terbuka saat aplikasi dimulai ulang.
- **Unduhan, Torrent & Media Viewer:** Pantau unduhan HTTP maupun torrent (`magnet:` / `.torrent`, termasuk dukungan proxy SOCKS5) di satu kartu ringkas sidebar **Unduhan**. Berkas PDF, video, audio, dan gambar lokal dibuka otomatis di tab Ephemeral terisolasi dengan ikon sesuai jenis media.

## Pengujian Web (Mode Developer)

Aktifkan **Mode Developer** di **Monitor & Setelan -> Pengaturan** untuk membuka **Developer Toolbox** dan **DevTools (`F12`)** secara identik di Windows, Linux, dan macOS:

- **Dual-View (`Konfigurasi Space`):** Bandingkan tampilan Desktop dan Mobile berdampingan dalam satu sesi login profil yang sama, lengkap dengan preset lebar layar, opsi *Mobile UA*, **Sync Scroll / Input / Click**, serta **DevTools Desktop** dan **DevTools Mobile** terpisah.
- **Mobile Sim (`Ctrl+Shift+M`):** Uji situs di dalam frame perangkat (`iPhone SE`, `15 Pro`, `15 Pro Max`, `Pixel 8`, `Galaxy S24`, `iPad Mini`, atau ukuran custom) dengan rotasi *Portrait/Landscape*, simulasi sentuhan, *Virtual Keyboard*, skema warna *Dark/Light*, zoom proporsional, serta *spoofing* koordinat GPS.
- **Web Diagnostics (`Ctrl+Shift+Y`)** membuka Konfigurasi Space dalam Mode Developer. Pilih **Ukur Ulang** untuk membaca waktu navigasi terakhir. Pilih Desktop, Mobile, atau Keduanya di Dual-View. Tunggu sampai penerapan selesai sebelum memuat ulang. Offline masih mengizinkan cache dan service worker. Offline Ketat melewati keduanya tanpa menghapus data situs. Jika penerapan gagal, pilih **Coba lagi** atau **Normal**. Menutup Dual-View menghentikan batas khusus Mobile dan mempertahankan batas Desktop. Menutup Diagnostics atau keluar dari Mode Developer memulihkan jaringan normal.

## Filter Konten, Sandi & Kunci Browser

- **Ad Blocker Offline:** Ikon perisai di bilah alamat menampilkan jumlah elemen terblokir dan opsi **Bypass Situs Ini** atau pengaturan tingkat **Standar** / **Agresif**.
- **Brankas Sandi & Prompt Simpan Otomatis:** Pada profil reguler (bukan Ephemeral), Browserin menawarkan prompt simpan kata sandi non-blocking setelah login serta mengisi kredensial secara otomatis pada origin yang cocok.
- **App Lock (`Ctrl+Shift+L`):** Lindungi seluruh sesi aplikasi dengan kata sandi utama dan penguncian otomatis saat idle.

## Cadangan & Pemulihan

Sebelum menguji upgrade atau memindahkan perangkat, tutup Browserin dan cadangkan direktori data atau ekspor profil ke `.zip` lewat **Kelola Profil**. Simpan berkas cadangan secara pribadi karena berisi sesi login aktif. [Matriks fitur](PLATFORM.md) | [Build & rilis](RILIS.md)
