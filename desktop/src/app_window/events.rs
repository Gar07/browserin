//! Extracted from `app_window` (audit item 18); behavior unchanged.

use super::*;

impl BrowserWindow {
    pub(super) fn drain_events(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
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
                AppEvent::AiTextState { status, output, ready, plugin, href, public_id, webdriver } => {
                    self.handle_ai_text_state(&status, &output, ready, plugin, &href, &public_id, webdriver);
                }
                AppEvent::AiImageState { status, ready, plugin, images, href, public_id, webdriver, note } => {
                    self.handle_ai_image_state(&status, ready, plugin, &images, &href, &public_id, webdriver, &note);
                }
                AppEvent::AiImageDone { status, images } => {
                    self.handle_ai_image_done(&status, &images);
                }
                AppEvent::PasswordCaptured {
                    tab_id,
                    origin,
                    username,
                    password,
                } => {
                    if self.core.lock.is_locked() {
                        return;
                    }
                    let save_enabled = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).save_passwords;
                    let Some(tab) = self.tabs.iter().find(|t| t.entry.id == tab_id) else {
                        return;
                    };
                    let pid = tab.entry.profile_id.clone();
                    let pname = tab.entry.profile_key.clone();
                    let pcol = tab.entry.profile_color.clone();
                    let Some(norm_origin) = should_prompt_password_save(
                        &self.core.passwords,
                        save_enabled,
                        tab.entry.is_ephemeral,
                        &pid,
                        &origin,
                        &username,
                        &password,
                    ) else {
                        return;
                    };

                    let mut rc = RECT::default();
                    unsafe {
                        let _ = GetClientRect(self.hwnd, &mut rc);
                    }
                    let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
                    let w_dip = px_to_dip((rc.right - rc.left).max(1), dpi);
                    let density = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).ui_density;
                    let (tab_h, bar_h) = shell_metrics(density);
                    let top_h = tab_h + bar_h + if self.find_open { 38.0 } else { 0.0 };
                    let mut pt = POINT {
                        x: dip_to_px((w_dip - 356.0).max(8.0), dpi),
                        y: dip_to_px(top_h + 6.0, dpi),
                    };
                    unsafe {
                        let _ = ClientToScreen(self.hwnd, &mut pt);
                    }
                    self.menu_ctx = Some(MenuContext::PasswordPrompt(PendingPasswordSave {
                        profile_id: pid,
                        origin: norm_origin.clone(),
                        username: username.clone(),
                        password,
                    }));
                    self.popup.show_save_password(
                        pt.x,
                        pt.y,
                        pname,
                        pcol,
                        norm_origin,
                        username,
                    );
                }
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
            }
        }
    }
}
