# Browserin

[English](docs/PROJECTS.en.md) | [Panduan pengguna](docs/id/PENGGUNAAN.md) | [Matriks platform](docs/id/PLATFORM.md) | [Rancangan pemilik](docs/ROADMAP.md)

Browserin adalah browser desktop untuk memakai beberapa akun pada situs yang sama, membandingkan pengalaman antarpengguna, dan menguji tampilan web. Mode Kasual mengutamakan navigasi dan sesi harian. Mode Developer menambahkan inspektor dan alat pengujian sesuai kemampuan mesin browser di tiap OS.

## Keputusan arsitektur

| Bagian | Tanggung jawab |
|---|---|
| `core/` (`roletab_core`) | Preferensi, profil, penyimpanan atomik, sesi, bookmark, riwayat, workspace, unduhan, dan kebijakan filter. Uji logika di sini sebelum menghubungkannya ke UI. |
| `desktop/` | Jendela Win32, chrome Direct2D, pengendali WebView2, aksesibilitas, dan integrasi Windows. |
| `ports/desktop/` | Jendela Tao, Wry dengan WebKitGTK atau WKWebView, UI tepercaya terpisah, serta adaptor penyimpanan dan unduhan. |
| `ports/webkit-isolation/` | Uji dua profil persisten, dua tab Ephemeral, restart, dan pewarisan sesi pada popup. |
| `packaging/` | Installer, arsip portabel, `.deb`, `.dmg`, dan fixture uji aplikasi terpasang. |

Profil reguler memiliki penyimpanan sendiri. Tab Ephemeral memiliki konteks sementara sendiri. Popup login mengikuti konteks pembukanya. Dual-View berbagi sesi profil yang sama karena fungsinya membandingkan tampilan. Pemulihan sesi menyimpan tab HTTP(S) reguler yang profilnya masih tersedia. Browserin Windows mengenali jalur data lama RoleTab. Gunakan salinan profil untuk menguji migrasi atau rollback.

Halaman situs adalah input tak tepercaya. UI Browserin memiliki hak untuk membuat tab, mengubah preferensi, dan mengakses berkas. Validasi pesan yang melintasi batas tersebut terhadap asal, tampilan, profil, dan navigasi yang berwenang. Simpan kredensial melalui penyimpanan aman OS yang tersedia. [Penyimpanan dan arsitektur](docs/ARCHITECTURE.md)

## Alur kontribusi

1. Mulai dari `main` fork yang telah dibandingkan dengan upstream. Buat branch `release/browserin-*` untuk satu perubahan yang dapat ditinjau.
2. Uji perilaku dengan `Cargo.lock`, fixture lokal, dan paket bila menyentuh distribusi. Catat OS dan versi runtime aktual.
3. Push ke fork dan tinjau CI pada SHA akhir. Buka draft PR upstream setelah hasil di fork tersedia. Gunakan hasil CI upstream sebelum merge dan rilis.

[Aturan proyek](AGENTS.md) | [Kontribusi](CONTRIBUTING.md) | [Build dan rilis](docs/id/RILIS.md)
