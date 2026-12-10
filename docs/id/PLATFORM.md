# Dukungan platform

[English](../PLATFORMS.md) | [Panduan pengguna](PENGGUNAAN.md)

| Platform | Bukti kandidat `v1.1.0-rc.1` | Fitur utama |
|---|---|---|
| Windows 11 x64 | Uji pemasangan dan rollback. | Profil, Ephemeral, pustaka, pemulihan sesi, unduhan, vault, filter konten, dan Toolbox. |
| Ubuntu 24.04 x64 | Uji paket `.deb` dan probe isolasi WebKitGTK. | Profil, Ephemeral, popup, pustaka, pemulihan sesi, unduhan dasar, inspektor dan viewport. |
| macOS Apple Silicon | Uji paket di macOS 26 dan probe isolasi di macOS 15. Minimum aplikasi 14. | Cakupan preview WebKit seperti Linux. |

PDF, media, jaringan, dan integrasi desktop mengikuti kemampuan engine dan sistem. Unduhan Linux mengikuti folder Unduhan sistem. Di macOS, berkas masuk ke `Downloads/Browserin` atau `Downloads/Browserin Preview`. [Matriks terperinci](../PLATFORMS.md) | [Hasil paket](https://github.com/insansimple/browserin/actions/runs/48316859149) | [Probe WebKit](https://github.com/insansimple/browserin/actions/runs/48316872709)

Windows 10 22H2 dan Ubuntu 22.04 adalah kandidat pengujian tambahan. Paket Ubuntu 24.04 memakai `libgtk-3-0t64`, sehingga dukungan Ubuntu 22.04 memerlukan validasi dependensi dan build pada rilis tersebut. Ventura belum memenuhi desain penyimpanan profil persisten saat ini karena API data store ber-ID mulai tersedia di macOS 14. Windows 7, 8, dan 8.1 berada di luar jalur rilis modern. [Microsoft](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-supported-operating-systems) | [Apple](https://developer.apple.com/documentation/webkit/wkwebsitedatastore/init(foridentifier:)) | [Advisori WebKitGTK](https://webkitgtk.org/security.html)
