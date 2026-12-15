# Browserin project guide

[Bahasa Indonesia](../PROJECTS.md) | [User guide](USER_GUIDE.md) | [Platform matrix](PLATFORMS.md) | [Owner roadmap](ROADMAP.en.md)

Browserin is a cross-platform desktop browser for signing into the same site with multiple accounts simultaneously, comparing user roles, and testing web responsiveness and network behavior. Casual mode prioritizes clean daily browsing, while Developer mode unlocks the unified **Developer Toolbox** (**Dual-View**, **Mobile Sim**, **Web Diagnostics**, and **DevTools**) with full feature parity across Windows, Linux, and macOS.

`roletab_core` owns shared preferences, profiles, atomic storage, sessions, bookmarks, history, workspaces, downloads, torrent tasks, security lock, ad filtering, and QA payload builders. `ports/desktop-cef` owns the unified multi-OS shell, per-profile browser contexts, Chrome-style tab strip, floating sidebars, `v1.1.x` migration, and installers/packages. Legacy `desktop/` and `ports/desktop/` remain preserved for `v1.1.x` compatibility until final `v2.0.0` cutover.

Regular profiles keep separate disk storage. Each Ephemeral tab receives an isolated temporary context. Login popups inherit the opener's role context. Dual-View deliberately shares a profile session to compare desktop and mobile views side by side. Upgrades from `v1.1.x` (`com.browserin.browser`) migrate data non-destructively while keeping `backups/v1-pre-cef` and preserving original data for rollback.

Treat web content as untrusted. Keep internal `browserin://shell/` views separate from site tabs and validate any cross-boundary events by origin, profile, and active navigation. [Architecture and local data](ARCHITECTURE.md)

Start changes on topic branches based on `main`. Add unit tests (`#[cfg(test)]`) for business logic, state transitions, parsers, and bug fixes, and verify CI before merging or releasing. [Contribution guide](../CONTRIBUTING.md) | [Release guide](RELEASE.md)
