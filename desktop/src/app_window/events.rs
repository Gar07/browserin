//! Extracted from `app_window` (audit item 18); behavior unchanged.

use super::*;

mod ai;
mod downloads;
mod drawer_ev;
mod menu;
mod misc;
mod nav;
mod tabs;

impl BrowserWindow {
    pub(super) fn drain_events(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                AppEvent::WebViewCreated { .. }
                | AppEvent::WebViewInitFailed { .. }
                | AppEvent::NavStarting { .. }
                | AppEvent::SourceChanged { .. }
                | AppEvent::HistoryChanged { .. }
                | AppEvent::NavCompleted { .. }
                | AppEvent::TitleChanged { .. }
                | AppEvent::FaviconBytes { .. }
                | AppEvent::AudioChanged { .. }
                | AppEvent::ProcessFailed { .. }
                | AppEvent::EnvProcessExited { .. }
                | AppEvent::DiskCacheCleared { .. }
                => self.ev_nav(ev),
                AppEvent::AiTextState { .. }
                | AppEvent::AiImageState { .. }
                | AppEvent::AiImageDone { .. }
                => self.ev_ai(ev),
                AppEvent::NewTabRequested { .. }
                | AppEvent::OpenLinkInProfile { .. }
                | AppEvent::ExternalLaunchTarget(_)
                => self.ev_tabs(ev),
                AppEvent::DownloadProgress { .. }
                | AppEvent::DownloadFinished { .. }
                | AppEvent::DownloadListChanged
                => self.ev_downloads(ev),
                AppEvent::Accelerator { .. }
                | AppEvent::SuggestPicked { .. }
                | AppEvent::MenuPicked { .. }
                => self.ev_menu(ev),
                AppEvent::PopupDismissed
                | AppEvent::DrawerAction { .. }
                | AppEvent::DrawerTooltipChanged { .. }
                | AppEvent::DrawerHistoryQuery(_)
                | AppEvent::DrawerBookmarkQuery(_)
                | AppEvent::DrawerProfileQuery(_)
                | AppEvent::DrawerDownloadQuery(_)
                | AppEvent::DrawerDevToolsQuery(_)
                | AppEvent::AdblockStatsChanged { .. }
                | AppEvent::AdblockQuickAction(_)
                => self.ev_drawer(ev),
                AppEvent::TorrentMagnetRequested { .. }
                | AppEvent::ExternalSchemeRequested { .. }
                | AppEvent::UpdateChecked(_)
                | AppEvent::UpdateDownloadProgress { .. }
                | AppEvent::UpdateReadyToInstall(_)
                | AppEvent::UpdateError(_)
                | AppEvent::ScrollSynced { .. }
                | AppEvent::FullScreenChanged { .. }
                => self.ev_misc(ev),
            }
        }
    }
}
