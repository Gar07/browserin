> **Browserin Lab** adalah build uji Gar07. Profil, kunci vault, dan pembaruannya terpisah dari Browserin resmi dan Preview. [Panduan pengujian Lab](docs/id/RILIS.md) · [Rilis fork](https://github.com/Gar07/browserin/releases). Tautan rilis resmi di bawah mengarah ke proyek pemilik.

<div align="center">

<img src="assets/icon.png" alt="Browserin Logo" width="96" height="96" />

# Browserin — Multi-Role & Dual-View Browser

**Satu jendela browser, banyak identitas role secara bersamaan tanpa bentrok sesi — di Windows, Linux, dan macOS.**

[English](README.en.md) | [Panduan pengguna](docs/id/PENGGUNAAN.md) | [Dukungan platform](docs/id/PLATFORM.md) | [Arsitektur](PROJECTS.md) | [Build dan rilis](docs/id/RILIS.md) | [Kontribusi](CONTRIBUTING.md)

<a href="https://github.com/insansimple/browserin/releases/latest"><img src="https://badgen.net/github/release/insansimple/browserin?icon=github&label=Releases&color=0f766e&scale=1.15" alt="Halaman Releases" /></a>
&nbsp;
<a href="https://github.com/insansimple/browserin/releases"><img src="https://badgen.net/github/assets-dl/insansimple/browserin/total?icon=github&label=Downloads&color=0369a1&scale=1.15" alt="Total Downloads" /></a>

</div>

---

## Apa Itu Browserin?

Pernah merasa lelah karena harus terus **login-logout**, membuka banyak jendela *Incognito*, atau memasang beberapa browser sekaligus hanya untuk membuka akun **Admin**, **Kasir**, dan **User** di aplikasi web yang sama?

**Browserin** adalah browser desktop lintas platform untuk membuka banyak akun secara paralel dan menguji aplikasi web secara menyeluruh. Setiap tab dapat berjalan dengan profil peran yang berbeda—memisahkan cookies, penyimpanan situs, riwayat, dan kata sandi—sementara tab **Ephemeral** menyediakan sesi sementara yang terhapus otomatis saat ditutup.

Baik di **Windows**, **Ubuntu Linux**, maupun **macOS Apple Silicon**, **Mode Kasual** dipakai untuk browsing harian yang bersih, sementara **Mode Developer** menghadirkan **Developer Toolbox** terpadu (**Dual-View**, **Mobile Sim**, **Web Diagnostics**, dan **DevTools `F12`**). [Status dukungan platform](docs/id/PLATFORM.md)

---

## Tangkapan Layar Browserin

### 1. Multi-Profile Session Isolation & Tab Strip Modern
Buka profil **Admin**, **User**, dan tab **Ephemeral** secara paralel dalam satu strip tab bergaya desktop modern, lengkap dengan panel **Profil Peran** dan ukuran penyimpanan riil per profil:

![Multi-Profile Session Isolation](docs/media/browserin-multi-profile.png)

### 2. Bookmark Multi-Role (Sidebar Kiri & Akses Pojok Kiri Atas)
Kelola bookmark per profil atau lintas profil dari tombol pojok kiri atas (`Ctrl + Shift + B`) dengan tab filter **Profil Aktif** / **Semua** serta impor/ekspor `bookmarks.html`:

![Bookmark Sidebar Browserin](docs/media/browserin-bookmarks.png)

### 3. Dual-View Responsive QA (Desktop Monitor + Mobile Smartphone)
Bandingkan tata letak Desktop dan Mobile berdampingan dalam satu sesi login yang sama, lengkap dengan preset lebar perangkat, *Mobile UA*, serta *Sync Scroll*, *Sync Input*, *Sync Click*, dan DevTools masing-masing pane:

![Dual-View Responsive QA](docs/media/browserin-dual-view.png)

### 4. Developer Toolbox & Web Diagnostics Terintegrasi
Kelola **Dual-View**, **Mobile Sim**, **DevTools**, dan **Web Diagnostics** (`4G`, `3G`, `Offline`, `Strict Offline`, plus metrik navigasi per pane) langsung di **Konfigurasi Space** sidebar kanan:

![Developer Toolbox dan Web Diagnostics](docs/media/browserin-toolbox.png)

[Lihat demo alur Dual-View, Toolbox & Mobile Sim (GIF)](docs/media/browserin-toolbox-demo.gif)

### 5. Mobile Sim (Simulasi Perangkat Mobile, Sentuhan & Lokasi GPS)
Uji halaman dalam frame perangkat (`iPhone SE` / `15 Pro` / `15 Pro Max`, `Pixel 8`, `Galaxy S24`, `iPad Mini`, atau ukuran custom) dengan rotasi *Portrait/Landscape*, sentuhan, *Virtual Keyboard*, skema warna *Dark/Light*, skala zoom, dan *spoofing* koordinat GPS:

![Mobile Sim](docs/media/browserin-mobile-sim.png)

---

## Mengapa Pakai Browserin?

| Masalah di Browser Biasa | Solusi di Browserin |
| --- | --- |
| Login akun baru menimpa sesi akun lama di tab sebelah | Setiap profil punya ruang penyimpanan terisolasi; buka **Admin** dan **User** berdampingan tanpa saling ganggu |
| Menguji akun sementara berulang kali merepotkan | Mode **Ephemeral** membuat sesi sekali pakai yang terpisah per tab dan otomatis dibersihkan saat tab ditutup |
| Harus membuka ulang banyak tab satu per satu tiap hari | Simpan kombinasi tab role & URL favorit ke **Workspace**, lalu buka semuanya dalam **1 klik** |
| Membuka banyak tab menguras RAM laptop | **Smart Tab Sleep** menidurkan tab latar belakang yang diam otomatis, sambil tetap menjaga tab **Audio** atau yang di-**Pin** |
| Situs penuh iklan dan pop-up liar mengganggu pengujian maupun browsing | **Ad Blocker** offline memblokir iklan jaringan, elemen kosmetik, dan pop-up liar tanpa mengganggu pop-up login **OAuth / SSO** |
| Perlu mengetes akses lewat jaringan/VPN berbeda | Setiap profil bisa memakai **Proxy** (`Direct`, `HTTP`, `SOCKS5`) dan **DNS over HTTPS (DoH)** masing-masing |

### Cocok Untuk:
- **QA Engineer & Tester:** Menguji alur RBAC end-to-end serta responsivitas Desktop vs Mobile dan simulasi jaringan dalam satu jendela.
- **Full-Stack & Frontend Developer:** Menguji `localhost` atau staging lintas role dengan **Mode Developer**, **Dual-View**, **Mobile Sim**, dan **DevTools (`F12`)**.
- **Tim Operasional & Pengguna Multi-Akun:** Mengelola beberapa dashboard SaaS, portal internal, atau marketplace secara paralel tanpa tertukar sesi.

---

## Fitur Utama (Windows, Linux & macOS)

### Isolasi Multi-Profil, Bookmark & Manajemen Tab
- **Profil Role Berwarna & Pencarian Cepat:** Bedakan tiap tab melalui badge warna role, dengan pencarian cepat di sidebar **Profil Peran**, **Riwayat**, **Bookmark**, dan **Unduhan**.
- **Tab Ephemeral & Pewarisan Popup:** Tab sementara terisolasi penuh; popup autentikasi OAuth/SSO tetap mewarisi profil tab pembukanya.
- **1-Klik Workspace & Pemulihan Sesi:** Simpan tab aktif menjadi preset **Workspace**, buka kembali tab tertutup (`Ctrl + Shift + T`), atau cari tab terbuka (`Ctrl + Shift + A`).
- **Bookmark Multi-Role (`Ctrl + D` / `Ctrl + Shift + B`):** Simpan bookmark per profil atau untuk semua profil, saran otomatis di Address Bar, serta impor/ekspor `bookmarks.html`.
- **Export/Import Profil (`.zip`) & Kontrol Cache:** Pindahkan profil antar perangkat, bersihkan cache tanpa menghapus cookie login, atau atur batas ukuran cache otomatis (`64`–`512 MB`).
- **Smart Tab Sleep, Audio Guard & Bahasa UI:** Tidurkan tab diam secara otomatis, jaga tab yang memutar audio/disematkan, atur mute per tab, dan ganti bahasa UI **Indonesia / English** secara instan.

### Mode Kasual & Mode Developer (`Developer Toolbox`)
- **Mode Kasual (Default):** Antarmuka bersih dengan 5 panel utama (**Riwayat**, **Unduhan**, **Workspace**, **Profil Peran**, dan **Monitor & Setelan**).
- **Mode Developer:** Mengaktifkan tombol **Developer Toolbox** dengan **Konfigurasi Space** terintegrasi untuk **Dual-View**, **Mobile Sim**, **Web Diagnostics** (`4G`, `3G`, `Offline`, `Strict Offline`), dan **DevTools (`F12`)**. Saat keluar ke mode normal, seluruh simulasi ukuran/UA/jaringan dipulihkan penuh ke desktop. [Panduan pengujian web](docs/id/PENGGUNAAN.md#pengujian-web-mode-developer)

### Privasi, Ad Blocker, Unduhan & Keamanan Lokal
- **Ad Blocker & Pemblokir Pop-Up Offline:** Saring iklan jaringan, elemen kosmetik, dan pop-up liar (mode **Standar** / **Agresif** + **Bypass Situs** lewat ikon perisai di Address Bar).
- **Proxy, DoH, Download Manager & Torrent:** Konfigurasi Proxy & DoH terpisah per profil, unduhan HTTP multi-segmen serta torrent (`magnet:` / `.torrent` + proxy SOCKS5) dalam satu kartu **Unduhan** dengan opsi **Hapus dari Disk** ke Trash/Recycle Bin.
- **Built-in Media & PDF Viewer:** Buka berkas lokal `.pdf`, video, audio, dan gambar langsung di tab Ephemeral terisolasi dengan ikon media yang sesuai.
- **Brankas Sandi & App Lock Lokal:** Tangkapan login otomatis dengan prompt non-blocking, autofill per origin terverifikasi, proteksi brankas lokal terisolasi per profil, dan **Kunci Browser (`Ctrl + Shift + L`)** dengan auto-lock idle.

---

## Mulai Cepat

1. Unduh rilis sesuai sistem operasi Anda (`Browserin-win-x64-setup.exe` / `.zip` di Windows, `Browserin-linux-x64.deb` di Ubuntu x64, atau `Browserin-macos-arm64.dmg` di macOS Apple Silicon). [Rilis stabil resmi](https://github.com/insansimple/browserin/releases/latest) | [Semua rilis resmi](https://github.com/insansimple/browserin/releases)
2. Jika sebelumnya memakai Browserin `v1.1.x`, profil, bookmark, riwayat, preferensi, dan kata sandi Anda dimigrasikan otomatis saat pertama kali dibuka dengan salinan cadangan aman untuk rollback.
3. Buat profil peran pertama Anda (misal `Admin` dan `User`), buka tab berdampingan, atau aktifkan **Mode Developer** di **Monitor & Setelan** untuk mencoba Dual-View dan Mobile Sim.

## Pengembangan Proyek

Lihat arsitektur data di [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), pembagian komponen di [PROJECTS.md](PROJECTS.md), dan peta fitur di [docs/ROADMAP.md](docs/ROADMAP.md). Kontribusi melalui [CONTRIBUTING.md](CONTRIBUTING.md) dan laporan keamanan privat melalui [SECURITY.md](SECURITY.md).

---

## Pintasan Keyboard

| Pintasan | Fungsi |
| --- | --- |
| `Ctrl + T` | Buka tab baru sesuai role tab aktif |
| `Ctrl + Shift + T` | Buka kembali tab web reguler yang terakhir ditutup |
| `Ctrl + Shift + A` | Cari tab terbuka berdasarkan judul, URL, atau profil |
| `Ctrl + Shift + N` | Buka tab Ephemeral (anonim terisolasi) |
| `Ctrl + N` | Buka jendela Browserin baru |
| `Ctrl + W` | Tutup tab aktif |
| `Ctrl + Tab` / `Ctrl + Shift + Tab` | Pindah ke tab berikutnya / sebelumnya |
| `Ctrl + L` | Fokus ke Address Bar |
| `Ctrl + Shift + L` | Kunci browser (*App Lock*, bila diaktifkan) |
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

<details>
<summary><strong>Untuk Developer: Cara Build & Uji dari Source</strong></summary>

### Prasyarat Build
- Rust (stable) & `Cargo.lock`
- Variabel environment `CEF_PATH` yang menunjuk ke direktori distribusi Chromium Embedded Framework (`158.1.1`) sesuai OS target (`Windows x64`, `Ubuntu Linux x64`, atau `macOS arm64`).

### Struktur Repositori
- `core/` (`roletab_core`) — Logika bisnis inti lintas OS (profil, bookmark, riwayat, workspace, download & torrent, vault sandi, lock, adblock, responsive & mobile sim, state).
- `ports/desktop-cef/` (`browserin-cef`) — Shell desktop terpadu lintas OS (`Windows`, `Linux`, `macOS`), bundle helper, migrasi `v1.1.x`, dan skrip pemaketan `.exe`/`.zip`/`.deb`/`.dmg`.
- `desktop/` & `ports/desktop/` — Implementasi legacy `v1.1.x`, dipertahankan hingga cutover akhir `v2.0.0`.

```powershell
# Uji dan buat bundel Windows x64
cargo test --manifest-path core/Cargo.toml --locked
cd ports/desktop-cef
cargo test --locked
# Windows x64
cargo rustc --locked --release --lib --crate-type=cdylib
cargo run --locked --bin bundle-app -- --release -o dist
```

Jalankan `dist/browserin-cef.exe` bersama DLL di folder yang sama agar sandbox Windows aktif. Lihat [panduan build Linux dan macOS](docs/id/RILIS.md).

</details>

## Komunitas

[Kontributor](https://github.com/insansimple/browserin/graphs/contributors) | [Riwayat bintang](https://www.star-history.com/#insansimple/browserin&Date)

## Lisensi

Browserin dilisensikan di bawah **Apache License, Version 2.0** — lihat [LICENSE](LICENSE) dan [NOTICE](NOTICE). Komponen pihak ketiga (CEF/Chromium, WebView2/WebKit sistem, Inno Setup) tetap berada di bawah lisensi masing-masing; lihat [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
