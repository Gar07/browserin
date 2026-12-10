# Build, uji, dan rilis

[English](../RELEASE.md) | [Dukungan platform](PLATFORM.md)

Gunakan Rust stable dan `Cargo.lock`. Di Windows siapkan Visual Studio Build Tools x64, WebView2 Runtime, dan Inno Setup 6. Jalankan `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets --locked`, dan `cargo build --release --locked -p browserin`. Untuk Ubuntu 24.04 pasang `libgtk-3-dev`, `libwebkit2gtk-4.1-dev`, dan `libx11-dev`. Untuk Apple Silicon siapkan Xcode Command Line Tools dan `MACOSX_DEPLOYMENT_TARGET=14.0`. Pada Ubuntu atau macOS jalankan `cargo test --locked -p roletab_core -p browserin-webkit` dan `cargo build --locked --release -p browserin-webkit`.

1. Jalankan workflow paket pada commit kandidat dan simpan hasil uji tiga platform. Gunakan profil sekali pakai untuk menguji popup login, Ephemeral, pemasangan bersih, upgrade dan uninstall.
2. Ukur startup, perpindahan tab, dan penggunaan memori pada mesin dan runtime yang sama sebanyak minimal lima kali. Bandingkan median dan selidiki regresi di atas 10%. Ukur EXE mentah terhadap batas 10 MB.
3. Cocokkan tag, commit, artefak dan `SHA256SUMS.txt`. Gunakan `Get-FileHash -Algorithm SHA256`, `sha256sum`, atau `shasum -a 256` sesuai sistem. Tandai versi `-rc.N` sebagai prarilis di GitHub. Catat status tanda tangan penerbit dan hasil uji platform pada catatan rilis.

Untuk rollback, tutup Browserin, cadangkan direktori data dan pengaturan, pasang kembali paket sebelumnya, lalu pulihkan cadangan yang cocok bila skema berbeda. Uji bookmark dan pemisahan akun dengan profil uji sebelum memakai profil utama. [Paket sebelumnya](https://github.com/insansimple/browserin/releases) | [Langkah build dan paket terperinci](../RELEASE.md)
