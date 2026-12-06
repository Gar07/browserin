<div align="center">

<img src="assets/icon.png" alt="Browserin Logo" width="96" height="96" />

# Browserin — Multi-Role & Dual-View Browser

**Satu jendela browser, banyak identitas role secara bersamaan tanpa bentrok sesi.**

[![Halaman Releases](https://img.shields.io/github/v/release/insansimple/browserin?style=for-the-badge&label=Releases&color=0f766e)](https://github.com/insansimple/browserin/releases)

</div>

---

## Apa Itu Browserin?

Pernah merasa lelah karena harus terus **login-logout**, membuka banyak jendela *Incognito*, atau memasang tiga browser berbeda hanya untuk menguji akun **Admin**, **Kasir**, dan **User** di aplikasi web yang sama?

**Browserin** adalah browser desktop ringan untuk **Windows 10 & Windows 11** di mana **setiap tab dapat terikat ke profil peran (role) yang berbeda**. Cookies, LocalStorage, dan sesi login setiap profil terpisah 100%, namun tetap tersusun rapi dalam satu jendela tab seperti Chrome atau Edge.

---

## Tangkapan Layar

### 1. Multi-Profile Session Isolation (Beberapa Role dalam 1 Jendela)
Dua profil terpisah (**Admin** dan **Warga**) aktif bersamaan di satu strip tab dengan sesi login dan cookies masing-masing yang terisolasi:

![Multi-Profile Session Isolation](screenshots/multi-profile.png)

### 2. Dual-View Responsive QA (Desktop Monitor + Mobile Smartphone)
Bandingkan tata letak Desktop dan Mobile berdampingan dalam satu navigasi dan satu sesi login yang sama, lengkap dengan preset ukuran, *Mobile UA*, serta opsi *Sync Scroll*, *Sync Input*, dan *Sync Click*:

![Dual-View Responsive QA](screenshots/dual-veiw-responsive-qa.png)

---

## Mengapa Pakai Browserin? (Kegunaan Nyata)

| Masalah di Browser Biasa | Solusi di Browserin |
| --- | --- |
| Login akun baru menimpa sesi akun lama di tab sebelah | Setiap profil punya ruang data terisolasi (`.data_directory()`); buka **Admin** dan **User** berdampingan tanpa saling ganggu |
| Menguji 2–3 akun anonim baru berulang kali merepotkan | Mode **Ephemeral** membuat ruang sesi sekali pakai yang terpisah per tab dan otomatis bersih saat ditutup |
| Harus membuka ulang banyak tab satu per satu tiap pagi | Simpan kombinasi tab & URL favorit ke **Workspace**, lalu buka semua role sekaligus dalam **1 klik** |
| Membuka banyak tab menguras RAM laptop | **Smart Tab Sleep** menidurkan tab latar belakang yang diam otomatis, tetap menjaga tab **Audio** atau yang di-**Pin** |
| Perlu mengetes akses lewat jaringan/VPN berbeda | Setiap profil dapat memakai pengaturan **Proxy** masing-masing (`Direct`, `HTTP`, atau `SOCKS5`) |

### Cocok Untuk:
- **QA Engineer & Tester:** Menguji alur RBAC end-to-end (misalnya pengajuan oleh *Staff* $\rightarrow$ persetujuan *Manager* $\rightarrow$ cek laporan oleh *Admin*) secara langsung dalam hitungan detik.
- **Full-Stack & Frontend Developer:** Menguji `localhost` atau staging lintas akun/role lengkap dengan **DevTools (`F12`)** di tiap tab.
- **Tim Operasional & Multi-Akun:** Mengelola beberapa akun dashboard SaaS, portal internal, atau marketplace dalam satu aplikasi yang rapi tanpa tertukar sesi.

---

## Fitur Unggulan

- **Dual-View Responsive (Desktop + Mobile):** Uji tampilan desktop (bingkai monitor berskala proporsional) dan smartphone (`360 px` / `390 px` / `430 px` skala `1:1`) bersebelahan dalam satu sesi login dan navigasi, lengkap dengan *Mobile UA*, opsi *Sync Scroll* / *Sync Input* / *Sync Click*, dan pemilih *DevTools*.
- **Profil Role Berwarna & Terisolasi:** Bedakan setiap tab secara instan lewat badge warna role (`adm`, `usr`, `eph`, dll.).
- **Proxy, DNS over HTTPS (DoH) & Kata Sandi per Profil:** Atur Proxy (`Direct`, `HTTP`, `SOCKS5`), DNS khusus (`System`, preset DoH, atau Custom), serta kelola simpan/autofill kredensial terenkripsi lokal (DPAPI) terisolasi per profil.
- **1-Klik Multi-Role Workspace:** Simpan kumpulan tab role + URL aktif menjadi preset dan luncurkan ulang kapan saja.
- **Klik Kanan Tautan ke Profil Lain:** Klik kanan link di halaman Admin $\rightarrow$ *Buka Link di Profil* $\rightarrow$ langsung buka di tab User atau Ephemeral.
- **Export & Import Profil (`.zip`):** Pindahkan profil beserta sesi login, proxy, dan pengaturan DNS antar komputer tim dengan aman.
- **Task Monitor & Crash Recovery:** Pantau pemakaian RAM & PID per profil, dan pulihkan tab yang crash tanpa mematikan tab lainnya.
- **Download Manager & Built-in Torrent Engine:** Unduhan multi-thread HTTP dan torrent (`magnet:` maupun `.torrent`) terpadu dalam satu sidebar **Unduhan**, lengkap dengan perapian folder `Downloads\Browserin\<NamaProfil>\`, batas kecepatan, opsi *Auto-Stop Seeding*, serta dukungan **Proxy Torrent (`SOCKS5`)**.
- **Floating Sidebar Overlay:** Panel Riwayat, Unduhan, Workspace, dan Monitor/Setelan tampil mengambang di atas halaman tanpa mengubah ukuran viewport web yang sedang dibuka.
- **Zoom & Find-in-Page (`Ctrl+F`) per Tab:** Atur zoom independen (`25%`–`300%`) dan cari teks di halaman dengan cepat.
- **OAuth / SSO Popup Friendly & Auto-Updater:** Login Google/Microsoft/Auth0 via `window.open()` berjalan normal sesuai sesi tab pemanggil, lengkap dengan pemeriksaan pembaruan otomatis dari halaman rilis GitHub.

---

## Cara Mulai Cepat

1. Unduh paket rilis terbaru dari halaman **[Releases](https://github.com/insansimple/browserin/releases/latest)**:
   - **Installer (`Browserin-win-x64-setup.exe`):** Pemasangan resmi per akun pengguna tanpa hak Administrator (lengkap dengan shortcut Start Menu/Desktop & uninstaller).
   - **Portable (`Browserin-win-x64.exe` atau `.zip`):** File tunggal siap dijalankan langsung tanpa instalasi.
2. Jalankan **Browserin**, buat profil pertama Anda (misal `Admin` merah dan `User` biru), lalu buka tab berdampingan tanpa bentrok login.

---

## Pintasan Keyboard

| Pintasan | Fungsi |
| --- | --- |
| `Ctrl + T` | Buka tab baru sesuai role tab aktif |
| `Ctrl + Shift + N` | Buka tab Ephemeral (anonim terisolasi) |
| `Ctrl + W` | Tutup tab aktif |
| `Ctrl + Tab` / `Ctrl + Shift + Tab` | Pindah antar tab |
| `Ctrl + L` | Fokus ke Address Bar |
| `Ctrl + F` | Cari teks di halaman (`Find-in-Page`) |
| `Ctrl + +` / `Ctrl + -` / `Ctrl + 0` | Perbesar / Perkecil / Reset Zoom tab |
| `F5` / `Ctrl + R` | Muat ulang halaman |
| `F12` | Buka Developer Tools tab aktif |

---

## Keamanan & Privasi

- **100% Lokal:** Seluruh sesi login, cookies, preferensi, DNS profil, kata sandi terenkripsi (Windows DPAPI), dan workspace hanya tersimpan di direktori lokal Windows Anda (`%LOCALAPPDATA%\com.browserin.browser` & `%APPDATA%\com.browserin.browser`).
- **Isolasi Sesi Ketat:** Situs web berjalan di lingkungan WebView2 per profil dengan kontrol jembatan tervalidasi tanpa membuka API sistem host secara bebas.

---

<details>
<summary><strong>Untuk Developer: Cara Build & Uji dari Source</strong></summary>

### Prasyarat
- Windows 10 / 11 (x64) dengan Microsoft Edge WebView2 Runtime
- Rust (stable)

```powershell
# 1. Jalankan seluruh unit & QA suite workspace (core & desktop)
cargo test --workspace

# 2. Jalankan mode development
cargo run -p browserin

# 3. Build binary release Windows (target/release/browserin.exe)
cargo build --release -p browserin

# 4. (Opsional) Build installer Windows memakai Inno Setup 6 (output ke dist/Browserin-win-x64-setup.exe)
iscc "/DAppVersion=1.0.1" packaging/windows/browserin.iss
```

</details>
