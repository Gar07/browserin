# Platform and feature support

| Platform | Status | Browser runtime |
| --- | --- | --- |
| Windows 10 and 11 x64 | Existing released desktop shell | Edge WebView2 |
| Ubuntu 24.04 x64 | Port target | WebKitGTK |
| macOS 14+ Apple Silicon | Port target | WKWebView |

The Windows build provides multi-role browsing, Ephemeral sessions, Dual-View, Mobile Sim, offline ad filtering, downloads, Windows default-browser registration, and a DPAPI-protected vault. System WebView APIs determine which features a desktop shell can support.

Before labelling another platform supported, verify the packaged app, isolated persistent and Ephemeral contexts, popup sign-in, downloads, keyboard navigation, and clean uninstall on that platform. Track specific results for per-profile Proxy and DoH, DevTools, PDF/media formats, simulated geolocation, and file associations. Publish feature support only after runtime verification.
