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

Press `F12` for DevTools and choose a pane in Dual-View. Press `Ctrl+Shift+Y` for Web Diagnostics in Tool Configuration. Multiple active tools appear as configuration tabs. Choose **Measure Again** to sample DNS, TCP, TLS, TTFB, transfer, first contentful paint, DOMContentLoaded, and load timing from the current HTTP(S) document. A dash indicates unavailable timing. The sample stays in memory.

Choose **Offline** to test a disconnected network while site caches and service workers can still serve responses. **Strict Offline** also bypasses HTTP cache and service workers for the selected WebView without clearing site data. In Dual-View, choose Desktop, Mobile, or Both. Wait for the preset to apply before reloading and choose Normal to reset.

Native downloads and other tabs keep their own network conditions. Returning to Casual mode resets Browserin's simulations across windows.

On Linux and macOS, Tool Configuration in the library offers Web Inspector, **Measure Again**, and a **Viewport width** dropdown. Choose a device width or **Window width**, then close the library to see the site. The selection follows the current tab until it closes. The viewport fits within the available window width. Select a profile next to the new-tab button for a separate browsing session. The library shows the selected profile's history and shared bookmarks. Ephemeral tabs leave no Browserin history or saved session.

Enable **Dual-View** there to compare Desktop and Mobile panes with the same site session. The address bar and navigation buttons operate on both panes. Links and forms operate within the selected page. Choose **Desktop Inspector** or **Mobile Inspector** to inspect each view. Choose Desktop or Mobile in **Measurement pane**, then select **Measure Again**. Each pane retains its own sample until its next navigation.

Turn on **iPhone User Agent** and reload to test how a site responds to that user agent in the Mobile pane. Turn it off and reload to restore the WebKit default. The Mobile pane still runs on the system WebKit engine, with its existing device and input capabilities.

In the library, use **Save Workspace** to keep a group of open HTTP(S) tabs and their profiles. **Include Ephemeral addresses** saves the addresses of temporary tabs for a fresh Ephemeral session the next time you open the workspace. Browserin loads the selected tab first and loads the other tabs when you switch to them.

In **Settings → Ad Blocker**, Aggressive protection adds offline third-party tracker rules from EasyPrivacy and its compatibility exceptions. Switch to Standard or use the site shield if a site's features need the blocked resource. Localhost and site exceptions retain their existing bypass.

In the rc.5 preview for Linux and macOS, open the address bar shield to see filter status and settings. **Exclude Site** pauses the bundled third-party domain filter for that domain and its subdomains. Open the domain where you added the exception, select **Enable Filter**, and reload to restore protection. Local development hosts are excluded automatically.

## Password vault

In Linux and macOS development builds, select a regular tab and open the vault in **Settings and library**. Enter an HTTPS origin or a local development address, then save the account. **Fill Password** is available on a matching site and leaves form submission to you. Ephemeral tabs lack access to saved passwords.

macOS uses Keychain. Ubuntu requires `libsecret-tools` and an available Secret Service such as GNOME Keyring. If Browserin reports that secure storage or the vault key is unavailable, unlock the OS store and reopen the vault. Back up the OS credential store as well as the Browserin data before moving either to another account or computer.

## Backup and recovery

Close Browserin and back up the local and roaming app directories before testing an upgrade. A profile archive may include sensitive site state. Store it privately. Cookies and password vault data can be tied to the original device and Windows account. Use a separate test profile when rehearsing a restore.
