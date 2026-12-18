# Build, uji, dan rilis

[English](../RELEASE.md) | [Dukungan platform](PLATFORM.md)

Gunakan Rust stable dan `Cargo.lock`. Di Windows siapkan Visual Studio Build Tools x64, WebView2 Runtime, dan Inno Setup 6. Jalankan `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets --locked`, dan `cargo build --release --locked -p browserin`. Untuk Ubuntu 24.04 pasang `libgtk-3-dev`, `libwebkit2gtk-4.1-dev`, dan `libx11-dev`. Untuk Apple Silicon siapkan Xcode Command Line Tools dan `MACOSX_DEPLOYMENT_TARGET=14.0`. Pada Ubuntu atau macOS jalankan `cargo test --locked -p roletab_core -p browserin-webkit` dan `cargo build --locked --release -p browserin-webkit`.

Isi `BROWSERIN_BUILD_VERSION` dengan versi rilis saat build. Workflow Windows mencocokkan `ProductVersion` pada EXE dan memeriksa bahwa checksum executable yang terpasang sama dengan versi portabel. Di Linux dan macOS, `packaging/unix/package.sh` mencocokkan keluaran `--version` dengan versi yang diminta. Versi yang sama tampil di Pengaturan.

Build MSVC x64 menautkan runtime Visual C++ secara statis. Workflow paket memeriksa dependensi DLL pada EXE. Uji installer dan EXE portabel pada VM bersih yang memakai WebView2 Evergreen tanpa instalasi Visual C++ Redistributable terpisah.

Di fork Gar07, jalankan **WebKit isolation probe** dengan dua ID run **Package Browserin** yang lulus untuk menguji upgrade dan rollback. Matriks runner mencakup Windows, Ubuntu 22.04 dan 24.04, serta macOS 15 dan 26. Catat hasil uji terpisah untuk setiap versi Windows desktop yang diklaim pada rilis.

Untuk `v1.1.0`, kualifikasi paket macOS pada Apple Silicon mencakup macOS 15 dan 26. Paket masih dibangun dengan target minimum macOS 14. Pengujian langsung macOS 14 masih tertunda. Pada VM Windows 10, catat versi dan nomor build dari `winver`. Target kualifikasi ialah Windows 10 22H2 x64, build 19045, dengan WebView2 Evergreen yang mutakhir. Catat hasilnya terpisah dari Windows 11 dan runner CI Windows Server.

1. Jalankan workflow paket pada commit kandidat dan simpan hasil uji tiga platform. Gunakan profil sekali pakai untuk menguji popup login, Ephemeral, pemasangan bersih, upgrade dan uninstall.
2. Ukur startup, perpindahan tab, dan penggunaan memori pada mesin dan runtime yang sama sebanyak minimal lima kali. Bandingkan median dan selidiki regresi di atas 10%. Workflow menghentikan pembuatan paket jika EXE mentah melebihi 10.000.000 byte.
3. Cocokkan tag, commit, artefak dan `SHA256SUMS.txt`. Gunakan `Get-FileHash -Algorithm SHA256`, `sha256sum`, atau `shasum -a 256` sesuai sistem. Tandai versi `-rc.N` sebagai prarilis di GitHub. Catat status tanda tangan penerbit dan hasil uji platform pada catatan rilis.

Pada desktop Windows, jalankan benchmark berikut dengan Python 3.10 ke atas dan `psutil`. Gunakan `--preview` apabila kedua build memakai identitas Gar07.

```powershell
python packaging/windows/benchmark.py .\baseline\Browserin-win-x64.exe .\candidate\Browserin-win-x64.exe --pairs 5 --preview
```

Uji ini bergantian menjalankan kedua build dengan direktori data baru dan halaman lokal yang sama. Hasilnya mencakup waktu hingga omnibox siap, waktu pindah tab hingga alamat berubah, memori privat aplikasi dan proses turunannya dengan dua tab, serta ukuran EXE. Ringkasan mencatat build Windows dan runtime WebView2 yang benar-benar dipakai. Catat penggunaan memori dengan satu tab, sepuluh tab, dan setelah tab tidur secara terpisah.

Tambahkan `--open-urls` untuk membandingkan dengan versi sebelum pemulihan sesi, seperti `v1.0.9`. Tiap executable membuka URL uji pertama saat diluncurkan dan menerima URL kedua melalui alur tautan eksternal. Pada mode ini, perpindahan pertama diukur saat kembali ke halaman pertama yang sudah dimuat. Tutup jendela Browserin lain sebelum menjalankan pengukuran.

Untuk uji Toolbox Windows, gunakan server HTTP lokal dengan respons tertunda, halaman yang bisa disimpan di cache, dan halaman yang dilayani service worker. Catat waktu navigasi dan jumlah permintaan server. Uji 3G, Offline, Offline Ketat, dan reset ke Normal. Periksa cakupan Desktop, Mobile, dan Keduanya pada Dual-View, termasuk saat pane baru dibuat. Coba reset dengan keluar dari Mode Developer di jendela lain.

Buka Web Diagnostics dari kartu Toolbox dan `Ctrl+Shift+Y`. Periksa fokus dan urutan keyboard, nama dropdown dengan Narrator, tab konfigurasi ketika dua alat aktif, jendela sempit, serta tema kontras tinggi. Pindah tab atau halaman saat pengukuran berlangsung untuk memastikan hasil lama tidak muncul di panel aktif.

Untuk rollback, tutup Browserin, cadangkan direktori data dan pengaturan, pasang kembali paket sebelumnya, lalu pulihkan cadangan yang cocok bila skema berbeda. Uji bookmark dan pemisahan akun dengan profil uji sebelum memakai profil utama. [Paket sebelumnya](https://github.com/insansimple/browserin/releases) | [Langkah build dan paket terperinci](../RELEASE.md)

Untuk menguji upgrade Windows di kanal resmi, simpan setiap installer terverifikasi di folder yang sama dengan EXE portable pasangannya. Gunakan akun Windows khusus pengujian yang bebas dari instalasi Browserin resmi.

```powershell
python packaging/unix/lifecycle.py .\baseline\Browserin-win-x64-setup.exe .\candidate\Browserin-win-x64-setup.exe --official
```
