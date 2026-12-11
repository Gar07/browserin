# Rancangan pengembangan

[English](ROADMAP.en.md) | [Dukungan platform](id/PLATFORM.md)

Rancangan berikut berasal dari pemilik proyek. Paritas tercapai ketika alur pengguna dan isolasi profil lulus dari paket terpasang di setiap OS yang diklaim. Bukti pengujian di tabel mencakup kemampuan yang sudah ada.

| Rancangan | Status dan bukti | Cakupan uji | Tahap berikut |
|---|---|---|---|
| 13 · Simulasi jaringan | Windows memiliki panel terpadu, Offline, Offline Ketat dan pilihan pane. WebKit punya pengukuran navigasi. [Aturan preset](../core/src/network_simulation.rs) | Fixture WebView2 mengukur latensi, cache, service worker, isolasi WebView, dan reset. | Buktikan kemampuan simulasi per engine dan cakupan pane sebelum membuka kontrol WebKit. |
| 14 · Bukti bug | Inspektor mesin tersedia di ketiga OS. Penangkapan bukti Browserin direncanakan. | Uji gambar dan ekspor belum tersedia. | Mulai dari tangkapan layar pada tindakan pengguna dan ringkasan kesalahan. |
| 15 · Penyimpanan situs | Inspektor mesin tersedia. Windows memiliki pembersihan cache profil. [Modul profil](../core/src/profile.rs) | Tes cache memastikan cookie tetap tersimpan. | Inspeksi dan reset terarah ke situs serta profil terpilih. |
| 16 · Mock API | Editor skenario Browserin direncanakan. | Fixture HTTP tersedia di uji runtime. | Mulai dari respons tiruan serta kegagalan fungsional pada fixture sendiri. |
| 17 · Data formulir | Windows memiliki pengisian sandi dari vault. [Modul vault](../core/src/passwords.rs) | Uji skrip pengisian sandi dan gerbang simpan. | Pengisian data sintetis atas tindakan pengguna pada formulir uji. |
| 18 · Lokasi, waktu, bahasa | Windows Mobile Sim menyediakan lokasi uji dan memeriksa izin. [Logika Mobile Sim](../core/src/mobile_sim.rs) | Validasi koordinat, radius, perangkat, dan payload CDP. | Port lokasi dengan izin situs, lalu studi zona waktu dan bahasa per engine. |
| 19 · Perekaman aksi | Dual-View Windows menyinkronkan navigasi dan interaksi terpilih. [Logika responsif](../core/src/responsive.rs) | Uji skrip sinkronisasi dan pencegahan putaran navigasi. | Perekaman langkah yang dipilih pengguna pada fixture QA. |
| 21 · Kinerja API | Web Diagnostics mengukur navigasi. [Uji WebView2](../desktop/src/webview_host_runtime_tests.rs) | Fixture lokal mengukur waktu dengan respons tertunda. | Benchmark latensi dan konkurensi dengan target uji lokal. |
| 25 · Domain mirip | Windows menampilkan status koneksi. [Omnibox](../core/src/omnibox.rs) | Uji normalisasi URL dan klasifikasi host lokal. | Peringatan domain mirip dengan contoh sintetis dan nama domain yang jelas. |
| 26 · Pelacak | Windows memakai EasyPrivacy di mode Agresif. Build pengembangan WebKit memblokir domain pihak ketiga dari daftar bawaan dan mendukung pengecualian situs. [Aturan WebKit](../core/src/webkit_filter.rs) | Fixture paket menghitung permintaan pelacak, domain pembanding, dan pengecualian subdomain. [Fixture](../packaging/unix/check_content_filter.py) | Uji cakupan popup dan perluas dukungan EasyPrivacy dengan pengecualian kompatibilitasnya, kemudian evaluasi pembersihan parameter pelacak. |
| 27 · Kesehatan sandi | Windows memiliki vault per profil dengan DPAPI. [Modul vault](../core/src/passwords.rs) | Uji isolasi profil, perubahan data terenkripsi, dan migrasi vault. | Keychain dan Secret Service, lalu pemeriksaan lokal sandi lemah atau duplikat. |
| 28 · Izin situs | Windows menangani izin lokasi Mobile Sim. Ephemeral memakai konteks terpisah di ketiga OS. | Uji payload Mobile Sim dan probe isolasi WebKit lintas restart. | Pengelolaan izin dan reset sesi atas tindakan pengguna. |
| 29 · Verifikasi peran | Profil reguler dan Ephemeral memberi fondasi pengujian multiakun. [Probe WebKit](../ports/webkit-isolation/) | Probe memeriksa cookie dan local storage yang terpisah, popup, serta restart. | Uji otorisasi fixture aplikasi sendiri dengan hasil yang ditentukan. |
| 30 · Header dan cookie | Inspektor mesin menampilkan metadata jaringan. Panel Browserin direncanakan. | Pengujian redaksi panel belum tersedia. | Pemeriksaan pasif header dan flag cookie dengan redaksi nilai sensitif. |
| 31 · JWT | Inspeksi Browserin direncanakan. | Pengujian parser dan redaksi belum tersedia. | Inspeksi lokal token uji yang dimasukkan pengguna. |
| 32 · Konfigurasi DOM | Windows memvalidasi pesan dari dokumen aktif. [Adaptor WebView2](../desktop/src/webview_host.rs) | Uji pengirim dokumen saat ini dan smoke test tanpa bridge IPC WebKit. | Peringatan pasif mixed content dan konfigurasi yang dapat diamati. |
| 33 · Metadata permintaan | Inspektor mesin menyediakan panel Network. Ringkasan Browserin direncanakan. | Pengujian redaksi ringkasan belum tersedia. | Ringkas permintaan yang sudah terjadi dengan redaksi kredensial dan isi formulir. |

Gunakan PR terpisah untuk fondasi repo, Toolbox Windows, paritas navigasi dan pustaka, paritas pengujian web, privasi, lalu integrasi OS. Pertahankan artefak rilis terakhir yang baik. [Platform](PLATFORMS.md) | [Audit repo](REPOSITORY_AUDIT.md)
