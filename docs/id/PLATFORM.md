# Dukungan platform

[English](../PLATFORMS.md) | [Panduan pengguna](PENGGUNAAN.md)

| Platform | Bukti prarilis Gar07 `v1.1.0-rc.4` | Fitur utama |
|---|---|---|
| Windows 11 x64 | Uji lokal pemasangan bersih, upgrade, penghapusan, dan rollback. | Profil, Ephemeral, pustaka, pemulihan sesi, unduhan, vault, filter konten, dan Toolbox. |
| Ubuntu 24.04 x64 | Uji siklus pemasangan paket `.deb` serta probe isolasi profil dan popup. | Profil, Ephemeral, popup, pustaka, pemulihan sesi, unduhan dasar, inspektor, viewport, dan Dual-View. |
| Ubuntu 22.04 x64 | Paket `.deb` yang sama lulus uji unduhan, pemasangan bersih, upgrade, penghapusan, dan rollback. | Cakupan preview WebKitGTK seperti Ubuntu 24.04. |
| macOS Apple Silicon | Uji pemasangan dan isolasi lulus pada macOS 15 dan 26. Aplikasi memerlukan macOS 14 ke atas. | Cakupan preview WebKit seperti Linux. |

PDF, media, jaringan, dan integrasi desktop mengikuti kemampuan engine dan sistem. Unduhan Linux mengikuti folder Unduhan sistem. Di macOS, berkas masuk ke `Downloads/Browserin` atau `Downloads/Browserin Preview`. [Matriks terperinci](../PLATFORMS.md) | [Rilis rc.4](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.4) | [Uji paket](https://github.com/Gar07/browserin/actions/runs/48698555699) | [Probe WebKit](https://github.com/Gar07/browserin/actions/runs/48543912853)

Build pengembangan Linux dan macOS memakai filter bawaan WebKit untuk memblokir permintaan ke domain iklan dan pelacak pihak ketiga. Pengguna dapat mengecualikan situs dari perisai di bilah alamat. Mode Agresif EasyPrivacy, penyembunyian elemen iklan, dan perisai popup masih memakai implementasi Windows. [Panduan filter](PENGGUNAAN.md#filter-konten)

Windows 10 22H2 x64 tetap menjadi target pengujian. Dukungan Ventura memerlukan desain yang mempertahankan isolasi profil persisten saat popup login dan restart. API data store ber-ID yang dipakai Browserin tersedia mulai macOS 14. Windows 7, 8, dan 8.1 berada di luar jalur rilis modern. [Microsoft](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-supported-operating-systems) | [Apple](https://developer.apple.com/documentation/webkit/wkwebsitedatastore/init(foridentifier:)) | [Advisori WebKitGTK](https://webkitgtk.org/security.html)
