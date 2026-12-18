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

### Pembersihan setelah Workspace / Cleanup after Workspace

Workspace diuji dari paket fork pada `a01e39e`. Setelah pemeriksaan upstream lulus dan PR #34 digabung, `main` fork diperbarui secara fast-forward ke `439a101fd754a2e6c5fcb1a81d3e77840f0eab2b`. [Paket fork](https://github.com/Gar07/browserin/actions/runs/48702759333) | [PR #34](https://github.com/insansimple/browserin/pull/34)

Ke-17 branch di bawah dihapus dari fork dan checkout lokal setelah tip masing-masing dipastikan tercakup di kedua `main`. Pemeriksaan mengecualikan setiap branch yang dipakai PR terbuka atau worktree. SHA berikut dapat dipakai untuk membuat kembali branch jika diperlukan.

The 17 branches below were removed from the fork and the local checkout after their tips were confirmed reachable from both default branches. Open PRs and worktrees were checked before deletion. Each SHA can be used to recreate its branch.

| Branch | SHA terakhir / Last SHA |
|---|---|
| `release/browserin-channel-qa` | `40617783a93ee1ae7692b5ad287129babc3af80e` |
| `release/browserin-docs-qualification` | `9115ccbdc4bc7ec613658684a47cf12ffcddec25` |
| `release/browserin-native-parity` | `12b3d9d0556828c932b16c5bca2f00822f0fb459` |
| `release/browserin-native-tools` | `50149763518c842f9489259210ce85560df9584f` |
| `release/browserin-package-qa` | `fa9aa716bfd551ecac29b43c449ed9b2eafbdf3d` |
| `release/browserin-platform-lifecycle` | `ee854e592a470fc2d0bb26d9810a70cdcfded224` |
| `release/browserin-project-foundation` | `d0e4c9d88e9755f09b64fabd30f8a6bc492a7fda` |
| `release/browserin-release-benchmark` | `c8f4f5a0ea55e9eac82d018165da9f2a159a56f2` |
| `release/browserin-stable-readiness` | `955d0ba63247e14f98127f7aacfbaa83c9da60f1` |
| `release/browserin-stable-upgrade` | `31bd9159a16010459fb499baf09fccdc3b141b2c` |
| `release/browserin-toolbox` | `b50e81b659bd838faf47b7e63eb4d6355259b4dc` |
| `release/browserin-webkit-dual-view` | `77a8d5f5ea021cce570155d5c51122038a8a117d` |
| `release/browserin-webkit-mobile-ua` | `c2af119a2ca36cba715001fd9a6330919d4958eb` |
| `release/browserin-webkit-pane-diagnostics` | `ffd967d1b627b567e1946700d61346ae46d92025` |
| `release/browserin-webkit-viewport` | `8e8ac04a9bbe716ef78a171f5736927e996be3a1` |
| `release/browserin-webkit-workspaces` | `a01e39e9ab67dd4ba5f55c24d5abf06eef40e3be` |
| `release/browserin-windows-offline-qa` | `a02a37325ff388f6b28a88b0a478dddc0f426e63` |

Branch worktree, Dependabot, kandidat aktif, dan titik rollback rilis dipertahankan. Upstream PR #22 masih punya commit eksperimen. Implementasi probe di `main` sudah menguji dua profil reguler dan dua Ephemeral secara bersamaan, popup, dan restart. [PR #22](https://github.com/insansimple/browserin/pull/22) | [Probe isolasi](../ports/webkit-isolation/isolation.py)

Active worktree branches, Dependabot updates, the candidate branch, and release rollback refs were retained. Upstream PR #22 retains its experimental commits. The probe on `main` covers concurrent regular and Ephemeral profiles, popups, and restart.

### Sinkronisasi versi paket / Package version sync

`main` di fork dan upstream mencapai `624047c3cafcf2803f37527f28d592d530f35003` setelah PR #40 digabung. Pemeriksaan di fork menguji paket Windows, Ubuntu 22.04 dan 24.04, serta macOS Apple Silicon. Tujuh job CI dan probe upstream lulus pada `5c0c7d9` sebelum merge. [PR #40](https://github.com/insansimple/browserin/pull/40) | [Paket fork](https://github.com/Gar07/browserin/actions/runs/48748002863)

The fork and upstream default branches reached `624047c3cafcf2803f37527f28d592d530f35003` after PR #40 merged. Fork packaging covered Windows, Ubuntu 22.04 and 24.04, and Apple Silicon macOS. Seven upstream CI and WebKit probe jobs passed on `5c0c7d9` before merge. [PR #40](https://github.com/insansimple/browserin/pull/40) | [Fork packages](https://github.com/Gar07/browserin/actions/runs/48748002863)

Enam cabang fitur berikut dihapus dari fork dan checkout lokal. Tip masing-masing sudah tercakup di kedua `main`. Pemeriksaan juga mencocokkan SHA remote dan memastikan cabang tidak dipakai PR terbuka atau worktree. Each commit remains reachable from both default branches and can be used to recreate its branch.

| Cabang / Branch | SHA terakhir / Last SHA |
|---|---|
| `release/browserin-download-history` | `f2f9d77e1cd8727a9797ba9970c799f4f6a7d3a0` |
| `release/browserin-package-size-gate` | `689f36ee54030389b1343d4f9aae128fb11b1347` |
| `release/browserin-rc5-qualification` | `02f6fa398226e6d0ca8b6a89354f4a0a42554655` |
| `release/browserin-repo-audit` | `783250dcbd1efc2fc2bdbaedcc1b5b9fe6e97020` |
| `release/browserin-webkit-filter` | `9c4acc3280b14ba15485f080d9f3b85e2c05f5b8` |
| `release/browserin-native-build-version` | `5c0c7d995fd4520789b36365077714bbbe1fb2c6` |

Cabang Dependabot, worktree, probe, dan rollback tetap tersedia. PR upstream #22 menjalankan profil macOS secara terpisah, sehingga penerapannya akan mengurangi cakupan uji isolasi serentak yang sudah berjalan di `main`. PR dan commit eksperimen dipertahankan sebagai referensi. Rilis `rc.5` di fork dan `rc.1` di upstream tetap berstatus prarilis. Rilis stabil terbaru upstream masih `v1.0.9`. [PR #22](https://github.com/insansimple/browserin/pull/22) | [Fork rc.5](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.5) | [Rilis stabil upstream](https://github.com/insansimple/browserin/releases/latest)

Dependabot, active worktree, probe, and rollback branches remain available. The macOS probe in upstream PR #22 serializes profiles. Merging it would reduce the concurrent isolation coverage already in `main`. The experimental PR remains available for reference. The fork's `rc.5` and upstream's `rc.1` are still prereleases. Upstream's latest stable release is `v1.0.9`. [PR #22](https://github.com/insansimple/browserin/pull/22) | [Fork rc.5](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.5) | [Upstream stable release](https://github.com/insansimple/browserin/releases/latest)

## Sinkronisasi 12 Desember 2026 / December 12, 2026 sync

Fork dan upstream mencapai `5893837f5b18867852091cee21393b7d9a605574` melalui PR #41, #42, dan #43. Paket Windows dari SHA tersebut lulus uji upgrade dari `v1.0.9` dan rollback di Windows 11. Cookie dan `localStorage` profil uji tetap terbaca. [PR #41](https://github.com/insansimple/browserin/pull/41) | [PR #42](https://github.com/insansimple/browserin/pull/42) | [PR #43](https://github.com/insansimple/browserin/pull/43) | [Paket upstream](https://github.com/insansimple/browserin/actions/runs/48924369807)

Both default branches reached `5893837f5b18867852091cee21393b7d9a605574`. The Windows package from this commit passed upgrade from `v1.0.9` and rollback on Windows 11 with the fixture's cookie and local storage intact.

Tiga cabang berikut dihapus dari fork dan checkout lokal setelah tip dicocokkan dengan SHA remote, PR terbuka, worktree, dan ancestry kedua `main`. Each commit remains reachable from both default branches.

| Cabang / Branch | SHA terakhir / Last SHA |
|---|---|
| `release/browserin-sync-audit` | `db30af43ed143d46eb99c7a117739f7abb0a038f` |
| `release/browserin-vault-integrity` | `c616a18acf0fc8799fff29206472c15f8578f28e` |
| `release/browserin-windows-build-version` | `721f96787acdd7e9c792623038c603a6d7d0071c` |

Fork menerbitkan `v1.1.0-rc.6` dari `049e888405a1e5fa6b4043abceabd3dd240057f4`. Tag dan keenam digest aset terverifikasi setelah publikasi. Paket, CI, probe WebKit, RustSec, serta uji upgrade dan rollback lulus pada SHA tersebut. Perubahan brankas native diajukan melalui PR #44. [Prarilis rc.6](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.6) | [Paket fork](https://github.com/Gar07/browserin/actions/runs/48925110895) | [Siklus pemasangan](https://github.com/Gar07/browserin/actions/runs/48926176024) | [PR #44](https://github.com/insansimple/browserin/pull/44)

The fork published `v1.1.0-rc.6` at `049e888405a1e5fa6b4043abceabd3dd240057f4`. The tag and six asset digests were checked again after publication. Packaging, CI, WebKit isolation, RustSec, and upgrade and rollback passed on that commit. Upstream's latest stable tag is `v1.0.9`.

Uji setelah publikasi menjalankan rc.6 fork dan rc.1 upstream secara berdampingan pada Windows, Ubuntu 24.04, dan macOS 26. Cookie dan penyimpanan situs tetap terpisah, dan data kanal resmi tetap terbaca setelah build fork dihapus. The post-publication test verified separate site data on all three desktop platforms. [Uji antarkanal / Channel isolation](https://github.com/Gar07/browserin/actions/runs/48926540383)

Pengujian langsung terhadap endpoint publik menjalankan kode updater Browserin. Hasilnya memilih rc.6 untuk kanal fork dan `v1.0.9` untuk kanal stabil resmi, beserta checksum installer yang cocok. [Fork prerelease](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.6) | [Upstream stable](https://github.com/insansimple/browserin/releases/latest)

### Setelah rc.5 / After rc.5

Kedua `main` mencapai `ed788eb603755baca8119f611134a831c4301f02` setelah perbaikan riwayat unduhan, catatan audit, dan filter WebKit digabung lewat PR #35, #36, dan #37. Tag fork `v1.1.0-rc.5` tetap menunjuk ke `5cfa8d0e678feec809f59f3c031d4ffdd3c124e8`, commit yang dipakai untuk membuat paket prarilis dan memverifikasi manifest SHA-256. [PR #35](https://github.com/insansimple/browserin/pull/35) | [PR #36](https://github.com/insansimple/browserin/pull/36) | [PR #37](https://github.com/insansimple/browserin/pull/37) | [Prarilis fork](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.5)

Both default branches reached `ed788eb` after the download history fix, audit record, and WebKit filter merged. The fork rc.5 tag preserves the verified package commit. Post-publication isolation checks confirmed separate site data when official rc.1 and fork rc.5 were installed side by side. [Channel isolation](https://github.com/Gar07/browserin/actions/runs/48743576789)

### Benchmark Windows / Windows benchmark

Kedua `main` disinkronkan di `84dd69d6881c9b71bd0845859c48aebd9b503945` setelah PR #46 menambahkan cara membandingkan rilis lama sebelum pemulihan sesi. Cabang fork `release/browserin-stable-benchmark` dihapus pada tip `c9dce6d5c758d18916cd160ce8c68607ff8a7bae` setelah SHA dicocokkan dengan remote, commit terbukti tercakup di kedua `main`, dan pemeriksaan PR terbuka serta worktree selesai. [PR #46](https://github.com/insansimple/browserin/pull/46) | [Paket fork](https://github.com/Gar07/browserin/actions/runs/48929152148)

Both default branches reached `84dd69d6881c9b71bd0845859c48aebd9b503945` after PR #46 added benchmarking support for releases before session restore. The fork benchmark branch was removed at `c9dce6d5c758d18916cd160ce8c68607ff8a7bae` after verifying its remote tip, reachability from both default branches, and absence of open PRs and active worktrees.

### Setelah rc.7 / After rc.7

Kedua `main` mencapai `11553270e6d386eeebc7dffc88680fd1dbeda121` setelah probe jaringan WebKit, cakupan kualifikasi, uji unduhan paket Windows, dan workflow paket resmi digabung. Tiga branch fitur dibersihkan pada `f19a1779285bd1c1d63f7026a349ba3746242305` setelah tip terbukti tercakup di kedua `main` dan pemeriksaan PR terbuka serta worktree selesai. [PR #47](https://github.com/insansimple/browserin/pull/47) | [PR #48](https://github.com/insansimple/browserin/pull/48) | [PR #49](https://github.com/insansimple/browserin/pull/49) | [PR #50](https://github.com/insansimple/browserin/pull/50)

| Cabang fork yang dihapus / Removed fork branch | SHA terakhir / Last SHA |
|---|---|
| `release/browserin-webkit-network-probe` | `ac1b7c8735b78e179b1b68fa083259b1d40556b8` |
| `release/browserin-stable-coverage` | `9b0fdcfc506052cd2c4ce182c84482c49b100093` |
| `release/browserin-windows-package-download` | `92af577d3628526425d4b4373595d26c1f3aa220` |

Fork menerbitkan rc.7 pada `2d7536318839c80f11bef4e1249a639d1b8852f3`. Kelima paket dan manifest checksum terverifikasi setelah publikasi. The fork published rc.7 at the tested commit. All five packages and the checksum manifest were verified again after publication. [Prarilis / Prerelease](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.7) | [Paket / Packages](https://github.com/Gar07/browserin/actions/runs/48934086952) | [Uji paket / Lifecycle](https://github.com/Gar07/browserin/actions/runs/48935040492)

### Pemisahan jalur pada 18 Desember 2026 / Channel split on 18 December 2026

Kedua branch utama telah disinkronkan ke `a2c384376abd86cb758fd3f9388dae56b9d838b2`. Pemilik memilih CEF untuk versi 2. Jalur `release/browserin-native-preview` di fork mempertahankan WebView2 dan WebKit. Jalur ini menyatukan riwayat kualifikasi `37977f9` dengan perubahan CRT statis dari `2d75363`. Build kandidat `1.1.0-rc.8` untuk pengujian belum diterbitkan.

Both default branches reached the same CEF commit. The fork keeps the system-engine Preview separate, with the static Windows runtime from rc.7 and the previous qualification record. An rc.8 CI build does not constitute a release.

| Branch fork yang dibersihkan / Removed fork branch | SHA tersimpan / Preserved SHA |
|---|---|
| `release/browserin-native-vault` | `049e888405a1e5fa6b4043abceabd3dd240057f4` |
| `release/browserin-official-lifecycle` | `fad54352b8db192d3be47e5a519e420da8a07c88` |
| `release/browserin-three-platforms` | `1e758e1e6dcb3d75a00cd972d39e2576036a5484` |
| `release/browserin-rc5` | `5cfa8d0e678feec809f59f3c031d4ffdd3c124e8` |
| `release/browserin-rc7-qualification` | `37977f934547125b509dc81e9e4a20e9c6167418` |
