# Dukungan platform

[English](../PLATFORMS.md) | [Panduan pengguna](PENGGUNAAN.md)

Browserin kini berjalan di atas satu runtime desktop terpadu untuk Windows, Ubuntu Linux, dan macOS Apple Silicon sehingga seluruh fitur harian, isolasi profil, hingga Developer Toolbox berperilaku identik di ketiga sistem operasi.

| Platform | Format paket | Status kualifikasi & pengujian |
|---|---|---|
| Windows 10 / 11 x64 | Installer per pengguna (`.exe`) dan ZIP portabel | Diuji lokal di Windows 11 x64 dan CI (`windows-latest`): pemasangan bersih, migrasi `v1.1.x`, upgrade, uninstall, dan uji isolasi profil. |
| Ubuntu 22.04 & 24.04 x64 | Paket Debian (`.deb`) | Diuji di CI (`ubuntu-24.04`, `ubuntu-22.04`): siklus `.deb`, smoke test Xvfb, probe isolasi, dan cek migrasi. |
| macOS 14+ Apple Silicon | Disk image (`.dmg` berisi `Browserin.app`) | Diuji di CI (`macos-26`): pasang `.dmg`, verifikasi helper bundle, probe isolasi, dan cek migrasi. Rilis publik memerlukan Apple Developer ID & notarization. |

## Paritas Fitur Lintas OS (`v2.0`)
- **Isolasi Sesi & Tab:** Profil reguler persisten, tab **Ephemeral** terisolasi, pewarisan sesi popup login OAuth/SSO, pemulihan tab tertutup (`Ctrl+Shift+T`), pencarian tab (`Ctrl+Shift+A`), dan pemulihan sesi opsional.
- **Mode Kasual & UI:** Strip tab bergaya browser desktop, sidebar Bookmark (`Ctrl+Shift+B`) dengan filter `Profil Aktif`/`Semua` dan impor/ekspor HTML, Riwayat per profil, Workspace 1-klik, tema Dark/Light, dan bahasa **Indonesia / English**.
- **Developer Toolbox:** **Dual-View** (*Sync Scroll/Input/Click* + DevTools per pane), **Mobile Sim** lengkap (bezel perangkat, Portrait/Landscape, sentuhan, Virtual Keyboard, skema warna, GPS spoofing), serta **Web Diagnostics** (`4G`, `3G`, `Offline`, `Strict Offline`) — semuanya identik di Windows, Linux, dan macOS.
- **Privasi, Unduhan & Produktivitas:** Ad Blocker offline (+ mode Agresif EasyPrivacy & pemblokir pop-up), Proxy (`Direct`/`HTTP`/`SOCKS5`) & DoH per profil, Download Manager & Torrent paralel, built-in PDF/Video/Audio/Gambar Viewer, penyimpanan sandi lokal terlindungi dengan prompt simpan otomatis, serta App Lock.
- **Upgrade & Rollback Aman (`v1.1.x` -> `v2.0`):** Saat pertama kali dijalankan, data profil, bookmark, riwayat, unduhan, preferensi, dan brankas sandi dari `v1.1.x` disalin otomatis secara non-destruktif dengan salinan cadangan agar tetap aman jika perlu rollback.

Windows 7, 8, 8.1 dan macOS di bawah versi 14 berada di luar dukungan sistem modern. Rilis publik macOS memerlukan penandatanganan Apple Developer ID serta notarization agar tidak diblokir Gatekeeper.
