# Berkontribusi ke Browserin

Terima kasih sudah mau berkontribusi. Untuk laporan bug, sertakan versi Browserin, sistem operasi, dan langkah reproduksi dengan profil sekali pakai. Untuk perubahan yang lebih besar, buka diskusi/proposal dulu agar dampaknya terhadap isolasi profil, responsivitas startup, dan paket rilis bisa ditinjau bersama.

1. Fork repositori ini dan buat branch topik dari `main`.
2. Pasang Rust stable dan Microsoft Edge WebView2 Runtime (Windows 10/11 x64). Build Windows membutuhkan MSVC x64 + Windows SDK; installer `.iss` membutuhkan Inno Setup 6.
3. Taruh logika bisnis bersama, parser, dan transisi state di `core/` (`roletab_core`) agar tidak duplikasi antar-shell. Shell native Windows ada di `desktop/`.
4. Tambahkan unit test (`#[cfg(test)]`) untuk setiap perbaikan bug, transisi state, parser/serializer, atau perubahan helper murni. Selama pengembangan jalankan test terarah, misalnya `cargo test -p roletab_core ...`.
5. Sebelum membuka pull request, verifikasi rangkaian penuh: `cargo test --workspace`, lalu `cargo clippy --workspace --all-targets -- -D warnings` bila tersedia di toolchain kamu. Format kode Rust baru dengan rapi dan pisahkan edit format yang tidak terkait ke commit terpisah.
6. Simpan data uji di direktori sekali pakai / fixture `localhost`, jaga **zero internal security-algorithm/framework exposure** di UI yang terlihat pengguna (pakai label publik generik seperti "Terenkripsi Lokal"), dan dokumentasikan dampak apa pun terhadap data tersimpan atau packaging.

Dengan berkontribusi, kamu menyetujui kontribusimu dilisensikan di bawah [Apache License 2.0](LICENSE) yang sama dengan proyek ini.

Lihat juga [kebijakan keamanan](SECURITY.md) dan [kode etik](CODE_OF_CONDUCT.md).
