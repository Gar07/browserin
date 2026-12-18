<div align="center">

<img src="assets/icon.png" alt="Browserin Logo" width="96" height="96" />

# Browserin — Multi-Role & Dual-View Browser

**Satu jendela browser, banyak identitas role secara bersamaan tanpa bentrok sesi.**

[English](README.en.md) | [Panduan pengguna](docs/id/PENGGUNAAN.md) | [Dukungan platform](docs/id/PLATFORM.md) | [Arsitektur](PROJECTS.md) | [Build dan rilis](docs/id/RILIS.md) | [Kontribusi](CONTRIBUTING.md)

<a href="https://github.com/insansimple/browserin/releases/latest"><img src="https://badgen.net/github/release/insansimple/browserin?icon=github&label=Releases&color=0f766e&scale=1.15" alt="Halaman Releases" /></a>
&nbsp;
<a href="https://github.com/insansimple/browserin/releases"><img src="https://badgen.net/github/assets-dl/insansimple/browserin/total?icon=github&label=Downloads&color=0369a1&scale=1.15" alt="Total Downloads" /></a>

</div>

> **Browserin Preview milik Gar07**
> Branch ini mempertahankan WebView2 di Windows serta WebKitGTK dan WKWebView di Linux dan macOS. [Unduh prarilis Preview](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.7) atau lihat [jalur CEF resmi](https://github.com/insansimple/browserin). Paket Preview memakai direktori data dan kanal pembaruan tersendiri. Nomor kandidat di artefak CI belum menandakan rilis publik.

---

## Apa Itu Browserin?

Pernah merasa lelah karena harus terus **login-logout**, membuka banyak jendela *Incognito*, atau memasang beberapa browser sekaligus hanya untuk membuka akun **Admin**, **Kasir**, dan **User** di aplikasi web yang sama?

**Browserin** adalah browser desktop berbasis Rust untuk membuka beberapa akun dan menguji aplikasi web. Setiap tab dapat memakai profil peran yang berbeda. Profil memisahkan penyimpanan situs seperti cookie dan `localStorage`, sementara tab Ephemeral menyediakan sesi sementara.

Di Windows, **Mode Kasual** dipakai untuk penjelajahan harian dan **Mode Developer** menyediakan Toolbox pengujian web. Kandidat Windows diuji di Windows 11 x64. Preview Linux dan macOS memakai WebKit sistem. [Status dukungan](docs/id/PLATFORM.md)

---

## Tangkapan layar Windows

### 1. Multi-Profile Session Isolation (Beberapa Role dalam 1 Jendela)
Dua profil terpisah (**Admin** dan **Warga**) aktif bersamaan di satu strip tab dengan sesi login dan cookies masing-masing yang terisolasi:

![Multi-Profile Session Isolation](screenshots/multi-profile.png)

### 2. Dual-View Responsive QA (Desktop Monitor + Mobile Smartphone)
Bandingkan tata letak Desktop dan Mobile berdampingan dalam satu navigasi dan satu sesi login yang sama, lengkap dengan preset ukuran, *Mobile UA*, serta opsi *Sync Scroll*, *Sync Input*, dan *Sync Click*:

![Dual-View Responsive QA](screenshots/dual-veiw-responsive-qa.png)

### 3. Mobile Sim (Simulasi Perangkat Mobile & Lokasi GPS)
Uji halaman dalam frame perangkat mobile (`iPhone SE` / `15 Pro` / `15 Pro Max`, `Pixel 8`, `Galaxy S24`, `iPad Mini`, atau ukuran kustom) lengkap dengan panel kontrol langsung untuk orientasi *Portrait/Landscape*, *User-Agent*, skema warna *Dark/Light*, simulasi *Virtual Keyboard*, skala zoom, serta *spoofing* koordinat GPS:

![Mobile Sim](screenshots/mobile-sim.png)

---

## Mengapa Pakai Browserin?

| Masalah di Browser Biasa | Solusi di Browserin |
| --- | --- |
| Login akun baru menimpa sesi akun lama di tab sebelah | Setiap profil punya ruang data terisolasi (`.data_directory()`); buka **Admin** dan **User** berdampingan tanpa saling ganggu |
| Menguji akun sementara berulang kali merepotkan | Mode **Ephemeral** membuat sesi sekali pakai yang terpisah per tab dan otomatis dibersihkan saat tab ditutup |
| Harus membuka ulang banyak tab satu per satu tiap hari | Simpan kombinasi tab role & URL favorit ke **Workspace**, lalu buka semuanya dalam **1 klik** |
| Membuka banyak tab menguras RAM laptop | **Smart Tab Sleep** menidurkan tab latar belakang yang diam otomatis, sambil tetap menjaga tab **Audio** atau yang di-**Pin** |
| Situs penuh iklan dan pop-up liar mengganggu pengujian maupun browsing | **Ad Blocker Engine** offline memblokir iklan jaringan, elemen kosmetik, overlay klik tersembunyi, dan pop-up iklan tanpa mengganggu pop-up login OAuth/SSO |
| Perlu mengetes akses lewat jaringan/VPN berbeda | Setiap profil bisa memakai **Proxy** (`Direct`, `HTTP`, `SOCKS5`) dan **DNS over HTTPS (DoH)** masing-masing |

### Cocok Untuk:
- **QA Engineer & Tester:** Menguji alur RBAC end-to-end (misalnya pengajuan *Staff* ke persetujuan *Manager* lalu audit *Admin*) serta tampilan Desktop vs Mobile secara langsung dalam satu jendela.
- **Full-Stack & Frontend Developer:** Menguji `localhost` atau staging lintas role lengkap dengan **Mode Developer**, **Dual-View Responsive**, dan **DevTools (`F12`)**.
- **Tim Operasional & Pengguna Multi-Akun:** Mengelola beberapa akun dashboard SaaS, portal internal, atau marketplace secara paralel tanpa tertukar sesi dan bebas iklan mengganggu.

---

## Fitur Windows

### Isolasi Multi-Profil & Manajemen Tab
- **Profil Role Berwarna & Pencarian Cepat:** Bedakan tiap tab secara instan melalui badge warna role (`Admin`, `User`, `Ephemeral`, dan profil kustom), lengkap dengan fitur pencarian cepat di sidebar **Kelola Profil**, **Riwayat**, dan **Unduhan**.
- **Tab Ephemeral:** Tab anonim terisolasi yang otomatis membersihkan data sesinya begitu ditutup.
- **1-Klik Multi-Role Workspace:** Simpan kumpulan tab role + URL aktif menjadi preset dan luncurkan kembali kapan saja.
- **Bookmark Multi-Role (Sidebar Kiri & Tombol Pojok Kiri Atas):** Simpan bookmark (`Ctrl + D` / ikon bintang Omnibox) dengan pilihan folder, target profil pembuka, dan opsi **Hanya Untuk Profil**, lengkap dengan pencarian, saran Address Bar, Impor/Ekspor `bookmarks.html` Chrome/Edge, serta akses cepat dari pojok kiri atas (`Ctrl + Shift + B`).
- **Klik Kanan Tautan ke Profil Lain:** Klik kanan tautan di halaman mana pun lalu pilih **Buka Link di Profil** untuk langsung membukanya sebagai peran lain.
- **Export & Import Profil (`.zip`):** Pindahkan profil lengkap beserta data sesi, pengaturan Proxy, dan DNS antar perangkat.
- **Kontrol Cache Profil (`Clear Cache` & Batas Otomatis):** Bersihkan `Cache`, `Code Cache`, dan `GPUCache` per profil atau semua profil tanpa menghapus cookies/login, serta aktifkan batas ukuran profil otomatis (`64`–`512 MB`) di kartu **Privasi & Data**.
- **Smart Tab Sleep & Audio Pin Guard:** Tab idle ditidurkan otomatis sesuai jadwal, tetapi tab yang sedang memutar audio atau disematkan tetap aktif.

### Mode Kasual & Mode Developer (`Developer Toolbox`)
- **Mode Kasual (Default):** Antarmuka bersih dengan 5 panel utama (**Riwayat**, **Profil**, **Unduhan**, **Workspace**, dan **Monitor & Setelan**) tanpa memenuhi layar dengan kontrol teknis.
- **Mode Developer:** Mengaktifkan tombol **Developer Toolbox** dengan tata letak sidebar *split-vertical* (daftar *Tool* di atas dan konfigurasi dinamis di bawah) serta membuka akses **`F12` DevTools**.
- **Diagnostik Web (`Ctrl+Shift+Y`):** Ukur navigasi di Konfigurasi Space. Pilih 4G, 3G, Offline, atau Offline Ketat untuk Desktop, Mobile, atau keduanya di Dual-View. Pilih Normal untuk reset. Pengukuran membaca navigasi yang sudah terjadi dan tetap lokal. [Panduan pengujian web](docs/id/PENGGUNAAN.md#pengujian-web)

![Pane Desktop dan Mobile dengan Web Diagnostics di Konfigurasi Space pada build pengembangan Windows](docs/media/browserin-toolbox.png)

[Demo membuka Dual-View dan Web Diagnostics](docs/media/browserin-toolbox-demo.gif)
- **Dual-View Responsive QA:** Menampilkan viewport Desktop (skala proporsional) dan Mobile (`360 px` / `390 px` / `430 px`) berdampingan dalam satu sesi login, lengkap dengan preset perangkat, *Mobile UA*, *Sync Scroll*, *Sync Input*, dan *Sync Click*.
- **Mobile Sim (Complete Mobile Simulation):** Uji 1 perangkat mobile penuh di area browser dengan panel kontrol langsung di samping frame (`iPhone SE` / `15 Pro` / `15 Pro Max`, `Pixel 8`, `Galaxy S24`, `iPad Mini`, dan ukuran `Custom`), rotasi **Portrait/Landscape**, **User-Agent & Client Hints**, sentuhan mouse-to-touch, skema warna **Dark/Light**, simulasi **Virtual Keyboard**, skala zoom, serta **spoofing koordinat GPS** (`Latitude`, `Longitude`, preset kota, dan pengacakan radius `1`/`5`/`10`/`15 km`).

### Ad Blocker & Pemblokir Pop-Up Offline
- **Pemblokiran Jaringan & Kosmetik Offline:** Menyaring skrip/domain iklan dan pelacak di tingkat permintaan web serta menyembunyikan banner iklan dan *transparent click-overlay* di halaman.
- **Pemblokir Pop-Up Cerdas:** Menahan banjir pop-up iklan (`NewWindowRequested`) dan jendela mini liar sambil tetap meloloskan pop-up autentikasi **OAuth / SSO** dan navigasi tautan normal.
- **Indikator Perisai Address Bar:** Menampilkan status proteksi serta jumlah elemen terblokir pada tab aktif beserta popup cepat untuk **Bypass Situs Ini** atau mematikan proteksi sementara. Saat Ad Blocker dinonaktifkan, indikator perisai disembunyikan sepenuhnya agar Address Bar tetap lega.
- **Kontrol & Whitelist:** Atur tingkat blokir (`Standar` / `Agresif`), blokir pop-up, tampilan angka blokir, serta daftar **Whitelist** domain melalui tab **Pengaturan**.

### Jaringan, Audio, Riwayat & Keamanan Lokal
- **Proxy & DNS per Profil:** Konfigurasi **Proxy** (`Direct`, `HTTP`, `SOCKS5`) dan **DNS** (`System`, preset *DNS over HTTPS*, atau *Custom DoH*) terpisah untuk setiap profil.
- **Kontrol Suara Universal & Per Tab:** Atur volume master, mute global, serta pantau atau bisukan suara langsung pada tiap tab (termasuk proses audio turunan WebView2).
- **Riwayat per Profil & Saran Omnibox:** Riwayat kunjungan dipisah per profil, dapat dicari langsung dari Address Bar, dan mendukung pengaturan masa simpan (`7` / `30` / `90` hari atau selamanya).
- **Password Vault Terenkripsi:** Penyimpanan dan *autofill* kata sandi terisolasi per profil di luar folder sesi browsing biasa.
- **Kunci Browser (App Lock):** Perlindungan aplikasi dengan kata sandi utama lokal, dukungan *Auto-Lock Idle* otomatis, jeda proteksi percobaan gagal progresif, dan pintasan cepat `Ctrl + Shift + L`.

### Download Manager, Torrent & Produktivitas
- **Download Manager & Built-in Torrent Engine:** Unduhan HTTP multi-thread dan torrent paralel (`magnet:` maupun `.torrent`) terpadu dalam satu kartu sidebar **Unduhan** yang ringkas dengan menu aksi (`...`), konfirmasi **Hapus dari Disk** ke Recycle Bin, opsi folder `Downloads\Browserin\<NamaProfil>\`, batas kecepatan, *Auto-Stop Seeding*, dan **Proxy Torrent (`SOCKS5`)**.
- **Built-in Media & PDF Viewer:** Buka berkas lokal PDF, video (`MP4`/`WebM`), audio (`MP3`/`WAV`/`FLAC`/`OGG`/`M4A`), dan gambar langsung di **tab Ephemeral terisolasi** tanpa label peran tambahan, lengkap dengan favicon sesuai tipe media serta dukungan asosiasi berkas `.pdf` Windows.
- **Sidebar:** Riwayat, profil, unduhan, workspace, dan pengaturan dapat dibuka dari toolbar. Dual-View memberi ruang untuk kedua pane di samping Developer Toolbox pada jendela lebar.
- **Task Monitor & Crash Recovery:** Pantau penggunaan memori dan PID per profil, serta pulihkan tab yang mengalami crash tanpa mematikan tab lain.
- **Browser Default Windows & Pembuka HTML:** Daftarkan **Browserin** di *Windows Settings -> Default apps* lewat tab **Info** (atau otomatis saat instalasi) dan tentukan profil tujuan (`Profil Default`, `Profil Tab Aktif`, atau `Tab Ephemeral`) saat membuka tautan `HTTP`/`HTTPS` atau berkas `.html`/`.htm` dari aplikasi lain.
- **Zoom, Find-in-Page & Auto-Updater:** Atur zoom independen (`25%`–`300%`) per tab, cari teks dengan `Ctrl + F`, dan periksa pembaruan langsung dari GitHub Releases.

---

## Mulai cepat

1. Pilih rilis stabil untuk Windows atau prarilis lintas OS. Di Windows x64, gunakan installer per pengguna atau ZIP portable. Di Ubuntu x64, gunakan paket `.deb`. Di Mac Apple Silicon, buka `.dmg` dan salin Browserin ke Applications. [Rilis stabil resmi](https://github.com/insansimple/browserin/releases/latest) | [Semua rilis resmi](https://github.com/insansimple/browserin/releases) | [Prarilis Gar07](https://github.com/Gar07/browserin/releases)
2. Jalankan **Browserin**, buat profil peran pertama Anda (misal `Admin` dan `User`), lalu buka tab berdampingan tanpa bentrok login.
3. Aktifkan **Mode Developer** di Windows untuk membuka Developer Toolbox dan DevTools. Di Linux dan macOS, buka menu pustaka untuk Web Inspector dan pilihan lebar viewport per tab. [Matriks fitur](docs/PLATFORMS.md)

## Pengembangan proyek

Lihat pembagian tanggung jawab komponen, pemisahan data profil, dan alur fork ke upstream di [PROJECTS.md](PROJECTS.md). Perkembangan fitur dari rancangan pemilik dicatat dalam [roadmap](docs/ROADMAP.md). Siapkan perubahan melalui [panduan kontribusi](CONTRIBUTING.md) dan gunakan [kanal privat](SECURITY.md) untuk melaporkan kerentanan.

---

## Pintasan Windows

| Pintasan | Fungsi |
| --- | --- |
| `Ctrl + T` | Buka tab baru sesuai role tab aktif |
| `Ctrl + Shift + T` | Buka kembali tab web reguler yang terakhir ditutup |
| `Ctrl + Shift + A` | Cari tab terbuka berdasarkan judul, URL, atau nama profil |
| `Ctrl + Shift + N` | Buka tab Ephemeral (anonim terisolasi) |
| `Ctrl + N` | Buka jendela Browserin baru |
| `Ctrl + W` | Tutup tab aktif |
| `Ctrl + Tab` / `Ctrl + Shift + Tab` | Pindah ke tab berikutnya / sebelumnya |
| `Ctrl + L` | Fokus ke Address Bar |
| `Ctrl + Shift + L` | Kunci browser (*Browser Lock*, bila diaktifkan) |
| `Ctrl + H` | Buka sidebar Riwayat profil aktif |
| `Ctrl + D` | Simpan atau edit bookmark halaman aktif |
| `Ctrl + Shift + B` | Buka/tutup sidebar kiri **Bookmark** |
| `Ctrl + F` | Cari teks di halaman (*Find-in-Page*) |
| `Ctrl + +` / `Ctrl + -` / `Ctrl + 0` | Perbesar / Perkecil / Reset Zoom tab |
| `F5` / `Ctrl + R` | Muat ulang halaman |
| `F11` | Masuk / keluar mode layar penuh (*Fullscreen*) |
| `Ctrl + Shift + M` | Buka/tutup **Mobile Sim** tab aktif (Mode Developer) |
| `F12` | Buka/tutup Developer Tools tab aktif (Mode Developer) |

---

## Keamanan dan privasi

- **Data tersimpan lokal:** Build resmi Windows memakai `%LOCALAPPDATA%\com.browserin.browser` dan `%APPDATA%\com.browserin.browser` untuk data aplikasi dan profil. Build fork memakai direktori tersendiri. [Arsitektur penyimpanan](docs/ARCHITECTURE.md)
- **Penyimpanan Sandi Terproteksi:** *Browser Lock* dan *Password Vault* per profil diamankan dan terenkripsi secara lokal.
- **Isolasi Sesi Ketat:** Situs web berjalan di lingkungan WebView2 per profil dengan jembatan pesan tervalidasi tanpa mengekspos API sistem host secara bebas.

---

<details>
<summary><strong>Untuk Developer: Cara Build & Uji dari Source</strong></summary>

### Prasyarat
- Windows x64 dengan Microsoft Edge WebView2 Runtime. [Versi yang sudah diuji](docs/id/PLATFORM.md)
- Rust (stable)

### Struktur repositori
- `core/` (`roletab_core`) - Logika inti: manajemen profil, workspace, riwayat, download HTTP & torrent, Password Vault, Browser Lock, Ad Blocker engine, *responsive split* & *mobile simulation*, state, dan FFI.
- `desktop/` (`browserin`) - Shell native Windows (Win32 + Direct2D/DirectWrite + WebView2 COM host).
- `ports/desktop/` (`browserin-webkit`) - Shell Tao/Wry untuk WebKitGTK di Linux dan WKWebView di macOS.
- `packaging/windows/` - Konfigurasi installer Inno Setup 6 (`browserin.iss`).
- `packaging/unix/` - Paket Debian, image macOS, dan fixture paket.

```powershell
# 1. Jalankan seluruh unit & integration test workspace (core & desktop)
cargo test --workspace --locked

# 2. Jalankan mode development
cargo run -p browserin --locked

# 3. Build binary release Windows (target/release/browserin.exe)
cargo build --release -p browserin --locked

# 4. (Opsional) Build installer Windows memakai Inno Setup 6 (output ke dist/Browserin-win-x64-setup.exe)
iscc "/DAppVersion=1.1.0" packaging/windows/browserin.iss
```

</details>

## Komunitas

[Kontributor](https://github.com/insansimple/browserin/graphs/contributors) | [Riwayat bintang](https://www.star-history.com/#insansimple/browserin&Date) | [Audit repositori](docs/REPOSITORY_AUDIT.md)
