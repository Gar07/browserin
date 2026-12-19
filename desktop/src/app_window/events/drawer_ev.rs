//! Drawer action/query events and adblock quick actions.
//!
//! Child of `app_window::events`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

impl BrowserWindow {
    pub(super) fn ev_drawer(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::PopupDismissed => {
                self.popup.hide();
                self.menu_ctx = None;
            }
            AppEvent::DrawerAction { action, anchor_x, anchor_y } => {
                match action {
                    DrawerAction::ProfileMenu(pid) => {
                        self.show_profile_actions_menu(pid, anchor_x, anchor_y);
                    }
                    DrawerAction::BookmarkMenu(bm_id) => {
                        self.show_bookmark_actions_menu(bm_id, anchor_x, anchor_y);
                    }
                    DrawerAction::DownloadItemMenu { id, is_torrent } => {
                        self.show_download_item_actions_menu(id, is_torrent, anchor_x, anchor_y);
                    }
                    DrawerAction::OpenDropdown(kind) => {
                        self.show_drawer_dropdown_menu(kind, anchor_x, anchor_y);
                    }
                    other => {
                        self.popup.hide();
                        self.menu_ctx = None;
                        self.handle_drawer_action(other);
                    }
                }
            }
            AppEvent::DrawerTooltipChanged { tooltip } => {
                self.handle_drawer_tooltip_changed(tooltip);
            }
            AppEvent::DrawerHistoryQuery(q) => {
                self.history_filter = q;
                self.reload_history_rows();
                self.sync_drawer(false);
            }
            AppEvent::DrawerBookmarkQuery(q) => {
                self.bookmark_query = q;
                self.sync_drawer(false);
            }
            AppEvent::DrawerProfileQuery(q) => {
                self.profile_query = q;
                self.sync_drawer(false);
            }
            AppEvent::DrawerDownloadQuery(q) => {
                self.download_query = q;
                self.sync_drawer(false);
            }
            AppEvent::DrawerDevToolsQuery(q) => {
                self.dev_query = q;
                self.sync_drawer(false);
            }
            AppEvent::AdblockStatsChanged { tab_id, blocked_count } => {
                let mut vis_changed = false;
                if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == tab_id) {
                    vis_changed = (t.adblock_blocked == 0) != (blocked_count == 0);
                    t.adblock_blocked = blocked_count;
                }
                if self.active_tab_id.as_deref() == Some(tab_id.as_str()) {
                    if vis_changed {
                        self.layout_children();
                    }
                    self.repaint();
                }
            }
            AppEvent::AdblockQuickAction(cmd) => {
                self.popup.hide();
                self.menu_ctx = None;
                if let Some(idx) = cmd.strip_prefix("ab:open_popup:").and_then(|s| s.parse::<usize>().ok()) {
                    if let Some(t) = self.active_tab().cloned() {
                        let popups = self.core.adblock.recent_blocked_popups(&t.entry.id);
                        if let Some(target_url) = popups.get(idx).cloned() {
                            self.core.adblock.remove_blocked_popup(&t.entry.id, &target_url);
                            let key = if t.entry.is_ephemeral {
                                "ephemeral".to_string()
                            } else {
                                t.entry.profile_id.clone()
                            };
                            self.open_tab(key, t.entry.is_ephemeral, Some(&target_url));
                        }
                    }
                } else {
                    match cmd.as_str() {
                        "ab:site" => {
                            if let Some(url) = self.active_tab().map(|t| t.entry.url.clone()) {
                                let changed = {
                                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                                    let res = toggle_site_whitelist(&mut p.adblock.whitelist, &url);
                                    if res.is_ok() {
                                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                                    }
                                    res.is_ok()
                                };
                                if changed {
                                    self.sync_all_adblock_shields();
                                    self.layout_children();
                                    self.reload_active_if_web();
                                    self.sync_drawer(false);
                                    self.repaint();
                                }
                            }
                        }
                        "ab:global" => {
                            {
                                let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                                p.adblock.enabled = !p.adblock.enabled;
                                if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                            }
                            self.sync_all_adblock_shields();
                            self.layout_children();
                            self.reload_active_if_web();
                            self.sync_drawer(false);
                            self.repaint();
                        }
                        "ab:manage" => {
                            self.monitor_subtab = MonitorSubTab::Settings;
                            self.drawer = Some(DrawerTab::Monitor);
                            self.layout_children();
                            self.sync_drawer(false);
                            self.repaint();
                        }
                        _ => {}
                    }
                }
            }
            AppEvent::ManualDownloadReady {
                tab_id,
                profile_id,
                profile_name,
                profile_color,
                is_ephemeral,
                url,
                target_dir,
                file_name_override,
                threads,
                cookie_header,
                user_agent,
                proxy_url,
            } => {
                let _dl_id = self.core.downloads.start_segmented_download(
                    SegmentedDownloadRequest {
                        dl_id: None,
                        tab_id,
                        profile_id,
                        profile_name,
                        profile_color,
                        is_ephemeral,
                        url,
                        target_dir,
                        file_name_override,
                        total_bytes: None,
                        supports_range: false,
                        threads,
                        cookie_header,
                        user_agent,
                        proxy_url,
                        probe_before_start: true,
                    },
                    self.download_notifier(),
                );
                self.downloads = self.core.downloads.list();
                self.sync_drawer(false);
                self.repaint();
            }
            _ => {}
        }
    }
}
