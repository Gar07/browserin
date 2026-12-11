# Platform and feature support

| Platform | Status | Browser runtime |
| --- | --- | --- |
| Windows x64 | Win32 desktop build. Candidate QA uses Windows 11. | Edge WebView2 |
| Ubuntu 24.04 x64 | Native preview distributed as a Debian package | WebKitGTK 4.1 |
| Ubuntu 22.04 x64 | The Gar07 rc.3 Debian package passed clean install, launch, download, and removal on 22.04. | WebKitGTK 4.1 |
| macOS 14+ Apple Silicon | Native preview distributed as a disk image. CI uses macOS 26 for installation and macOS 15 for profile isolation. | WKWebView |

| Feature | Windows | Ubuntu and macOS previews |
| --- | --- | --- |
| Regular and Ephemeral profiles, isolated popup login | Available | Available |
| Tabs, recently closed tabs, session restoration | Available | Available |
| Bookmark and history | Browser library and omnibox suggestions | Browser library and profile history |
| HTTP(S) downloads | Download manager and segmented downloads | Linux uses the WebKitGTK system download folder. macOS saves to `Downloads/Browserin` or `Downloads/Browserin Preview`. |
| Workspaces | Save and open tab groups by profile | Save and open HTTP(S) tab groups by profile, with optional Ephemeral addresses |
| Developer tools | WebView2 DevTools, Web Diagnostics, network simulation, Dual-View and Mobile Sim | Web Inspector, navigation timings, per-tab width presets, and Dual-View with shared toolbar navigation and a Mobile pane user-agent toggle |
| Ad blocking, Proxy/DoH, vault, App Lock, torrent, default-browser registration | Available | Windows only for this release |

Native previews use system light and dark themes and offer Indonesian and English controls. PDF and media behavior depends on the installed WebKit runtime and media codecs. Linux and macOS use the local application data directory under `com.browserin.browser`. The cookie and local storage format follows the OS engine.

Windows 10 22H2 x64 remains a qualification target. Windows 7, 8, and 8.1 fall outside the supported WebView2 and toolchain versions. Ventura requires a design that preserves isolated persistent profiles across popup login and application restarts. The WebKit data-store identifiers used by Browserin require macOS 14. [Gar07 rc.3 package evidence](https://github.com/Gar07/browserin/actions/runs/48500577096) | [Microsoft OS requirements](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-supported-operating-systems) | [Apple data-store API](https://developer.apple.com/documentation/webkit/wkwebsitedatastore/init(foridentifier:))
