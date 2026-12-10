# Platform and feature support

| Platform | Status | Browser runtime |
| --- | --- | --- |
| Windows x64 | Win32 desktop build. Candidate QA uses Windows 11. | Edge WebView2 |
| Ubuntu 24.04 x64 | Native preview distributed as a Debian package | WebKitGTK 4.1 |
| macOS 14+ Apple Silicon | Native preview distributed as a disk image. CI uses macOS 26 for installation and macOS 15 for profile isolation. | WKWebView |

| Feature | Windows | Ubuntu and macOS previews |
| --- | --- | --- |
| Regular and Ephemeral profiles, isolated popup login | Available | Available |
| Tabs, recently closed tabs, session restoration | Available | Available |
| Bookmark and history | Browser library and omnibox suggestions | Browser library and profile history |
| HTTP(S) downloads | Download manager and segmented downloads | Linux uses the WebKitGTK system download folder. macOS saves to `Downloads/Browserin` or `Downloads/Browserin Preview`. |
| Developer tools | WebView2 DevTools, Web Diagnostics, network simulation, Dual-View and Mobile Sim | Web Inspector, navigation timings, per-tab width presets, and Dual-View with shared toolbar navigation |
| Ad blocking, Proxy/DoH, vault, App Lock, workspaces, torrent, default-browser registration | Available | Windows only for this release |

Native previews use system light and dark themes and offer Indonesian and English controls. PDF and media behavior depends on the installed WebKit runtime and media codecs. Linux and macOS use the local application data directory under `com.browserin.browser`. The cookie and local storage format follows the OS engine.
