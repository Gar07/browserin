# Changelog

All notable Browserin changes are recorded here. Versions use Semantic Versioning; binary release notes live on [GitHub Releases](https://github.com/insansimple/browserin/releases).

## [Unreleased]

- Added the project [Apache-2.0](LICENSE) license with a `NOTICE` file, and completed the GitHub documentation (English README, CONTRIBUTING, SECURITY, CODE_OF_CONDUCT, issue/PR templates, and this changelog).

## 1.0.9

Bug fixes in mobile sim mode, download-delete fixes, and UI/UX improvements.

- Deleting a download now moves the file to the Recycle Bin (no permanent deletion), including torrent payloads, with a confirmation modal and error handling.
- Fixed Mobile Sim scale/layout sync when drawers open or close, plus a reload that now waits for the device-metrics override (CDP) to commit first.
- Info tab: fixed the update-link layout; unregistering the default browser now asks for confirmation.
- Internal technology/algorithm names are no longer shown in the UI (the vault label is now generic, "Encrypted Locally").
