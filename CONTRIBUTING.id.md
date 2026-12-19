# Berkontribusi ke Browserin

Terima kasih sudah mau berkontribusi. Untuk laporan bug, sertakan versi Browserin, sistem operasi, dan langkah reproduksi dengan profil sekali pakai. Untuk perubahan yang lebih besar, buka diskusi/proposal dulu agar dampaknya terhadap isolasi profil, responsivitas startup, dan packaging lintas OS bisa ditinjau bersama.

1. Fork repositori ini dan buat branch topik dari `main`.
2. Pasang Rust stable dan siapkan `CEF_PATH` berisi runtime Chromium Embedded Framework untuk OS kamu, beserta toolchain platform (MSVC x64 + Windows SDK di Windows, pustaka dev GTK 3/NSS/X11 di Linux, atau Xcode Command Line Tools di macOS).
3. Taruh logika bisnis bersama, parser, dan transisi state di `core/` (`roletab_core`) agar Windows, Linux, dan macOS berbagi satu sumber kebenaran.
4. Tambahkan unit test (`#[cfg(test)]`) untuk setiap perbaikan bug, transisi state, parser/serializer, atau perubahan helper murni. Selama pengembangan jalankan test terarah (`cargo test -p roletab_core ...` atau `cargo test --manifest-path ports/desktop-cef/Cargo.toml --bin browserin-cef --locked`).
5. Sebelum membuka pull request atau commit untuk rilis, verifikasi rangkaian penuh (`cargo test --locked`, `cargo clippy --all-targets --locked -- -D warnings`, probe runtime `--smoke-test`, `--shell-smoke`, `--isolation-probe`, dan `--migrate-check`). Format kode Rust baru dengan rapi dan pisahkan edit format yang tidak terkait.
6. Simpan data uji di direktori sekali pakai / fixture `localhost`, jaga zero internal security-algorithm/framework exposure di UI yang terlihat pengguna, dan dokumentasikan dampak terhadap data tersimpan atau packaging.

Dengan berkontribusi, kamu menyetujui kontribusimu dilisensikan di bawah [Apache License 2.0](LICENSE) yang sama dengan proyek ini.

Lihat juga [panduan proyek](PROJECTS.md), [catatan arsitektur](docs/ARCHITECTURE.md), [arsitektur (Indonesia)](docs/id/ARSITEKTUR.md), [panduan rilis](docs/id/RILIS.md), [kode etik](CODE_OF_CONDUCT.md), dan [kebijakan keamanan](SECURITY.md).
