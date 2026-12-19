# Changelog

Semua perubahan penting Browserin dicatat di sini. Versi memakai Semantic Versioning; catatan rilis biner ada di [GitHub Releases](https://github.com/insansimple/browserin/releases).

## [Belum dirilis]

- Menambahkan lisensi proyek [Apache-2.0](LICENSE) beserta `NOTICE`, dan melengkapi dokumentasi GitHub (README Inggris, CONTRIBUTING, SECURITY, CODE_OF_CONDUCT, template issue/PR, changelog ini).

## 1.0.9

Perbaikan bug di mode mobile sim, perbaikan fungsi delete download contents, perbaikan UI/UX.

- Hapus unduhan kini memindahkan berkas ke Recycle Bin (bukan hapus permanen), termasuk payload torrent, dengan modal konfirmasi dan penanganan error.
- Perbaikan sinkronisasi skala/layout Mobile Sim saat drawer dibuka/ditutup, plus reload yang menunggu override metrik perangkat selesai (CDP) terlebih dahulu.
- Tab Info: tata letak link pembaruan diperbaiki; melepas registrasi browser default kini meminta konfirmasi.
- Nama teknologi/algritma internal tidak lagi ditampilkan di UI (label vault menjadi generik, "Terenkripsi Lokal").
