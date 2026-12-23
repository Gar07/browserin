> **Browserin Lab** is the Gar07 test build. Profiles, vault keys and updates are separate from official Browserin and Preview. [Lab testing guide](docs/RELEASE.md) · [Fork releases](https://github.com/Gar07/browserin/releases). Official release links below refer to the owner’s project.

# Browserin

[Bahasa Indonesia](README.md) | [User guide](docs/USER_GUIDE.md) | [Platform support](docs/PLATFORMS.md) | [Architecture](docs/PROJECTS.en.md) | [Build and release](docs/RELEASE.md) | [Contributing](CONTRIBUTING.md)

Browserin is a cross-platform multi-role desktop browser for signing into multiple accounts simultaneously and testing web apps across Windows, Linux, and macOS. Role tabs isolate cookies, site storage, history, and credentials, while **Ephemeral** tabs provide disposable temporary sessions. Both **Casual** and **Developer** modes share identical behavior across all three operating systems.

![Multi-Profile Session Isolation](docs/media/browserin-multi-profile.png)

## Highlights

- **Multi-Role & Ephemeral Isolation:** Open `Admin`, `User`, and disposable `Eph` tabs side by side in one desktop window, with isolated login popups and 1-click **Workspaces**.
- **Bookmarks & Everyday Tools (`Ctrl+Shift+B`):** Role-scoped left Bookmarks sidebar with HTML import/export, open-tab search (`Ctrl+Shift+A`), closed-tab recovery (`Ctrl+Shift+T`), smart tab sleep, audio controls, and live Indonesian/English UI switching.
- **Developer Toolbox (`Konfigurasi Space`):** Unified **Dual-View** (Desktop + Mobile split with Sync Scroll/Input/Click & per-pane DevTools), **Mobile Sim** (device bezels, rotation, touch, virtual keyboard, dark/light, GPS spoofing), and **Web Diagnostics** (`4G`, `3G`, `Offline`, `Strict Offline`).
- **Privacy, Downloads & Vault:** Offline Ad Blocker (+ EasyPrivacy Aggressive & pop-up shield), per-profile Proxy & DoH, HTTP + Torrent Download Manager, isolated local Media/PDF Viewer, non-blocking auto-capture password prompt, and App Lock.

![Dual-View & Web Diagnostics](docs/media/browserin-toolbox.png)

## Get started

1. Download the release package for your OS (Windows `.exe` installer / `.zip`, Ubuntu `.deb`, or macOS `.dmg` for Apple Silicon). [Official stable release](https://github.com/insansimple/browserin/releases/latest) | [All official releases](https://github.com/insansimple/browserin/releases)
2. Upgrading from `v1.1.x` automatically performs a safe, non-destructive migration of existing profiles, bookmarks, history, preferences, and credentials while preserving backups for rollback.
3. Create role profiles, open tabs side by side, or enable **Developer mode** in **Monitor & Settings -> Settings**. [Developer tools guide](docs/USER_GUIDE.md#developer-tools)

## Screenshots & media

- [Multi-profile & Profiles sidebar](docs/media/browserin-multi-profile.png)
- [Bookmarks left sidebar](docs/media/browserin-bookmarks.png)
- [Dual-View split mode](docs/media/browserin-dual-view.png)
- [Developer Toolbox & Web Diagnostics](docs/media/browserin-toolbox.png)
- [Mobile Sim](docs/media/browserin-mobile-sim.png)
- [Interactive workflow demo (GIF)](docs/media/browserin-toolbox-demo.gif)

## Build and test (for contributors)

Requires Rust stable, `Cargo.lock`, and `CEF_PATH` pointing to the platform Chromium Embedded Framework distribution.

```sh
cargo test --manifest-path core/Cargo.toml --locked
cd ports/desktop-cef
cargo test --locked
# Windows x64
cargo rustc --locked --release --lib --crate-type=cdylib
cargo run --locked --bin bundle-app -- --release -o dist
```

Launch `dist/browserin-cef.exe` alongside its DLL to initialize the Windows sandbox. See the [Linux and macOS build instructions](docs/RELEASE.md).

See the [release guide](docs/RELEASE.md) for cross-OS packaging and lifecycle verification, and [SECURITY.md](SECURITY.md) for private vulnerability reporting.

## Project and community

[Development roadmap](docs/ROADMAP.en.md) | [Contributors](https://github.com/insansimple/browserin/graphs/contributors) | [Star history](https://www.star-history.com/#insansimple/browserin&Date)

## License

Browserin is licensed under the **Apache License, Version 2.0** — see [LICENSE](LICENSE) and [NOTICE](NOTICE). Third-party components (CEF/Chromium, the system WebView2/WebKit, Inno Setup) remain under their own licenses; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
