# Changelog

Semua perubahan penting Browserin dicatat di sini. Versi memakai Semantic Versioning; catatan rilis biner ada di [GitHub Releases](https://github.com/insansimple/browserin/releases).

## [Belum dirilis]

- Menambahkan lisensi proyek [Apache-2.0](LICENSE) beserta `NOTICE`, dan melengkapi dokumentasi GitHub (README Inggris, CONTRIBUTING, SECURITY, CODE_OF_CONDUCT, template issue/PR, changelog ini).
- Memperkeras auto-updater: unduhan kini wajib HTTP 200, jumlah byte lengkap, dan SHA-256 yang cocok dengan `SHA256SUMS.txt` pada rilis sebelum file apa pun dijalankan, serta aset rilis dicocokkan per platform tanpa fallback. Pengerasan CI/rilis: `cargo test --locked`, clippy dengan warnings sebagai error, `cargo audit`, actions workflow dipin ke SHA, konsistensi versi Cargo/manifest/installer/binary/tag, `LICENSE`/`NOTICE` ikut dalam artifact, bahasa installer Indonesia, dan pemasangan WebView2 Runtime bila belum ada.

## 1.0.9

Perbaikan bug di mode mobile sim, perbaikan fungsi delete download contents, perbaikan UI/UX.

- Hapus unduhan kini memindahkan berkas ke Recycle Bin (bukan hapus permanen), termasuk payload torrent, dengan modal konfirmasi dan penanganan error.
- Perbaikan sinkronisasi skala/layout Mobile Sim saat drawer dibuka/ditutup, plus reload yang menunggu override metrik perangkat selesai (CDP) terlebih dahulu.
- Tab Info: tata letak link pembaruan diperbaiki; melepas registrasi browser default kini meminta konfirmasi.
- Nama teknologi/algritma internal tidak lagi ditampilkan di UI (label vault menjadi generik, "Terenkripsi Lokal").
