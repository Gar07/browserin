//! Shortcut accelerator, omnibox suggestions, and popup-menu picks.
//!
//! Child of `app_window::events`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

impl BrowserWindow {
    pub(super) fn ev_menu(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::Accelerator { action } => self.handle_shortcut(&action),
            AppEvent::SuggestPicked { index } => {
                if let Some(item) = self.suggestions.get(index).cloned() {
                    if item.kind == "bookmark" {
                        self.open_bookmark_url_with_binding(
                            &item.url,
                            item.target_profile_id.as_deref(),
                            false,
                        );
                    } else {
                        self.navigate_active(&item.url);
                    }
                }
            }
            AppEvent::MenuPicked { id } => {
                self.popup.hide();
                let ctx = self.menu_ctx.take();
                match ctx {
                    Some(MenuContext::RolePicker(map)) => {
                        if id == "eph" {
                            self.open_tab("ephemeral".into(), true, None);
                        } else if id == "create" {
                            self.pending_modal = Some(PendingModal::CreateProfile);
                        } else if let Some((_, pid, eph)) = map.into_iter().find(|(k, _, _)| k == &id) {
                            self.open_tab(pid, eph, None);
                        }
                    }
                    Some(MenuContext::TabOverflow) => {
                        if let Some(tid) = id.strip_prefix("ovf:") {
                            self.activate_tab_by_id(tid);
                        }
                    }
                    Some(MenuContext::TabContext(tid)) => match id.as_str() {
                        "ctx:pin" => {
                            if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == tid) {
                                t.entry.is_pinned = !t.entry.is_pinned;
                            }
                            self.repaint();
                        }
                        "ctx:sleep" => self.sleep_tab(&tid),
                        "ctx:close" => self.close_tab_by_id(&tid),
                        "ctx:others" => {
                            let drop_ids: Vec<String> = self
                                .tabs
                                .iter()
                                .filter(|t| t.entry.id != tid && !t.entry.is_pinned)
                                .map(|t| t.entry.id.clone())
                                .collect();
                            for d in drop_ids {
                                self.close_tab_by_id(&d);
                            }
                        }
                        _ => {}
                    },
                    Some(MenuContext::ProfileActions(pid)) => match id.as_str() {
                        "pa:open" => self.open_tab(pid, false, None),
                        "pa:edit" => {
                            self.pending_modal = Some(PendingModal::EditProfile(pid));
                        }
                        "pa:dns" => {
                            self.pending_modal = Some(PendingModal::EditProfileDns {
                                profile_id: pid,
                                force_custom: false,
                            });
                        }
                        "pa:proxy" => {
                            self.pending_modal = Some(PendingModal::EditProfileProxy {
                                profile_id: pid,
                                force_mode: None,
                            });
                        }
                        "pa:default" => {
                            let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
                            let next = if def.as_deref() == Some(pid.as_str()) {
                                None
                            } else {
                                Some(pid)
                            };
                            let _ = set_default_profile_record(
                                &self.core.profiles_dir,
                                &self.core.profiles_store_path,
                                &self.core.profile_names_path,
                                next.as_deref(),
                            );
                            {
                                let mut prefs = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                                prefs.default_profile = next;
                                if let Err(persist_err) = save_preferences(&self.core.prefs_path, &prefs) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                            }
                            self.sync_drawer(false);
                            self.repaint();
                        }
                        "pa:export" => {
                            self.pending_modal = Some(PendingModal::ExportProfile(pid));
                        }
                        "pa:clear_cache" => {
                            self.pending_modal = Some(PendingModal::ClearProfileCache(pid));
                        }
                        "pa:clear" => {
                            self.pending_modal = Some(PendingModal::ClearProfileData(pid));
                        }
                        "pa:delete" => {
                            self.pending_modal = Some(PendingModal::DeleteProfile(pid));
                        }
                        _ => {}
                    },
                    Some(MenuContext::BookmarkActions(bm_id)) => {
                        if let Some(bm) = self.core.bookmarks.find_by_id(&bm_id) {
                            if id == "bm:new_tab" {
                                self.open_bookmark_url_with_binding(
                                    &bm.url,
                                    bm.target_profile_id.as_deref(),
                                    true,
                                );
                            } else if id == "bm:edit" {
                                self.open_bookmark_modal_for_entry(bm);
                            } else if id == "bm:delete" {
                                match self.core.bookmarks.remove_bookmark(&bm.id) {
                                    Ok(_) => {
                                        self.bookmark_notice = Some("Bookmark dihapus.".into());
                                    }
                                    Err(e) => {
                                        self.bookmark_notice = Some(format!(
                                            "Gagal menghapus bookmark: {e}"
                                        ));
                                    }
                                }
                                self.sync_drawer(false);
                                self.repaint();
                            } else if let Some(pid) = id.strip_prefix("bm:open_prof:") {
                                self.open_tab(pid.to_string(), false, Some(&bm.url));
                            }
                        }
                    }
                    Some(MenuContext::DownloadItemActions {
                        id: item_id,
                        is_torrent,
                    }) => match id.as_str() {
                        "dlm:open" => {
                            if is_torrent {
                                if let Some(tor) = self.torrents.iter().find(|t| t.id == item_id).cloned() {
                                    let p = resolve_torrent_open_path(&tor);
                                    self.open_local_path_in_tab_or_os(&p, true, false);
                                }
                            } else if let Some(dl) = self.downloads.iter().find(|d| d.id == item_id).cloned() {
                                self.open_local_path_in_tab_or_os(&PathBuf::from(dl.path), false, false);
                            }
                        }
                        "dlm:reveal" => {
                            if is_torrent {
                                if let Some(tor) = self.torrents.iter().find(|t| t.id == item_id) {
                                    let _ = roletab_core::downloads::reveal_in_explorer(&resolve_torrent_open_path(tor));
                                }
                            } else if let Some(dl) = self.downloads.iter().find(|d| d.id == item_id) {
                                let _ = roletab_core::downloads::reveal_in_explorer(&PathBuf::from(&dl.path));
                            }
                        }
                        "dlm:open_os" => {
                            if is_torrent {
                                if let Some(tor) = self.torrents.iter().find(|t| t.id == item_id).cloned() {
                                    let p = resolve_torrent_open_path(&tor);
                                    self.open_local_path_in_tab_or_os(&p, true, true);
                                }
                            } else if let Some(dl) = self.downloads.iter().find(|d| d.id == item_id).cloned() {
                                self.open_local_path_in_tab_or_os(&PathBuf::from(dl.path), false, true);
                            }
                        }
                        "dlm:pause" => {
                            if is_torrent {
                                self.handle_drawer_action(DrawerAction::TorrentPause(item_id));
                            } else {
                                self.handle_drawer_action(DrawerAction::DownloadPause(item_id));
                            }
                        }
                        "dlm:resume" => {
                            if is_torrent {
                                self.handle_drawer_action(DrawerAction::TorrentResume(item_id));
                            } else {
                                self.handle_drawer_action(DrawerAction::DownloadResume(item_id));
                            }
                        }
                        "dlm:cancel" => {
                            if !is_torrent {
                                self.handle_drawer_action(DrawerAction::DownloadCancel(item_id));
                            }
                        }
                        "dlm:remove_list" => {
                            if is_torrent {
                                self.handle_drawer_action(DrawerAction::TorrentRemove(item_id));
                            } else {
                                self.handle_drawer_action(DrawerAction::DownloadRemove(item_id));
                            }
                        }
                        "dlm:remove_disk" => {
                            if is_torrent {
                                if let Some(tor) = self.torrents.iter().find(|t| t.id == item_id) {
                                    self.pending_modal = Some(PendingModal::ConfirmDeleteDownloadFromDisk {
                                        id: item_id,
                                        is_torrent: true,
                                        name: tor.name.clone(),
                                        path: resolve_torrent_open_path(tor).display().to_string(),
                                    });
                                }
                            } else if let Some(dl) = self.downloads.iter().find(|d| d.id == item_id) {
                                self.pending_modal = Some(PendingModal::ConfirmDeleteDownloadFromDisk {
                                    id: item_id,
                                    is_torrent: false,
                                    name: dl.file_name.clone(),
                                    path: dl.path.clone(),
                                });
                            }
                        }
                        _ => {}
                    },
                    Some(MenuContext::PasswordPrompt(cap)) => {
                        match id.as_str() {
                            "pw:save" => {
                                match self.core.passwords.upsert_credential(
                                    &cap.profile_id,
                                    &cap.origin,
                                    &cap.username,
                                    &cap.password,
                                    unix_now_secs(),
                                ) {
                                    Ok(_) => {
                                        self.action_notice =
                                            Some("Kata sandi tersimpan di brankas.".into());
                                    }
                                    Err(e) => {
                                        eprintln!("ERROR menyimpan kredensial: {e}");
                                        self.action_notice = Some(format!(
                                            "Gagal menyimpan kata sandi: {e}"
                                        ));
                                    }
                                }
                                self.sync_drawer(false);
                            }
                            "pw:never" => {
                                if let Err(e) = self
                                    .core
                                    .passwords
                                    .mark_origin_never_save(&cap.profile_id, &cap.origin)
                                {
                                    eprintln!("ERROR menandai never-save: {e}");
                                    self.action_notice = Some(format!(
                                        "Gagal menandai origin never-save: {e}"
                                    ));
                                }
                                self.sync_drawer(false);
                            }
                            _ => {}
                        }
                    }
                    Some(MenuContext::DevToolsPicker(tid)) => {
                        let ctrls = self.controllers.borrow();
                        match id.as_str() {
                            "dt:desktop" => {
                                if let Some(c) = ctrls.get(&tid) {
                                    c.open_devtools();
                                }
                            }
                            "dt:mobile" => {
                                if let Some(mc) = ctrls.get(&mobile_ctrl_key(&tid)) {
                                    mc.open_devtools();
                                }
                            }
                            "dt:both" => {
                                if let Some(c) = ctrls.get(&tid) {
                                    c.open_devtools();
                                }
                                if let Some(mc) = ctrls.get(&mobile_ctrl_key(&tid)) {
                                    mc.open_devtools();
                                }
                            }
                            _ => {}
                        }
                    }
                    Some(MenuContext::DrawerDropdown(kind)) => {
                        self.handle_drawer_dropdown_pick(kind, &id);
                    }
                    Some(MenuContext::MobileSimDropdown(kind)) => {
                        self.handle_mobile_sim_dropdown_pick(kind, &id);
                    }
                    Some(MenuContext::AdblockQuick) | None => {}
                }
            }
            _ => {}
        }
    }
}
