use super::*;

impl BrowserWindow {
    pub(super) fn show_bookmark_actions_menu(&mut self, bm_id: String, screen_x: i32, screen_y: i32) {
        if self.popup.is_visible()
            && matches!(&self.menu_ctx, Some(MenuContext::BookmarkActions(cur)) if cur == &bm_id)
        {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
        let profiles = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def.as_deref(),
        );
        let mut rows = vec![
            MenuRow {
                id: "bm:new_tab".into(),
                label: "Buka Tab Baru".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "bm:edit".into(),
                label: "Edit Bookmark".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "sep".into(),
                label: String::new(),
                badge_color: None,
                is_separator: true,
            },
        ];
        for p in profiles.into_iter().take(6) {
            rows.push(MenuRow {
                id: format!("bm:open_prof:{}", p.id),
                label: format!("Buka: {}", p.name),
                badge_color: Some(p.color),
                is_separator: false,
            });
        }
        rows.push(MenuRow {
            id: "sep2".into(),
            label: String::new(),
            badge_color: None,
            is_separator: true,
        });
        rows.push(MenuRow {
            id: "bm:delete".into(),
            label: "Hapus Bookmark".into(),
            badge_color: None,
            is_separator: false,
        });
        self.menu_ctx = Some(MenuContext::BookmarkActions(bm_id));
        self.popup.show_menu(screen_x, screen_y, 196.0, rows);
    }

    pub(super) fn show_download_item_actions_menu(
        &mut self,
        item_id: String,
        is_torrent: bool,
        screen_x: i32,
        screen_y: i32,
    ) {
        if self.popup.is_visible()
            && matches!(
                &self.menu_ctx,
                Some(MenuContext::DownloadItemActions { id, is_torrent: cur_tor })
                if id == &item_id && *cur_tor == is_torrent
            )
        {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let mut rows: Vec<MenuRow> = Vec::new();
        let row = |id: &str, label: &str| MenuRow {
            id: id.to_string(),
            label: label.to_string(),
            badge_color: None,
            is_separator: false,
        };
        let sep = || MenuRow {
            id: "sep".into(),
            label: String::new(),
            badge_color: None,
            is_separator: true,
        };
        if is_torrent {
            let Some(tor) = self.torrents.iter().find(|t| t.id == item_id) else {
                return;
            };
            match tor.state {
                TorrentState::Initializing | TorrentState::Downloading | TorrentState::Seeding => {
                    rows.push(row("dlm:pause", "Jeda"));
                }
                TorrentState::Paused | TorrentState::Error => {
                    rows.push(row("dlm:resume", "Lanjut"));
                }
                TorrentState::Completed => {
                    rows.push(row("dlm:open", "Buka File"));
                    rows.push(row("dlm:reveal", "Buka Folder"));
                    let p = resolve_torrent_open_path(tor);
                    if !resolve_torrent_media_targets(&p).is_empty() {
                        rows.push(row("dlm:open_os", "Buka Aplikasi OS"));
                    }
                }
            }
        } else {
            let Some(dl) = self.downloads.iter().find(|d| d.id == item_id) else {
                return;
            };
            match dl.status {
                DownloadStatus::InProgress => {
                    rows.push(row("dlm:pause", "Jeda"));
                    rows.push(row("dlm:cancel", "Batal"));
                }
                DownloadStatus::Paused => {
                    rows.push(row("dlm:resume", "Lanjut"));
                    rows.push(row("dlm:cancel", "Batal"));
                }
                DownloadStatus::Failed | DownloadStatus::Cancelled => {
                    rows.push(row("dlm:resume", "Lanjut"));
                }
                DownloadStatus::Completed => {
                    rows.push(row("dlm:open", "Buka File"));
                    rows.push(row("dlm:reveal", "Buka Folder"));
                    if classify_local_media_file(std::path::Path::new(&dl.path))
                        .is_some_and(LocalMediaKind::is_rich_media)
                    {
                        rows.push(row("dlm:open_os", "Buka Aplikasi OS"));
                    }
                }
            }
        }
        rows.push(sep());
        rows.push(row("dlm:remove_list", "Hapus Riwayat"));
        rows.push(row("dlm:remove_disk", "Hapus dari Disk"));
        self.menu_ctx = Some(MenuContext::DownloadItemActions {
            id: item_id,
            is_torrent,
        });
        self.popup.show_menu(screen_x, screen_y, 190.0, rows);
    }

    pub(super) fn open_bookmark_url_with_binding(
        &mut self,
        url: &str,
        target_profile_id: Option<&str>,
        force_new_tab: bool,
    ) {
        let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
        let profiles = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def.as_deref(),
        );
        let avail_ids: Vec<String> = profiles.into_iter().map(|p| p.id).collect();
        let (active_pid, active_eph) = self
            .active_tab()
            .map(|t| (Some(t.entry.profile_id.clone()), t.entry.is_ephemeral))
            .unwrap_or((None, true));
        let (resolved_opt, needs_target_prof) = resolve_bookmark_open_profile(
            target_profile_id,
            &avail_ids,
            active_pid.as_deref(),
            active_eph,
        );
        if needs_target_prof {
            if let Some(pid) = resolved_opt {
                self.open_tab(pid, false, Some(url));
                return;
            }
        }
        if force_new_tab {
            let (pid, eph) = self
                .active_tab()
                .map(|t| (t.entry.profile_id.clone(), t.entry.is_ephemeral))
                .unwrap_or_else(|| {
                    def.filter(|d| avail_ids.iter().any(|p| p == d))
                        .or_else(|| avail_ids.into_iter().next())
                        .map(|id| (id, false))
                        .unwrap_or_else(|| ("ephemeral".to_string(), true))
                });
            self.open_tab(pid, eph, Some(url));
        } else {
            self.navigate_active(url);
        }
    }

    pub(super) fn prompt_bookmark_for_active_tab(&mut self) {
        let Some(t) = self.active_tab().cloned() else {
            return;
        };
        let Ok(clean_url) = normalize_bookmark_url(&t.entry.url) else {
            self.bookmark_notice = Some("Buka halaman web terlebih dahulu.".into());
            if self.drawer == Some(DrawerTab::Bookmarks) {
                self.sync_drawer(false);
            }
            return;
        };
        if let Some(existing) = self.core.bookmarks.find_by_url(&clean_url) {
            self.open_bookmark_modal_for_entry(existing);
        } else {
            let title = if t.entry.title.trim().is_empty() {
                clean_url.clone()
            } else {
                t.entry.title
            };
            self.pending_modal = Some(PendingModal::BookmarkUpsert {
                edit_id: None,
                title,
                url: clean_url,
                folder: DEFAULT_BOOKMARK_FOLDER.into(),
                target_profile_id: (!t.entry.is_ephemeral).then_some(t.entry.profile_id),
                profile_only: false,
                favicon_url: t.entry.favicon_url,
            });
        }
    }

    pub(super) fn open_bookmark_modal_for_entry(&mut self, bm: BookmarkEntry) {
        self.pending_modal = Some(PendingModal::BookmarkUpsert {
            edit_id: Some(bm.id),
            title: bm.title,
            url: bm.url,
            folder: bm.folder,
            target_profile_id: bm.target_profile_id,
            profile_only: bm.profile_only,
            favicon_url: bm.favicon_url,
        });
    }
}
