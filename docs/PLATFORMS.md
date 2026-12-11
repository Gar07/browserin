# Platform and feature support

| Platform | Status | Browser runtime |
| --- | --- | --- |
| Windows 11 x64 | The Gar07 rc.4 installer passed local clean install, upgrade, uninstall, and rollback. | Edge WebView2 |
| Ubuntu 24.04 x64 | The rc.4 Debian package passed installation and rollback. The profile and popup isolation probe passed. | WebKitGTK 4.1 |
| Ubuntu 22.04 x64 | The same rc.4 Debian package passed download, clean install, upgrade, uninstall, and rollback. | WebKitGTK 4.1 |
| macOS Apple Silicon | The rc.4 disk image passed installation and rollback on macOS 15 and 26. The application requires macOS 14 or later. | WKWebView |

| Feature | Windows | Ubuntu and macOS previews |
| --- | --- | --- |
| Regular and Ephemeral profiles, isolated popup login | Available | Available |
| Tabs, recently closed tabs, session restoration | Available | Available |
| Bookmark and history | Browser library and omnibox suggestions | Browser library and profile history |
| HTTP(S) downloads | Download manager and segmented downloads | Linux uses the WebKitGTK system download folder. macOS saves to `Downloads/Browserin` or `Downloads/Browserin Preview`. |
| Workspaces | Save and open tab groups by profile | Development builds save and open HTTP(S) tab groups by profile, with optional Ephemeral addresses. |
| Developer tools | WebView2 DevTools, Web Diagnostics, network simulation, Dual-View and Mobile Sim | Web Inspector, navigation timings, per-tab width presets, and Dual-View with shared toolbar navigation and a Mobile pane user-agent toggle |
| Ad and tracker blocking | Full bundled engine with EasyPrivacy Aggressive mode | Development builds filter bundled third-party domains and offer site exceptions. |
| Proxy/DoH, vault, App Lock, torrent, default-browser registration | Available | Windows only |

Native previews use system light and dark themes and offer Indonesian and English controls. PDF and media behavior depends on the installed WebKit runtime and media codecs. Linux and macOS use separate local data directories for the official and Gar07 channels. The cookie and local storage format follows the OS engine. [Gar07 rc.4](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.4) | [Package lifecycle results](https://github.com/Gar07/browserin/actions/runs/48698555699)

Windows 10 22H2 x64 remains a qualification target. Windows 7, 8, and 8.1 fall outside the supported WebView2 and toolchain versions. Ventura requires a design that preserves isolated persistent profiles across popup login and application restarts. The WebKit data-store identifiers used by Browserin require macOS 14. [Microsoft OS requirements](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-supported-operating-systems) | [Apple data-store API](https://developer.apple.com/documentation/webkit/wkwebsitedatastore/init(foridentifier:))
