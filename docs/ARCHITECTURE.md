# Architecture and local data

The workspace contains `roletab_core` for profile metadata, history, bookmarks, workspaces, downloads, ad filtering, and reusable browser state. The Windows `browserin` crate owns Win32 windows, Direct2D chrome, WebView2 controllers, Windows shell registration, and OS integration.

Persistent tabs use the WebView environment for their role. Ephemeral tabs get their own data directory. Dual-View uses the same role session by design. New code must preserve that distinction through navigation, popup handling, workspace launch, and crash recovery.

Windows browsing data is under `%LOCALAPPDATA%\com.browserin.browser`. Preferences and profile metadata are under `%APPDATA%\com.browserin.browser`. Downloads normally use the user's Downloads directory and can be configured independently. The application recognizes the former `com.roletab.browser` data paths. Password vault keys use Windows DPAPI and are tied to the operating-system account.

The Gar07 preview uses `com.gar07.browserin.preview` under both base directories. When session restoration is enabled, `session.json` in the roaming app directory holds the ordered regular HTTP(S) tabs for open windows and their selected tabs.

Keep browser UI and untrusted web content separate. Native operations require explicit app-side authorization. Messages from web content must be scoped to the intended view, profile, and navigation and validated before they can affect app state. Prefer a local fixture to test changes crossing that boundary.
