# Platform and feature support

[Bahasa Indonesia](id/PLATFORM.md) | [User guide](USER_GUIDE.md)

| Platform | Status | Browser runtime |
| --- | --- | --- |
| Windows 11 x64 | The Gar07 rc.7 installer passed local clean install, upgrade, uninstall, and rollback. | Edge WebView2 |
| Ubuntu 24.04 x64 | The rc.7 Debian package passed installation and rollback. The profile and popup isolation probe passed. | WebKitGTK 4.1 |
| Ubuntu 22.04 x64 | The same rc.7 Debian package passed download, clean install, upgrade, uninstall, and rollback. | WebKitGTK 4.1 |
| macOS Apple Silicon | The rc.7 disk image passed installation and rollback on macOS 15 and 26. macOS 14 is the deployment target, with direct qualification pending. | WKWebView |

| Feature | Windows | Ubuntu and macOS previews |
| --- | --- | --- |
| Regular and Ephemeral profiles, isolated popup login | Available | Available |
| Tabs, recently closed tabs, session restoration | Available | Available |
| Bookmark and history | Browser library and omnibox suggestions | Browser library and profile history |
| HTTP(S) downloads | Download manager and segmented downloads | Linux uses the WebKitGTK system download folder. macOS saves to `Downloads/Browserin` or `Downloads/Browserin Preview`. |
| Workspaces | Save and open tab groups by profile | Save and open HTTP(S) tab groups by profile, with optional Ephemeral addresses. Ubuntu passed the installed-app workspace fixture. |
| Developer tools | WebView2 DevTools, Web Diagnostics, network simulation, Dual-View and Mobile Sim | Web Inspector, navigation timings, per-tab width presets, and Dual-View with shared toolbar navigation and a Mobile pane user-agent toggle |
| Ad and tracker blocking | Bundled engine with EasyPrivacy Aggressive mode | Filters bundled third-party domains and offers site exceptions. Ubuntu passed the installed-app filter fixture. WKWebView passed the shared adapter fixture. |
| Password vault | DPAPI-backed storage, manual entries, and browser-assisted capture and fill | macOS Keychain or a Linux Secret Service with `secret-tool` for manual entries and explicit fill. |
| Proxy/DoH, App Lock, torrent, default-browser registration | Available | Windows only |

Native previews use system light and dark themes and offer Indonesian and English controls. PDF and media behavior depends on the installed WebKit runtime and media codecs. Linux and macOS use separate local data directories for the official and Gar07 channels. The cookie and local storage format follows the OS engine. [Gar07 rc.7](https://github.com/Gar07/browserin/releases/tag/v1.1.0-rc.7) | [Installed package tests](https://github.com/Gar07/browserin/actions/runs/48934086952) | [Package lifecycle](https://github.com/Gar07/browserin/actions/runs/48935040492)

WebKit proxy settings apply to the profile data manager on Linux or the website data store on macOS. Dual-View shares that store with its companion pane. Testing network simulation for one pane therefore requires an engine mechanism with per-view scope that preserves the shared login session. [Platform adapters](../ports/desktop/src/browser/platform.rs) | [WebKitGTK](https://webkitgtk.org/reference/webkit2gtk/stable/method.WebsiteDataManager.set_network_proxy_settings.html) | [WKWebView](https://developer.apple.com/documentation/webkit/wkwebsitedatastore/proxyconfigurations-cdc1)

A loopback probe on Ubuntu 24.04, macOS 15, and macOS 26 found that a content rule blocked document requests in one pane and outgoing HTTP requests from the shared service worker in both panes. Both kept their cookie and local storage. The companion document could still fetch directly. Worker requests recovered in both panes after reset. HTTP cache reuse and top-level navigation remain unverified. WebKit network presets require evidence of per-pane isolation for these requests. [Scope probe logs](https://github.com/Gar07/browserin/actions/runs/48935042914)

The portable development build passed smoke testing on Windows 10 22H2 x64 build 19045.3803 with WebView2 159.0.4402.55. Release installer qualification on Windows 10 is pending. Windows 7, 8, and 8.1 fall outside the supported WebView2 and toolchain versions. Ventura requires a design that preserves isolated persistent profiles across popup login and application restarts. The WebKit data-store identifiers used by Browserin require macOS 14. [Microsoft OS requirements](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-supported-operating-systems) | [Apple data-store API](https://developer.apple.com/documentation/webkit/wkwebsitedatastore/init(foridentifier:))
