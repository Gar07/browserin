# Changelog

All notable Browserin changes are recorded here. Versions use Semantic Versioning; binary release notes live on [GitHub Releases](https://github.com/insansimple/browserin/releases).

## [Unreleased]

- Added the project [Apache-2.0](LICENSE) license with a `NOTICE` file, and completed the GitHub documentation (English README, CONTRIBUTING, SECURITY, CODE_OF_CONDUCT, issue/PR templates, and this changelog).
- Hardened the auto-updater: downloads now require HTTP 200, a complete byte count, and a matching SHA-256 from the release `SHA256SUMS.txt` before anything is launched, and release assets are matched per platform without fallback. Release/CI hardening: `cargo test --locked`, clippy with warnings as errors, `cargo audit`, pinned workflow actions, version consistency across Cargo/manifest/installer/binary/tag, `LICENSE`/`NOTICE` shipped in artifacts, Indonesian installer language, and WebView2 Runtime installation when missing.

## 1.0.9

Bug fixes in mobile sim mode, download-delete fixes, and UI/UX improvements.

- Deleting a download now moves the file to the Recycle Bin (no permanent deletion), including torrent payloads, with a confirmation modal and error handling.
- Fixed Mobile Sim scale/layout sync when drawers open or close, plus a reload that now waits for the device-metrics override (CDP) to commit first.
- Info tab: fixed the update-link layout; unregistering the default browser now asks for confirmation.
- Internal technology/algorithm names are no longer shown in the UI (the vault label is now generic, "Encrypted Locally").
