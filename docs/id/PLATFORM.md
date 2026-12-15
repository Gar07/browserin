# Dukungan platform

[English](../PLATFORMS.md) | [Panduan pengguna](PENGGUNAAN.md)

| Platform | Status dukungan | Fitur utama |
|---|---|---|
| Windows 11 x64 | Uji lokal pemasangan bersih, upgrade, penghapusan, dan rollback. | Profil, Ephemeral, pustaka, pemulihan sesi, unduhan, brankas sandi, filter konten, dan Toolbox. |
| Ubuntu 24.04 x64 | Uji siklus pemasangan paket `.deb` serta probe isolasi profil dan popup. | Profil, Ephemeral, popup, pustaka, pemulihan sesi, unduhan dasar, inspektor, viewport, dan Dual-View. |
| Ubuntu 22.04 x64 | Paket `.deb` yang sama lulus uji unduhan, pemasangan bersih, upgrade, penghapusan, dan rollback. | Cakupan preview Linux seperti Ubuntu 24.04. |
| macOS Apple Silicon | Uji pemasangan dan isolasi lulus pada macOS 15 dan 26. Aplikasi memerlukan macOS 14 ke atas. | Cakupan preview macOS seperti Linux. |

PDF, media, jaringan, dan integrasi desktop mengikuti kemampuan mesin browser dan sistem. Unduhan Linux mengikuti folder Unduhan sistem. Di macOS, berkas masuk ke `Downloads/Browserin`. [Matriks terperinci](../PLATFORMS.md)

Prarilis Linux dan macOS menyediakan Workspace dan filter bawaan untuk domain iklan dan pelacak pihak ketiga. Pengguna dapat mengecualikan situs dari perisai di bilah alamat. Uji paket Ubuntu mencakup Workspace, pemblokiran, dan pengecualian domain. Mode Agresif EasyPrivacy, penyembunyian elemen iklan, dan perisai popup tersedia di Windows. [Panduan filter](PENGGUNAAN.md#filter-konten)

Pengaturan proxy berlaku per profil di Linux dan macOS. Kedua pane Dual-View berbagi penyimpanan untuk mempertahankan sesi login. Simulasi per pane memerlukan mekanisme yang bisa mengubah akses jaringan satu tampilan sambil mempertahankan sesi bersama. [Adaptor platform](../../ports/desktop/src/browser/platform.rs) | [WebKitGTK](https://webkitgtk.org/reference/webkit2gtk/stable/method.WebsiteDataManager.set_network_proxy_settings.html) | [WKWebView](https://developer.apple.com/documentation/webkit/wkwebsitedatastore/proxyconfigurations-cdc1)

Probe loopback di Ubuntu 24.04, macOS 15, dan macOS 26 menemukan bahwa aturan konten memblokir permintaan dokumen di satu pane serta permintaan HTTP dari service worker bersama di kedua pane. Cookie dan penyimpanan lokal tetap tersedia. Dokumen di pane pendamping masih bisa mengirim permintaan langsung. Penggunaan ulang cache HTTP dan navigasi utama belum terverifikasi. Preset jaringan memerlukan bukti isolasi permintaan tersebut per pane.

Prarilis Linux dan macOS menyediakan brankas sandi manual per profil yang dilindungi oleh penyimpanan kredensial sistem operasi. Pengisian sandi dipicu pengguna untuk origin yang terdaftar. App Lock dan penyimpanan sandi otomatis tersedia di Windows. [Panduan brankas](PENGGUNAAN.md#brankas-sandi)

Windows 10 22H2 x64 tetap menjadi target pengujian. Dukungan Ventura memerlukan desain yang mempertahankan isolasi profil persisten saat popup login dan restart. API data store ber-ID yang dipakai Browserin tersedia mulai macOS 14. Windows 7, 8, dan 8.1 berada di luar jalur rilis modern. [Microsoft](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-supported-operating-systems) | [Apple](https://developer.apple.com/documentation/webkit/wkwebsitedatastore/init(foridentifier:)) | [Advisori WebKitGTK](https://webkitgtk.org/security.html)
