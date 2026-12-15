# Architecture and local data

The repository shares `roletab_core` (`core/`) for profile metadata, history, bookmarks, workspaces, downloads, torrent tasks, ad filtering, security lock, and browser state. The unified `ports/desktop-cef` shell owns cross-OS desktop windows, interface rendering (`browserin://shell/`), per-profile browser contexts, developer QA tooling, and platform packaging across Windows, Linux, and macOS.

Persistent role tabs use an isolated `profiles/<profile_id>` context directory for their role. Ephemeral tabs run in an in-memory temporary context cleared automatically when closed. Dual-View intentionally shares the active tab's role session so Desktop and Mobile layouts can be tested against the same signed-in session. Login popups inherit the opener's role context to prevent cross-profile session leakage.

Unified data roots use `com.browserin.browser.cef-preview` under `%LOCALAPPDATA%` on Windows, `$XDG_DATA_HOME` (`~/.local/share`) on Linux, and `~/Library/Application Support` on macOS. On first launch, Browserin checks for legacy `v1.1.x` (`com.browserin.browser` / `com.roletab.browser`) profile, bookmark, history, download, preference, and credential directories, performs a non-destructive copy while keeping `backups/v1-pre-cef` and leaving the original `v1.1.x` directory untouched for safe rollback.

When opt-in session restoration is enabled, `session.json` stores regular HTTP(S) tabs whose profiles still exist. Saved credential storage is tied to the local user account and protected by the operating system.

Browser shell UI (`browserin://shell/`) and untrusted web content remain strictly separated. Web pages never receive privileged shell bridges, and allowed QA/autofill hooks validate message origin, profile, and active navigation state.
