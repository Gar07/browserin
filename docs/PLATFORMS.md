# Platform and feature support

[Bahasa Indonesia](id/PLATFORM.md) | [User guide](USER_GUIDE.md)

| Platform | Status | Browser runtime |
| --- | --- | --- |
| Windows 11 x64 | Passed clean install, upgrade, uninstall, and rollback tests. | Edge WebView2 |
| Ubuntu 24.04 x64 | The Debian package passed installation, rollback, and profile/popup isolation checks. | WebKitGTK 4.1 |
| Ubuntu 22.04 x64 | The same Debian package passed download, clean install, upgrade, uninstall, and rollback. | WebKitGTK 4.1 |
| macOS Apple Silicon | The disk image passed installation and rollback on macOS 15 and 26 (requires macOS 14 or later). | WKWebView |

| Feature | Windows | Ubuntu and macOS previews |
| --- | --- | --- |
| Regular and Ephemeral profiles, isolated popup login | Available | Available |
| Tabs, recently closed tabs, session restoration | Available | Available |
| Bookmark and history | Browser library and omnibox suggestions | Browser library and profile history |
| HTTP(S) downloads | Download manager and segmented downloads | Linux uses the system download folder. macOS saves to `Downloads/Browserin`. |
| Workspaces | Save and open tab groups by profile | Save and open HTTP(S) tab groups by profile, with optional Ephemeral addresses. Ubuntu passed the installed-app workspace fixture. |
| Developer tools | DevTools, Web Diagnostics, network simulation, Dual-View and Mobile Sim | Inspector, navigation timings, per-tab width presets, and Dual-View with shared toolbar navigation and a Mobile pane user-agent toggle |
| Ad and tracker blocking | Bundled engine with EasyPrivacy Aggressive mode | Filters bundled third-party domains and offers site exceptions. Ubuntu passed the installed-app filter fixture. WKWebView passed the shared adapter fixture. |
| Password vault | OS-protected local storage, manual entries, and capture/fill | OS-protected local credential store for manual entries and explicit fill |
| Proxy/DoH, App Lock, torrent, default-browser registration | Available | Windows only |

Native previews use system light and dark themes and offer Indonesian and English controls. PDF and media behavior depends on the installed system runtime and media codecs. The cookie and local storage format follows the OS engine.

Proxy settings apply per profile on Linux and macOS. Dual-View shares that store with its companion pane. Testing network simulation for one pane therefore requires an engine mechanism with per-view scope that preserves the shared login session. [Platform adapters](../ports/desktop/src/browser/platform.rs) | [WebKitGTK](https://webkitgtk.org/reference/webkit2gtk/stable/method.WebsiteDataManager.set_network_proxy_settings.html) | [WKWebView](https://developer.apple.com/documentation/webkit/wkwebsitedatastore/proxyconfigurations-cdc1)

A loopback probe on Ubuntu 24.04, macOS 15, and macOS 26 found that a content rule blocked document requests in one pane and outgoing HTTP requests from the shared service worker in both panes. Both kept their cookie and local storage. The companion document could still fetch directly. HTTP cache reuse and top-level navigation remain unverified. WebKit network presets require evidence of per-pane isolation for these requests.

Windows 10 22H2 x64 remains a qualification target. Windows 7, 8, and 8.1 fall outside the supported WebView2 and toolchain versions. Ventura requires a design that preserves isolated persistent profiles across popup login and application restarts. The WebKit data-store identifiers used by Browserin require macOS 14. [Microsoft OS requirements](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-supported-operating-systems) | [Apple data-store API](https://developer.apple.com/documentation/webkit/wkwebsitedatastore/init(foridentifier:))
