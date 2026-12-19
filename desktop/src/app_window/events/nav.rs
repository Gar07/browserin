//! Navigation/lifecycle events (webview creation, nav state, env exits, cache).
//!
//! Child of `app_window::events`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

impl BrowserWindow {
    pub(super) fn ev_nav(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::WebViewCreated { tab_id, pid } => {
                // Hidden AI controllers: kick off any queued
                // navigation now that the controller exists.
                if tab_id == AI_TEXT_CTRL_ID && self.ai_chat_busy {
                    if let Some(ctrl) = self.controllers.borrow().get(AI_TEXT_CTRL_ID).cloned() {
                        ctrl.enable_focus_emulation(); ctrl.install_document_script(AI_WEBDRIVER_SPOOF_JS);
                        ctrl.navigate(AI_TEXT_HIDDEN_URL);
                    }
                } else if tab_id == AI_IMAGE_CTRL_ID && self.ai_image_busy {
                    if let Some(ctrl) = self.controllers.borrow().get(AI_IMAGE_CTRL_ID).cloned() {
                        ctrl.enable_focus_emulation(); ctrl.install_document_script(AI_WEBDRIVER_SPOOF_JS);
                        ctrl.navigate(AI_IMAGE_HIDDEN_URL);
                    }
                }
                let (base_id, pane) = split_ctrl_key(&tab_id);
                if pane == PaneRole::Desktop {
                    if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == base_id) {
                        t.entry.browser_pid = Some(pid);
                        t.entry.memory_mb = read_process_memory_mb(pid);
                    }
                }
                self.sync_universal_audio();
                self.layout_children();
                self.repaint();
            }
            AppEvent::WebViewInitFailed { tab_id, error } => {
                if tab_id == AI_TEXT_CTRL_ID {
                    self.ai_chat_busy = false;
                    self.ai_chat_status = format!("Gagal memuat AI: {error}");
                    self.ai_pending_text_prompt = None;
                    self.stop_ai_poll_if_idle();
                    if self.drawer.is_some() {
                        self.sync_drawer(false);
                    }
                } else if tab_id == AI_IMAGE_CTRL_ID {
                    self.ai_image_busy = false;
                    self.ai_image_status = format!("Gagal memuat AI: {error}");
                    self.ai_image_visible = false;
                    self.stop_ai_poll_if_idle();
                    if self.drawer.is_some() {
                        self.sync_drawer(false);
                    }
                }
                let (base_id, pane) = split_ctrl_key(&tab_id);
                if pane == PaneRole::Desktop {
                    if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == base_id) {
                        t.entry.crash_kind = Some(TabCrashKind::BrowserProcessExited);
                        t.entry.title = error;
                    }
                }
                self.layout_children();
                self.repaint();
            }
            AppEvent::NavStarting { tab_id } => {
                let (base_id, pane) = split_ctrl_key(&tab_id);
                if pane == PaneRole::Desktop {
                    if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == base_id) {
                        t.entry.is_loading = true;
                        t.entry.has_cert_warning = false;
                        t.entry.crash_kind = None;
                    }
                }
                self.repaint();
            }
            AppEvent::SourceChanged { tab_id, url, can_back, can_fwd } => {
                let (base_id, pane) = split_ctrl_key(&tab_id);
                let base_id = base_id.to_string();
                let now_ms = unix_now_ms();
                let mut sync_target: Option<(PaneRole, String)> = None;
                if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == base_id) {
                    if pane == PaneRole::Desktop {
                        t.entry.url = url.clone();
                        t.entry.can_go_back = can_back;
                        t.entry.can_go_forward = can_fwd;
                    }
                    if t.split.enabled {
                        sync_target = t.sync_guard.on_source_changed(pane, &url, now_ms);
                        if let Some((PaneRole::Desktop, ref target_url)) = sync_target {
                            t.entry.url = target_url.clone();
                        }
                    }
                }
                if let Some((target_pane, target_url)) = sync_target {
                    if !is_blank_url(&target_url) {
                        let target_key = match target_pane {
                            PaneRole::Desktop => base_id.clone(),
                            PaneRole::Mobile => mobile_ctrl_key(&base_id),
                        };
                        if let Some(ctrl) = self.controllers.borrow().get(&target_key) {
                            ctrl.navigate(&target_url);
                        }
                    }
                }
                if self.active_tab_id.as_deref() == Some(base_id.as_str()) {
                    self.sync_url_edit();
                }
                self.repaint();
            }
            AppEvent::HistoryChanged { tab_id, can_back, can_fwd } => {
                let (base_id, pane) = split_ctrl_key(&tab_id);
                if pane == PaneRole::Desktop {
                    if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == base_id) {
                        t.entry.can_go_back = can_back;
                        t.entry.can_go_forward = can_fwd;
                    }
                }
                self.repaint();
            }
            AppEvent::NavCompleted { tab_id, url, can_back, can_fwd, pid, success, cert_warning } => {
                let (base_id, pane) = split_ctrl_key(&tab_id);
                let mut record = None;
                if pane == PaneRole::Desktop {
                    if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == base_id) {
                        t.entry.is_loading = false;
                        if !url.is_empty() { t.entry.url = url; }
                        if local_media_tab_kind(&t.entry.url).is_some() {
                            if let Some(fname) = extract_local_media_display_title(&t.entry.url) {
                                t.entry.title = fname;
                            }
                        }
                        t.entry.can_go_back = can_back;
                        t.entry.can_go_forward = can_fwd;
                        t.entry.has_cert_warning = cert_warning;
                        if pid > 0 {
                            t.entry.browser_pid = Some(pid);
                            t.entry.memory_mb = read_process_memory_mb(pid);
                        }
                        if success && !cert_warning && !t.entry.is_ephemeral {
                            record = Some((t.entry.profile_id.clone(), t.entry.url.clone(), t.entry.title.clone()));
                        }
                    }
                }
                if let Some((pid_str, rec_url, rec_title)) = record {
                    if self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).save_history {
                        self.core.history.record_visit(&pid_str, &rec_url, &rec_title, unix_now_ms());
                        unsafe { let _ = SetTimer(Some(self.hwnd), TIMER_HISTORY_FLUSH, 2000, None); }
                    }
                }
                if self.active_tab_id.as_deref() == Some(base_id) {
                    self.sync_url_edit();
                }
                let mut resync_mobile_sim = false;
                if pane == PaneRole::Desktop && success && self.is_dev_mode() {
                    if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == base_id) {
                        if t.mobile_sim.enabled {
                            t.last_mobile_sim_sig = None;
                            resync_mobile_sim = true;
                        }
                    }
                }
                if resync_mobile_sim {
                    self.layout_children();
                }
                // AI assistant: on the hidden controllers, inject
                // the in-page poller (redundant with the shell
                // poll). Prompt delivery is shell-driven
                // (send-on-ready), so nothing is consumed here.
                if success && pane == PaneRole::Desktop {
                    if base_id == AI_TEXT_CTRL_ID {
                        if let Some(ctrl) = self.controllers.borrow().get(AI_TEXT_CTRL_ID).cloned() {
                            ctrl.execute_script(AI_TEXT_POLLER_JS);
                        }
                    } else if base_id == AI_IMAGE_CTRL_ID {
                        if let Some(ctrl) = self.controllers.borrow().get(AI_IMAGE_CTRL_ID).cloned() {
                            ctrl.execute_script(AI_IMAGE_POLLER_JS);
                        }
                    }
                }
                self.repaint();
            }
            AppEvent::TitleChanged { tab_id, title } => {
                let (base_id, pane) = split_ctrl_key(&tab_id);
                let mut rec = None;
                if pane == PaneRole::Desktop {
                    if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == base_id) {
                        if local_media_tab_kind(&t.entry.url).is_some() {
                            if let Some(fname) = extract_local_media_display_title(&t.entry.url) {
                                t.entry.title = fname;
                            }
                        } else {
                            t.entry.title = title.clone();
                        }
                        if !t.entry.is_ephemeral {
                            rec = Some((t.entry.profile_id.clone(), t.entry.url.clone()));
                        }
                    }
                }
                if let Some((pid_str, rec_url)) = rec {
                    if self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).save_history {
                        self.core.history.update_title(&pid_str, &rec_url, &title, unix_now_ms());
                    }
                }
                self.repaint();
            }
            AppEvent::FaviconBytes { tab_id, uri, png } => {
                let (base_id, pane) = split_ctrl_key(&tab_id);
                if pane == PaneRole::Desktop {
                    let bmp = self.rt.borrow().as_ref().and_then(|rt| decode_png_bitmap(&self.factories, rt, &png));
                    let mut rec = None;
                    if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == base_id) {
                        t.entry.favicon_url = uri.clone();
                        if let Some(b) = bmp { t.favicon = Some(b); }
                        if !t.entry.is_ephemeral {
                            if let Some(u) = uri {
                                rec = Some((t.entry.profile_id.clone(), t.entry.url.clone(), u));
                            }
                        }
                    }
                    if let Some((pid_str, rec_url, fav)) = rec {
                        self.core.history.update_favicon(&pid_str, &rec_url, &fav, unix_now_ms());
                    }
                    self.repaint();
                }
            }
            AppEvent::AudioChanged { tab_id, playing } => {
                let (base_id, pane) = split_ctrl_key(&tab_id);
                if pane == PaneRole::Desktop {
                    if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == base_id) {
                        t.entry.is_playing_audio = playing;
                    }
                    if playing {
                        self.sync_universal_audio();
                    }
                    self.layout_children();
                    self.repaint();
                }
            }
            AppEvent::ProcessFailed { tab_id, kind } => {
                if self.html_fullscreen_ctrl.as_deref() == Some(tab_id.as_str()) {
                    self.clear_html_fullscreen(false);
                }
                let (base_id, pane) = split_ctrl_key(&tab_id);
                if pane == PaneRole::Desktop {
                    if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == base_id) {
                        t.entry.crash_kind = Some(kind);
                        t.entry.is_loading = false;
                        t.entry.is_playing_audio = false;
                    }
                    self.layout_children();
                    self.repaint();
                }
            }
            AppEvent::EnvProcessExited { data_dir } => {
                self.env_cache.mark_exited(&data_dir);
                let mut ready_tabs = Vec::new();
                let mut flushed_pids = HashSet::new();
                let mut remaining = Vec::with_capacity(self.pending_dns_respawns.len());
                for (dd, pid, tid) in self.pending_dns_respawns.drain(..) {
                    if dd == data_dir {
                        flushed_pids.insert(pid);
                        ready_tabs.push(tid);
                    } else {
                        remaining.push((dd, pid, tid));
                    }
                }
                self.pending_dns_respawns = remaining;

                let orphan_pids: Vec<String> = self
                    .pending_dns_profiles
                    .iter()
                    .filter(|pid| {
                        profile_data_dir(&self.core.profiles_dir, pid)
                            .display()
                            .to_string()
                            == data_dir
                    })
                    .cloned()
                    .collect();
                for pid in flushed_pids.into_iter().chain(orphan_pids) {
                    self.write_profile_dns_to_disk(&pid);
                    self.pending_dns_profiles.remove(&pid);
                    self.pending_proxy_profiles.remove(&pid);
                }
                for tid in ready_tabs {
                    self.spawn_webview_for(&tid);
                }
                let done_cache_pids: Vec<String> = self
                    .pending_cache_clear_profiles
                    .iter()
                    .filter(|pid| {
                        profile_data_dir(&self.core.profiles_dir, pid)
                            .display()
                            .to_string()
                            == data_dir
                    })
                    .cloned()
                    .collect();
                for pid in done_cache_pids {
                    let pdir = profile_data_dir(&self.core.profiles_dir, &pid);
                    let _ = clear_profile_cache_dirs(&pdir);
                    self.pending_cache_clear_profiles.remove(&pid);
                }
                if self.drawer.is_some() {
                    self.sync_drawer(false);
                }
                self.repaint();
            }
            AppEvent::DiskCacheCleared { profile_id } => {
                let pdir = profile_data_dir(&self.core.profiles_dir, &profile_id);
                let stats = clear_profile_cache_dirs(&pdir);
                if !stats.had_locked_files {
                    self.pending_cache_clear_profiles.remove(&profile_id);
                }
                if self.drawer.is_some() {
                    self.sync_drawer(false);
                }
                self.repaint();
            }
            AppEvent::AiPageText {
                tab_id,
                title,
                url,
                text,
                has_selection,
            } => {
                self.handle_ai_page_text(&tab_id, &title, &url, &text, has_selection);
            }
            _ => {}
        }
    }
}
