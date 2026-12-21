# Changelog

Release versions use Semantic Versioning. See [GitHub Releases](https://github.com/insansimple/browserin/releases) for historical binaries and published notes.

## Unreleased

- Project license changed from MIT to **Apache-2.0** (`LICENSE`, new `NOTICE`, and the `license` fields of all workspace `Cargo.toml` files).
- Completed the GitHub community docs with Indonesian translations: `CONTRIBUTING.id.md`, `CODE_OF_CONDUCT.id.md`, and `docs/id/ARSITEKTUR.md`.

## 2.0.0

- Unified the desktop application across Windows x64, Ubuntu Linux x64, and macOS Apple Silicon (`ports/desktop-cef`) over the shared `roletab_core` engine with full feature parity in both Casual and Developer modes.
- Redesigned the browser Chrome-like tab strip with concave top flares, role badges, inline top-left Bookmark toggle tab, and vector iconography.
- Unified Developer Toolbox with integrated `Konfigurasi Space` for **Dual-View**, **Mobile Sim** (device bezels, portrait/landscape, touch emulation, virtual keyboard, dark/light emulation, custom presets, and GPS spoofing), and **Web Diagnostics** (`4G`, `3G`, `Offline`, `Strict Offline`) with clean desktop restoration on exit.
- Added automatic login credential capture with non-blocking Save Password prompt, native OS modal dialog windows, bookmark profile scoping (`Active Profile` / `All`) + HTML import/export fixes, and live Indonesian/English localization across all panels.
- Added non-destructive `v1.1.x` (`com.browserin.browser`) -> `v2.0` profile, vault, history, bookmark, and session migration with automatic rollback backup preservation (`backups/v1-pre-cef`), plus unified `.exe`/`.zip`, `.deb`, and `.dmg` packaging and lifecycle verification.

## 1.1.0

- Added Windows Web Diagnostics, per-tab network simulation presets (`4G`, `3G`, `Offline`, `Strict Offline`), and unified Developer Toolbox configuration for Dual-View and Mobile Sim.
- Added open-tab search (`Ctrl+Shift+A`), recently closed regular tab recovery (`Ctrl+Shift+T`), opt-in session restoration, and three search engine choices.
- Added bundled offline EasyPrivacy third-party tracker filtering in Aggressive mode, system high-contrast theme support, and UI Automation accessibility names.
- Restored one-click Windows in-app update download and installer launch with checksum verification before running the package.
- Preserved Windows password vault data on missing keys or failed writes, committed download history atomically, and enforced system TLS and SOCKS5 route guards for torrent sessions.
- Added cross-platform Linux and macOS previews (`browserin-webkit`) with isolated profiles, Dual-View, workspaces, third-party domain filtering, and OS-protected manual password storage.
- Standardized repository CI, Windows release size/version verification, and official `v*` tag multi-platform Draft Release packaging.

## 1.1.0-rc.6

- Add manual password storage and origin-checked autofill per regular profile on Linux and macOS.
- Preserve Windows vault data when a key is missing, vault data is unreadable, or file replacement fails.
- Verify the version reported by each executable before packaging. Keep the Windows portable executable within 10,000,000 bytes.
- Qualify packages on Windows 11 x64, Ubuntu 22.04 and 24.04 x64, and macOS 15 and 26 Apple Silicon.

## 1.1.0-rc.5

- Save and reopen workspaces with shared profile IDs on native Linux and macOS.
- Add native filtering for bundled third-party ad and tracker domains on Linux and macOS, with site exceptions and a status control beside the address bar.
- Measure Desktop and Mobile navigation separately in the Linux and macOS Toolbox.
- Commit completed download history atomically before exposing its final status.
- Verified upgrade, removal, and rollback on Windows, Ubuntu 22.04 and 24.04, and macOS 15 and 26.

## 1.1.0-rc.4

- Add native Dual-View with one profile session, an inspector for each pane, mobile width presets, and an optional mobile user agent on Linux and macOS.
- Add per-tab viewport width presets to the native Linux and macOS Toolbox and improve Windows Toolbox keyboard focus.
- Add repeatable Windows startup, tab switching, and memory measurements.

## 1.1.0-rc.3

- Keep both Dual-View panes visible beside the Toolbox on wide Windows windows.
- Harden native downloads and use the system Downloads folder on Linux.
- Verify the same Debian package on Ubuntu 22.04 and add repeatable upgrade and rollback checks.

## 1.1.0-rc.2

- Moved Windows Web Diagnostics and Dual-View settings into Tool Configuration. Added Strict Offline and a choice of Desktop, Mobile, or both panes.
- Added navigation timing to the Linux and macOS preview toolbox.
- Verified package lifecycle and data preservation on Windows 11 x64, Ubuntu 24.04 x64, and macOS 26 Apple Silicon.

## 1.1.0-rc.1

- Added native WebKitGTK and WKWebView previews for Ubuntu x64 and macOS Apple Silicon, with isolated profiles, tabs, bookmarks, history, HTTP(S) downloads, session recovery and Web Inspector.
- Added build, packaging and install smoke tests for all three desktop systems.

- Added contributor documentation, platform support and release guides, issue forms, and pull request checks.
- Added scheduled dependency updates for Cargo packages and GitHub Actions.
- Added open-tab search, recently closed tabs, opt-in session restoration, and three search engine choices.
- Added system high-contrast support, names for native address, search, and password fields, and Indonesian installer messages.
- Scoped WebView messages and simulated geolocation, staged profile imports, and routed unsigned updates through a checksum-identified release page.
- Added preview packages with workflow checksums and installer lifecycle smoke tests.
- Updated Serde and serde_json to replace yanked packages and address three RustSec advisories.
- Pinned the upstream uTP fix for the Ringbuf advisory until it is published on crates.io.
- Added Web Diagnostics for page loading and connection timings, with per-tab 4G, 3G, and offline simulations.
- Added pinned offline EasyPrivacy tracking filters and compatibility rules to Aggressive protection.
- Optimized the Windows release executable for size while keeping the existing feature set.
- Switched the torrent HTTPS client to system TLS, alongside the existing HTTPS updater and native HTTP downloads.
- Restricted proxied torrents to supported route types and disabled direct peer discovery while a torrent SOCKS5 proxy is configured.

## 1.0.9

- Added Recycle Bin handling for download deletion.
- Improved the Info panel, default browser unregistration confirmation, and Mobile Sim layout synchronization.
