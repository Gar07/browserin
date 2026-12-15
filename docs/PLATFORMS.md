# Platform and feature support

[Bahasa Indonesia](id/PLATFORM.md) | [User guide](USER_GUIDE.md)

Browserin uses one unified Chromium-based desktop runtime across Windows, Ubuntu Linux, and macOS Apple Silicon so daily browsing, profile isolation, and Developer QA tooling behave identically on all three operating systems.

| Platform | Package formats | Qualification & status |
| --- | --- | --- |
| Windows 10 / 11 x64 | Per-user setup installer (`.exe`) and portable `.zip` | Tested locally on Windows 11 x64 and CI (`windows-latest`): clean install, `v1.1.x` migration, upgrade, uninstall, and isolation probes. |
| Ubuntu 22.04 & 24.04 x64 | Debian package (`.deb`) | Tested in CI (`ubuntu-24.04`, `ubuntu-22.04`): `.deb` lifecycle, Xvfb smoke & isolation probes, and migration checks. |
| macOS 14+ Apple Silicon | Disk image (`.dmg` with `Browserin.app`) | Tested in CI (`macos-26`): `.dmg` mount/install, helper bundle verification, isolation probes, and migration checks. Public releases require Apple Developer ID signing and notarization. |

| Feature | Windows x64 | Ubuntu x64 | macOS Apple Silicon |
| --- | --- | --- | --- |
| Regular & Ephemeral profiles, OAuth popup inheritance | Full | Full | Full |
| Tabs, search (`Ctrl+Shift+A`), closed tab recovery, session restore | Full | Full | Full |
| Bookmarks (Active Profile / All scope, HTML import/export) & profile history | Full | Full | Full |
| Dual-View (Desktop + Mobile split, Sync Scroll/Input/Click, per-pane DevTools) | Full | Full | Full |
| Mobile Sim (device presets, rotation, touch, virtual keyboard, dark/light, GPS spoofing) | Full | Full | Full |
| Web Diagnostics (`4G`, `3G`, `Offline`, `Strict Offline`, per-pane timing) | Full | Full | Full |
| Ad Blocker (network, cosmetic, EasyPrivacy Aggressive, pop-up shield, whitelist) | Full | Full | Full |
| Download Manager (multi-thread HTTP) & Torrent client (`magnet:` / `.torrent` + SOCKS5) | Full | Full | Full |
| Built-in PDF, video, audio & image viewer (isolated Ephemeral tab) | Full | Full | Full |
| Locally protected Password Vault (auto-capture prompt, autofill) & App Lock | Full | Full | Full |
| Per-profile Proxy & DoH, Workspaces, Cache limit, Trash deletion, Indonesia/English UI | Full | Full | Full |
| Safe `v1.1.x` -> `v2.0` migration with rollback backup | Full | Full | Full |

Legacy `v1.1.x` platform paths (Windows 7/8/8.1 and macOS < 14) remain outside supported OS versions. Note that public macOS distribution requires Apple Developer ID signing and notarization so Gatekeeper does not block execution.
