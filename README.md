<div align="center">

<img src="assets/icon.png" alt="Browserin Logo" width="96" height="96" />

# Browserin — Multi-Role & Dual-View Browser

**Satu jendela browser, banyak identitas role secara bersamaan tanpa bentrok sesi.**

[English](README.en.md) | [Berkontribusi](CONTRIBUTING.md) | [Keamanan](SECURITY.md) | [Changelog](CHANGELOG.id.md)

<a href="https://github.com/insansimple/browserin/releases/latest"><img src="https://badgen.net/github/release/insansimple/browserin?icon=github&label=Releases&color=0f766e&scale=1.15" alt="Halaman Releases" /></a>
&nbsp;
<a href="https://github.com/insansimple/browserin/releases"><img src="https://badgen.net/github/assets-dl/insansimple/browserin/total?icon=github&label=Downloads&color=0369a1&scale=1.15" alt="Total Downloads" /></a>

</div>

---

## Apa Itu Browserin?

Pernah merasa lelah karena harus terus **login-logout**, membuka banyak jendela *Incognito*, atau memasang beberapa browser sekaligus hanya untuk membuka akun **Admin**, **Kasir**, dan **User** di aplikasi web yang sama?

**Browserin** adalah browser desktop ringan untuk **Windows 10 & Windows 11** yang mengikat setiap tab ke profil peran (*role*) yang berbeda. Cookies, `LocalStorage`, riwayat, kata sandi, Proxy, hingga DNS tiap profil terpisah 100%, namun tetap tersusun rapi dalam satu jendela tab bergaya browser desktop modern.

Browserin tersedia dalam **Mode Kasual** yang ringkas untuk pemakaian harian maupun **Mode Developer** dengan **Developer Toolbox** khusus untuk pengujian aplikasi web dan responsivitas.

---

## Tangkapan Layar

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

## Fitur Utama

### Isolasi Multi-Profil & Manajemen Tab
- **Profil Role Berwarna & Pencarian Cepat:** Bedakan tiap tab secara instan melalui badge warna role (`Admin`, `User`, `Ephemeral`, dan profil kustom), lengkap dengan fitur pencarian cepat di sidebar **Kelola Profil**, **Riwayat**, dan **Unduhan**.
- **Tab Ephemeral:** Tab anonim terisolasi yang berjalan in-private WebView2 — data sesi hanya di memori, tidak ditulis ke disk, dan hilang saat tab ditutup.
- **1-Klik Multi-Role Workspace:** Simpan kumpulan tab role + URL aktif menjadi preset dan luncurkan kembali kapan saja.
- **Bookmark Multi-Role (Sidebar Kiri & Tombol Pojok Kiri Atas):** Simpan bookmark (`Ctrl + D` / ikon bintang Omnibox) dengan pilihan folder, target profil pembuka, dan opsi **Hanya Untuk Profil**, lengkap dengan pencarian, saran Address Bar, Impor/Ekspor `bookmarks.html` Chrome/Edge, serta akses cepat dari pojok kiri atas (`Ctrl + Shift + B`).
- **Klik Kanan Tautan ke Profil Lain:** Klik kanan tautan di halaman mana pun lalu pilih **Buka Link di Profil** untuk langsung membukanya sebagai peran lain.
- **Export & Import Profil Terenkripsi (`.zip`):** Pindahkan profil beserta data sesi antar perangkat sebagai arsip terenkripsi passphrase (Argon2id + ChaCha20-Poly1305; cache tidak ikut diekspor). Saat impor, pengaturan Proxy/DNS dari arsip selalu direset ke Direct/System demi keamanan — atur ulang secara eksplisit bila diperlukan.
- **Kontrol Cache Profil (`Clear Cache` & Batas Otomatis):** Bersihkan `Cache`, `Code Cache`, dan `GPUCache` per profil atau semua profil tanpa menghapus cookies/login, serta aktifkan batas ukuran profil otomatis (`64`–`512 MB`) di kartu **Privasi & Data**.
- **Smart Tab Sleep & Audio Pin Guard:** Tab idle ditidurkan otomatis sesuai jadwal, tetapi tab yang sedang memutar audio atau disematkan tetap aktif.

### Mode Kasual & Mode Developer (`Developer Toolbox`)
- **Mode Kasual (Default):** Antarmuka bersih dengan 5 panel utama (**Riwayat**, **Profil**, **Unduhan**, **Workspace**, dan **Monitor & Setelan**) tanpa memenuhi layar dengan kontrol teknis.
- **Mode Developer:** Mengaktifkan tombol **Developer Toolbox** dengan tata letak sidebar *split-vertical* (daftar *Tool* di atas dan konfigurasi dinamis di bawah) serta membuka akses **`F12` DevTools**.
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
- **Password Vault Terenkripsi:** Penyimpanan dan *autofill* kata sandi terisolasi per profil di luar folder sesi browsing biasa. Sandi yang disalin dikecualikan dari clipboard history Windows dan dibersihkan otomatis setelah 20 detik (bila tidak berubah), reveal sandi tersembunyi lagi setelah 15 detik, dan penghapusan kredensial meminta konfirmasi.
- **Kunci Browser (App Lock):** Perlindungan aplikasi dengan kata sandi utama lokal (minimal 10 karakter), dukungan *Auto-Lock Idle* otomatis, jeda proteksi percobaan gagal progresif yang tetap berlaku setelah aplikasi di-restart, dan pintasan cepat `Ctrl + Shift + L`.
- **Izin Situs per-Profil:** Permintaan kamera, mikrofon, geolokasi, dan notifikasi ditanya per origin (selalu izinkan / sekali ini / blokir), tersimpan per profil, dan dapat dicabut lewat kartu **Izin Situs** di Pengaturan.

### Download Manager, Torrent & Produktivitas
- **Download Manager & Built-in Torrent Engine:** Unduhan HTTP multi-thread dan torrent paralel (`magnet:` maupun `.torrent`) terpadu dalam satu kartu sidebar **Unduhan** yang ringkas dengan menu aksi (`...`), konfirmasi **Hapus dari Disk** ke Recycle Bin, opsi folder `Downloads\Browserin\<NamaProfil>\`, batas kecepatan, *Auto-Stop Seeding*, dan **Proxy Torrent (`SOCKS5`)**. Segmen unduhan terverifikasi terhadap `Content-Range` serta `ETag`/`Last-Modified` hasil probe (mismatch otomatis memulai ulang sebagai unduhan single-stream), cookie hanya dikirim ke origin unduh, dan redirect https→http ditolak; nama klien torrent yang disiarkan ke peer tidak memuat versi.
- **Built-in Media & PDF Viewer:** Buka berkas lokal PDF, video (`MP4`/`WebM`), audio (`MP3`/`WAV`/`FLAC`/`OGG`/`M4A`), dan gambar langsung di **tab Ephemeral terisolasi** tanpa label peran tambahan, lengkap dengan favicon sesuai tipe media serta dukungan asosiasi berkas `.pdf` Windows.
- **AI Assistant (Perchance):** Tombol **AI Assistant** (ikon sparkles) di navigation bar membuka sidebar kanan dengan dua tab: **Chat** dan **Image Generator**. Prompt diproses oleh controller WebView2 tersembunyi (headless) yang memuat generator Perchance terkait di profil aktif — halaman Perchance tidak dibuka sebagai tab — lalu hasil streaming/gambar dilempar kembali ke sidebar (gambar disimpan ke folder `browserin-ai` di direktori unduhan). Kotak prompt multi-line (Enter = baris baru, Ctrl+Enter = Kirim) selalu terlihat di bagian atas dengan tombol Kirim/Berhenti tepat di bawahnya; transkrip chat memakai bubble (pesan Anda rata kanan, balasan AI rata kiri) dan hasil gambar tampil langsung sebagai thumbnail dalam grid dua kolom (klik untuk membuka ukuran penuh). Selama gambar dibuat, controller gambar ditampilkan sekilas berukuran penuh di sudut kiri bawah halaman (verifikasi embed Perchance memerlukannya), lalu kembali tersembunyi 1x1 setelah selesai/gagal/dihentikan. Tombol **Tanya AI tentang halaman ini** / **Buat gambar dari halaman ini** mengirim teks halaman aktif (atau teks terpilih) ke AI. Prompt dan teks halaman yang dikirim keluar ke server Perchance.
- **Floating Sidebar Overlay:** Panel **Riwayat**, **Profil**, **Unduhan**, **Workspace**, **Monitor & Setelan**, serta **Developer Toolbox** mengambang di atas halaman tanpa menggeser ukuran viewport web aktif.
- **Task Monitor & Crash Recovery:** Pantau penggunaan memori dan PID per profil, serta pulihkan tab yang mengalami crash tanpa mematikan tab lain.
- **Browser Default Windows & Pembuka HTML:** Daftarkan **Browserin** di *Windows Settings -> Default apps* lewat tab **Info** (atau otomatis saat instalasi) dan tentukan profil tujuan (`Profil Default`, `Profil Tab Aktif`, atau `Tab Ephemeral`) saat membuka tautan `HTTP`/`HTTPS` atau berkas `.html`/`.htm` dari aplikasi lain.
- **Zoom, Find-in-Page & Auto-Updater:** Atur zoom independen (`25%`–`300%`) per tab, cari teks dengan `Ctrl + F`, dan periksa pembaruan langsung dari GitHub Releases (terverifikasi SHA-256 sebelum dipasang).

---

## Cara Mulai Cepat

1. Unduh paket rilis terbaru dari halaman **[Releases](https://github.com/insansimple/browserin/releases/latest)**:
   - **Installer (`Browserin-win-x64-setup.exe`):** Pemasangan resmi per akun pengguna tanpa memerlukan hak Administrator (lengkap dengan shortcut Start Menu / Desktop & uninstaller).
   - **Portable (`Browserin-win-x64.exe` atau `.zip`):** File tunggal siap dijalankan langsung tanpa instalasi.
2. Jalankan **Browserin**, buat profil peran pertama Anda (misal `Admin` dan `User`), lalu buka tab berdampingan tanpa bentrok login.
3. Aktifkan **Mode Developer** di tab **Pengaturan** apabila ingin memakai **Developer Toolbox** (seperti **Dual-View Responsive QA**) dan **`F12` DevTools**.

---

### Memulihkan sesi dengan aman

Aktifkan **Pulihkan sesi** di Pengaturan jika ingin melanjutkan pekerjaan setelah Browserin ditutup. Saat membuka Browserin tanpa alamat tujuan, pilih **Pulihkan**. Jika App Lock aktif, buka kunci terlebih dahulu. Browserin memuat tab aktif dan menunggu sampai Anda memilih tab lain untuk memuat halamannya.

Hanya tab HTTP dan HTTPS dari profil reguler yang masih tersedia yang dapat dipulihkan. Tab Ephemeral, berkas lokal, dan alamat yang menyertakan nama pengguna atau kata sandi tidak disimpan dalam sesi. Alamat lengkap, termasuk parameter kueri, dan judul halaman dapat tersimpan di `session.json` beserta cadangannya. Nonaktifkan fitur ini untuk menghapus kedua berkas.

## Pintasan Keyboard

| Pintasan | Fungsi |
| --- | --- |
| `Ctrl + T` | Buka tab baru sesuai role tab aktif |
| `Ctrl + Shift + N` | Buka tab Ephemeral (anonim terisolasi) |
| `Ctrl + N` | Buka jendela Browserin baru |
| `Ctrl + W` | Tutup tab aktif |
| `Ctrl + Tab` / `Ctrl + Shift + Tab` | Pindah ke tab berikutnya / sebelumnya |
| `Ctrl + Shift + T` | Buka kembali hingga 20 tab reguler terakhir di jendela ini selama profilnya masih ada |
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

## Keamanan & Privasi

- **Penyimpanan Lokal, Tanpa Telemetri Browserin:** Seluruh sesi login, cookies, preferensi, DNS profil, riwayat, Ad Blocker filter/whitelist, kata sandi vault, dan workspace tersimpan lokal di direktori Windows Anda (`%LOCALAPPDATA%\com.browserin.browser` & `%APPDATA%\com.browserin.browser`). Browserin sendiri tidak mengirim telemetri/analytics ke mana pun. Komunikasi keluar yang tetap terjadi:
  - **Browsing itu sendiri** membuka situs yang Anda tuju.
  - **Pencarian omnibox** mengirim query ke mesin pencari terpilih (default: Google; dapat diganti ke Bing/DuckDuckGo di Pengaturan, atau dimatikan sepenuhnya lewat opsi **Tanpa Pencarian** — mengetik teks non-URL lalu akan ditolak dengan pesan, bukan dikirim ke mana pun).
  - **Unduhan** mengambil berkas dari URL sumber.
  - **Torrent** mengumumkan ke peer/DHT dan tetap melakukan seeding hingga auto-stop tercapai (SOCKS5 per profil tersedia).
  - **Cek pembaruan** menghubungi `api.github.com` (repo ini) saat aplikasi dimulai dan saat diminta manual dari tab Info.
  - **DNS-over-HTTPS** mengirim query resolusi nama ke resolver yang dipilih profil.
- **Daftar Filter Adblock Adalah Snapshot Lokal:** Daftar filter bawaan adalah snapshot kurasi lokal yang integritasnya diverifikasi SHA-256 oleh aplikasi sebelum dipakai — bukan daftar EasyList lengkap.
- **Penyimpanan Sandi Terproteksi:** *Browser Lock* dan *Password Vault* per profil diamankan dan terenkripsi secara lokal.
- **Isolasi Sesi Ketat:** Situs web berjalan di lingkungan WebView2 per profil dengan jembatan pesan tervalidasi tanpa mengekspos API sistem host secara bebas.

---

<details>
<summary><strong>Untuk Developer: Cara Build & Uji dari Source</strong></summary>

### Prasyarat
- Windows 10 / 11 (x64) dengan Microsoft Edge WebView2 Runtime
- Rust (stable)

### Struktur Workspace (`app/`)
- `core/` (`roletab_core`) - Logika inti: manajemen profil, workspace, riwayat, download HTTP & torrent, Password Vault, Browser Lock, Ad Blocker engine, *responsive split* & *mobile simulation*, state, dan FFI.
- `desktop/` (`browserin`) - Shell native Windows (Win32 + Direct2D/DirectWrite + WebView2 COM host).
- `packaging/windows/` - Konfigurasi installer Inno Setup 6 (`browserin.iss`).

```powershell
# 1. Jalankan seluruh unit & integration test workspace (core & desktop)
cargo test --workspace

# 2. Jalankan mode development
cargo run -p browserin

# 3. Build binary release Windows (target/release/browserin.exe)
cargo build --release -p browserin

# 4. (Opsional) Build installer Windows memakai Inno Setup 6 (output ke dist/Browserin-win-x64-setup.exe)
iscc "/DAppVersion=1.0.9" packaging/windows/browserin.iss
```

</details>


---

## Lisensi

Browserin dilisensikan di bawah **Apache License, Version 2.0** — lihat [LICENSE](LICENSE) dan [NOTICE](NOTICE). Komponen pihak ketiga (mis. Microsoft Edge WebView2 Runtime dari sistem dan Inno Setup) tetap berada di bawah lisensi masing-masing.

## Komunitas

[Rencana audit & perbaikan](docs/PLAN_AUDIT.md) | [Kontributor](https://github.com/insansimple/browserin/graphs/contributors) | [Riwayat bintang](https://www.star-history.com/#insansimple/browserin&Date) | [Panduan kontribusi](CONTRIBUTING.md) | [Kebijakan keamanan](SECURITY.md)
