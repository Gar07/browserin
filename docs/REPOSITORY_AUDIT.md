# Audit repositori / Repository audit

Baseline for both default branches was `1e758e1e6dcb3d75a00cd972d39e2576036a5484`. Upstream PR #16 includes the Windows commits from closed PR #4 and the developer-tools commits from fork PR #1. The WebKit probe sources from fork PR #2 match the upstream tree. Upstream CI also covers PRs and desktop port changes. [PR #4](https://github.com/insansimple/browserin/pull/4) | [PR #16](https://github.com/insansimple/browserin/pull/16)

PR #1 dan #2 di fork ditutup setelah penelusuran tersebut. Branch berikut dihapus dari fork setelah pengecekan ancestry, SHA remote, PR, dan worktree. Branch integrasi, dependensi, serta kedua branch probe dipertahankan.

| Branch | SHA terakhir / Last SHA |
|---|---|
| `patch-1` | `3cea45c54bf5bacfccad69a8a6845a7453672e53` |
| `release/browserin-foundation` | `b80c87f3ade1f1c7b4ff8496059f6e4da372dcb8` |
| `release/browserin-developer-tools` | `927bf1f183c340477492346b4d2e62d4c1e4d0d1` |
| `release/browserin-windows` | `d5213061595c08f076b4cd8d425603a34d5e95aa` |

Metadata GitHub `v1.1.0-rc.1` dikoreksi menjadi prarilis. Tag tetap menunjuk ke commit baseline, seluruh digest aset cocok dengan catatan sebelum koreksi, dan endpoint stable kembali memilih `v1.0.9`. The tag, target and asset digests were verified after correcting the GitHub prerelease flag. [Release](https://github.com/insansimple/browserin/releases/tag/v1.1.0-rc.1)

CI runs locked Windows workspace tests, Clippy, and a release build. Linux/macOS run the core tests and have separate packaging and isolation workflows. Dependabot covers Cargo and GitHub Actions. Rust advisory scanning and dependency license inventory are present. Private reporting is enabled on the fork. See the maintainer route for official builds. [Security policy](../SECURITY.md)

## Sinkronisasi 10 Desember 2026 / December 10, 2026 sync

Kedua branch `main` disinkronkan di commit `a9b95d20` setelah upstream menerima Toolbox dan perbaikan fixture melalui PR #23. GitHub juga menandai PR #19, #20, dan #21 sebagai merged karena commit masing-masing tercakup dalam PR #23. Uji WebKit dalam PR #23 menjaga semua konteks tetap hidup di satu proses selama tiap fase. [PR #23](https://github.com/insansimple/browserin/pull/23)

The Gar07 fork published `v1.1.0-rc.3` from commit `2b9b5f17` after package, isolation, and upgrade and rollback tests. Both fork preview tags remain available. The upstream latest stable release remains `v1.0.9`. [Fork rc.3](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.3) | [Fork rc.2](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.2) | [Upstream stable](https://github.com/insansimple/browserin/releases/latest)

Kedua branch `main` kembali tersinkron di `c8a48e4` setelah PR #24 menambahkan pengujian paket Ubuntu 22.04, perbaikan unduhan, dan preset viewport native. Uji instalasi berdampingan kemudian menjalankan prarilis resmi `rc.1` dan fork `rc.3` dengan UUID profil yang sama pada Windows, Ubuntu 24.04, dan macOS 26. Masing-masing mempertahankan cookie dan penyimpanan situs sendiri, termasuk saat build resmi dibuka ulang setelah build fork dihapus. [PR #24](https://github.com/insansimple/browserin/pull/24) | [Uji instalasi antarkanal](https://github.com/Gar07/browserin/actions/runs/48539776615)

Both `main` branches reached `c8a48e4` after PR #24 added Ubuntu 22.04 package checks, download fixes, and native viewport presets. A separate side-by-side test verified that official `rc.1` and fork `rc.3` isolated site data when using the same profile UUID on Windows, Ubuntu 24.04, and macOS 26. The official app retained that data after removal of the fork build.

## Sinkronisasi 11 Desember 2026 / December 11, 2026 sync

Kedua `main` mencapai `4cfee52` setelah benchmark Windows dan User-Agent Mobile masuk upstream. Uji lokal Windows 11 berawal dari paket resmi `v1.0.9` dan berlanjut ke installer resmi dari commit itu. Site fixture masih membaca cookie dan `localStorage` profil setelah upgrade dan rollback. [Rilis v1.0.9](https://github.com/insansimple/browserin/releases/tag/v1.0.9) | [Build resmi 4cfee52](https://github.com/insansimple/browserin/actions/runs/48698899357)

Both `main` branches reached `4cfee52` after the Windows benchmark and Mobile pane user agent landed. On Windows 11, a local test upgraded the official `v1.0.9` installer to the official build from that commit and rolled it back. The same test profile retained its cookie and local storage throughout.
