# Model ancaman bridge WebView2 (`postMessage`)

Dokumen ini mencatat model keamanan jalur komunikasi halaman web → shell
Browserin yang diimplementasikan pada audit Fase 3 (item 6, 8, 9, 7).
Kode terkait: `desktop/src/webview_host.rs` (handler `WebMessageReceived`,
`NavigationStarting`, `NewWindowRequested`, `PermissionRequested`),
`core/src/navigation_policy.rs`, `core/src/site_permissions.rs`,
`core/src/passwords.rs` (`login_capture_matches_top_frame`).

## Prinsip utama

**Setiap pesan dari halaman adalah input tak tepercaya.** Handler
`WebMessageReceived` dapat dipicu oleh frame mana pun di halaman yang
sedang tampil — termasuk iframe iklan, skrip pihak ketiga, atau halaman
jahat yang sengaja berpura-pura menjadi bagian dari Browserin. Isi payload
JSON, termasuk klaim `origin` di dalamnya, adalah *asersi dari pengirim*,
bukan bukti. Karena itu handler hanya boleh mempercayai keadaan yang
disimpan shell sendiri, dan mengabaikan pesan yang tidak lolos
pemeriksaan di bawah ini.

Pemeriksaan yang tersedia di sisi shell:

- URL top-frame saat ini (dipertahankan handler `NavigationStarting`).
- Flag yang disetel shell sendiri untuk tab itu: dev-hooks terpasang
  (`TabWebView::dev_hooks_installed`) dan Dual-View aktif
  (`dual_view_active`, diperbarui `refresh_sync_bridge_flags` di
  `app_window.rs`).
- Rate-limit token-bucket per tab per jenis pesan (`BridgeTokenBucket`).

## Jenis pesan & gerbangnya

| Jenis pesan (`kind`) | Gerbang sebelum diproses |
|---|---|
| `roletab_login_capture` | `normalize_password_origin(payload.origin)` **wajib sama** dengan origin URL top-frame saat ini; username & password non-kosong; rate-limit login (burst 10, refill 1/dtk). Halaman A yang memposting origin B diabaikan dan tidak memicu prompt simpan sandi. |
| `roletab_scroll_sync`, `roletab_input_sync`, `roletab_click_sync` | Dev-hooks Browserin terpasang untuk tab itu **dan** Dual-View aktif untuk tab itu; rate-limit sync (burst 240, refill 120/dtk). Sync palsu dari frame iklan diabaikan. Gerbang sisi-apply di `app_window.rs` (dev-mode + flag sync per fitur) tetap dipertahankan sebagai lapis kedua. |
| `roletab_adblock_link_intent`, `roletab_adblock_popup_blocked` | Rate-limit adblock (burst 60, refill 20/dtk). Data yang dicatat tetap divalidasi terhadap URL top-frame saat ini di core. |
| Pesan lain / JSON tidak valid | Diabaikan. |

## Kebijakan skema navigasi (item 8)

Top-frame (termasuk jalur `NewWindowRequested`/popup OAuth) hanya boleh
menavigasi langsung ke skema `http`, `https`, `about`, `blob`
(`core/src/navigation_policy.rs`):

- `file:` hanya untuk navigasi yang diminta UI Browserin sendiri
  (omnibox, menu Open File, media lokal — dicatat `TabWebView::navigate`)
  atau gestur user yang dilaporkan platform. `window.open("file:…")` dari
  halaman selalu ditolak.
- Skema eksternal lain (`mailto:`, `tel:`, handler kustom, …) dibatalkan
  di browser dan hanya diserahkan ke aplikasi Windows setelah user
  menyetujui prompt konfirmasi (`AppEvent::ExternalSchemeRequested`).
  `magnet:` tetap melalui jalur torrent yang diminta user bila torrent
  aktif.
- `data:`, `javascript:`, `vbscript:`, skema internal browser, dan URL
  tanpa skema valid selalu dibatalkan.

## Izin situs (item 9)

Permintaan kamera/mikrofon/geolokasi/notifikasi memicu prompt per origin:
**Ya** = selalu izinkan (disimpan), **Tidak** = blokir (disimpan),
**Batal** = izinkan sekali ini saja (tidak disimpan). Keputusan disimpan
per profil di `site_permissions.json` (`core/src/site_permissions.rs`,
penulisan atomik + backup last-good) dan dapat dicabut lewat kartu
"Izin Situs" di Pengaturan. Tab Ephemeral memakai store in-memory.

Pengecualian: izin geolokasi yang diberikan karena spoof GPS Mobile Sim
aktif diizinkan **tanpa** mencatatnya sebagai izin asli origin — spoof
tidak pernah dipersistensikan.

## Tab Ephemeral (item 7)

Controller WebView2 tab Ephemeral (termasuk popup OAuth-nya) dibuat dengan
`SetIsInPrivateModeEnabled(true)` melalui
`ICoreWebView2ControllerOptions` (`ICoreWebView2Environment10`), sehingga
cookie, cache, dan storage sesi hanya hidup di memori dan tidak ditulis ke
disk. Bila `Environment10` tidak tersedia, pembuatan controller gagal
(fail-closed) alih-alih berjalan diam-diam tanpa mode in-private — tab
menampilkan kegagalan inisialisasi, bukan sesi persisten.

Batasan yang masih ada: direktori data environment WebView2 tetap unik per
tab sebagai kunci cache/lifecycle dan **tidak** dibuat lebih dulu oleh
aplikasi. WebView2 dapat membuat folder scaffold environment kosong; bila
proses dimatikan paksa (kill −9) folder tersebut dapat tertinggal tanpa
data sesi apa pun, dan dibersihkan oleh `cleanup_stale_ephemeral_dirs`
pada peluncuran berikutnya (perilaku lama yang dipertahankan).
