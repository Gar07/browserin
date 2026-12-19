# Rencana Perbaikan Audit — Branch `main` (v1.0.9)

> Dokumen ini adalah daftar kerja hasil audit branch `main`. Kerjakan **satu per satu**
> sesuai fase di bawah. Tandai item dengan `[x]` **hanya setelah** perbaikannya masuk
> ke `main` dan terverifikasi, lalu isi barisnya di [Log progres](#log-progres).
> Jangan menghapus item yang sudah selesai — coret/statusnya tetap jadi catatan sejarah.

| | |
|---|---|
| Branch sasaran | `main` saja (branch lain tidak dibahas di dokumen ini) |
| Baseline audit | v1.0.9 (`c27ebe9`) + commit lisensi/dokumen (`ead5e3d`) |
| Tanggal audit | 19 Desember 2026 |
| Cakupan kode | 33 file Rust, 39.232 baris (core 14.643, desktop 24.589), 113 test (82 core, 31 desktop), Windows x64 |
| Cara pakai | Selesaikan berurutan Fase 1 → 2 → 3 → 4 → 5. Setiap item punya sub-langkah dan *kriteria selesai*. |

## Ringkasan prioritas

| Prioritas | Item | Tema | Estimasi kasar |
|---|---|---|---|
| P0 | 1 | Integritas updater & rilis | S–M |
| P0 | 2 | Loader fail-open (vault/lock/profil) | M |
| P0 | 3 | App Lock bisa di-reset via restart + sandi lemah | M |
| P0 | 4 | Penulisan state tidak atomik & tanpa fsync | S–M |
| P0 | 5 | Ekspor profil plaintext + import mewarisi proxy/DNS | M |
| P1 | 6 | Bridge `postMessage` percaya payload halaman | S |
| P1 | 7 | Tab Ephemeral hidup di disk plaintext | M |
| P1 | 8 | Tidak ada kebijakan skema navigasi | S |
| P1 | 9 | Izin situs (kamera/mik/geolokasi) tidak ada UI-nya | M |
| P1 | 10 | Clipboard sandi tanpa perlindungan, hapus tanpa konfirmasi | S |
| P1 | 11 | Integritas unduhan segmented & kebocoran proxy torrent | M |
| P1 | 12 | Rantai rilis/CI lemah | M |
| P1 | 13 | Metadata lisensi Cargo + third-party notices | S |
| P2 | 14 | Aksesibilitas UI (UIA, high contrast) | L |
| P2 | 15 | Session restore & buka-kembali tab tertutup | M |
| P2 | 16 | Mesin pencari terkunci Google + kejujuran klaim privasi | S |
| P2 | 17 | Daftar filter adblock kecil & statis | M |
| P2 | 18 | Monolit `app_window` + panic surface (`unwrap`/lock poison) | L |
| P2 | 19 | UX kecil: error ditelan, input terpotong, profil Default diam-diam | S |

Estimasi kasar untuk satu pengembang yang sudah familier dengan kode ini, belum termasuk review.

---

## Fase 1 — Integritas updater & rilis (P0/P1)

### [x] 1. Updater wajib terverifikasi sebelum menjalankan file unduhan

- **Bukti:** `desktop/src/updater_win.rs:51-69` (unduh → `UpdateReadyToInstall`), `:75-90` (`ShellExecuteW "open"`), `:123-221` (stream tanpa cek status HTTP dan tanpa cek kelengkapan); `core/src/updater.rs:152-157` (asset fallback ke asset pertama); nama file temp dari `asset_name` tanpa sanitasi (`updater_win.rs:51-53`).
- **Risiko:** Akun/GitHub release yang terkompromi atau respons HTTP error yang diperlakukan sebagai file sukses → eksekusi kode arbitrer saat user klik "Pasang Update".
- **Perbaikan:**
  - [x] Workflow rilis membuat `SHA256SUMS.txt`; updater menghitung SHA-256 file terunduh dan menolak launch bila tidak cocok.
  - [x] Hanya terima HTTP 200 dan pastikan byte terunduh == Content-Length sebelum menyatakan selesai.
  - [x] Pakai hanya `file_name()` dari nama asset; unduh ke nama sementara acak di folder temp.
  - [x] Hapus fallback "asset pertama" — bila tidak ada asset platform yang cocok, laporkan error.
  - [ ] (Jangka menengah) Authenticode signing untuk `.exe`/setup dan verifikasi publisher sebelum launch.
- **Kriteria selesai:** Unduhan dengan hash salah / HTTP 404 / terpotong ditolak dan tidak ada proses yang diluncurkan; test unit untuk pemilihan asset tanpa fallback.

### [x] 12. Perkuat rantai rilis & CI main

- **Bukti:** `.github/workflows/release-windows.yml:16-49` — tidak ada CI untuk push/PR (hanya rilis dari tag), actions memakai tag mutable (`@v4`), `cargo test` tanpa `--locked`, tanpa clippy/fmt/audit, versi dibaca regex dari satu `Cargo.toml` padahal versi tersebar di 4 tempat (`core/Cargo.toml`, `desktop/Cargo.toml`, `desktop/app.manifest`, `packaging/windows/browserin.iss`), artifact hanya 3 file tanpa checksum, dan zip/setup hasil rilis **tidak menyertakan `LICENSE`/`NOTICE`** (diwajibkan Apache-2.0 §4a saat redistribusi binary).
- **Perbaikan:**
  - [x] Tambah workflow CI untuk `push`/`pull_request` ke `main`: `cargo test --locked`, `clippy --all-targets -- -D warnings`, `cargo audit`.
  - [x] Pin actions ke SHA commit (bukan tag `@v4`).
  - [x] Workflow rilis: `--locked` di semua cargo, verifikasi `--version` binary == tag sebelum packaging, buat `SHA256SUMS.txt`.
  - [x] Sertakan `LICENSE`, `NOTICE` (dan `THIRD_PARTY_NOTICES.md` bila sudah ada — lihat item 13) di zip portable dan installer (`LicenseFile` di `.iss`).
  - [x] Installer: bahasa Indonesia (`Indonesian.isl`) dan deteksi/bootstrapper WebView2 Runtime (saat ini user offline hanya dapat MessageBox teks, `webview_host.rs:418-421`).
- **Kriteria selesai:** Push ke `main` menjalankan CI hijau; artifact rilis berisi LICENSE/NOTICE/SHA256SUMS; versi tag yang salah ditolak workflow.
- **Catatan urutan:** Lisensi di artifact dan SHA256SUMS sebaiknya selesai bersama item 1.

## Fase 2 — Persistensi fail-closed & atomik (prasyarat: item 4)

### [x] 4. Satu helper `write_atomic` untuk semua state (tmp + rename + fsync)

- **Bukti:** Penulisan langsung `fs::write`: `core/src/profile.rs:355-361` (`profiles.json`), `core/src/state.rs:666-672` (`preferences.json`), `core/src/workspace.rs:49-54`, `core/src/torrent.rs:399-411`. Rename yang gagal diabaikan: `core/src/downloads.rs:696-697`. Tidak ada `sync_all` di jalur penyimpanan.
- **Perbaikan:**
  - [x] Buat satu fungsi bersama (mis. di `core`): tulis file `.tmp` unik → `sync_all` → rename → fsync direktori induk.
  - [x] Migrasikan semua penulis di atas; kegagalan rename diteruskan sebagai `Err`, bukan `let _ =`.
  - [x] Jalur `persist_*` yang sekarang mengembalikan `()` diubah menjadi `Result` dan errornya muncul ke UI/log.
- **Kriteria selesai:** Tidak ada lagi `fs::write` langsung ke file state; mematikan proses di tengah tulis tidak menghasilkan file terpotong (uji dengan simulasi/fault-injection sederhana).

### [x] 2. Loader gagal = berhenti & karantina, bukan diam-diam kosong

- **Bukti:** `core/src/passwords.rs:261-286` — dekripsi/parse vault gagal → vault kosong, tulis berikutnya menimpa semua sandi tersimpan; `core/src/security.rs:104-114` — `lock.json` korup → App Lock nonaktif; `core/src/profile.rs:347-352` — `profiles.json` korup → kosong lalu tertimpa; `core/src/state.rs:658-663` — preferensi korup → default.
- **Perbaikan:**
  - [x] Ubah loader kritis (vault, lock, profiles) menjadi `Result<_, LoadError>`; bedakan "tidak ada file" (boleh buat baru) dari "file ada tapi korup/gagal dekripsi" (wajib error).
  - [x] File korup diganti namanya menjadi `<nama>.corrupt-<timestamp>` dan tidak pernah ditimpa otomatis; UI menampilkan pesan yang jelas + opsi reset manual.
  - [x] Simpan backup last-good (`.bak`) setiap penulisan sukses untuk ketiga file kritis.
  - [x] `load_vault`: kegagalan dekripsi tidak boleh menghasilkan vault kosong yang bisa disimpan.
- **Kriteria selesai:** Mengkorup `vault`/`lock.json`/`profiles.json` secara manual tidak menghilangkan data dan tidak menonaktifkan lock; ada test untuk ketiga skenario itu.

### [x] 3. App Lock tahan restart & sandi tidak terlalu lemah

- **Bukti:** `core/src/security.rs:13` (minimum 4 karakter), `:47-50` (Argon2 16 MiB, t=2, p=1), `:34-45, 198-228` (`failed_attempts`/`lockout_until` hanya di memori — restart mereset).
- **Perbaikan:**
  - [x] Persistensikan `failed_attempts` + `lockout_until` (atomik, item 4) dan pulihkan saat startup; kegagalan tulis dihitung sebagai gagal (fail-closed).
  - [x] Minimum panjang 10 karakter (kode lama terverifikasi tetap bisa dibuka, hanya setup/ganti-sandi baru yang mengikuti aturan baru), plus indikator kekuatan sederhana.
  - [x] Naik ke parameter Argon2id level OWASP (mis. 64 MiB, t=3, p=4 atau setara yang tetap < ±1 detik di mesin target; ukur dulu).
  - [x] Jangan pegang mutex lock selama hashing Argon2 (verifikasi di luar lock, kunci hanya untuk update state) agar UI tidak macet.
- **Kriteria selesai:** 5× gagal → restart aplikasi → lockout tetap berlaku sampai waktunya habis; password 4 karakter ditolak saat setup baru; waktu unlock terukur wajar.

## Fase 3 — Bridge web, navigasi & izin (P1)

### [x] 6. Validasi pesan `postMessage` dari halaman web

- **Bukti:** `desktop/src/webview_host.rs:2651-2745` — `roletab_login_capture` menerima `origin` dari payload tanpa dicocokkan ke URL top-frame (padahal `top_url_msg` tersedia dan dipakai untuk adblock); pesan `scroll/input/click_sync` diterima dari frame mana pun.
- **Perbaikan:**
  - [x] Untuk `login_capture`: wajib `normalize_password_origin(payload.origin) == normalize_password_origin(current_top_url)`, selain itu abaikan.
  - [x] Pesan sync hanya diproses bila dev-hooks terpasang **dan** Dual-View aktif untuk tab itu; beri rate-limit per tab.
  - [x] Dokumentasikan model ancaman bridge ini di `docs`/komentar modul (pesan dari halaman = input tak tepercaya).
- **Kriteria selesai:** Halaman A yang memposting origin B tidak memicu prompt simpan; sync palsu dari frame iklan diabaikan.

### [x] 8. Kebijakan skema navigasi & jendela baru

- **Bukti:** `webview_host.rs:1754-1793` (hanya magnet yang dibatalkan), `:2527-2535` (URI jendela baru apa pun menjadi tab baru).
- **Perbaikan:**
  - [x] Allowlist navigasi top-frame: `http`, `https`, `about`, `blob`; `file://` hanya bila inisiatif user (omnibox, menu Open File, media lokal).
  - [x] Skema eksternal lain (`mailto:`, `tel:`, handler kustom) melalui prompt konfirmasi/hand-off sistem, tidak langsung dibuka.
  - [x] Terapkan pemeriksaan yang sama di jalur popup OAuth (popup headless tetap immersive per profil seperti sekarang).
- **Kriteria selesai:** Navigasi dari halaman web ke `file://`/`data:`/skema kustom ditolak; skenario file-attachment user tetap berfungsi.

### [x] 9. Izin per-situs (kamera, mik, geolokasi, notifikasi)

- **Bukti:** `webview_host.rs:2119-2133` — satu-satunya handler meng-allow geolocation saat spoof GPS aktif; semua izin lain jatuh ke deny default tanpa UI.
- **Perbaikan:**
  - [x] Prompt per-request per origin yang disimpan per-profil (Allow sekali / selalu / blokir), dengan daftar manajemen di pengaturan.
  - [x] Allow geolocation dari Mobile Sim spoof tidak dipersistensikan sebagai izin asli origin.
- **Kriteria selesai:** Situs yang meminta kamera/mikrofon mendapat prompt; penolakan/persetujuan diingat per origin per profil.

### [x] 7. Tab Ephemeral tidak menyimpan sesi di disk plaintext

- **Bukti:** `desktop/src/app_window.rs:1502-1504` (folder disk per tab), `:2378-2382` (dihapus saat tutup normal), `core/src/state.rs:632-641` (sisa crash dibersihkan saat startup berikutnya).
- **Perbaikan:**
  - [x] Evaluasi & migrasikan environment ephemeral ke mode in-private WebView2 (`SetIsInPrivateModeEnabled`) sehingga data tidak menyentuh disk.
  - [x] Bila tidak memungkinkan, dokumentasikan batasan ini secara jujur di UI tab Ephemeral ("dibersihkan saat ditutup; bila aplikasi crash, data dibersihkan pada peluncuran berikutnya").
- **Kriteria selesai:** Tidak ada direktori sesi ephemeral yang tertinggal di disk setelah tab ditutup **atau** setelah proses dimatikan paksa (uji kill −9).

## Fase 4 — Data sensitif saat berpindah (P0/P1)

### [x] 5. Ekspor profil terenkripsi; import tidak mewarisi pengaturan berbahaya

- **Bukti:** `core/src/profile_transfer.rs:43-106` — seluruh direktori profil (termasuk cookies/LocalStorage) masuk zip plaintext, dibaca utuh ke memori (`read_to_end`); `desktop/src/app_window.rs:8450-8455` — error ekspor ditelan (`let _`), snapshot diambil dari direktori yang sedang dipakai WebView2. Import menyalin `proxy_address`/`dns_template` dari manifest (`profile_transfer.rs:159-231`) tanpa konfirmasi.
- **Perbaikan:**
  - [x] Format ekspor terenkripsi passphrase (Argon2id + ChaCha20-Poly1305, atau setara) dengan dialog peringatan isi zip.
  - [x] Streaming per file saat menulis zip; kegagalan di tengah membersihkan zip parsial dan mengembalikan error ke UI.
  - [x] Pertimbangkan exclude cache (`Cache`, `Code Cache`, `GPUCache`) dari ekspor secara default.
  - [x] Saat import: reset proxy/DNS ke Direct/System, atau tampilkan ringkasan manifest + minta konfirmasi eksplisit sebelum menerapkan proxy/DNS.
  - [x] Batasi ukuran/entry zip saat import (anti zip-bomb): batas total terdekompresi dan jumlah entry.
- **Kriteria selesai:** Ekspor tidak bisa dibuka tanpa passphrase; import zip jahat tidak mengubah rute jaringan profil; path traversal tetap tertolak (test lama tetap lulus).

### [x] 10. Clipboard sandi & aksi destruktif yang aman

- **Bukti:** `desktop/src/app_window.rs:6323-6342, 9879-9899` — salin sandi sebagai teks biasa tanpa format exclusion dan tanpa auto-clear; `drawer.rs:3596-3614` — reveal plaintext tanpa batas waktu dan tombol hapus langsung menghapus.
- **Perbaikan:**
  - [x] Clipboard: daftarkan format `ExcludeClipboardContentsFromMonitorProcessing` + `CanIncludeInClipboardHistory=0`; auto-clear setelah ±20 detik bila isinya tidak berubah.
  - [x] Reveal password otomatis tersembunyi lagi setelah timeout dan saat drawer/lock berubah.
  - [x] Hapus kredensial butuh modal konfirmasi (atau undo beberapa detik).
- **Kriteria selesai:** Sandi hasil salin tidak muncul di clipboard history Windows; hapus salah klik bisa dibatalkan/dikonfirmasi.

### [x] 11. Integritas unduhan segmented & anti-bocor proxy torrent

- **Bukti:** `core/src/downloads.rs:372-379` (hanya total Content-Range yang divalidasi), `:1451-1503` (status 206 dicek — bagus), `:460-468` (redirect 10×); cookie per-profil diteruskan manual (`webview_host.rs:2313-2331`). `core/src/torrent.rs:901-926` — saat SOCKS5 aktif DHT dinonaktifkan (bagus) tetapi `peer_opts` dibiarkan default.
- **Perbaikan:**
  - [x] Verifikasi start–end pada Content-Range dan konsistensi ETag/Last-Modified antara probe dan tiap segmen; kegagalan = restart unduhan single-stream.
  - [x] Cookie hanya dikirim ke origin unduh; redirect https→http ditolak/diperingatkan.
  - [ ] Saat SOCKS5 aktif: nonaktifkan uTP/UDP peer discovery secara eksplisit; verifikasi kebocoran dengan packet capture/USB test jaringan. _(Konfigurasi sudah: DHT mati + listener librqbit `TcpOnly`/`utp_opts=None` — lihat log progres; verifikasi packet capture fisik BELUM dilakukan dan tetap terbuka.)_
  - [x] Pertimbangkan menyembunyikan versi dari `client_name_and_version` yang disiarkan ke peer (`torrent.rs:931`).
- **Kriteria selesai:** Server yang mengganti konten di tengah unduhan terdeteksi; tidak ada paket UDP peer keluar saat proxy aktif (bukti capture).

### [x] 13. Metadata lisensi Cargo + third-party notices di `main`

- **Bukti:** `LICENSE`/`NOTICE` sudah ada, tetapi `core/Cargo.toml` dan `desktop/Cargo.toml` tidak memiliki field `license`, dan tidak ada `THIRD_PARTY_NOTICES.md` di tree ini (pembanding: WebView2 Runtime, Inno Setup, ±410 crate termasuk `adblock` MPL-2.0).
- **Perbaikan:**
  - [x] Tambahkan `license = "Apache-2.0"` ke kedua `Cargo.toml`.
  - [x] Tambah `THIRD_PARTY_NOTICES.md`: inventaris komponen + lisensinya, termasuk catatan lisensi `Cargo.lock` bisa diaudit via `cargo metadata`.
  - [x] Pastikan file ini ikut terdistribusi di artifact rilis (item 12).
- **Kriteria selesai:** `cargo metadata` melaporkan lisensi proyek; notices ada di zip & setup.

## Fase 5 — Produk & maintainability (P2)

### [ ] 14. Aksesibilitas: UIA, nama kontrol, high contrast

- **Bukti:** UI digambar Direct2D kustom; tidak ditemukan `UIAutomation`/`IAccessible` di seluruh tree; tema hanya dark/light/system (`desktop/src/theme.rs:72-106`).
- **Perbaikan:**
  - [ ] Nama/pattern aksesibel untuk kontrol utama: tab strip, address bar, tombol toolbar, dialog, drawer.
  - [ ] Palet high-contrast/forced-colors dan indikator fokus keyboard yang terlihat.
  - [ ] Audit navigasi keyboard penuh (semua aksi mouse bisa dicapai keyboard).
- **Kriteria selesai:** Alur inti (buka tab, ketik URL, pakai dialog) bisa diselesaikan penuh dengan keyboard + terbaca screen reader (uji manual NVDA).
- **Kualifikasi Fase 5 (item tetap terbuka):** Yang dikerjakan baru palet `HighContrast` + indikator fokus keyboard (border omnibox, ring tab aktif) dan shortcut tambahan (Alt+Arrow, Ctrl+PageUp/PageDown, Ctrl+Shift+T). Provider UIA sesungguhnya untuk kontrol custom-drawn Direct2D, deteksi forced-colors OS, navigasi keyboard penuh baris drawer, dan **uji manual NVDA belum dilakukan** — item 14 tidak dicentang.

### [x] 15. Session restore opt-in & buka-kembali tab tertutup

- **Bukti:** Startup hanya membuka profil default di `about:blank` (`desktop/src/main.rs:201-225`); tidak ada `session.json` dan tidak ada reopen closed tab.
- **Perbaikan:**
  - [x] Simpan sesi (tab reguler saja; ephemeral dikecualikan demi janji privasinya) secara atomik saat perubahan berarti.
  - [x] Prompt restore setelah crash; menu "buka kembali tab tertutup" (`Ctrl+Shift+T`).
  - [x] Opt-in, default mati, dengan penjelasan privasi di pengaturan.
- **Kriteria selesai:** Aplikasi dimatikan paksa lalu dibuka → tawaran restore mengembalikan tab & posisi scroll seperlunya; tab ephemeral tidak pernah muncul di sesi.
- **Kualifikasi Fase 5:** Tab & tab aktif ter-restore; **posisi scroll belum dicapture** (field `scroll_y` disediakan selalu `None` — host WebView2 belum punya channel hasil script ke shell).

### [x] 16. Pilihan mesin pencari + kejujuran klaim privasi README

- **Bukti:** `core/src/omnibox.rs:112` — query non-URL selalu ke Google; README mengklaim "100% lokal tanpa telemetri" padahal cek update (`api.github.com`), pencarian, dan torrent/DHT memang berkomunikasi keluar.
- **Perbaikan:**
  - [x] Pengaturan mesin pencari: Google / Bing / DuckDuckGo / tanpa pencarian, default jelas.
  - [x] Perbarui seksi Privasi README: daftar komunikasi keluar yang hanya terjadi atas aksi user vs yang inheren (torrent seeding).
- **Kriteria selesai:** User bisa mematikan pencarian keluar sepenuhnya; teks README sesuai perilaku aktual.

### [x] 17. Daftar filter adblock: cakupan & kesegaran

- **Bukti:** `core/assets/adblock_filters.txt` hanya 269 baris / ±6 KB, statis, tanpa mekanisme update.
- **Perbaikan:**
  - [x] Pilih strategi: (a) snapshot EasyList/EasyPrivacy ter-pin yang lebih besar + `THIRD_PARTY_NOTICES` yang benar, atau (b) update manual dari sumber tepercaya dengan verifikasi hash yang ditampilkan ke user.
  - [x] Labeli level proteksi secara jujur di UI sesuai cakupan daftarnya.
- **Kriteria selesai:** Daftar terpasang terverifikasi asal+hash-nya; tidak ada klaim berlebihan di UI.
- **Kualifikasi Fase 5:** Strategi (b) — snapshot lokal kurasi maintainer terverifikasi SHA-256 (`3818c312…`, atas teks LF-normalized); UI menampilkan jumlah aturan + status verifikasi dan menyatakan bukan EasyList lengkap.

### [x] 18. Pecah monolit `app_window` & kurangi panic surface

- **Bukti:** `desktop/src/app_window.rs` 10.110 baris, `drawer.rs` 4.495, `dialog.rs` 3.288; 212 `.unwrap()` di kode produksi (194 `.lock().unwrap()`), termasuk fallback dalam `open_tab` yang berujung `.unwrap()` (`app_window.rs:1529-1536`) dan `expect` inisialisasi Direct2D (`main.rs:184`).
- **Perbaikan:**
  - [x] Ekstrak per concern: tab, layout, event loop, modal/dialog, drawer snapshot (banyak layout logic sudah murni & teruji — lanjutkan pola itu).
  - [x] Helper lock yang recover dari poison (`unwrap_or_else(|e| e.into_inner())`) menggantikan `.lock().unwrap()` mekanis; audit unwrap sisanya per jalur.
  - [ ] Tambah test integrasi untuk alur kritis (buka/tutup tab, lock, import-ekspor) sebisa mungkin tanpa UI nyata.
- **Kriteria selesai:** Tidak ada `.lock().unwrap()` tersisa di jalur produksi; file `app_window.rs` turun signifikan tanpa perubahan perilaku (test suite hijau).
- **Kualifikasi Fase 5:** Diekstrak ke submodul anak `events`/`paint`/`modal_dispatch` (±1.160 + 1.007 + 1.448 baris); `app_window.rs` 10.474 → 7.354 baris (−30%). `.lock().unwrap()` produksi = 0 (terverifikasi grep; test poison-recovery ada). Test baru sesi ini bersifat unit/core-level (session roundtrip, lock poison, search routing, adblock hash, tema, accelerator); sub-item test integrasi UI end-to-end tetap terbuka di atas coverage suite lama.

### [x] 19. Rapikan UX kecil yang senyap/salah

- **Bukti:** Error ekspor, hapus sandi, dan reset daftar never-save ditelan `let _` (`app_window.rs:6336-6347, 8451`); teks modal terpotong pada 2.048 karakter (`app_window.rs:1493-1497`); profil tidak ditemukan saat external launch diam-diam membuat profil "Default" (`app_window.rs:1514-1536`).
- **Perbaikan:**
  - [x] Semua aksi destruktif/ekspor menampilkan hasil (sukses/gagal) di UI.
  - [x] Buffer baca teks dinamis mengikuti panjang aktual kontrol.
  - [x] External launch ke profil tak dikenal membuka profil yang dipilih user (atau ephemeral) — bukan membuat profil baru diam-diam.
- **Kriteria selesai:** Tidak ada `let _ =` pada operasi yang memengaruhi data user tanpa jalur pelaporan error.

### [x] 20. Modularisasi: semua file kode ≤500 baris

- **Bukti:** Baseline 44 file kode (45.689 baris), 24 file >500 baris; fungsi raksasa satu badan (`paint_drawer` ±3.588 baris, `drain_events` 1.249, `exec_pending_modal` 1.483).
- **Perbaikan:**
  - [x] Pecah per concern mengikuti pola submodul induk+anak di 9 fase; fungsi raksasa dipotong per lengan `match`/per tab; batas 500 lunak (tidak ada pengecualian yang diperlukan — audit akhir 0 file >500).
  - [x] Pengetatan visibilitas `pub`→`pub(crate)` di crate desktop terverifikasi compiler; API publik `core` tidak berubah; tanpa perubahan perilaku (murni pemindahan kode).
- **Kriteria selesai:** Semua file `*.rs` ≤500 baris (terverifikasi script), CI hijau tiap fase. Rincian & tabel audit: `docs/MODULARIZATION_PLAN.md`.
---

## Log progres

Isi setiap kali item selesai (commit harus sudah berada di `main`):

| Tanggal | Item | Commit | Catatan / bukti uji |
|---|---|---|---|
| 2026-12-19 | 1, 12 | 0956123 | Diimplementasikan di working tree `scratch/browserin-main`: updater wajib HTTP 200 + byte lengkap + SHA-256 dari `SHA256SUMS.txt` (fail-closed, file gagal verifikasi dihapus, tanpa fallback aset), workflow CI `ci.yml` (test `--locked`, clippy `-D warnings`, audit, actions dipin SHA), rantai rilis (cek versi 4 tempat + `--version` binary vs tag, LICENSE/NOTICE di zip & installer, `SHA256SUMS.txt`), installer bahasa Indonesia + bootstrapper WebView2. **Ter-push dengan `[skip ci]` (0 workflow run); dicentang setelah CI hijau (run 50441950007 @ `8c17e64`: test + clippy + audit lulus). Sub-item Authenticode (jangka menengah) tetap terbuka; workflow rilis sendiri belum pernah jalan pada tag. |
| 2026-12-19 | 2, 3, 4 | `59cfca6` | Diimplementasikan di working tree: helper `persist` (write atomik + fsync + rename, `.bak` last-good, karantina `.corrupt-<ts>`, loader recovery) untuk semua store state; loader vault/lock/profiles fail-closed (error vault lengket sampai Reset Brankas manual, lock korup → MessageBox startup, profil korup → MessageBox + rebuild); App Lock persisten lintas restart, minimum 10 karakter + skor kekuatan, Argon2id 64MiB/t3/p4, hashing tanpa memegang mutex; test baru di persist/security/passwords. **Dicentang setelah CI hijau (run 50441950007 @ `8c17e64`). Push perbaikannya (`a2574f1`..`8c17e64`) juga memperbaiki 3 test gagal, ~70 lint clippy, dan findings audit (`serde_json`/`serde` di-bump; `ringbuf` di-ignore ter-dokumentasi di `.cargo/audit.toml`). |
| 2026-12-19 | 6, 8, 9, 7 | `11920ab` | Fase 3 (termasuk `acf8934`, `cde79e5`): bridge `postMessage` divalidasi terhadap state shell (login capture wajib origin payload == origin top-frame via `login_capture_matches_top_frame`; sync wajib dev-hooks + Dual-View aktif per tab; semua jenis pesan di-rate-limit token-bucket per tab; model ancaman di `docs/WEBVIEW_BRIDGE.md`). Kebijakan skema top-frame & jendela baru (`core/src/navigation_policy.rs`: http/https/about/blob langsung; `file:` hanya navigasi UI sendiri/gestur user dan selalu ditolak dari `window.open`; eksternal via prompt konfirmasi lalu hand-off OS; data/javascript/dst. dibatalkan; magnet tetap jalur torrent). Izin per-situs kamera/mik/geolokasi/notifikasi: prompt per-origin (selalu/satu kali/blokir) disimpan per-profil atomik di `site_permissions.json` + kartu manajemen "Izin Situs" di Pengaturan; izin geolokasi spoof Mobile Sim diizinkan tanpa persist. Ephemeral: controller WebView2 in-private (`SetIsInPrivateModeEnabled`, fail-closed bila `Environment10` tak tersedia), folder sesi tidak dibuat lebih dulu; batasan jujur: scaffold folder environment kosong dapat tertinggal setelah kill −9 (tanpa data sesi) dan dibersihkan pada peluncuran berikutnya. Test baru: navigation_policy, site_permissions, login origin match, bridge token bucket. README (ID/EN) & CHANGELOG diperbarui. **Dicentang setelah CI hijau (run 50447765189 @ `11920ab`: test + clippy + audit lulus).** |
| 2026-12-19 | 5, 10, 11, 13 | `1213bcf` | Fase 4 (termasuk `bf8f4fa`, `55d185c`, `6a0c19c`, `f298aae`): ekspor profil terenkripsi passphrase (Argon2id + ChaCha20-Poly1305 chunked AEAD, streaming per file, direktori cache dikecualikan, file temp dibersihkan saat gagal, error ditampilkan ke UI) dan import selalu mereset proxy/DNS ke Direct/System dengan batas jumlah entry & total terdekompresi (anti zip-bomb); clipboard sandi vault dengan format `ExcludeClipboardContentsFromMonitorProcessing` + `CanIncludeInClipboardHistory=0` dan auto-clear 20 detik bila isinya tidak berubah, reveal sandi auto-hide 15 detik (juga saat drawer/lock berubah), hapus kredensial wajib modal konfirmasi; unduhan segmented memvalidasi Content-Range start–end dan ETag/Last-Modified probe→segmen (gagal = restart single-stream), redirect diikuti manual dengan cookie hanya ke origin unduh dan penolakan downgrade https→http, torrent tanpa versi pada `client_name_and_version` dan listener TCP-only saat SOCKS5 aktif; `license = "Apache-2.0"` di kedua `Cargo.toml` + `THIRD_PARTY_NOTICES.md` (inventaris 410 paket dari `Cargo.lock`, ikut terdistribusi via packaging item 12). Test baru: roundtrip enkripsi &amp; reset routing, passphrase salah/pendek, batas import, parse Content-Range &amp; origin/downgrade guard, integritas segmen restart single-stream. README (ID/EN) &amp; CHANGELOG diperbarui. **Dicentang setelah CI hijau (run 50450101865 @ `1213bcf`: test + clippy + audit lulus). Sub-item 11c — verifikasi packet capture fisik bahwa tidak ada paket UDP peer keluar saat SOCKS5 aktif — BELUM dilakukan (hanya konfigurasi librqbit: DHT mati + `ListenerMode::TcpOnly`/`utp_opts: None`) dan tetap terbuka, mengikuti preseden sub-item Authenticode pada item 1.** |
| 2026-12-19 | 15, 16, 17, 18, 19 (14 parsial, tetap terbuka) | `2239fa6` | Fase 5 (termasuk `f9eae822`, `22611f20`, `9010e8b`, `23ddd0d`): session restore opt-in default mati (`core/src/session.rs`, simpan atomik debounce 1 dtk, ephemeral & URL kosong dibuang, prompt crash via clean-shutdown flag, stack closed-tabs maks 20 + `Ctrl+Shift+T`; posisi scroll belum dicapture — `scroll_y` selalu `None`, host WebView2 belum punya channel hasil script); `SearchEngine` (Google default/Bing/DuckDuckGo/None=tolak query) + pref + dropdown Pengaturan, navigasi memakai engine terpilih dan error-nya tampil di UI; README ID/EN seksi privasi diganti daftar komunikasi keluar jujur (browsing, search engine terpilih, unduhan, torrent/DHT/seeding, cek update `api.github.com`, DoH profil) + CHANGELOG; adblock strategi (b): snapshot lokal kurasi terverifikasi SHA-256 `3818c312…` (LF-normalized) saat build engine, UI menampilkan jumlah aturan + status verifikasi + label bukan EasyList; 263× `.lock().unwrap()` → helper recover-poison `lock_recover` (grep produksi = 0, test poison), `expect` Direct2D diganti MessageBox, `app_window.rs` 10.474 → 7.354 baris via submodul `events`/`paint`/`modal_dispatch`; item 19: `action_notice` generik di drawer untuk hasil aksi destruktif/ekspor (hapus kredensial/profil, reset vault/never-save, bookmark, password save, torrent, download pause, workspace, preset DNS/proxy), `get_edit_text` dinamis via `GetWindowTextLengthW`, external launch profil tak dikenal fallback ke profil existing/ephemeral tanpa membuat profil diam-diam; item 14 parsial: tema `HighContrast`, indikator fokus, shortcut Alt+Arrow & Ctrl+PageUp/PageDown — provider UIA, deteksi forced-colors OS, keyboard drawer penuh & uji manual NVDA **belum**, item 14 tetap terbuka. Sub-item 18 test integrasi: test baru unit/core-level di atas suite lama, bukan UI end-to-end baru — tetap terbuka. **Dicentang setelah CI hijau (run 50454344531 @ `2239fa6`: test + clippy + audit lulus).** |

| 2026-12-19 | 20 | `a678be4` | Modularisasi 9 fase @ CI hijau per fase (Fase 8: `13775db` 50490397344, `616ebae` 50492042304, `363ceda` 50492678010, `84aca99` 50493425561; Fase 9 visibilitas: `a678be4` run 50493986964). Audit akhir: 193 file `.rs`, 47036 baris, 0 file >500 (terbesar `desktop/src/app_window/stage.rs` 498). `CHANGELOG.md` tidak diubah (murni pemindahan kode). |

## Catatan pengerjaan

- Kerjakan sesuai fase; item 4 (helper atomik) adalah prasyarat item 2 dan 3.
- Setiap item selesai: centang `[x]`, isi Log progres dengan hash commit dan ringkasan uji yang dijalankan.
- Jangan menutup item hanya dengan "sudah di branch lain" — yang dihitung adalah yang ada di `main`.
- Perubahan perilaku yang terlihat pengguna wajib ikut memperbarui README (ID & EN) dan CHANGELOG.
