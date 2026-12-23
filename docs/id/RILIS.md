# Build, Uji, dan Rilis

[English](../RELEASE.md) | [Dukungan platform](PLATFORM.md)

## 1. Alur Rilis Terpadu Lintas OS (`ports/desktop-cef`)

Browserin kini dibangun dan dirilis dari satu basis desktop terpadu untuk **Windows (`x64`)**, **Linux (`x64`)**, dan **macOS (`arm64`)** pada direktori `ports/desktop-cef/` (menggunakan core bersama di `core/`).

### Prasyarat

- **Semua OS**: Rust stable sesuai `ports/desktop-cef/Cargo.lock` dan variabel lingkungan `CEF_PATH` menuju bundel CEF yang sesuai (lihat [CONTRIBUTING.md](../../CONTRIBUTING.md)).
- **Windows (`x64`)**: Visual Studio Build Tools x64 (MSVC), Windows SDK, dan Inno Setup 6 (`iscc`).
- **Linux (`x64`)**: `libgtk-3-dev`, `libnss3-dev`, `libasound2-dev`, `libxtst-dev`, dan `dpkg-deb`.
- **macOS (`arm64`)**: Xcode Command Line Tools (`MACOSX_DEPLOYMENT_TARGET=14.0`).

### Verifikasi & Pemaketan Lokal

Jalankan pengujian unit, pemeriksaan lint, dan penyusunan runtime dari dalam `ports/desktop-cef/`:

```sh
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
```

Pilih satu perintah build sesuai sistem operasi.

| OS | Cargo |
|---|---|
| Windows x64 | `cargo rustc --locked --release --lib --crate-type=cdylib` |
| Linux x64 | `cargo build --locked --release --bin browserin-cef` |
| macOS arm64 | `cargo build --locked --release --bin browserin-cef --bin browserin-cef-helper` |

Di Windows, siapkan CMake dan Ninja di `PATH`. Peluncur CEF di `dist/browserin-cef.exe` mengaktifkan sandbox dan memuat `browserin-cef.dll`. Keduanya harus berada dalam folder yang sama. Ukur ukuran peluncur, DLL, dan seluruh bundel secara terpisah.

Di Linux, gunakan akun biasa pada mesin yang mengizinkan *user namespace* untuk Browserin. Bundel tidak memasang helper setuid. Saat menjalankan `--shell-smoke`, Browserin memeriksa pohon prosesnya sendiri melalui `/proc`. Minimal satu perender harus berjalan di ruang PID tersendiri dengan `NoNewPrivs=1` dan `Seccomp=2`. Jika kebijakan distribusi membatasi pembuatan namespace atau hasilnya tidak dapat diverifikasi, tahan rilis untuk lingkungan tersebut. Pertahankan kebijakan keamanan sistem dan sandbox selama pengujian. Di Ubuntu 24.04, uji paket DEB yang terpasang. Profil AppArmor 4 memberi izin `userns` hanya pada jalur biner di dalam `/opt`. Kebijakan lokal yang sudah ada tetap diutamakan.

Di macOS, setiap helper menginisialisasi sandbox sebelum memuat framework CEF. Uji paket memeriksa keberadaan `libcef_sandbox.dylib` serta identitas helper. Catat versi macOS, arsitektur, hasil uji isolasi profil, dan hasil verifikasi tanda tangan pada DMG yang sama.

```sh
cargo run --locked --bin bundle-app -- --release -o dist
```

Setelah `dist/` tersusun, paketkan per platform dari `ports/desktop-cef/`:

- **Windows (`x64`)**: Arsipkan `dist/` ke `dist-packages/Browserin-win-x64.zip` serta buat installer per-user lewat `iscc packaging/browserin-cef.iss` (`dist-packages/Browserin-win-x64-setup.exe`).
- **Linux (`x64` `.deb`)**: Jalankan `bash packaging/package-cef.sh <versi>` untuk menyusun `/opt/browserin/`, peluncur `/usr/bin/browserin`, entri desktop, ikon, dan pemberitahuan lisensi ke `dist-packages/Browserin-linux-x64.deb`.
- **macOS (`arm64` `.dmg`)**: Jalankan `bash packaging/package-cef.sh <versi>` untuk menyusun `Browserin.app` beserta ikon dan helper ke `dist-packages/Browserin-macos-arm64.dmg`. Untuk rilis publik macOS, aplikasi wajib ditandatangani dengan **Apple Developer ID** dan melalui **Notarization** agar tidak diblokir Gatekeeper.

Di Windows, jalankan `./scripts/test-windows-console.ps1` dari PowerShell pada desktop uji yang menganggur. Skrip memeriksa bahwa satu tab tampil tanpa proses Windows Terminal atau OpenConsole baru. Skrip tidak menutup terminal pengguna. Di macOS, skrip pengemasan memberi ID tersendiri kepada setiap helper, menandatangani komponen dari dalam ke luar, lalu menguji aplikasi yang sama sebelum membuat DMG. Tanda tangan ad hoc hanya untuk pengujian.

Gunakan mesin uji terpisah untuk perintah berikut. Skrip memasang dan menghapus aplikasi. Skrip memeriksa migrasi data contoh dari `v1.1.x` ke `v2.0`, mempertahankan data sumber dan cadangan `backups/v1-pre-cef`, lalu menguji peluncuran serta isolasi profil setelah pemasangan ulang versi yang sama. Uji peningkatan dari paket lama dan pemulihan versi sebelumnya tetap diperlukan.

```sh
python3 packaging/verify-lifecycle.py <jalur-paket> --version <versi>
```

### Workflow CI & Rilis GitHub

- **Rilis tag (`v*`)**: Push tag `v*` memicu [`.github/workflows/release.yml`](../../.github/workflows/release.yml) untuk mem-build paket Windows (`x64` ZIP + Setup EXE), Linux (`x64` `.deb`), dan macOS (`arm64` `.dmg`), menyusun `SHA256SUMS.txt`, serta membuat Draft Release GitHub (tag `-rc.N` ditandai sebagai prarilis).
- **Probe runtime & isolasi lintas OS**: Jalankan [`.github/workflows/cef-probe.yml`](../../.github/workflows/cef-probe.yml) secara manual untuk menguji isolasi profil/Ephemeral, penangkapan sandi, dan siklus upgrade pada runner Windows, Ubuntu, dan macOS.

## 2. Daftar Periksa Sebelum Publikasi

1. Pastikan seluruh job CI dan `cef-probe.yml` lulus pada commit kandidat yang sama dengan tag rilis.
2. Cocokkan `--version` / `ProductVersion` dan verifikasi checksum `SHA256SUMS.txt` (`Get-FileHash -Algorithm SHA256`, `sha256sum`, atau `shasum -a 256`).
3. Uji smoke menggunakan profil sekali pakai di ketiga platform: isolasi cookie antar profil, pembersihan tab Ephemeral, reset Developer Toolbox Dual-View / Mobile Sim kembali ke Desktop Normal, prompt simpan sandi dan Kunci Browser, unduhan, bookmark, serta upgrade/rollback.
4. Untuk rilis stabil, cek skala DPI 100-200%, layout jendela sempit, navigasi keyboard, serta perbandingan cold-start dan memori dengan rilis sebelumnya.
5. Publikasikan kandidat `-rc.N` sebagai prarilis terlebih dahulu sebelum mempromosikan rilis final.

---

## 3. Referensi Legacy `v1.1.x`

Rilis hingga `v1.1.0` memakai crate terpisah (`desktop/` dan `ports/desktop/`). Untuk rollback ke `v1.1.x`, tutup Browserin sepenuhnya, pastikan snapshot pra-migrasi tersimpan di `backups/v1-pre-cef` pada direktori data profil, pasang ulang paket versi sebelumnya dari [halaman rilis](https://github.com/insansimple/browserin/releases), lalu uji profil salinan terlebih dahulu. [Panduan lengkap (English)](../RELEASE.md)

Untuk memverifikasi instalasi bersih, migrasi data profil `v1.1.x` secara non-destruktif (menyimpan data asli `com.browserin.browser` dan cadangan `backups/v1-pre-cef` untuk rollback aman), upgrade, serta uninstall di ketiga OS, jalankan:

```sh
python3 packaging/verify-lifecycle.py <path-paket> --version <versi>
```

Untuk menguji upgrade Windows di kanal resmi, simpan setiap installer terverifikasi di folder yang sama dengan EXE portable pasangannya. Gunakan akun Windows khusus pengujian yang bebas dari instalasi Browserin resmi.

```powershell
python packaging/unix/lifecycle.py .\baseline\Browserin-win-x64-setup.exe .\candidate\Browserin-win-x64-setup.exe --official
```
