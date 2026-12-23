# Using Browserin

## Installation and profiles

Download the package for your operating system from the [official releases page](https://github.com/insansimple/browserin/releases):
- **Windows x64:** Per-user setup installer (`.exe`) or portable `.zip`.
- **Ubuntu 22.04 / 24.04 x64:** Install with `sudo apt install ./Browserin-linux-x64.deb` (runs via `/usr/bin/browserin`).
- **macOS 14+ Apple Silicon:** Open `Browserin-macos-arm64.dmg` and drag `Browserin.app` to `Applications`.

**Check Updates** checks the version, package origin for your OS and SHA-256 metadata. On Linux and macOS, **View Release** opens the official release page. On Windows, **Download Update** verifies the file and opens that page without running the installer. Compare the digest with `SHA256SUMS.txt` and check the publisher signature before installing. Keep your current version if verification fails.

Open the **Profiles** sidebar to create separate role profiles (for example `Admin` and `User`). Each regular profile isolates its own cookies, local storage, browsing history, and saved credentials. Tabs opened within the same role share that role's session, while **Ephemeral** tabs (`Ctrl+Shift+N` on Windows/Linux) provide disposable temporary sessions cleared automatically when closed.

When upgrading from `v1.1.x` (`com.browserin.browser`), Browserin automatically copies your existing profiles, bookmarks, history, preferences, and saved password vault on first launch while keeping your original `v1.1.x` folder and a pre-migration backup intact for safe rollback.

## Everyday browsing

- **Omnibox & Tab Strip:** Switch tabs in a desktop-style tab bar, search open tabs by title, URL, or role (`Ctrl+Shift+A`), reopen recently closed regular tabs (`Ctrl+Shift+T`), or focus the address bar (`Ctrl+L`). Choose Google, DuckDuckGo, or Brave Search under **Monitor & Settings -> Settings**.
- **Bookmarks (`Ctrl+Shift+B` / `Ctrl+D`):** Open the left Bookmarks sidebar from the top-left tab button, filter by **Active Profile** or **All**, assign profile bindings, or import/export Chrome/Edge `bookmarks.html` files.
- **Workspaces & Session Restore:** Save role + URL tab groups into 1-click **Workspaces**. Enable opt-in **Restore session** in Settings to reopen regular HTTP(S) tabs after restarting (Ephemeral and local-file tabs remain excluded).
- **Ad & Pop-Up Shield:** View per-site blocking status in the address bar shield, toggle site exceptions (**Bypass Site**), or switch between **Standard** and **Aggressive** protection in Settings.
- **Downloads & Media Viewer:** Monitor segmented HTTP(S) transfers and torrents (`magnet:` or `.torrent`, with optional SOCKS5 proxy routing) in the **Downloads** sidebar. Opening local PDF, video, audio, or image files displays them in an isolated Ephemeral tab with matching media icons.

## Developer tools

Enable **Developer mode** in **Monitor & Settings -> Settings** to reveal the **Developer Toolbox** button and `F12` DevTools across Windows, Linux, and macOS:

- **Dual-View (`Konfigurasi Space`):** Compare Desktop and Mobile viewports side by side in the same logged-in role session, with device width presets, optional Mobile UA, **Sync Scroll / Input / Click**, and per-pane DevTools (`DevTools Desktop` / `DevTools Mobile`).
- **Mobile Sim (`Ctrl+Shift+M`):** Preview pages inside an interactive device frame (`iPhone SE`, `15 Pro`, `15 Pro Max`, `Pixel 8`, `Galaxy S24`, `iPad Mini`, or custom size) with Portrait/Landscape rotation, touch emulation, virtual keyboard toggle, Dark/Light color-scheme emulation, zoom fit, and GPS coordinate spoofing (city presets or randomized radius).
- **Web Diagnostics (`Ctrl+Shift+Y`)** opens Space Configuration in Developer mode. Choose **Measure Again** to read the last navigation. In Dual-View select Desktop, Mobile, or Both. Wait for the simulation to finish applying before reloading. Offline allows cache and service worker responses. Strict Offline bypasses both without deleting site data. On failure, choose **Retry** or **Normal**. Leaving Dual-View ends a mobile-only limit and keeps any desktop limit. Closing Diagnostics or exiting Developer mode restores normal networking.

## Password vault & App Lock

When **Save passwords** is enabled in regular tabs, Browserin prompts to save credentials after login submissions without blocking navigation, and offers autofill when revisiting matching origins (never exposed to Ephemeral tabs). Credentials and **App Lock** (`Ctrl+Shift+L` with idle auto-lock) are protected locally by your operating system account.

## Backup and recovery

Before testing a major upgrade or migrating across devices, close Browserin and back up your application data folder (or export individual profiles as `.zip` from **Manage Profiles**). To roll back after upgrading from `v1.1.x`, restore the previous installer; original `v1.1.x` data remains untouched alongside `backups/v1-pre-cef`. [Platform matrix](PLATFORMS.md) | [Release guide](RELEASE.md)
