//! Torrent magnet, external scheme, update, sync-scroll, and fullscreen events.
//!
//! Child of `app_window::events`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

impl BrowserWindow {
    pub(super) fn ev_misc(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::TorrentMagnetRequested { tab_id, uri } => {
                let (_, pid, pname, pcol, eph, px, dir, _) =
                    self.resolve_download_target_context(Some(&tab_id));
                self.pending_modal = Some(PendingModal::ConfirmTorrentMagnet {
                    uri,
                    profile_id: pid,
                    profile_name: pname,
                    profile_color: pcol,
                    is_ephemeral: eph,
                    save_dir: dir,
                    proxy_url: px,
                });
            }
            AppEvent::ExternalSchemeRequested { url } => {
                // Audit item 8: external schemes are never handed to the
                // OS automatically; ask first, then ShellExecute on Ya.
                let body = HSTRING::from(format!(
                    "Aplikasi eksternal diminta membuka:\n\n{url}\n\nBuka dengan aplikasi bawaan Windows?"
                ));
                let res = unsafe {
                    MessageBoxW(
                        Some(self.hwnd),
                        &body,
                        w!("Browserin - Buka Aplikasi Eksternal"),
                        MB_YESNO | MB_ICONQUESTION,
                    )
                };
                if res == IDYES {
                    let wurl = HSTRING::from(url);
                    unsafe {
                        let _ = ShellExecuteW(None, w!("open"), &wurl, None, None, SW_SHOWNORMAL);
                    }
                }
            }
            AppEvent::TorrentUrlFetched {
                profile_id,
                profile_name,
                profile_color,
                is_ephemeral,
                url,
                target_dir,
                confirm_before_start,
                proxy_url,
                result,
            } => {
                match result {
                    Ok(bytes) => {
                        let tor_socks = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).torrent.socks5_proxy.clone();
                        if confirm_before_start || (proxy_url.is_some() && tor_socks.is_none()) {
                            self.pending_modal = Some(PendingModal::ConfirmTorrentBytes {
                                bytes,
                                source_url: url,
                                profile_id,
                                profile_name,
                                profile_color,
                                is_ephemeral,
                                save_dir: target_dir,
                                proxy_url,
                            });
                        } else if let Err(err) = self.core.torrents.add_torrent_bytes(
                            bytes,
                            &url,
                            &profile_id,
                            &profile_name,
                            &profile_color,
                            is_ephemeral,
                            &target_dir,
                        ) {
                            self.pending_modal = Some(PendingModal::AddTorrent {
                                init_input: url,
                                error: Some(err),
                            });
                        } else {
                            self.torrents = self.core.torrents.snapshot_tasks();
                            self.drawer = Some(DrawerTab::Downloads);
                            self.layout_children();
                            self.sync_drawer(true);
                            self.repaint();
                        }
                    }
                    Err(err) => {
                        self.pending_modal = Some(PendingModal::AddTorrent {
                            init_input: url,
                            error: Some(err),
                        });
                    }
                }
            }
            AppEvent::UpdateChecked(res) => {
                self.update_status = if let Some(err) = &res.error {
                    format!("Gagal cek: {err}")
                } else if res.available {
                    format!("Tersedia v{}", res.latest_version.as_deref().unwrap_or(""))
                } else {
                    format!("Sudah versi terbaru ({})", res.current_version)
                };
                self.update_result = Some(res);
                self.layout_children();
                self.repaint();
            }
            AppEvent::UpdateDownloadProgress { percent, bytes, total } => {
                let _ = total;
                self.update_percent = percent;
                self.update_status = percent
                    .map(|p| format!("Mengunduh... {p}%"))
                    .unwrap_or_else(|| format!("Mengunduh {} KB", bytes / 1024));
                self.sync_drawer(false);
                self.repaint();
            }
            AppEvent::UpdateReadyToInstall(path) => {
                self.update_percent = Some(100);
                self.update_status = "Menjalankan paket pembaruan...".into();
                self.sync_drawer(false);
                self.repaint();
                launch_downloaded_update(&path);
            }
            AppEvent::UpdateError(err) => {
                self.update_percent = None;
                self.update_status = format!("Error: {err}");
                self.sync_drawer(false);
                self.repaint();
            }
            AppEvent::ScrollSynced { tab_id, pane, ratio } => {
                if !self.is_dev_mode() {
                    continue;
                }
                let sync_enabled = self
                    .tabs
                    .iter()
                    .find(|x| x.entry.id == tab_id)
                    .is_some_and(|x| x.split.enabled && x.split.sync_scroll);
                if sync_enabled {
                    let target_key = match pane.other() {
                        PaneRole::Desktop => tab_id,
                        PaneRole::Mobile => mobile_ctrl_key(&tab_id),
                    };
                    if let Some(ctrl) = self.controllers.borrow().get(&target_key) {
                        ctrl.apply_scroll_ratio(ratio);
                    }
                }
            }
            AppEvent::InputSynced {
                tab_id,
                pane,
                payload_json,
            } => {
                if !self.is_dev_mode() {
                    continue;
                }
                let sync_enabled = self
                    .tabs
                    .iter()
                    .find(|x| x.entry.id == tab_id)
                    .is_some_and(|x| x.split.enabled && x.split.sync_input);
                if sync_enabled {
                    let target_key = match pane.other() {
                        PaneRole::Desktop => tab_id,
                        PaneRole::Mobile => mobile_ctrl_key(&tab_id),
                    };
                    if let Some(ctrl) = self.controllers.borrow().get(&target_key) {
                        ctrl.apply_input_sync(&payload_json);
                    }
                }
            }
            AppEvent::ClickSynced {
                tab_id,
                pane,
                payload_json,
            } => {
                if !self.is_dev_mode() {
                    continue;
                }
                let sync_enabled = self
                    .tabs
                    .iter()
                    .find(|x| x.entry.id == tab_id)
                    .is_some_and(|x| x.split.enabled && x.split.sync_click);
                if sync_enabled {
                    let target_key = match pane.other() {
                        PaneRole::Desktop => tab_id,
                        PaneRole::Mobile => mobile_ctrl_key(&tab_id),
                    };
                    if let Some(ctrl) = self.controllers.borrow().get(&target_key) {
                        ctrl.apply_click_sync(&payload_json);
                    }
                }
            }
            AppEvent::FullScreenChanged { ctrl_key, is_fullscreen } => {
                let (base_id, _) = split_ctrl_key(&ctrl_key);
                if is_fullscreen {
                    if !self.core.lock.is_locked()
                        && self.active_tab_id.as_deref() == Some(base_id)
                    {
                        self.html_fullscreen_ctrl = Some(ctrl_key.clone());
                        self.sync_fullscreen_window_state();
                        self.layout_children();
                        if let Some(ctrl) = self.controllers.borrow().get(&ctrl_key) {
                            ctrl.focus();
                        }
                        self.repaint();
                    } else if let Some(ctrl) = self.controllers.borrow().get(&ctrl_key) {
                        ctrl.exit_dom_fullscreen();
                    }
                } else if self.html_fullscreen_ctrl.as_deref() == Some(ctrl_key.as_str()) {
                    self.html_fullscreen_ctrl = None;
                    self.sync_fullscreen_window_state();
                    self.layout_children();
                    self.repaint();
                }
            }
            _ => {}
        }
    }
}
