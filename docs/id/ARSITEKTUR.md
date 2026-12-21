# Arsitektur dan data lokal

Repositori ini memakai `roletab_core` (`core/`) bersama untuk metadata profil, riwayat, bookmark, workspace, unduhan, tugas torrent, filter iklan, kunci keamanan, dan state browser. Shell terpadu `ports/desktop-cef` menangani jendela desktop lintas OS, rendering antarmuka (`browserin://shell/`), konteks browser per profil, perkakas QA pengembang, dan packaging platform di Windows, Linux, dan macOS.

Tab role persisten memakai direktori konteks terisolasi `profiles/<profile_id>` untuk perannya. Tab Ephemeral berjalan dalam konteks sementara di memori yang otomatis dibersihkan saat ditutup. Dual-View sengaja berbagi sesi role tab aktif agar tampilan Desktop dan Mobile dapat diuji terhadap sesi login yang sama. Popup login mewarisi konteks role tab pembukanya untuk mencegah kebocoran sesi antarprofil.

Root data terpadu memakai `com.browserin.browser.cef-preview` di `%LOCALAPPDATA%` pada Windows, `$XDG_DATA_HOME` (`~/.local/share`) pada Linux, dan `~/Library/Application Support` pada macOS. Pada peluncuran pertama, Browserin memeriksa direktori profil, bookmark, riwayat, unduhan, preferensi, dan kredensial legacy `v1.1.x` (`com.browserin.browser` / `com.roletab.browser`), melakukan salinan non-destruktif sambil menyimpan `backups/v1-pre-cef` dan membiarkan direktori `v1.1.x` asli tidak tersentuh demi rollback yang aman.

Saat pemulihan sesi opt-in diaktifkan, `session.json` menyimpan tab HTTP(S) reguler yang profilnya masih ada. Penyimpanan kredensial terikat pada akun pengguna lokal dan dilindungi oleh sistem operasi.

UI shell browser (`browserin://shell/`) dan konten web tak tepercaya tetap terpisah ketat. Halaman web tidak pernah menerima jembatan shell berperivilege, dan hook QA/autofill yang diizinkan memvalidasi asal pesan, profil, dan state navigasi aktif.

Versi Inggris: [ARCHITECTURE.md](../ARCHITECTURE.md)
