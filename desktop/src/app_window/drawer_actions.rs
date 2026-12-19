use super::*;

impl BrowserWindow {
    pub(super) fn handle_drawer_action(&mut self, da: DrawerAction) {
        match da {
            DrawerAction::Close | DrawerAction::SelectMonitorTab(..) => self.da_g1(da),
            DrawerAction::BookmarkClearQuery | DrawerAction::BookmarkFilterSelect(..) | DrawerAction::BookmarkAddCurrent | DrawerAction::BookmarkImportHtml | DrawerAction::BookmarkExportHtml | DrawerAction::BookmarkOpen(..) | DrawerAction::BookmarkMenu(..) | DrawerAction::ClearHistory | DrawerAction::HistoryClearQuery | DrawerAction::HistoryOpen(..) | DrawerAction::HistoryDelete(..) => self.da_g2(da),
            DrawerAction::CreateProfile | DrawerAction::ImportProfile | DrawerAction::ProfileClearQuery | DrawerAction::ProfileMenu(..) | DrawerAction::ConfirmClearAllCache | DrawerAction::DownloadOpen(..) | DrawerAction::DownloadReveal(..) | DrawerAction::DownloadFilterSelect(..) | DrawerAction::DownloadClearQuery | DrawerAction::DownloadPromptUrl | DrawerAction::DownloadPromptTorrent | DrawerAction::DownloadConfirmClear | DrawerAction::DownloadPause(..) | DrawerAction::DownloadResume(..) | DrawerAction::DownloadCancel(..) | DrawerAction::DownloadItemMenu { .. } | DrawerAction::DownloadRemove(..) | DrawerAction::TorrentPause(..) | DrawerAction::TorrentResume(..) | DrawerAction::TorrentRemove(..) | DrawerAction::TorrentOpen(..) | DrawerAction::TorrentReveal(..) | DrawerAction::DownloadsPickFolder | DrawerAction::DownloadsResetFolder | DrawerAction::EditTorrentProxy => self.da_g3(da),
            DrawerAction::WorkspaceCreate | DrawerAction::WorkspaceLaunch(..) | DrawerAction::WorkspaceDelete(..) | DrawerAction::TabSleep(..) | DrawerAction::ProfileSetDnsPreset(..) | DrawerAction::ProfileEditDnsCustom(..) | DrawerAction::ProfileSetProxyDirect(..) | DrawerAction::ProfileEditProxy(..) | DrawerAction::PasswordAddOpen(..) | DrawerAction::PasswordFill(..) | DrawerAction::PasswordToggleReveal(..) | DrawerAction::PasswordCopy(..) | DrawerAction::PasswordDelete(..) | DrawerAction::PasswordVaultReset(..) | DrawerAction::PasswordResetNever(..) => self.da_g4(da),
            DrawerAction::ToggleSoundMuted | DrawerAction::SetSoundVolume(..) | DrawerAction::LockSetupOpen | DrawerAction::LockNow | DrawerAction::LockChangeOpen | DrawerAction::LockDisableOpen | DrawerAction::DefaultBrowserOpenSettings | DrawerAction::DefaultBrowserUnregister | DrawerAction::OpenDropdown(..) | DrawerAction::AdblockAddWhitelist | DrawerAction::AdblockRemoveWhitelist(..) | DrawerAction::SitePermissionRevoke(..) => self.da_g5(da),
            DrawerAction::DevClearQuery | DrawerAction::DevToggleTool(..) | DrawerAction::DevSelectConfigTab(..) | DrawerAction::DevSplitToggleSyncScroll | DrawerAction::DevSplitToggleSyncInput | DrawerAction::DevSplitToggleSyncClick | DrawerAction::DevSplitToggleMobileUa | DrawerAction::DevOpenDevTools | DrawerAction::CheckUpdate | DrawerAction::InstallUpdate => self.da_g6(da),
            DrawerAction::AiAskAboutActivePage | DrawerAction::AiImageFromActivePage | DrawerAction::SelectAiTab(..) | DrawerAction::AiSendCurrent | DrawerAction::AiStopCurrent | DrawerAction::AiOpenGeneratorTab | DrawerAction::AiOpenImageFile(..) => self.da_g7(da),
        }
    }

    pub(super) fn da_g1(&mut self, da: DrawerAction) {
        match da {
            DrawerAction::Close => {
                self.hide_revealed_password();
                self.drawer = None;
                self.drawer_win.hide();
                self.layout_children();
                self.repaint();
            }
            DrawerAction::SelectMonitorTab(sub) => {
                self.monitor_subtab = sub;
                self.hide_revealed_password();
                self.sync_drawer(true);
            }
            _ => {}
        }
    }

    pub(super) fn da_g2(&mut self, da: DrawerAction) {
        match da {
            DrawerAction::BookmarkClearQuery => {
                self.drawer_win.clear_edit();
                self.bookmark_query.clear();
                self.sync_drawer(false);
            }
            DrawerAction::BookmarkFilterSelect(f) => {
                self.bookmark_filter = f;
                self.sync_drawer(false);
            }
            DrawerAction::BookmarkAddCurrent => {
                self.prompt_bookmark_for_active_tab();
            }
            DrawerAction::BookmarkImportHtml => {
                self.pending_modal = Some(PendingModal::ImportBookmarksHtml);
            }
            DrawerAction::BookmarkExportHtml => {
                self.pending_modal = Some(PendingModal::ExportBookmarksHtml);
            }
            DrawerAction::BookmarkOpen(id) => {
                if let Some(bm) = self.core.bookmarks.find_by_id(&id) {
                    self.open_bookmark_url_with_binding(
                        &bm.url,
                        bm.target_profile_id.as_deref(),
                        false,
                    );
                }
            }
            DrawerAction::BookmarkMenu(_) => {}
            DrawerAction::ClearHistory => {
                if let Some(t) = self.active_tab() {
                    if !t.entry.is_ephemeral {
                        self.pending_modal = Some(PendingModal::ClearHistory {
                            profile_id: t.entry.profile_id.clone(),
                            profile_name: t.entry.profile_key.clone(),
                        });
                    }
                }
            }
            DrawerAction::HistoryClearQuery => {
                self.drawer_win.clear_edit();
                self.history_filter.clear();
                self.reload_history_rows();
                self.sync_drawer(false);
            }
            DrawerAction::HistoryOpen(url) => self.navigate_active(&url),
            DrawerAction::HistoryDelete(url) => {
                if let Some(t) = self.active_tab() {
                    self.core.history.delete(&t.entry.profile_id, &url, unix_now_ms());
                    self.reload_history_rows();
                    self.sync_drawer(false);
                }
            }
            _ => {}
        }
    }

    pub(super) fn da_g3(&mut self, da: DrawerAction) {
        match da {
            DrawerAction::CreateProfile => {
                self.pending_modal = Some(PendingModal::CreateProfile);
            }
            DrawerAction::ImportProfile => {
                self.pending_modal = Some(PendingModal::ImportProfile);
            }
            DrawerAction::ProfileClearQuery => {
                self.drawer_win.clear_edit();
                self.profile_query.clear();
                self.sync_drawer(false);
            }
            DrawerAction::ProfileMenu(_) => {}
            DrawerAction::ConfirmClearAllCache => {
                self.pending_modal = Some(PendingModal::ClearAllCache);
            }
            DrawerAction::DownloadOpen(path) => {
                self.open_local_path_in_tab_or_os(&PathBuf::from(path), false, false);
            }
            DrawerAction::DownloadReveal(path) => {
                let _ = roletab_core::downloads::reveal_in_explorer(&PathBuf::from(path));
            }
            DrawerAction::DownloadFilterSelect(f) => {
                self.download_filter = f;
                self.sync_drawer(false);
            }
            DrawerAction::DownloadClearQuery => {
                self.drawer_win.clear_edit();
                self.download_query.clear();
                self.sync_drawer(false);
            }
            DrawerAction::DownloadPromptUrl => {
                self.pending_modal = Some(PendingModal::DownloadUrl {
                    init_url: String::new(),
                    error: None,
                });
            }
            DrawerAction::DownloadPromptTorrent => {
                self.pending_modal = Some(PendingModal::AddTorrent {
                    init_input: String::new(),
                    error: None,
                });
            }
            DrawerAction::DownloadConfirmClear => {
                self.pending_modal = Some(PendingModal::ClearDownloads);
            }
            DrawerAction::DownloadPause(id) => {
                if let Some(entry) = self.downloads.iter().find(|d| d.id == id).cloned() {
                    if entry.engine == DownloadEngineKind::WebView {
                        self.env_cache.pause_webview_download(&id);
                        self.core.downloads.mark_webview_status(&id, DownloadStatus::Paused, None);
                    } else if !self.core.downloads.pause_segmented(&id) {
                        self.action_notice =
                            Some("Gagal menjeda unduhan: tugas tidak ditemukan.".into());
                    }
                    self.downloads = self.core.downloads.list();
                    self.sync_drawer(false);
                    self.repaint();
                }
            }
            DrawerAction::DownloadResume(id) => {
                if let Some(entry) = self.downloads.iter().find(|d| d.id == id).cloned() {
                    if entry.engine == DownloadEngineKind::WebView {
                        if entry.status == DownloadStatus::Paused && self.env_cache.resume_webview_download(&id) {
                            self.core.downloads.mark_webview_status(&id, DownloadStatus::InProgress, None);
                        } else {
                            self.restart_download_entry(entry, true);
                        }
                    } else {
                        let threads = self.configured_download_threads();
                        let proxy = self.profile_proxy_url_string(&entry.profile_id, entry.is_ephemeral);
                        if self.core.downloads.resume_segmented(
                            &id,
                            threads,
                            None,
                            None,
                            proxy,
                            self.download_notifier(),
                        ).is_err() {
                            self.restart_download_entry(entry, true);
                        }
                    }
                    self.downloads = self.core.downloads.list();
                    self.sync_drawer(false);
                    self.repaint();
                }
            }
            DrawerAction::DownloadCancel(id) => {
                if let Some(entry) = self.downloads.iter().find(|d| d.id == id).cloned() {
                    if entry.engine == DownloadEngineKind::WebView {
                        self.env_cache.cancel_webview_download(&id);
                        self.core.downloads.mark_webview_status(&id, DownloadStatus::Cancelled, None);
                    } else {
                        self.core.downloads.cancel_segmented(&id);
                    }
                    self.downloads = self.core.downloads.list();
                    self.sync_drawer(false);
                    self.repaint();
                }
            }
            DrawerAction::DownloadItemMenu { .. } => {}
            DrawerAction::DownloadRemove(id) => {
                if let Some(entry) = self.downloads.iter().find(|d| d.id == id) {
                    if entry.engine == DownloadEngineKind::WebView
                        && matches!(entry.status, DownloadStatus::InProgress | DownloadStatus::Paused)
                    {
                        self.env_cache.cancel_webview_download(&id);
                    }
                }
                self.core.downloads.remove_entry_with_disk(&id, false);
                self.downloads = self.core.downloads.list();
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::TorrentPause(id) => {
                self.core.torrents.pause_task(&id);
                self.torrents = self.core.torrents.snapshot_tasks();
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::TorrentResume(id) => {
                if let Err(e) = self.core.torrents.resume_task(&id) {
                    self.action_notice = Some(format!("Gagal melanjutkan torrent: {e}"));
                }
                self.torrents = self.core.torrents.snapshot_tasks();
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::TorrentRemove(id) => {
                self.core.torrents.remove_task(&id, false);
                self.torrents = self.core.torrents.snapshot_tasks();
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::TorrentOpen(path) => {
                self.open_local_path_in_tab_or_os(&PathBuf::from(path), true, false);
            }
            DrawerAction::TorrentReveal(path) => {
                let _ = roletab_core::downloads::reveal_in_explorer(&PathBuf::from(path));
            }
            DrawerAction::DownloadsPickFolder => {
                self.pending_modal = Some(PendingModal::PickDownloadsDir);
            }
            DrawerAction::DownloadsResetFolder => {
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.downloads_dir = None;
                    p.group_downloads_by_profile = false;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_drawer(false);
            }
            DrawerAction::EditTorrentProxy => {
                self.pending_modal = Some(PendingModal::EditTorrentProxy);
            }
            _ => {}
        }
    }
}
