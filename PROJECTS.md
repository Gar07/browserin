# Browserin

[English](docs/PROJECTS.en.md) | [Panduan pengguna](docs/id/PENGGUNAAN.md) | [Matriks platform](docs/id/PLATFORM.md) | [Rancangan pemilik](docs/ROADMAP.md)

Browserin adalah browser desktop lintas platform untuk memakai beberapa akun pada situs yang sama, membandingkan peran pengguna, dan menguji tampilan serta perilaku web. Mode Kasual mengutamakan penjelajahan harian yang bersih, sedangkan Mode Developer menghadirkan **Developer Toolbox** terpadu (**Dual-View**, **Mobile Sim**, **Web Diagnostics**, dan **DevTools**) dengan paritas penuh di Windows, Linux, dan macOS.

## Keputusan arsitektur

| Bagian | Tanggung jawab |
|---|---|
| `core/` (`roletab_core`) | Single source of truth untuk preferensi, profil, penyimpanan atomik, sesi, bookmark, riwayat, workspace, unduhan & torrent, vault sandi, lock aplikasi, filter iklan, serta generator payload QA. |
| `ports/desktop-cef/` | Shell desktop terpadu berbasis CEF untuk Windows, Linux, dan macOS: isolasi `RequestContext` per profil, *Tab Strip*, *Omnibox*, sidebar floating, *Developer Toolbox*, migrasi data `v1.1.x`, dan pemaketan `.exe`/`.zip`/`.deb`/`.dmg`. |
| `desktop/` & `ports/desktop/` | Implementasi legacy `v1.1.x` (Win32+WebView2 dan WebKit preview), dipertahankan sementara selama proses transisi dan siap diarsipkan saat cutover final `v2.0.0`. |

Setiap profil reguler memiliki ruang penyimpanan terisolasi sendiri, dan tab Ephemeral memakai konteks memori sementara yang bersih setelah ditutup. Popup login OAuth/SSO mewarisi konteks tab pembukanya. Dual-View sengaja berbagi sesi profil agar tampilan Desktop dan Mobile dapat dibandingkan pada status login yang sama.

Cabang khusus fork ini memakai **Browserin Lab**. Lokasi data memakai ID `com.gar07.browserin.lab` di bawah `%LOCALAPPDATA%` (Windows), `$XDG_DATA_HOME` atau `~/.local/share` (Linux), dan `~/Library/Application Support` (macOS). Keychain dan Secret Service memakai layanan `com.gar07.browserin.lab.vault`. Pembaruan berasal dari `Gar07/browserin`. Lab tidak mengimpor data Browserin resmi atau Preview secara otomatis.

Konten web selalu diperlakukan sebagai input tak tepercaya; skema internal `browserin://shell/` terpisah dari halaman web, dan pesan lintas batas divalidasi menurut asal, profil, dan navigasi aktif. [Penyimpanan dan arsitektur](docs/ARCHITECTURE.md)

## Alur kontribusi

1. Mulai dari branch `main` terbaru dan buat branch topik untuk satu perubahan yang terarah.
2. Tambahkan unit test (`#[cfg(test)]`) untuk setiap perubahan logika, parser, serialisasi, atau perbaikan bug.
3. Jalankan uji penuh (`cargo test --locked`, `cargo clippy --all-targets --locked -- -D warnings`, dan probe lifecycle) sebelum merge dan rilis.

[Kontribusi](CONTRIBUTING.md) | [Build dan rilis](docs/id/RILIS.md)
