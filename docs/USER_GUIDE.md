# Using Browserin

## Installation and profiles

Download a Windows x64 installer or portable archive from the appropriate repository's releases page. The upstream installer runs per user. The portable executable still needs WebView2 Runtime and uses the app's normal Windows data directories.

On Ubuntu 24.04 x64, install the downloaded package with `sudo apt install ./Browserin-linux-x64.deb`. On Apple Silicon, open the disk image and copy Browserin into Applications. Check the release notes for signature and verification details. [Supported features by platform](PLATFORMS.md)

Open the Profiles panel and create a role. Keep a separate role profile for each account whose cookies and site storage need isolation. Tabs opened within the same role can share that role's session. An Ephemeral tab is useful for a temporary login. Its site data is kept separately and cleaned up after use. Downloaded files have their own lifecycle and can remain after the tab closes.

## Everyday browsing

Use the omnibox for URLs, searches, and locally generated bookmark and history suggestions. Use `Ctrl+D` to add a bookmark and `Ctrl+Shift+B` to open the bookmarks panel. A workspace saves a collection of role and URL pairs for repeated use. Set the target role explicitly when opening links from another application.

Use `Ctrl+Shift+A` to search the current window's tabs by title, address, or profile. Use `Ctrl+Shift+T` to reopen a regular web tab with its original profile. In **Settings → Appearance & tabs**, choose Google, DuckDuckGo, or Brave Search. The search provider receives a query when you submit it.

Enable **Restore session** in the same section to save regular web tabs and their order on this device. Browserin restores the active tab first and opens background pages as you select them. Ephemeral and local-file tabs stay outside the saved session. Turning the setting off removes the local session file. Treat that file like browsing history when backing up your data.

Use the per-site shield to inspect or change ad blocking for the current site. Use the Downloads panel to monitor transfers and open completed files. Cache clearing targets browser cache files. Use profile removal only when you intend to remove that role's local data.

The torrent client has its own SOCKS5 setting. With that proxy enabled, use a magnet or local torrent file with HTTP(S)-only trackers. Browserin uses the proxy to resolve tracker hostnames and turns off direct peer discovery. BitTorrent still shares torrent and peer information with its configured trackers and peers.

## Developer tools

Enable Developer mode in Settings. Dual-View shows the same session in two viewports. Enable synchronization only while testing a page where repeating interaction is appropriate. Mobile Sim previews a site with a device viewport and simulated inputs. Confirm behavior on a physical device before relying on a simulation for release QA.

Press `F12` for WebView2 DevTools, including Elements, Console, Network, Sources, Application, and Performance. In Dual-View, choose the pane to inspect. For a quick timing check, open **Developer Toolbox → Web Diagnostics** or press `Ctrl+Shift+Y` after loading an HTTP(S) page. Read DNS, TCP, TLS, request-to-first-byte, transfer, first contentful paint, DOMContentLoaded, and load timings. TTFB includes transport and server processing. Resource entries are the browser's retained sample. A dash indicates an unavailable phase, which can occur with caches, service workers, or reused connections. Browserin displays the sample in memory and sends no measurement requests.

In the same dialog, apply **4G**, **3G**, or **Offline** to the primary WebView in the active tab. Reload and reopen the dialog to measure that navigation. Use F12 to inspect or bypass cache and to see individual requests. Cache and service workers can still serve responses in Offline mode. Select **Normal** to remove simulation or return to Casual mode to reset Browserin's simulations across windows. The companion Dual-View pane, native downloads, and other tabs keep their own network conditions.

On Linux and macOS, open the library menu to launch Web Inspector or switch to a 390 px viewport. Select a profile next to the new-tab button to open a separate browsing session. The library shows the selected profile's history and shared bookmarks. Ephemeral tabs leave no Browserin history or saved session.

In **Settings → Ad Blocker**, Aggressive protection adds offline third-party tracker rules from EasyPrivacy and its compatibility exceptions. Switch to Standard or use the site shield if a site's features need the blocked resource. Localhost and site exceptions retain their existing bypass.

## Backup and recovery

Close Browserin and back up the local and roaming app directories before testing an upgrade. A profile archive may include sensitive site state. Store it privately. Cookies and password vault data can be tied to the original device and Windows account. Use a separate test profile when rehearsing a restore.
