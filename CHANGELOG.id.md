# Changelog

Semua perubahan penting Browserin dicatat di sini. Versi memakai Semantic Versioning; catatan rilis biner ada di [GitHub Releases](https://github.com/insansimple/browserin/releases).

## [Belum dirilis]

- Menambahkan lisensi proyek [Apache-2.0](LICENSE) beserta `NOTICE`, dan melengkapi dokumentasi GitHub (README Inggris, CONTRIBUTING, SECURITY, CODE_OF_CONDUCT, template issue/PR, changelog ini).
- Memperkeras auto-updater: unduhan kini wajib HTTP 200, jumlah byte lengkap, dan SHA-256 yang cocok dengan `SHA256SUMS.txt` pada rilis sebelum file apa pun dijalankan, serta aset rilis dicocokkan per platform tanpa fallback. Pengerasan CI/rilis: `cargo test --locked`, clippy dengan warnings sebagai error, `cargo audit`, actions workflow dipin ke SHA, konsistensi versi Cargo/manifest/installer/binary/tag, `LICENSE`/`NOTICE` ikut dalam artifact, bahasa installer Indonesia, dan pemasangan WebView2 Runtime bila belum ada.
- Persistensi fail-closed: semua store state (profil, preferensi, workspace, bookmark, riwayat, unduhan, torrent, brankas sandi, kunci browser) kini menulis secara atomik (file temp + fsync + rename) dengan salinan cadangan last-good `.bak`. File state yang korup dikarantina ke `<name>.corrupt-<timestamp>` dan dipulihkan dari cadangan, bukan diam-diam direset menjadi kosong; korupsi vault/kunci yang tidak dapat dipulihkan menampilkan error (dengan reset brankas manual di drawer) alih-alih menonaktifkan perlindungan. Jeda gagal App Lock kini persisten lintas restart, sandi browser baru wajib minimal 10 karakter plus skor kekuatan minimum, dan biaya Argon2id dinaikkan ke 64 MiB / t=3 / p=4 (hash lama tetap terverifikasi).

## 1.0.9

Perbaikan bug di mode mobile sim, perbaikan fungsi delete download contents, perbaikan UI/UX.

- Hapus unduhan kini memindahkan berkas ke Recycle Bin (bukan hapus permanen), termasuk payload torrent, dengan modal konfirmasi dan penanganan error.
- Perbaikan sinkronisasi skala/layout Mobile Sim saat drawer dibuka/ditutup, plus reload yang menunggu override metrik perangkat selesai (CDP) terlebih dahulu.
- Tab Info: tata letak link pembaruan diperbaiki; melepas registrasi browser default kini meminta konfirmasi.
- Nama teknologi/algritma internal tidak lagi ditampilkan di UI (label vault menjadi generik, "Terenkripsi Lokal").
