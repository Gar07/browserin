# Changelog

Release versions use Semantic Versioning. See [GitHub Releases](https://github.com/insansimple/browserin/releases) for historical binaries and published notes.

## Unreleased

- Save and reopen workspaces with shared profile IDs on native Linux and macOS.
- Add native WebKit filtering for bundled third-party ad and tracker domains on Linux and macOS, with site exceptions and a status control beside the address bar.
- Add native Dual-View with one profile session, per-pane Web Inspector, mobile width presets, and an optional iPhone user agent on Linux and macOS.
- Measure Desktop and Mobile navigation separately in the Linux and macOS Toolbox.
- Add per-tab viewport width presets to the native Linux and macOS Toolbox.
- Keep both Dual-View panes visible beside the Toolbox on wide Windows windows. Added repeatable package upgrade and rollback checks.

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
