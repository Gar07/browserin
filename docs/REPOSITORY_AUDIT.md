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
