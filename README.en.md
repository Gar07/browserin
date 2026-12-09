# Browserin

[Bahasa Indonesia](README.md) · [User guide](docs/USER_GUIDE.md) · [Platform support](docs/PLATFORMS.md) · [Contributing](CONTRIBUTING.md)

Browserin is a Rust desktop browser for people who work with several accounts or test several roles in the same web app. Tabs for different roles can share a window while using separate WebView2 profile data. Developer mode provides Dual-View and Mobile Sim for inspecting desktop and mobile layouts.

## Get started

1. On Windows x64, download the installer or portable archive from the [upstream releases](https://github.com/insansimple/browserin/releases).
2. Install the [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) if Browserin prompts for it.
3. Create profiles for your roles, then open the same site in each profile. Use an Ephemeral tab for a temporary session.
4. Enable Developer mode in Settings to use Dual-View, Mobile Sim, or F12 DevTools. Open Web Diagnostics with `Ctrl+Shift+Y` to read page load and network timings or simulate 4G, 3G, and offline behavior. [Developer tools guide](docs/USER_GUIDE.md#developer-tools)

Browserin also includes role-aware bookmarks, local history, workspaces, offline ad and tracker filters, tab sleep, local media viewing, downloads, and a Windows-protected password vault. See the [platform matrix](docs/PLATFORMS.md) for availability and [architecture notes](docs/ARCHITECTURE.md) for how data is stored.

## Build and test

Use Windows with Rust stable, the MSVC x64 build tools, the Windows SDK, and WebView2 Runtime.

```powershell
cargo test --workspace --locked
cargo run -p browserin --locked
```

See the [release guide](docs/RELEASE.md) for installer builds, package verification, and rollbacks. See [SECURITY.md](SECURITY.md) for private vulnerability reporting.
