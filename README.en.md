# Browserin

> **Gar07 Browserin Preview**
> This branch retains WebView2 on Windows and WebKitGTK and WKWebView on Linux and macOS. [Download the Preview prerelease](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.7) or visit the [official CEF project](https://github.com/insansimple/browserin). Preview packages use separate profile storage and an independent update channel. Candidate builds from CI are for testing until published.

[Bahasa Indonesia](README.md) | [User guide](docs/USER_GUIDE.md) | [Platform support](docs/PLATFORMS.md) | [Architecture](docs/PROJECTS.en.md) | [Build and release](docs/RELEASE.md) | [Contributing](CONTRIBUTING.md)

Browserin is a Rust desktop browser for people who work with several accounts or test several roles in the same web app. Tabs for different roles can share a window while using separate browser profile data. Windows Developer mode provides Dual-View and Mobile Sim for inspecting desktop and mobile layouts.

## Get started

1. Choose the stable Windows release or a cross-platform prerelease. Use the installer or portable ZIP on Windows, the Debian package on Ubuntu x64, or the disk image on Apple Silicon Macs. [Official stable release](https://github.com/insansimple/browserin/releases/latest) | [All official releases](https://github.com/insansimple/browserin/releases) | [Gar07 releases](https://github.com/Gar07/browserin/releases)
2. Windows uses the system Microsoft Edge WebView2 Runtime. Ubuntu installs WebKitGTK through APT. macOS uses the system WKWebView. [Platform and feature support](docs/PLATFORMS.md)
3. Create profiles for your roles, then open the same site in each profile. Use an Ephemeral tab for a temporary session.
4. On Windows, enable Developer mode to access Dual-View, Mobile Sim, F12 DevTools, and Web Diagnostics. On Ubuntu and macOS, open the library menu for Web Inspector and per-tab viewport width presets. [Developer tools guide](docs/USER_GUIDE.md#developer-tools)

Browserin also includes role-aware bookmarks, local history, workspaces, offline ad and tracker filters, tab sleep, local media viewing, downloads, and a Windows-protected password vault. See the [platform matrix](docs/PLATFORMS.md) for availability and [architecture notes](docs/ARCHITECTURE.md) for how data is stored.

## Build and test

Use Windows with Rust stable, the MSVC x64 build tools, the Windows SDK, and WebView2 Runtime.

```powershell
cargo test --workspace --locked
cargo run -p browserin --locked
```

See the [release guide](docs/RELEASE.md) for installer builds, package verification, and rollbacks. See [SECURITY.md](SECURITY.md) for private vulnerability reporting.

## Project and community

[Windows Toolbox screenshot](docs/media/browserin-toolbox.png) | [Toolbox demo](docs/media/browserin-toolbox-demo.gif)

[Development roadmap](docs/ROADMAP.en.md) | [Repository audit](docs/REPOSITORY_AUDIT.md) | [Contributors](https://github.com/insansimple/browserin/graphs/contributors) | [Star history](https://www.star-history.com/#insansimple/browserin&Date)
