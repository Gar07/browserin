# Browserin project guide

[Bahasa Indonesia](../PROJECTS.md) | [User guide](USER_GUIDE.md) | [Platform matrix](PLATFORMS.md) | [Owner roadmap](ROADMAP.en.md)

Browserin is a desktop browser for signing into the same site with several accounts, comparing user roles, and testing web layouts. Casual mode focuses on daily browsing. Developer mode adds inspection and testing tools where the system engine supports them.

`roletab_core` owns shared preferences, profiles, atomic storage, sessions, bookmarks, history, workspaces, downloads, and filtering. The Windows shell owns its Win32 windows, Direct2D interface, WebView2 controllers, accessibility, and OS integration. The Tao/Wry shell uses WebKitGTK and WKWebView on Linux and macOS. The WebKit isolation probe tests separate persistent and Ephemeral contexts, popup inheritance, and restarts. The packaging directory contains installer definitions and installed-app smoke fixtures.

Regular profiles have separate storage. Each Ephemeral tab gets a temporary context. Login popups inherit the opener's context. Dual-View deliberately shares a profile session to compare layouts. Session restore records regular HTTP(S) tabs whose profiles still exist. Windows recognizes legacy RoleTab paths. Use a disposable copy for migrations and rollback rehearsals.

Treat site content as untrusted. Limit app actions to trusted browser UI and validate messages by source, view, profile, and navigation. Use OS-backed secret storage when available. [Architecture and local data](ARCHITECTURE.md)

Start changes on `release/browserin-*` branches based on the fork's synchronized `main`. Use the locked workspace, local fixtures, and installed packages for verification. Review CI on the final fork commit before opening a draft upstream PR. Record results against the tested OS, runtime, and commit. [Project rules](../AGENTS.md) | [Contribution guide](../CONTRIBUTING.md) | [Release guide](RELEASE.md)
