# Using Browserin

## Installation and profiles

Download a Windows x64 installer or portable archive from the appropriate repository's releases page. The upstream installer runs per user. The portable executable still needs WebView2 Runtime and uses the app's normal Windows data directories.

Open the Profiles panel and create a role. Keep a separate role profile for each account whose cookies and site storage need isolation. Tabs opened within the same role can share that role's session. An Ephemeral tab is useful for a temporary login. Its site data is kept separately and cleaned up after use. Downloaded files have their own lifecycle and can remain after the tab closes.

## Everyday browsing

Use the omnibox for URLs, searches, and locally generated bookmark and history suggestions. Use `Ctrl+D` to add a bookmark and `Ctrl+Shift+B` to open the bookmarks panel. A workspace saves a collection of role and URL pairs for repeated use. Set the target role explicitly when opening links from another application.

Use `Ctrl+Shift+A` to search the current window's tabs by title, address, or profile. Use `Ctrl+Shift+T` to reopen a regular web tab with its original profile. In **Settings → Appearance & tabs**, choose Google, DuckDuckGo, or Brave Search. The search provider receives a query when you submit it.

Enable **Restore session** in the same section to save regular web tabs and their order on this device. Browserin restores the active tab first and opens background pages as you select them. Ephemeral and local-file tabs stay outside the saved session. Turning the setting off removes the local session file. Treat that file like browsing history when backing up your data.

Use the per-site shield to inspect or change ad blocking for the current site. Use the Downloads panel to monitor transfers and open completed files. Cache clearing targets browser cache files. Use profile removal only when you intend to remove that role's local data.

## Developer tools

Enable Developer mode in Settings. Dual-View shows the same session in two viewports. Enable synchronization only while testing a page where repeating interaction is appropriate. Mobile Sim previews a site with a device viewport and simulated inputs. Confirm behavior on a physical device before relying on a simulation for release QA.

## Backup and recovery

Close Browserin and back up the local and roaming app directories before testing an upgrade. A profile archive may include sensitive site state. Store it privately. Cookies and password vault data can be tied to the original device and Windows account. Use a separate test profile when rehearsing a restore.
