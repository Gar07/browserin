//! Tab creation / external-launch events.
//!
//! Child of `app_window::events`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

impl BrowserWindow {
    pub(super) fn ev_tabs(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::NewTabRequested { source_tab_id, url } => {
                let (base_id, _) = split_ctrl_key(&source_tab_id);
                if let Some(src) = self.tabs.iter().find(|t| t.entry.id == base_id) {
                    let key = if src.entry.is_ephemeral { "ephemeral".into() } else { src.entry.profile_id.clone() };
                    let eph = src.entry.is_ephemeral;
                    self.open_tab(key, eph, Some(&url));
                }
            }
            AppEvent::OpenLinkInProfile { profile_id, is_ephemeral, url } => {
                if self.core.lock.is_locked() {
                    if self.pending_startup_tab.is_none() && self.tabs.is_empty() {
                        self.pending_startup_tab = Some((profile_id, is_ephemeral, Some(url)));
                    } else {
                        self.pending_external_urls.push(url);
                    }
                } else {
                    self.open_tab(profile_id, is_ephemeral, Some(&url));
                }
            }
            AppEvent::ExternalLaunchTarget(url) => {
                if self.core.lock.is_locked() {
                    self.pending_external_urls.push(url);
                } else {
                    self.open_external_launch_target(&url);
                }
            }
            AppEvent::DownloadStarted {
                dl_id,
                tab_id,
                profile_id,
                profile_name,
                profile_color,
                is_ephemeral,
                url,
                file_name,
                path,
                total_bytes,
            } => {
                self.core.downloads.register_webview_download(DownloadEntry {
                    id: dl_id,
                    tab_id,
                    profile_id,
                    profile_name,
                    profile_color,
                    is_ephemeral,
                    url,
                    file_name,
                    path,
                    status: DownloadStatus::InProgress,
                    received_bytes: 0,
                    total_bytes,
                    speed_bps: 0,
                    segments: 1,
                    active_threads: 1,
                    engine: DownloadEngineKind::WebView,
                    supports_range: false,
                    error: None,
                    started_at: unix_now_secs(),
                    finished_at: None,
                });
                self.downloads = self.core.downloads.list();
                self.sync_drawer(false);
                self.repaint();
            }
            AppEvent::DownloadProbeFinished {
                dl_id,
                probe,
                cookie_header,
                user_agent,
            } => {
                if let Some(pending) = self.env_cache.pending_downloads.borrow_mut().remove(&dl_id) {
                    let use_segmented = matches!(
                        &probe,
                        Ok(info)
                            if info.status < 400
                                && info.supports_range
                                && info.total_bytes.is_some_and(|b| b >= 512 * 1024)
                    );
                    if use_segmented {
                        let probe_info = probe.ok();
                        let suggested_name = probe_info
                            .as_ref()
                            .and_then(|p| p.suggested_name.clone())
                            .unwrap_or_else(|| pending.raw_name.clone());
                        let total_bytes = probe_info
                            .as_ref()
                            .and_then(|p| p.total_bytes)
                            .or(pending.total_bytes);
                        let final_url = probe_info
                            .map(|p| p.final_url)
                            .unwrap_or(pending.dl_url);
                        unsafe {
                            let _ = pending.args.SetCancel(true);
                            let _ = pending.args.SetHandled(true);
                            let _ = pending.def.Complete();
                        }
                        let _dl_id = self.core.downloads.start_segmented_download(
                            SegmentedDownloadRequest {
                                dl_id: Some(dl_id.clone()),
                                tab_id: pending.tab_id,
                                profile_id: pending.profile_id,
                                profile_name: pending.profile_name,
                                profile_color: pending.profile_color,
                                is_ephemeral: pending.is_ephemeral,
                                url: final_url,
                                target_dir: pending.target_dir,
                                file_name_override: Some(suggested_name),
                                total_bytes,
                                supports_range: true,
                                threads: pending.threads.max(1),
                                cookie_header,
                                user_agent,
                                proxy_url: pending.proxy_url,
                                probe_before_start: false,
                            },
                            self.download_notifier(),
                        );
                    } else {
                        let _ = std::fs::create_dir_all(&pending.target_dir);
                        let target =
                            resolve_unique_download_path(&pending.target_dir, &pending.raw_name);
                        let target_str = target.display().to_string();
                        let target_w = HSTRING::from(target_str.as_str());
                        unsafe {
                            let _ = pending.args.SetResultFilePath(&target_w);
                            let _ = pending.args.SetHandled(true);
                            let _ = pending.def.Complete();
                        }
                        let file_name = target
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("download.bin")
                            .to_string();
                        let probe_total = probe
                            .as_ref()
                            .ok()
                            .and_then(|p| p.total_bytes)
                            .filter(|&b| b > 0);
                        self.core.downloads.register_webview_download(DownloadEntry {
                            id: dl_id.clone(),
                            tab_id: pending.tab_id,
                            profile_id: pending.profile_id,
                            profile_name: pending.profile_name,
                            profile_color: pending.profile_color,
                            is_ephemeral: pending.is_ephemeral,
                            url: pending.dl_url,
                            file_name,
                            path: target_str,
                            status: DownloadStatus::InProgress,
                            received_bytes: 0,
                            total_bytes: pending.total_bytes.or(probe_total),
                            speed_bps: 0,
                            segments: 1,
                            active_threads: 1,
                            engine: DownloadEngineKind::WebView,
                            supports_range: false,
                            error: None,
                            started_at: unix_now_secs(),
                            finished_at: None,
                        });
                        attach_webview_download_op(
                            self.hwnd,
                            self.tx.clone(),
                            &self.env_cache,
                            dl_id,
                            pending.op,
                        );
                    }
                    self.downloads = self.core.downloads.list();
                    self.sync_drawer(false);
                    self.repaint();
                }
            }
            _ => {}
        }
    }
}
