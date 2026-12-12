# Changelog

Release versions use Semantic Versioning. See [GitHub Releases](https://github.com/insansimple/browserin/releases) for historical binaries and published notes.

## 1.1.0-rc.6 · Gar07 Preview

- Add manual password storage and origin-checked autofill per regular profile with Secret Service on Linux and Keychain on macOS.
- Preserve Windows vault data when a key is missing, ciphertext is unreadable, or file replacement fails.
- Verify the version reported by each executable before packaging. Keep the Windows portable executable within 10,000,000 bytes.
- Qualify packages on Windows 11 x64, Ubuntu 22.04 and 24.04 x64, and macOS 15 and 26 Apple Silicon. [Fork prerelease](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.6) | [Upgrade and rollback](https://github.com/Gar07/browserin/actions/runs/48926176024)

## 1.1.0-rc.5 · Gar07 Preview

- Save and reopen workspaces with shared profile IDs on native Linux and macOS.
- Add native WebKit filtering for bundled third-party ad and tracker domains on Linux and macOS, with site exceptions and a status control beside the address bar.
- Measure Desktop and Mobile navigation separately in the Linux and macOS Toolbox.
- Commit completed download history atomically before exposing its final status.
- Verified upgrade, removal, and rollback on Windows, Ubuntu 22.04 and 24.04, and macOS 15 and 26. [Fork prerelease](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.5) | [Package lifecycle](https://github.com/Gar07/browserin/actions/runs/48742889617)

## 1.1.0-rc.4 · Gar07 Preview

- Add native Dual-View with one profile session, a Web Inspector for each pane, mobile width presets, and an optional iPhone user agent on Linux and macOS.
- Add per-tab viewport width presets to the native Linux and macOS Toolbox and improve Windows Toolbox keyboard focus.
- Add repeatable Windows startup, tab switching, and memory measurements. [Fork prerelease](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.4)

## 1.1.0-rc.3 · Gar07 Preview

- Keep both Dual-View panes visible beside the Toolbox on wide Windows windows.
- Harden native downloads and use the system Downloads folder on Linux.
- Verify the same Debian package on Ubuntu 22.04 and add repeatable upgrade and rollback checks. [Fork prerelease](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.3)

## 1.1.0-rc.2 · Gar07 Preview

- Moved Windows Web Diagnostics and Dual-View settings into Tool Configuration. Added Strict Offline and a choice of Desktop, Mobile, or both panes.
- Added navigation timing to the Linux and macOS preview toolbox, and isolated their package and app data identities from official builds.
- Verified package lifecycle and data preservation on Windows 11 x64, Ubuntu 24.04 x64, and macOS 26 Apple Silicon. [Fork prerelease and measurements](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.2)

## 1.1.0-rc.1

- Added native WebKitGTK and WKWebView previews for Ubuntu x64 and macOS Apple Silicon, with isolated profiles, tabs, bookmarks, history, HTTP(S) downloads, session recovery and Web Inspector.
- Added build, packaging and install smoke tests for all three desktop systems.

- Added contributor documentation, platform support and release guides, issue forms, and pull request checks.
- Added scheduled dependency updates for Cargo packages and GitHub Actions.
- Added open-tab search, recently closed tabs, opt-in session restoration, and three search engine choices.
- Added system high-contrast support, names for native address, search, and password fields, and Indonesian installer messages.
- Scoped WebView messages and simulated geolocation, staged profile imports, and routed unsigned updates through a checksum-identified release page.
- Added isolated Gar07 preview packages with workflow checksums and installer lifecycle smoke tests.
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
