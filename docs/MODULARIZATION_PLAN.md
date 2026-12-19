# Rencana Modularisasi — Setiap File ≤ 500 Baris

Status: **PERENCANAAN** (belum dieksekusi). Baseline diukur dari working tree
`main` @ `2aeb50c` ditambah fix AI Assistant yang belum ter-push.

## 1. Tujuan dan aturan main

1. **Setiap file kode sumber ≤ 500 baris fisik** (termasuk baris kosong,
   komentar, dan test). Target kerja: 350–480 baris per file agar ada ruang
   tumbuh tanpa langsung melanggar batas. **Batas ini lunak (instruksi user
   2026-12-19): bila seam alami suatu file menghasilkan sedikit di atas
   500 baris, jangan dipaksakan dipecah — file utuh yang kohesif lebih
   penting daripada angka persis.** Yang dihitung: semua `*.rs` di
   `core/src` dan `desktop/src`. Di luar hitungan: `Cargo.lock`, aset biner
   (`assets/icon.png/.ico`), dan dokumen (`*.md`, `adblock_filters.txt` saat
   ini 270 baris — tetap dipantau).
2. **Satu file = satu concern.** File baru dinamai dari concern-nya, bukan
   dari nomor urut.
3. **Tanpa perubahan perilaku.** Modularisasi murni memindahkan kode:
   tidak ada refactor logika, tidak ada format ulang massal, tidak ada
   penggantian nama publik. API publik crate (`pub mod` di `core/src/lib.rs`,
   item `pub` desktop) tidak berubah — file induk mengekspor ulang dengan
   `pub use`.
4. **CI hijau pada setiap langkah.** Satu concern/kumpulan terkait per
   commit (atau satu rangkaian commit kecil per file asal), push tanpa
   `[skip ci]`, poll workflow (`cargo test --locked` + clippy `-D warnings`
   + `cargo audit`) sampai hijau sebelum lanjut.
5. **Freeze:** mulai sekarang tidak ada file baru > 500 baris dan tidak ada
   penambahan ke file yang sudah > 500 baris kecuali perbaikan bug seperlunya.

## 2. Inventaris baseline (44 file kode, 45.689 baris)

24 file melanggar batas, berisi 41.948 baris (92% dari total kode):

| File | Baris | Isi dominan saat ini |
|---|---:|---|
| `desktop/src/app_window.rs` | 8.444 | Induk: types+const+JS AI (1–460), layout helpers, `BrowserWindow` (1292), `create_browser_window`, 2 blok `impl BrowserWindow` (1858, 7558), test 8201–akhir |
| `desktop/src/drawer.rs` | 5.108 | Types/helpers (1–1191) + **satu fungsi `paint_drawer` 1192–4780 (±3.588 baris)** + test |
| `desktop/src/dialog.rs` | 3.369 | 4 keluarga modal: confirm (277–758), `ModalState` (758–1384), credential (1384–2042), chip DNS/proxy (2042–2677), bookmark (2677–3323) |
| `desktop/src/webview_host.rs` | 3.334 | `AppEvent`+`TabWebView` (174–1254), `EnvCache`+create (1363–1955), `wire_events` (1979–3296) |
| `core/src/downloads.rs` | 2.935 | Types+manager (1–999), segmented engine (999–2008), explorer reveal, test 2083–akhir (±850) |
| `core/src/torrent.rs` | 1.832 | Magnet parse (79–267), worker loop (267–1487), test |
| `desktop/src/app_window/modal_dispatch.rs` | 1.483 | Satu fungsi `exec_pending_modal` |
| `core/src/adblock.rs` | 1.286 | Prefs+engine+popup guard+cosmetic (1–983), test 983–akhir |
| `desktop/src/app_window/events.rs` | 1.249 | Satu fungsi `drain_events` (match raksasa atas `AppEvent`) |
| `core/src/mobile_sim.rs` | 1.226 | Katalog device, enum mode, geo override, config, stage layout, test |
| `core/src/profile.rs` | 1.181 | Types+store, DNS/proxy, cache clear (647–827), test |
| `core/src/ffi.rs` | 1.117 | Dispatch + handler per request kind, test |
| `core/src/state.rs` | 1.053 | Enum preferensi, `AppPreferences`, entry tab/download, `CoreContext` |
| `core/src/passwords.rs` | 1.040 | Vault crypto v1/v2 + manager, test |
| `desktop/src/app_window/paint.rs` | 1.008 | Satu fungsi `paint` |
| `desktop/src/popup.rs` | 897 | Window popup + `PopupInner` per jenis konten |
| `desktop/src/drawer_win.rs` | 844 | Jendela drawer + EDIT pencarian/prompt AI |
| `core/src/responsive.rs` | 801 | Preset, split layout, `UrlSyncGuard` |
| `desktop/src/icons.rs` | 694 | `IconKind`, data shape SVG, renderer |
| `core/src/profile_transfer.rs` | 661 | Export/import profil terenkripsi |
| `core/src/bookmarks.rs` | 636 | Types + `BookmarkManager` |
| `core/src/history.rs` | 617 | Store + grouping + manager |
| `core/src/security.rs` | 587 | Browser lock manager |
| `core/src/updater.rs` | 546 | Cek release + SHA-256 sendiri |

File yang sudah patuh (tetap dipantau pertumbuhannya): `d2d.rs` (435),
`default_browser.rs` (359), `omnibox.rs` (351), `main.rs` (305),
`updater_win.rs` (304), `media_viewer.rs` (289), `site_permissions.rs` (282),
`persist.rs` (272), `theme.rs` (225), dll.

## 3. Pola teknis (preseden sudah ada di repo)

Repo sudah membuktikan pola ini pada audit item 18: `app_window.rs`
mendeklarasikan `mod events; mod modal_dispatch; mod paint;` dan tiap
file anak berisi `use super::*; impl BrowserWindow { … }`. Pola yang sama
dipakai untuk semua pecahan:

- File asal yang dipecah menjadi **direktori modul**: `foo.rs` → `foo/mod.rs`
  (hanya berisi deklarasi `mod`, konstanta bersama yang kecil, dan
  `pub use` re-export agar API lama utuh), lalu `foo/<concern>.rs`.
- Alternatif `foo.rs` tetap sebagai induk + folder `foo/` juga legal di
  Rust 2018+ dan dipakai `app_window` saat ini; pilih satu pola per crate
  secara konsisten (desktop: pola `app_window` yang ada; core: pola
  direktori modul) dan jangan campur dalam satu crate.
- Test ikut pindah ke file concern pemiliknya (blok `#[cfg(test)]` di
  bawah file tersebut). Suite test raksasa (`downloads` ±850 baris,
  `drawer` ±330, `adblock` ±300) dipecah per topik menjadi
  `foo/tests_<topik>.rs` yang tetap dimuat sebagai `#[cfg(test)] mod`.
- Visibilitas: mulai dari yang ada (`pub`/`pub(super)`), perdalam ke
  `pub(crate)` hanya bila compiler membuktikan tidak ada pemakai luar —
  sebagai fase pengetatan tersendiri di akhir, bukan dicampur ke langkah
  pindah kode.
- Awas jalur relatif: `include_bytes!("../../assets/icon.png")`
  (`app_window.rs:117`) dan `include_str!("../assets/adblock_…")`
  (`adblock.rs`) berubah arti saat file pindah direktori — sesuaikan
  path-nya pada langkah yang sama.
- `static … OnceLock` pendaftar kelas jendela (`REG_MODAL`, `REG_DRAWER`,
  `REG_POPUP`, `REG_WEBPOPUP`, …) harus tetap tunggal: ia ikut file yang
  memiliki fungsi registrasi/pembuatan jendelanya, dan file lain
  memanggilnya lewat induk.

## 4. SOP per langkah (berlaku untuk semua fase)

1. Ukur ulang file sasaran dan petakan rentang baris tiap fungsi/blok
   `impl` (langkah ini yang sudah dilakukan untuk dokumen ini).
2. Ekstrak persis rentang baris tersebut (byte-for-byte) ke file baru —
   tanpa menyalin ulang manual dari ingatan.
3. Pindahkan test terkait, sesuaikan `use`/`pub use`/path aset.
4. Commit kecil: satu file asal per rangkaian commit. Push via Git Data
   API (parent = tip `main` terkini), poll CI sampai hijau; error compile
   diperbaiki pada commit lanjutan, tidak menumpuk dengan langkah berikut.
5. Perbarui tabel progres di dokumen ini pada setiap fase selesai.
6. Verifikasi batas: hitung ulang baris semua file `*.rs`
   (`fs`/script hitung baris) — tidak boleh ada file baru > 500.

Estimasi total: ±45–60 langkah push/CI (bisa digabung bila dua file kecil
sangat terkait). Tidak ada estimasi tanggal; urutan dipilih agar
file paling berisiko (fungsi raksasa `paint_drawer`, `drain_events`,
`exec_pending_modal`, `handle_drawer_action`, `wire_events`) dikerjakan
paling akhir dengan pola yang sudah teruji.

## 5. Target struktur per file (hasil akhir yang direncanakan)

Angka = perkiraan baris fisik hasil akhir (termasuk test pada file itu).
Rentang fungsi diambil dari peta `fn` baseline §2; bila pengukuran ulang
berbeda, rentang menang atas angka perkiraan ini.

### Fase 1 — Validasi pola pada file kecil–sedang (risiko rendah)

| Asal | Pecahan target |
|---|---|
| `core/src/updater.rs` (546) | `updater/mod.rs` ±130 (tipe hasil+re-export) · `updater/sha256.rs` ±190 (`Sha256` 234–391) · `updater/check.rs` ±230 (parse release+cek) · test ikut masing-masing |
| `core/src/security.rs` (587) | `security/mod.rs` ±300 (manager+status) · `security/store.rs` ±150 (persist config) · test ±140 |
| `core/src/history.rs` (617) | `history/mod.rs` ±230 (entry+grouping) · `history/manager.rs` ±170 · test ±160 |
| `core/src/bookmarks.rs` (636) | `bookmarks/mod.rs` ±200 · `bookmarks/store.rs` ±190 (persist) · test ±145 |
| `core/src/profile_transfer.rs` (661) | `profile_transfer/mod.rs` ±150 (konstanta+manifest) · `export.rs` ±250 · `import.rs` ±180 · test ±150 |
| `desktop/src/icons.rs` (694) | `icons/mod.rs` ±120 (`IconKind`+API) · `icons/paths.rs` ±230 (data `SvgShape` 70–292) · `icons/render.rs` ±320 (`SvgOp`+gambar 292–607) |

### Fase 2 — Core menengah

| Asal | Pecahan target |
|---|---|
| `core/src/responsive.rs` (801) | `responsive/mod.rs` ±150 (preset+`PaneRole`) · `layout.rs` ±280 (geometri split 103–336) · `url_sync.rs` ±180 · test ±120 |
| `core/src/adblock.rs` (1.286) | `adblock/mod.rs` ±200 (prefs+info filter bundled; **sesuaikan path `include_str!`**) · `engine.rs` ±450 (inti `check_network_request`) · `stats.rs` ±150 · `popup_guard.rs` ±180 · `cosmetic.rs` ±160 · `tests.rs` ±300 |
| `core/src/mobile_sim.rs` (1.226) | `mobile_sim/mod.rs` ±220 (katalog+enum) · `geo.rs` ±180 · `config.rs` ±320 · `stage.rs` ±340 · test ±175 |
| `core/src/profile.rs` (1.181) | `profile/mod.rs` ±250 (record+preset) · `store.rs` ±360 (CRUD) · `network.rs` ±240 (DNS/proxy) · `cache.rs` ±180 (cache clear) · test ±360 |
| `core/src/passwords.rs` (1.040) | `passwords/mod.rs` ±260 (types+manager) · `vault.rs` ±440 (crypto v1/v2 328–755) · test ±290 |
| `core/src/state.rs` (1.053) | `state/mod.rs` ±210 (enum+katalog) · `preferences.rs` ±210 · `entries.rs` ±160 (tab/download) · `context.rs` ±260 (`CoreContext`) · test ±270 |

### Fase 3 — Core besar

| Asal | Pecahan target |
|---|---|
| `core/src/ffi.rs` (1.117) | `ffi/mod.rs` ±250 (dispatch+envelope) · `ffi/handlers_core.rs` ±280 · `ffi/handlers_profile.rs` ±280 · `ffi/handlers_data.rs` ±260 · test ±245 (kelompok handler final mengikuti isi match dispatch) |
| `core/src/torrent.rs` (1.832) | `torrent/mod.rs` ±320 (types+`TorrentManager`) · `magnet.rs` ±200 (parse 79–267) · `worker.rs` ±470 (loop worker) · `engine.rs` ±470 (peer/download session) · test ±350 |
| `core/src/downloads.rs` (2.935) | `downloads/mod.rs` ±450 (types+manager inti+persist) · `segments.rs` ±400 (plan/probe/HTTP 242–821) · `engine.rs` ±480 (worker segmented 999–1496) · `workers.rs` ±480 (1496–2008) · `reveal.rs` ±160 (explorer+recycle bin) · `tests_segmented.rs` ±300 · `tests_probe.rs` ±300 · `tests_misc.rs` ±260 |

### Fase 4 — Desktop utilitas

| Asal | Pecahan target |
|---|---|
| `desktop/src/popup.rs` (897) | `popup/mod.rs` ±210 (window+`FloatingPopup`) · `menus.rs` ±300 · `adblock_quick.rs` ±210 · `save_password.rs` ±180 (konten dipecah per `PopupContent`) |
| `desktop/src/drawer_win.rs` (844) | `drawer_win/mod.rs` ±210 (registrasi+`FloatingDrawer`+reposition) · `inner.rs` ±450 (`DrawerInner`) · `edit.rs` ±190 (kedua EDIT + subclass) |
| `desktop/src/d2d.rs` (435) | Tidak dipecah; dipantau — bila tumbuh > 500, pecah mengikuti fungsi font/brush yang ada |

### Fase 5 — `webview_host.rs` (3.334)

`webview_host/mod.rs` ±260 (`AppEvent`, konstanta ID controller AI,
`TabSpawnParams`, re-export) ·
`tab.rs` ±480 (impl `TabWebView` 617–1254, termasuk focus emulation +
AI poll scripts) ·
`popup.rs` ±330 (`WebPopupState`+registrasi 89–418) ·
`env.rs` ±430 (`EnvCache`+create controller 1363–1793) ·
`download_ops.rs` ±280 (dispatch unduhan/torrent 1254–1363 & 1793–1955) ·
`wire.rs` ±450 (inti `wire_events`: navigasi + policy) ·
`wire_bridge.rs` ±450 (bridge `roletab_*`, cookie/UA, rate-limit bucket) ·
`wire_downloads.rs` ±420 (kejadian unduhan WebView2 di dalam `wire_events`)

### Fase 6 — `dialog.rs` (3.369)

Sudah terpotong alami per keluarga modal:
`dialog/mod.rs` ±320 (file picker 46–182 + ukuran modal + API publik) ·
`confirm.rs` ±190 (227–380, +test ukurannya) ·
`modal_core.rs` ±480 (`ModalState` 758–1384) ·
`credential.rs` ±480 (1384–2042) ·
`chip.rs` ±480 (DNS/proxy 2042–2677) ·
`bookmark.rs` ±480 (2677–3323)

### Fase 7 — `drawer.rs` (5.108) — fungsi raksasa dipotong per tab

`drawer/mod.rs` ±340 (enum/types/snapshot 32–331 + re-export) ·
`drawer/layout.rs` ±330 (semua `compute_*` 101–681 + `clamp_drawer_scroll`,
`format_bytes`) ·
`drawer/widgets.rs` ±450 (helper gambar 682–1191) ·
`drawer/paint/mod.rs` ±180 (dispatcher `paint_drawer`: header bersama, pin
subbar, lalu delegasi per tab) ·
`drawer/paint/ai.rs` (subtab Chat+Image Generator) ·
`drawer/paint/history.rs` · `drawer/paint/downloads.rs` ·
`drawer/paint/monitor.rs` · `drawer/paint/profiles.rs` ·
`drawer/paint/bookmarks.rs` · `drawer/paint/settings.rs` ·
`drawer/paint/info.rs` · `drawer/paint/toolbox.rs` ·
`drawer/paint/workspace.rs` — tiap file paint-tab ±200–450 (batas lengan
`match` di dalam `paint_drawer` diukur ulang saat langkah ini; tab
terbesar — kemungkinan Monitor/Pengaturan — boleh dipecah dua file) ·
`drawer/tests.rs` ±330.
Urutan di dalam fase: ekstrak satu lengan tab per langkah (mulai dari tab
terkecil), dispatcher menyusut bertahap sampai < 500.

### Fase 8 — `app_window` (8.444 + anak-anaknya 3.740) — terakhir, risiko tertinggi

Induk `desktop/src/app_window.rs` dipertahankan sebagai file induk
(pola yang sudah berjalan), menyusut menjadi ±480 berisi: `use`, deklarasi
`mod`, konstanta timer, struct `BrowserWindow`/`WindowBundle` dan enum
bersama (`HitAction`, `MenuContext`, `PendingModal`, dst) yang memang
milik induk. Pecahannya:

- `app_window/ai_const.rs` ±210 — konstanta URL AI, spoof JS, string poller
  (baris 178–384; string JS raksasa masing-masing 1 baris fisik).
- `app_window/ai.rs` ±340 — `ai_env_pair`…`set_ai_image_visible`
  (2071–2414) + `app_window/ai_handlers.rs` ±330 — `handle_ai_text_state`,
  `handle_ai_image_state`, `handle_ai_image_done`, `handle_ai_page_text`
  (2415–2745) + helper decode gambar (321–384 bila belum di const).
- `app_window/create.rs` ±360 — `create_browser_window` (1523–1856),
  `create_ui_font`, `get_edit_text` (**sesuaikan path `include_bytes!` icon
  bila lokasi induk berubah** — induk tetap di `app_window.rs` sehingga
  path relatif tidak berubah selama `APP_ICON_PNG` tetap di induk).
- `app_window/geometry.rs` ±380 — fungsi layout murni (472–655,
  `compute_nav_layout`, `compute_tab_strip_layout`, konversi rect, dst)
  beserta test-nya.
- `app_window/profile_ops.rs` ±450 — DNS/proxy profil + spawn webview
  (2746–3191).
- `app_window/tabs.rs` ±460 — siklus hidup tab + navigasi + omnibox
  (3192–3653).
- `app_window/session_lock.rs` ±450 — fullscreen (3678–3796), sesi
  restore (3819–3955), kunci browser (3956–4047).
- `app_window/layout.rs` ±470 — `layout_children` (4048–4467) +
  `compute_drawer_rect_px`/`reposition_drawer`/`sync_drawer`.
- `app_window/menus.rs` ±450 — `show_*_menu` (4535–5022) ·
  `app_window/menus_ctx.rs` ±400 — menu konteks bookmark/download/profil
  (4787–5316, disesuaikan dengan batas aktual).
- `app_window/dropdowns.rs` ±400 — `show_drawer_dropdown_menu` +
  `show_mobile_sim_dropdown_menu` (5023–5512) ·
  `app_window/dropdown_pick.rs` ±400 — `handle_*_dropdown_pick` (5411–5921).
- `app_window/actions.rs` ±420 — `handle_action` (6040–6410) +
  `toggle_drawer` + `handle_drawer_action` bagian kecil.
- `app_window/drawer_actions.rs` ±320 + `drawer_actions_pick.rs` ±320 —
  `handle_drawer_action` (6458–7070) dipecah per kelompok tab.
- `app_window/system.rs` ±480 — tema/font kontrol, zoom, shortcut,
  sleep tick, cache (7071–7557).
- `app_window/misc.rs` ±330 — tooltip hover + clipboard + media tab kind
  (7559–7615, 8066–8200) ·
  `app_window/win_cmd.rs` ±470 — `exec_pending_win_cmd` (7616–8066).
- Anak yang sudah ada, dipecah lebih lanjut dengan pola yang sama
  (file induk menjadi folder modul):
  - `events.rs` (1.249) → `events/mod.rs` ±220 (loop `drain_events`) +
    `events/nav.rs` ±250 + `events/tabs.rs` ±250 + `events/ai.rs` ±200 +
    `events/downloads.rs` ±250 + `events/misc.rs` ±200 (lengan match per
    kelompok `AppEvent`).
  - `paint.rs` (1.008) → `paint/mod.rs` ±180 (dispatcher) +
    `paint/chrome.rs` ±400 (tab strip + nav bar) +
    `paint/viewport.rs` ±300 (overlay viewport/find bar) +
    `paint/status.rs` ±200 (status bar + tooltip).
  - `modal_dispatch.rs` (1.483) → `modal_dispatch/mod.rs` ±180
    (dispatcher `exec_pending_modal`) + `profile.rs` ±300 +
    `bookmark.rs` ±300 + `credential.rs` ±300 + `mobile_sim.rs` ±250 +
    `misc.rs` ±200 (lengan per varian `PendingModal`).

### Fase 9 — Pengetatan dan audit akhir

1. Turunkan visibilitas berlebih (`pub` → `pub(crate)`/`pub(super)`)
   hanya bila compiler membuktikan aman, per crate.
2. Hapus re-export yang tidak terpakai; rapikan `use` (clippy membersihkan).
3. Audit akhir: script hitung baris melaporkan **0 file `*.rs` > 500**;
   lampirkan tabel hasil akhir di dokumen ini.
4. Perbarui `docs/PLAN_AUDIT.md` (tambah item/lingkup modularisasi) dan
   `CHANGELOG.md` bila perubahan terlihat pengguna — seharusnya tidak ada,
   karena ini murni pemindahan kode.

## 6. Risiko utama dan mitigasi

| Risiko | Mitigasi |
|---|---|
| Fungsi raksasa satu badan (`paint_drawer` ±3.588, `drain_events`, `exec_pending_modal`, `handle_drawer_action` ±612, `wire_events` ±1.317) tidak bisa dipindah per file tanpa memotong badan fungsi | Potong per lengan `match`/per bagian tab **di dalam langkah yang sama** dengan ekstraksinya; lengan adalah seam alami yang sudah ada |
| Path `include_bytes!`/`include_str!` berubah saat direktori bertambah | Inventaris semua `include_*!(…)` sebelum memecah file pemiliknya; sesuaikan path pada commit yang sama |
| `static OnceLock` registrasi kelas jendela terduplikasi | Satu pemilik per `REG_*`; file lain memanggil lewat induk; urutan inisialisasi tidak berubah |
| Field privat `BrowserWindow`/`DownloadManager` diakses lintas file anak | File anak adalah modul keturunan dari modul pemilik struct (pola `app_window` yang sudah berjalan membuktikan ini bekerja); bila perlu, naikkan field seperlunya ke `pub(super)` — bukan `pub` |
| Test memakai item privat | Test ikut pindah ke file pemilik sebagai `#[cfg(test)] mod tests` anak; suite raksasa dipecah per topik |
| CI iterasi compile-fix berantai | Ekstraksi byte-exact + commit per file asal; file kecil dulu (Fase 1) untuk mengkalibrasi pola sebelum file raksasa |
| Perilaku berubah tanpa disadari | Aturan keras: diff harus murni pemindahan (review `git diff -w`); dilarang menggabungkan perubahan logika apa pun ke langkah modularisasi |

## 7. Kriteria selesai

- [x] Semua file `*.rs` di `core/src` dan `desktop/src` ≤ 500 baris
      (terverifikasi script hitung baris, termasuk test).
- [x] CI hijau pada commit terakhir (test + clippy `-D warnings` + audit).
- [x] API publik crate tidak berubah; tidak ada perubahan perilaku terlihat.
- [x] Tabel progres per fase di dokumen ini terisi; `PLAN_AUDIT.md`
      item 20 + log; `CHANGELOG.md` tidak berubah (murni pemindahan kode, tanpa perubahan terlihat pengguna).

## 8. Tabel progres

| Fase | Isi | Status |
|---|---|---|
| 0 | Baseline + freeze (dokumen ini) | Selesai (dokumen ini) |
| 1 | Validasi pola: updater, security, history, bookmarks, profile_transfer, icons | Selesai @ `436359a` + fix `fd0395d`, `7c45b61`, `37eeb71`, `c2b82a8`, `f4c69e5`, `e2f0b76`, `84e7209` (CI hijau run 50476927615) |
| 2 | Core menengah: responsive, adblock, mobile_sim, profile, passwords, state | Selesai @ `51e9343` + fix `9a8d2f1`, `ccd039f`, `47f07cc`, `93356c2` (CI hijau run 50478289959) |
| 3 | Core besar: ffi, torrent, downloads | Selesai @ `4f7342a` + fix `45ee967`, `3950e0a`, `28f9539`, `005d98e`, `8b98143`, `217d237` (CI hijau run 50480119480) |
| 4 | Desktop utilitas: popup, drawer_win | Selesai @ `c1f89b7` + fix `7c833c8` (CI hijau run 50480572822) |
| 5 | `webview_host` | Selesai @ `cb1e88e` + fix `c7d9a98`, `7af16e5` (CI hijau run 50481860532) |
| 6 | `dialog` | Selesai @ `4e7ac3b` + fix `36cb2d2`, `bd0a11e`, `3fd9b92`, `424653f`, `3a3d89f` (CI hijau run 50483899549) |
| 7 | `drawer` (potong per tab) | Selesai @ `d781119` + fix `c2237b5`, `7dd5171`, `05456cb`, `72bc708`, `9e72f01`, `e7e6c0e`, `0135bb8`, `884d6e4`, `2c5721e`, `6d26391` (CI hijau run 50487341528) |
| 8 | `app_window` + events/paint/modal_dispatch | Selesai: 8a induk+17 anak @ `13775db` (run 50490397344); 8b `paint` per seksi @ `616ebae` (run 50492042304); 8c `events` per grup `AppEvent` @ `363ceda` (run 50492678010); 8d `modal_dispatch` per grup varian @ `84aca99` (run 50493425561) |
| 9 | Pengetatan visibilitas + audit akhir | Selesai @ `a678be4` (run 50493986964); audit §9 di bawah |

## 9. Audit akhir (Fase 9, 2026-12-19)

Metode: hitung baris per file `*.rs` di seluruh repo (termasuk test), diukur dengan `wc -l`. Hasil akhir: **193 file, 47036 baris, 0 file > 500 baris** (baseline Fase 0: 44 file kode, 24 file > 500).

10 file terbesar (semua ≤ 500):

| File | Baris |
|---|---|
| `desktop/src/app_window/stage.rs` | 498 |
| `desktop/src/webview_host.rs` | 485 |
| `desktop/src/drawer/paint/monitor_settings_b.rs` | 483 |
| `desktop/src/webview_host/wire.rs` | 479 |
| `core/src/downloads/workers.rs` | 478 |
| `desktop/src/app_window/tabs.rs` | 465 |
| `core/src/profile_transfer.rs` | 454 |
| `core/src/torrent/engine.rs` | 450 |
| `core/src/bookmarks.rs` | 450 |
| `desktop/src/app_window/profile_ops.rs` | 449 |

Pengetatan visibilitas: item `pub`→`pub(crate)` dan `pub use`→`pub(crate) use` hanya di crate `desktop` (binary; compiler CI membuktikan aman, item yang gagal E0364 dikembalikan lewat re-export `pub(crate)`). API publik `core` sengaja tidak diubah (kriteria §7). Re-export tak terpakai sudah dibersihkan clippy `-D warnings` di setiap fase.
