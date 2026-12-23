<div align="center">

<img src="assets/icon.png" alt="Browserin Logo" width="96" height="96" />

# Browserin — Multi-Role & Dual-View Browser

**One browser window, many role identities at the same time, without session conflicts.**

[Bahasa Indonesia](README.md)

<a href="https://github.com/insansimple/browserin/releases/latest"><img src="https://badgen.net/github/release/insansimple/browserin?icon=github&label=Releases&color=0f766e&scale=1.15" alt="Releases page" /></a>
&nbsp;
<a href="https://github.com/insansimple/browserin/releases"><img src="https://badgen.net/github/assets-dl/insansimple/browserin/total?icon=github&label=Downloads&color=0369a1&scale=1.15" alt="Total Downloads" /></a>

</div>

---

## What Is Browserin?

Tired of constantly **logging in and out**, opening many *Incognito* windows, or installing several browsers just to open **Admin**, **Cashier**, and **User** accounts in the same web app?

**Browserin** is a lightweight desktop browser for **Windows 10 & Windows 11** that binds each tab to a different role profile (*role*). Cookies, `LocalStorage`, history, passwords, Proxy, and even DNS are 100% separated per profile, yet neatly arranged in a single modern desktop-style tab window.

Browserin ships in a compact **Casual Mode** for everyday use and a **Developer Mode** with a dedicated **Developer Toolbox** for testing web apps and responsiveness.

---

## Screenshots

### 1. Multi-Profile Session Isolation (Multiple Roles in 1 Window)
Two separate profiles (**Admin** and **Citizen**) active at the same time in one tab strip, each with its own isolated login session and cookies:

![Multi-Profile Session Isolation](screenshots/multi-profile.png)

### 2. Dual-View Responsive QA (Desktop Monitor + Mobile Smartphone)
Compare Desktop and Mobile layouts side by side in a single navigation and the same login session, complete with size presets, *Mobile UA*, and *Sync Scroll*, *Sync Input*, and *Sync Click* options:

![Dual-View Responsive QA](screenshots/dual-veiw-responsive-qa.png)

### 3. Mobile Sim (Mobile Device Simulation & GPS Location)
Test a page inside a mobile device frame (`iPhone SE` / `15 Pro` / `15 Pro Max`, `Pixel 8`, `Galaxy S24`, or a custom size) with a direct control panel for *Portrait/Landscape* orientation, *User-Agent*, *Dark/Light* color scheme, *Virtual Keyboard* simulation, zoom scale, and GPS coordinate *spoofing*:

![Mobile Sim](screenshots/mobile-sim.png)

---

## Why Use Browserin?

| Problem in Regular Browsers | Browserin's Solution |
| --- | --- |
| Logging into a new account overwrites the old account's session in the next tab | Every profile has its own isolated data space (`.data_directory()`); open **Admin** and **User** side by side without interfering |
| Testing throwaway accounts over and over is a hassle | **Ephemeral Mode** creates a one-off session separated per tab and automatically cleaned up when the tab is closed |
| Having to reopen many tabs one by one every day | Save a combination of role tabs & favorite URLs to a **Workspace**, then open everything in **1 click** |
| Many open tabs drain laptop RAM | **Smart Tab Sleep** puts idle background tabs to sleep automatically, while keeping **Audio** or **Pinned** tabs alive |
| Ad-heavy sites and wild pop-ups disrupt testing and browsing | The offline **Ad Blocker Engine** blocks network ads, cosmetic elements, hidden click overlays, and ad pop-ups without disturbing OAuth/SSO login pop-ups |
| Need to test access through different networks/VPNs | Each profile can use its own **Proxy** (`Direct`, `HTTP`, `SOCKS5`) and **DNS over HTTPS (DoH)** |

### Great For:
- **QA Engineers & Testers:** Test RBAC flows end-to-end (e.g. *Staff* submission to *Manager* approval to *Admin* audit) and Desktop vs Mobile rendering directly in one window.
- **Full-Stack & Frontend Developers:** Test `localhost` or staging across roles with **Developer Mode**, **Dual-View Responsive**, and **DevTools (`F12`)**.
- **Operations Teams & Multi-Account Users:** Manage multiple SaaS dashboards, internal portals, or marketplaces in parallel without swapped sessions and free of annoying ads.

---

## Key Features

### Multi-Profile Isolation & Tab Management
- **Colored Role Profiles & Quick Search:** Tell tabs apart instantly through role color badges (`Admin`, `User`, `Ephemeral`, and custom profiles), complete with quick search in the **Manage Profiles**, **History**, and **Downloads** sidebars.
- **Ephemeral Tabs:** Isolated anonymous tabs running in WebView2 in-private mode — session data lives only in memory, is never written to disk, and is gone when the tab closes.
- **1-Click Multi-Role Workspace:** Save a set of role tabs + active URLs as a preset and relaunch them anytime.
- **Multi-Role Bookmarks (Left Sidebar & Top-Left Button):** Save bookmarks (`Ctrl + D` / the Omnibox star icon) with folder choice, opener-profile target, and a **Only For This Profile** option, complete with search, Address Bar suggestions, Chrome/Edge `bookmarks.html` Import/Export, and quick access from the top-left corner (`Ctrl + Shift + B`).
- **Right-Click a Link Into Another Profile:** Right-click any link on a page and choose **Open Link in Profile** to open it as another role directly.
- **Profile Export & Import, Encrypted (`.zip`):** Move a profile with its session data between devices as a passphrase-encrypted archive (Argon2id + ChaCha20-Poly1305; cache directories are not exported). On import, Proxy/DNS settings from the archive are always reset to Direct/System for safety — reconfigure them explicitly if needed.
- **Profile Cache Control (`Clear Cache` & Automatic Limit):** Clear `Cache`, `Code Cache`, and `GPUCache` per profile or for all profiles without deleting cookies/logins, and enable an automatic profile size limit (`64`–`512 MB`) in the **Privacy & Data** card.
- **Smart Tab Sleep & Audio Pin Guard:** Idle tabs are put to sleep on schedule, but tabs playing audio or pinned stay active.

### Casual Mode & Developer Mode (`Developer Toolbox`)
- **Casual Mode (Default):** A clean interface with 5 main panels (**History**, **Profiles**, **Downloads**, **Workspace**, and **Monitor & Settings**) without filling the screen with technical controls.
- **Developer Mode:** Enables the **Developer Toolbox** button with a split-vertical sidebar layout (tool list on top, dynamic configuration below) and unlocks **`F12` DevTools**.
- **Dual-View Responsive QA:** Shows a Desktop viewport (proportional scale) and a Mobile one (`360 px` / `390 px` / `430 px`) side by side in a single login session, complete with device presets, *Mobile UA*, *Sync Scroll*, *Sync Input*, and *Sync Click*.
- **Mobile Sim (Complete Mobile Simulation):** Test one full mobile device in the browser area with a control panel right next to the frame (`iPhone SE` / `15 Pro` / `15 Pro Max`, `Pixel 8`, `Galaxy S24`, and `Custom` sizes), **Portrait/Landscape** rotation, **User-Agent & Client Hints**, mouse-to-touch emulation, **Dark/Light** color scheme, **Virtual Keyboard** simulation, zoom scale, and GPS coordinate *spoofing* (`Latitude`, `Longitude`, city presets, and radius randomization of `1`/`5`/`10`/`15 km`).

### Offline Ad Blocker & Pop-Up Blocker
- **Offline Network & Cosmetic Blocking:** Filters ad/tracker scripts and domains at the web request level and hides ad banners and *transparent click-overlays* on pages.
- **Smart Pop-Up Blocker:** Holds back floods of ad pop-ups (`NewWindowRequested`) and stray mini windows while still letting **OAuth / SSO** authentication pop-ups and normal link navigation through.
- **Address Bar Shield Indicator:** Shows protection status and the blocked-element count on the active tab, with a quick popup to **Bypass This Site** or disable protection temporarily. When the Ad Blocker is off, the shield indicator is hidden entirely to keep the Address Bar roomy.
- **Controls & Whitelist:** Set blocking level (`Standard` / `Aggressive`), pop-up blocking, blocked-count display, and the domain **Whitelist** through the **Settings** tab.

### Networking, Audio, History & Local Security
- **Per-Profile Proxy & DNS:** Separate **Proxy** (`Direct`, `HTTP`, `SOCKS5`) and **DNS** (`System`, *DNS over HTTPS* presets, or *Custom DoH*) configuration for every profile.
- **Universal & Per-Tab Sound Control:** Set master volume, global mute, and monitor or mute sound per tab (including child WebView2 audio processes).
- **Per-Profile History & Omnibox Suggestions:** History is separated per profile, searchable directly from the Address Bar, and supports retention settings (`7` / `30` / `90` days or forever).
- **Encrypted Password Vault:** Isolated per-profile password storage and *autofill* outside the regular browsing session folder. Copied passwords are excluded from Windows clipboard history and auto-cleared after 20 seconds (if unchanged), revealed passwords re-hide after 15 seconds, and credential deletion requires confirmation.
- **Browser Lock (App Lock):** App protection with a local master password (minimum 10 characters), automatic *Auto-Lock Idle* support, progressive failed-attempt delays that survive an app restart, and the `Ctrl + Shift + L` shortcut.
- **Per-Profile Site Permissions:** Camera, microphone, geolocation, and notification requests are asked per origin (always allow / allow once / block), stored per profile, and revocable from the **Site Permissions** card in Settings.

### Download Manager, Torrent & Productivity
- **Download Manager & Built-in Torrent Engine:** Multi-threaded HTTP downloads and parallel torrents (`magnet:` and `.torrent`) unified in one compact **Downloads** sidebar card with an action menu (`...`), **Delete from Disk** confirmation to the Recycle Bin, a `Downloads\Browserin\<ProfileName>\` folder option, speed limits, *Auto-Stop Seeding*, and **Torrent Proxy (`SOCKS5`)**. Download segments are verified against the probe's `Content-Range` and `ETag`/`Last-Modified` (a mismatch automatically restarts as a single-stream download), cookies are only sent to the download origin, https→http redirects are rejected, and the torrent client name broadcast to peers carries no version.
- **Built-in Media & PDF Viewer:** Open local PDF files, video (`MP4`/`WebM`), audio (`MP3`/`WAV`/`FLAC`/`OGG`/`M4A`), and images directly in an **isolated Ephemeral tab** without extra role labels, complete with per-type media favicons and Windows `.pdf` file-association support.
- **AI Assistant (Perchance):** The **AI Assistant** button (sparkles icon) in the navigation bar opens a right sidebar with two tabs: **Chat** and **Image Generator**. Prompts are handled by hidden headless WebView2 controllers loading the matching Perchance generator in the active profile — no Perchance page is opened as a tab — and streamed results/generated images are delivered back into the sidebar (images are saved to the `browserin-ai` folder in your downloads directory). The prompt box is multi-line (Enter for a new line, Ctrl+Enter to send) and stays visible at the top with the Send/Stop buttons right below it; the chat transcript uses bubbles (your messages right-aligned, AI replies left-aligned) and generated images appear inline as thumbnails in a two-column grid (click to open full size). While an image is being made, the image controller is briefly shown at full size in the page's bottom-left corner (the Perchance embed's verification needs it), then shrinks back to hidden 1x1 when generation finishes, fails, or is stopped. **Ask AI about this page** / **Make an image from this page** send the active page's text (or selection) to the AI. Prompts and page text sent this way leave your device to Perchance's servers.
- **Floating Sidebar Overlay:** **History**, **Profiles**, **Downloads**, **Workspace**, **Monitor & Settings**, and **Developer Toolbox** panels float over the page without shifting the active web viewport size.
- **Task Monitor & Crash Recovery:** Monitor memory usage and PID per profile, and recover crashed tabs without killing other tabs.
- **Windows Default Browser & HTML Opener:** Register **Browserin** in *Windows Settings -> Default apps* through the **Info** tab (or automatically at install time) and choose the destination profile (`Default Profile`, `Active Tab Profile`, or `Ephemeral Tab`) when opening `HTTP`/`HTTPS` links or `.html`/`.htm` files from other apps.
- **Zoom, Find-in-Page & Auto-Updater:** Independent per-tab zoom (`25%`–`300%`), `Ctrl + F` text search, and update checks straight from GitHub Releases (verified by SHA-256 before installing).

---

## Quick Start

1. Download the latest release package from the **[Releases](https://github.com/insansimple/browserin/releases/latest)** page:
   - **Installer (`Browserin-win-x64-setup.exe`):** Official per-user install that requires no Administrator rights (complete with Start Menu / Desktop shortcuts & uninstaller).
   - **Portable (`Browserin-win-x64.exe` or `.zip`):** A single file ready to run with no installation.
2. Run **Browserin**, create your first role profiles (e.g. `Admin` and `User`), then open tabs side by side with no login conflicts.
3. Enable **Developer Mode** in the **Settings** tab if you want to use the **Developer Toolbox** (such as **Dual-View Responsive QA**) and **`F12` DevTools**.

---

### Restoring a session safely

Enable **Pulihkan sesi** in Settings to resume work after closing Browserin. Start Browserin without a target URL and choose **Pulihkan**. If App Lock is on, unlock first. Browserin loads the active tab and waits until you select each background tab to load its page.

Only HTTP and HTTPS tabs belonging to existing regular profiles can be restored. The session excludes Ephemeral tabs, local files and addresses containing a username or password. Full URLs, including query parameters, and page titles may be stored in `session.json` and its backup. Turn off session restore to delete both files.

## Keyboard Shortcuts

| Shortcut | Function |
| --- | --- |
| `Ctrl + T` | Open a new tab with the active tab's role |
| `Ctrl + Shift + N` | Open an Ephemeral tab (isolated anonymous) |
| `Ctrl + N` | Open a new Browserin window |
| `Ctrl + W` | Close the active tab |
| `Ctrl + Tab` / `Ctrl + Shift + Tab` | Switch to the next / previous tab |
| `Ctrl + Shift + T` | Reopen up to 20 recently closed regular tabs in this window while their profiles still exist |
| `Ctrl + L` | Focus the Address Bar |
| `Ctrl + Shift + L` | Lock the browser (*Browser Lock*, when enabled) |
| `Ctrl + H` | Open the active profile's History sidebar |
| `Ctrl + D` | Save or edit the active page's bookmark |
| `Ctrl + Shift + B` | Show/hide the left **Bookmarks** sidebar |
| `Ctrl + F` | Search text on the page (*Find-in-Page*) |
| `Ctrl + +` / `Ctrl + -` / `Ctrl + 0` | Zoom in / out / reset the tab zoom |
| `F5` / `Ctrl + R` | Reload the page |
| `F11` | Enter / exit fullscreen mode |
| `Ctrl + Shift + M` | Open/close **Mobile Sim** on the active tab (Developer Mode) |
| `F12` | Open/close DevTools on the active tab (Developer Mode) |

---

## Security & Privacy

- **Local Storage, No Browserin Telemetry:** All login sessions, cookies, preferences, profile DNS, history, Ad Blocker filters/whitelist, vault passwords, and workspaces are stored locally in your Windows directory (`%LOCALAPPDATA%\com.browserin.browser` & `%APPDATA%\com.browserin.browser`). Browserin itself sends no telemetry/analytics anywhere. Outbound traffic that still happens:
  - **Browsing itself** opens the sites you visit.
  - **Omnibox search** sends the query to your chosen search engine (default: Google; switchable to Bing/DuckDuckGo in Settings, or turned off entirely with **No Search** — typed non-URL text is then rejected with a message instead of being sent anywhere).
  - **Downloads** fetch files from their source URLs.
  - **Torrents** announce to peers/DHT and keep seeding until auto-stop triggers (per-profile SOCKS5 available).
  - **Update checks** contact `api.github.com` (this repo) at startup and on manual request from the Info tab.
  - **DNS-over-HTTPS** sends name-resolution queries to the profile's chosen resolver.
- **Adblock Filter List Is a Local Snapshot:** The bundled filter list is a curated local snapshot whose integrity the app verifies with SHA-256 before use — it is not the full EasyList.
- **Protected Password Storage:** The *Browser Lock* and each profile's *Password Vault* are secured and encrypted locally.
- **Strict Session Isolation:** Websites run in per-profile WebView2 environments with a validated message bridge that never freely exposes host system APIs.

---

## License

Browserin is licensed under the **Apache License, Version 2.0** — see [LICENSE](LICENSE) and [NOTICE](NOTICE). Third-party components (such as the system Microsoft Edge WebView2 Runtime and Inno Setup) remain under their own licenses.

---

<details>
<summary><strong>For Developers: Building & Testing from Source</strong></summary>

### Prerequisites
- Windows 10 / 11 (x64) with the Microsoft Edge WebView2 Runtime
- Rust (stable)

### Workspace Structure (`app/`)
- `core/` (`roletab_core`) - Core logic: profile management, workspaces, history, HTTP & torrent downloads, Password Vault, Browser Lock, the Ad Blocker engine, *responsive split* & *mobile simulation*, state, and FFI.
- `desktop/` (`browserin`) - The native Windows shell (Win32 + Direct2D/DirectWrite + WebView2 COM host).
- `packaging/windows/` - Inno Setup 6 installer configuration (`browserin.iss`).

```powershell
# 1. Run the full workspace unit & integration tests (core & desktop)
cargo test --workspace

# 2. Run in development mode
cargo run -p browserin

# 3. Build the Windows release binary (target/release/browserin.exe)
cargo build --release -p browserin

# 4. (Optional) Build the Windows installer with Inno Setup 6 (output to dist/Browserin-win-x64-setup.exe)
iscc "/DAppVersion=1.0.9" packaging/windows/browserin.iss
```

</details>

---

## Community

[Contributors](https://github.com/insansimple/browserin/graphs/contributors) | [Star history](https://www.star-history.com/#insansimple/browserin&Date) | [Contributing guide](CONTRIBUTING.en.md) | [Security policy](SECURITY.en.md) | [Code of conduct](CODE_OF_CONDUCT.md)
