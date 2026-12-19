//! Download progress/finished/list events.
//!
//! Child of `app_window::events`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

impl BrowserWindow {
    pub(super) fn ev_downloads(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::DownloadProgress { dl_id, received, total } => {
                self.core.downloads.update_webview_progress(&dl_id, received, total);
                self.downloads = self.core.downloads.list();
                if self.drawer == Some(DrawerTab::Downloads) {
                    self.sync_drawer(false);
                }
            }
            AppEvent::DownloadFinished { dl_id, status, error } => {
                self.core.downloads.mark_webview_status(&dl_id, status, error);
                self.downloads = self.core.downloads.list();
                self.sync_drawer(false);
                self.repaint();
            }
            AppEvent::DownloadListChanged => {
                self.downloads = self.core.downloads.list();
                self.torrents = self.core.torrents.snapshot_tasks();
                if self.drawer == Some(DrawerTab::Downloads) {
                    self.sync_drawer(false);
                }
                self.repaint();
            }
            _ => {}
        }
    }
}
