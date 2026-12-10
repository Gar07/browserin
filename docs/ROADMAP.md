# Rancangan pengembangan / Development roadmap

Status awal merujuk ke `1e758e1`. Fitur yang dipakai lewat inspektor mesin dan fitur yang sudah memiliki panel Browserin dicatat sesuai cakupannya. A feature reaches parity when the installed packages prove its user workflow and isolation on each supported OS.

| Rancangan / Proposal | Bukti awal / Baseline evidence | Tahap berikut / Next slice |
|---|---|---|
| 13 · Simulasi jaringan | `desktop/src/diagnostics.rs`, uji runtime WebView2. | Panel terpadu, Offline, Offline Ketat dan pilihan pane. |
| 14 · Bukti bug | DevTools mesin tersedia. Panel bukti khusus belum ditemukan. | Tangkapan layar atas tindakan pengguna dan ringkasan kesalahan. |
| 15 · Penyimpanan situs | Inspektor mesin dan pembersihan cache di `webview_host.rs`. | Inspeksi dan reset terarah ke situs serta profil terpilih. |
| 16 · Mock API | Browserin belum punya editor skenario mock. | Respons tiruan dan skenario kegagalan pada fixture aplikasi sendiri. |
| 17 · Data formulir | Pengisian sandi yang ada menggunakan vault. | Pengisian data sintetis atas tindakan pengguna pada formulir uji. |
| 18 · Lokasi, waktu, bahasa | Windows Mobile Sim memiliki emulasi lokasi dan pemeriksaan izin. | Paritas lokasi, lalu studi zona waktu dan bahasa per engine. |
| 19 · Perekaman aksi | Dual-View menyinkronkan beberapa interaksi. | Perekaman langkah yang dipilih pada fixture QA. |
| 21 · Kinerja API | Uji runtime memiliki server fixture dan simulasi latensi. | Benchmark latensi dan konkurensi dengan target uji lokal. |
| 25 · Domain mirip | Shell menampilkan status koneksi. | Peringatan domain mirip berdasarkan contoh sintetis dan nama domain yang jelas. |
| 26 · Pelacak | `core/src/adblock.rs` dan filter EasyPrivacy, aktif di Windows. | Port filter dan pengecualian situs, lalu pembersihan parameter pelacak. |
| 27 · Kesehatan sandi | `core/src/passwords.rs` dan vault Windows. | Keychain dan Secret Service, lalu pemeriksaan lokal sandi lemah atau duplikat. |
| 28 · Izin situs | Penanganan izin lokasi Mobile Sim dan konteks Ephemeral. | Pengelolaan izin dan reset sesi atas tindakan pengguna. |
| 29 · Verifikasi peran | Probe profil persisten dan Ephemeral menguji isolasi. | Tes otorisasi fixture aplikasi sendiri dengan keluaran yang ditentukan. |
| 30 · Header dan cookie | Inspektor mesin menampilkan metadata jaringan. | Pemeriksaan pasif header dan flag cookie dengan redaksi nilai sensitif. |
| 31 · JWT | Panel khusus belum ditemukan. | Inspeksi lokal token uji yang dimasukkan pengguna. |
| 32 · Konfigurasi DOM | Ada validasi pesan host dan indikator koneksi Windows. | Peringatan pasif mixed content dan konfigurasi yang dapat diamati. |
| 33 · Metadata permintaan | Panel Network tersedia lewat inspektor mesin. | Ringkasan permintaan yang sudah terjadi, dengan redaksi data sensitif. |

Gunakan PR terpisah untuk fondasi repo, Toolbox Windows, paritas navigasi dan pustaka, paritas pengujian web, privasi, lalu integrasi OS. Pertahankan artefak rilis terakhir yang baik. [Platform](PLATFORMS.md) | [Audit repo](REPOSITORY_AUDIT.md)
