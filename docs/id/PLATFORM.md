# Dukungan platform

[English](../PLATFORMS.md) | [Panduan pengguna](PENGGUNAAN.md)

| Platform | Bukti prarilis Gar07 `v1.1.0-rc.6` | Fitur utama |
|---|---|---|
| Windows 11 x64 | Uji lokal pemasangan bersih, upgrade, penghapusan, dan rollback. | Profil, Ephemeral, pustaka, pemulihan sesi, unduhan, vault, filter konten, dan Toolbox. |
| Ubuntu 24.04 x64 | Uji siklus pemasangan paket `.deb` serta probe isolasi profil dan popup. | Profil, Ephemeral, popup, pustaka, pemulihan sesi, unduhan dasar, inspektor, viewport, dan Dual-View. |
| Ubuntu 22.04 x64 | Paket `.deb` yang sama lulus uji unduhan, pemasangan bersih, upgrade, penghapusan, dan rollback. | Cakupan preview WebKitGTK seperti Ubuntu 24.04. |
| macOS Apple Silicon | Uji pemasangan dan isolasi lulus pada macOS 15 dan 26. Aplikasi memerlukan macOS 14 ke atas. | Cakupan preview WebKit seperti Linux. |

PDF, media, jaringan, dan integrasi desktop mengikuti kemampuan mesin browser dan sistem. Unduhan Linux mengikuti folder Unduhan sistem. Di macOS, berkas masuk ke `Downloads/Browserin` atau `Downloads/Browserin Preview`. [Matriks terperinci](../PLATFORMS.md) | [Rilis rc.6](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.6) | [Uji paket](https://github.com/Gar07/browserin/actions/runs/48925110895) | [Siklus paket](https://github.com/Gar07/browserin/actions/runs/48926176024) | [Uji isolasi kanal](https://github.com/Gar07/browserin/actions/runs/48926540383)

Prarilis Linux dan macOS menyediakan Workspace dan filter bawaan WebKit untuk domain iklan dan pelacak pihak ketiga. Pengguna dapat mengecualikan situs dari perisai di bilah alamat. Uji paket Ubuntu mencakup Workspace, pemblokiran, dan pengecualian domain. Uji WKWebView mencakup perilaku aturan lewat adaptor native. Mode Agresif EasyPrivacy, penyembunyian elemen iklan, dan perisai popup tersedia di Windows. [Panduan filter](PENGGUNAAN.md#filter-konten) | [Probe WebKit](https://github.com/Gar07/browserin/actions/runs/48925277779)

Pengaturan proxy WebKit berlaku pada pengelola data profil di Linux atau penyimpanan situs di macOS. Kedua pane Dual-View berbagi penyimpanan untuk mempertahankan sesi login. Simulasi per pane memerlukan mekanisme yang bisa mengubah akses jaringan satu tampilan sambil mempertahankan sesi bersama. [Adaptor platform](../../ports/desktop/src/browser/platform.rs) | [WebKitGTK](https://webkitgtk.org/reference/webkit2gtk/stable/method.WebsiteDataManager.set_network_proxy_settings.html) | [WKWebView](https://developer.apple.com/documentation/webkit/wkwebsitedatastore/proxyconfigurations-cdc1)

Probe loopback di Ubuntu 24.04, macOS 15, dan macOS 26 menemukan bahwa aturan konten memblokir permintaan dokumen di satu pane serta permintaan HTTP dari service worker bersama di kedua pane. Cookie dan penyimpanan lokal tetap tersedia. Dokumen di pane pendamping masih bisa mengirim permintaan langsung. Penggunaan ulang cache HTTP dan navigasi utama belum terverifikasi. Preset jaringan WebKit memerlukan bukti isolasi permintaan tersebut per pane. [Log probe jaringan](https://github.com/Gar07/browserin/actions/runs/48929732979)

Prarilis rc.6 menyediakan brankas sandi manual per profil melalui Keychain di macOS atau Secret Service di Linux. Pengisian sandi dipicu pengguna untuk origin yang terdaftar. App Lock dan penyimpanan sandi otomatis tersedia di Windows. [Panduan brankas](PENGGUNAAN.md#brankas-sandi)

Windows 10 22H2 x64 tetap menjadi target pengujian. Dukungan Ventura memerlukan desain yang mempertahankan isolasi profil persisten saat popup login dan restart. API data store ber-ID yang dipakai Browserin tersedia mulai macOS 14. Windows 7, 8, dan 8.1 berada di luar jalur rilis modern. [Microsoft](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-supported-operating-systems) | [Apple](https://developer.apple.com/documentation/webkit/wkwebsitedatastore/init(foridentifier:)) | [Advisori WebKitGTK](https://webkitgtk.org/security.html)
