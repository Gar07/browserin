# Dukungan platform

[English](../PLATFORMS.md) | [Panduan pengguna](PENGGUNAAN.md)

| Platform | Bukti prarilis Gar07 `v1.1.0-rc.3` | Fitur utama |
|---|---|---|
| Windows 11 x64 | Uji pemasangan dan rollback. | Profil, Ephemeral, pustaka, pemulihan sesi, unduhan, vault, filter konten, dan Toolbox. |
| Ubuntu 24.04 x64 | Uji paket `.deb` dan probe isolasi WebKitGTK. | Profil, Ephemeral, popup, pustaka, pemulihan sesi, unduhan dasar, inspektor dan viewport. |
| Ubuntu 22.04 x64 | Paket `.deb` yang sama lulus uji pemasangan bersih, peluncuran, unduhan, dan penghapusan. | Cakupan preview WebKitGTK seperti Ubuntu 24.04. |
| macOS Apple Silicon | Uji paket di macOS 26 dan probe isolasi di macOS 15. Minimum aplikasi 14. | Cakupan preview WebKit seperti Linux. |

PDF, media, jaringan, dan integrasi desktop mengikuti kemampuan engine dan sistem. Unduhan Linux mengikuti folder Unduhan sistem. Di macOS, berkas masuk ke `Downloads/Browserin` atau `Downloads/Browserin Preview`. [Matriks terperinci](../PLATFORMS.md) | [Hasil paket](https://github.com/Gar07/browserin/actions/runs/48500577096) | [Probe WebKit](https://github.com/Gar07/browserin/actions/runs/48500520986)

Windows 10 22H2 x64 tetap menjadi target pengujian. Dukungan Ventura memerlukan desain yang mempertahankan isolasi profil persisten saat popup login dan restart. API data store ber-ID yang dipakai Browserin tersedia mulai macOS 14. Windows 7, 8, dan 8.1 berada di luar jalur rilis modern. [Microsoft](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-supported-operating-systems) | [Apple](https://developer.apple.com/documentation/webkit/wkwebsitedatastore/init(foridentifier:)) | [Advisori WebKitGTK](https://webkitgtk.org/security.html)
