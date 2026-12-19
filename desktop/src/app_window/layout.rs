use super::*;

impl BrowserWindow {
    pub(super) fn layout_children(&mut self) {
        self.refresh_sync_bridge_flags();
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let w_dip = px_to_dip((rc.right - rc.left).max(1), dpi);
        let h_dip = px_to_dip((rc.bottom - rc.top).max(1), dpi);

        let density = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).ui_density;
        let (tab_h, bar_h) = shell_metrics(density);

        if self.core.lock.is_locked() {
            let top_h = tab_h + bar_h;
            self.viewport_rect_dip =
                LogicalRect::new(0.0, top_h, w_dip.max(100.0), (h_dip - top_h).max(80.0));
            let vp_px = self.viewport_px_rect();
            self.drawer_win.hide();
            self.popup.hide();
            for ctrl in self.controllers.borrow().values() {
                ctrl.set_bounds(vp_px, false);
            }
            let card_w = (w_dip - 48.0).clamp(260.0, 400.0);
            let card_h = 248.0;
            let card_x = (w_dip - card_w) * 0.5;
            let card_y = tab_h + ((h_dip - tab_h - card_h) * 0.5).max(16.0);
            let fallback_text_h = dip_to_px(18.0, dpi);
            let text_h = measure_font_line_height_px(self.hwnd, self.edit_font.get(), fallback_text_h);
            let box_y_px = dip_to_px(card_y + 116.0, dpi);
            let box_h_px = dip_to_px(34.0, dpi);
            let (ed_y, ed_h) = compute_centered_edit_box(box_y_px, box_h_px, text_h);
            unsafe {
                let _ = ShowWindow(self.url_edit, SW_HIDE);
                let _ = ShowWindow(self.find_edit, SW_HIDE);
                let _ = SetWindowPos(
                    self.lock_edit,
                    None,
                    dip_to_px(card_x + 28.0, dpi),
                    ed_y,
                    dip_to_px((card_w - 56.0).max(80.0), dpi),
                    ed_h,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            return;
        }

        let find_h = if self.find_open { 38.0 } else { 0.0 };
        let top_h = tab_h + bar_h + find_h;
        let in_fullscreen = self.is_fullscreen();
        self.viewport_rect_dip = compute_viewport_rect_dip(w_dip, h_dip, top_h, in_fullscreen);

        if in_fullscreen {
            self.omnibox_rect = LogicalRect::new(0.0, 0.0, 0.0, 0.0);
            unsafe {
                let _ = ShowWindow(self.lock_edit, SW_HIDE);
                let _ = ShowWindow(self.url_edit, SW_HIDE);
                let _ = ShowWindow(self.find_edit, SW_HIDE);
            }
        } else {
            // Compute omnibox bounds in Row 2
            let role_name = self.active_tab().map(|t| t.entry.profile_key.as_str()).unwrap_or("Role");
            let role_name_w = measure_text_width(&self.factories.dwrite, &self.factories.ui_11, role_name);
            let has_update = self.update_result.as_ref().is_some_and(|u| u.available);
            let app_mode = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).app_mode;
            let nav = compute_nav_layout(w_dip, tab_h, bar_h, role_name_w, has_update, app_mode);
            self.omnibox_rect = nav.omnibox_rect;

            let zoom_w = if self.active_tab().is_some_and(|t| {
                !t.split.enabled && !t.mobile_sim.enabled && (t.entry.zoom_factor - 1.0).abs() > 0.01
            }) {
                48.0
            } else {
                0.0
            };
            let (eff_muted, adblock_w) = {
                let p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                let (_, m) = p.effective_audio_state();
                let ab_w = self.omnibox_adblock_chip_width(&p.adblock, self.omnibox_rect.w);
                (m, ab_w)
            };
            let show_audio_chip = (eff_muted || self.active_tab().is_some_and(|t| t.entry.is_playing_audio))
                && self.omnibox_rect.w > 150.0;
            let audio_w = if show_audio_chip { 26.0 } else { 0.0 };
            let star_w = if self.omnibox_rect.w > 110.0 { 26.0 } else { 0.0 };
            let fallback_text_h = dip_to_px(18.0, dpi);
            let text_h = measure_font_line_height_px(self.hwnd, self.edit_font.get(), fallback_text_h);
            let omni_y_px = dip_to_px(self.omnibox_rect.y, dpi);
            let omni_h_px = dip_to_px(self.omnibox_rect.h, dpi);
            let ed_x = dip_to_px(self.omnibox_rect.x + 28.0, dpi);
            let (ed_y, ed_h) = compute_centered_edit_box(omni_y_px, omni_h_px, text_h);
            let ed_w = dip_to_px(
                (self.omnibox_rect.w - 60.0 - zoom_w - audio_w - adblock_w - star_w).max(40.0),
                dpi,
            );
            unsafe {
                let _ = ShowWindow(self.lock_edit, SW_HIDE);
                let _ = ShowWindow(self.url_edit, SW_SHOW);
                let _ = SetWindowPos(
                    self.url_edit,
                    None,
                    ed_x,
                    ed_y,
                    ed_w,
                    ed_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }

            // Find bar edit
            unsafe {
                if self.find_open {
                    let fy = tab_h + bar_h + 7.0;
                    let _ = SetWindowPos(
                        self.find_edit,
                        None,
                        dip_to_px((w_dip - 300.0).max(16.0), dpi),
                        dip_to_px(fy, dpi),
                        dip_to_px(210.0, dpi),
                        dip_to_px(24.0, dpi),
                        SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                } else {
                    let _ = ShowWindow(self.find_edit, SW_HIDE);
                }
            }
        }

        // Sync active WebView2 bounds, visibility, and responsive split viewport scaling
        let vp_px = self.viewport_px_rect();
        let active_msim_layout = self.active_tab().and_then(|t| self.active_mobile_sim_layout(t));
        let mut mobile_emu_updates: Vec<(String, u32, u32, bool)> = Vec::new();
        let mut mobile_sim_updates: Vec<(String, MobileSimConfig, f32)> = Vec::new();
        let dev_mode = self.is_dev_mode();
        let html_fs_ctrl = self.html_fullscreen_ctrl.as_deref();
        let active_tab_id_snap = self.active_tab_id.clone();
        let ctrls = self.controllers.borrow();
        for t in &mut self.tabs {
            let vis = active_tab_id_snap.as_deref() == Some(t.entry.id.as_str())
                && !t.entry.is_sleeping
                && t.entry.crash_kind.is_none()
                && !is_blank_url(&t.entry.url);
            let mkey = mobile_ctrl_key(&t.entry.id);
            if t.split.enabled {
                let (show_desk, show_mob, use_split) =
                    resolve_split_fullscreen_visibility(&t.entry.id, &mkey, vis, html_fs_ctrl);
                if use_split {
                    let sl = compute_split_layout(
                        self.viewport_rect_dip.x,
                        self.viewport_rect_dip.y,
                        self.viewport_rect_dip.w,
                        self.viewport_rect_dip.h,
                        &t.split,
                    );
                    if let Some(ctrl) = ctrls.get(&t.entry.id) {
                        ctrl.set_bounds(logical_to_px_rect(split_rect_to_logical(sl.desktop), dpi), vis);
                        ctrl.set_zoom(sl.desktop_zoom);
                    }
                    if let Some(mctrl) = ctrls.get(&mkey) {
                        mctrl.set_bounds(logical_to_px_rect(split_rect_to_logical(sl.mobile), dpi), vis);
                        mctrl.set_zoom(1.0);
                        let mw = sl.mobile.w.round().max(240.0) as u32;
                        let mh = sl.mobile.h.round().max(320.0) as u32;
                        let next_emu = (mw, mh, t.split.mobile_ua);
                        if t.last_mobile_emulation != Some(next_emu) {
                            t.last_mobile_emulation = Some(next_emu);
                            mobile_emu_updates.push((mkey, mw, mh, t.split.mobile_ua));
                        }
                    }
                } else {
                    if let Some(ctrl) = ctrls.get(&t.entry.id) {
                        ctrl.set_bounds(vp_px, show_desk);
                        if show_desk {
                            ctrl.set_zoom(1.0);
                        }
                    }
                    if let Some(mctrl) = ctrls.get(&mkey) {
                        mctrl.set_bounds(vp_px, show_mob);
                        if show_mob {
                            mctrl.set_zoom(1.0);
                        }
                    }
                }
            } else if dev_mode && t.mobile_sim.enabled {
                if html_fs_ctrl == Some(t.entry.id.as_str()) {
                    if let Some(ctrl) = ctrls.get(&t.entry.id) {
                        ctrl.set_bounds(vp_px, vis);
                    }
                } else if active_tab_id_snap.as_deref() == Some(t.entry.id.as_str()) {
                    if let Some(msl) = active_msim_layout {
                        if let Some(ctrl) = ctrls.get(&t.entry.id) {
                            ctrl.set_bounds(logical_to_px_rect(stage_rect_to_logical(msl.webview), dpi), vis);
                            ctrl.set_zoom(1.0);
                            let scale_milli = (msl.effective_scale * 1000.0).round() as u32;
                            let next_sig = (t.mobile_sim.clone(), scale_milli);
                            if t.last_mobile_sim_sig.as_ref() != Some(&next_sig) {
                                t.last_mobile_sim_sig = Some(next_sig);
                                mobile_sim_updates.push((
                                    t.entry.id.clone(),
                                    t.mobile_sim.clone(),
                                    msl.effective_scale,
                                ));
                            }
                        }
                    }
                } else if let Some(ctrl) = ctrls.get(&t.entry.id) {
                    ctrl.set_bounds(vp_px, false);
                }
                if let Some(mctrl) = ctrls.get(&mkey) {
                    mctrl.set_bounds(vp_px, false);
                }
            } else {
                if let Some(ctrl) = ctrls.get(&t.entry.id) {
                    ctrl.set_bounds(vp_px, vis);
                }
                if let Some(mctrl) = ctrls.get(&mkey) {
                    mctrl.set_bounds(vp_px, false);
                }
            }
        }
        for (mkey, mw, mh, use_ua) in mobile_emu_updates {
            if let Some(mctrl) = ctrls.get(&mkey) {
                mctrl.set_mobile_emulation(mw, mh, use_ua);
            }
        }
        for (tid, cfg, scale) in mobile_sim_updates {
            if let Some(ctrl) = ctrls.get(&tid) {
                ctrl.apply_mobile_simulation(&cfg, scale);
            }
        }
        drop(ctrls);
        self.reposition_drawer();
    }

    pub(super) fn compute_drawer_rect_px(&self) -> (i32, i32, i32, i32) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let density = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).ui_density;
        let (tab_h, bar_h) = shell_metrics(density);
        let top_h = tab_h + bar_h + if self.find_open { 38.0 } else { 0.0 };
        let top_px = dip_to_px(top_h, dpi);
        let avail_w = (rc.right - rc.left).max(200);
        let w_px =
            dip_to_px(DRAWER_WIDTH_DIP, dpi).min((avail_w - dip_to_px(16.0, dpi)).max(200));
        let left_px = if self.drawer == Some(DrawerTab::Bookmarks) {
            0
        } else {
            (rc.right - w_px).max(0)
        };
        let h_px = (rc.bottom - top_px).max(120);
        (left_px, top_px, w_px, h_px)
    }

    pub(super) fn reposition_drawer(&self) {
        if self.drawer.is_none() || unsafe { IsIconic(self.hwnd).as_bool() } {
            self.drawer_win.hide();
            return;
        }
        let (x, y, w, h) = self.compute_drawer_rect_px();
        self.drawer_win.reposition(x, y, w, h);
    }

    pub(super) fn sync_drawer(&self, reset_scroll: bool) {
        let Some(active_drawer) = self.drawer else {
            self.drawer_win.hide();
            return;
        };
        if unsafe { IsIconic(self.hwnd).as_bool() } {
            self.drawer_win.hide();
            return;
        }
        let (pt_x, pt_y, w_px, h_px) = self.compute_drawer_rect_px();

        let prefs = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let open_entries: Vec<TabEntry> = self.tabs.iter().map(|t| t.entry.clone()).collect();
        let summaries = roletab_core::profile::build_profile_summaries(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            &open_entries,
            prefs.default_profile.as_deref(),
        );
        let workspaces = load_workspaces(&self.core.workspaces_path);
        let total_mem = compute_dedup_memory_mb(&open_entries);
        let is_eph = self
            .active_tab()
            .map(|t| t.entry.is_ephemeral)
            .unwrap_or(true);
        let effective_dl = self.core.effective_downloads_dir().display().to_string();
        let has_custom_dl = prefs
            .downloads_dir
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());

        let active_pers_id = self
            .active_tab()
            .filter(|t| !t.entry.is_ephemeral)
            .map(|t| t.entry.profile_id.clone());
        let active_origin = self
            .active_tab()
            .and_then(|t| normalize_password_origin(&t.entry.url));
        let monitor_dns_profile_id = self
            .monitor_dns_profile_id
            .clone()
            .filter(|pid| summaries.iter().any(|p| &p.id == pid))
            .or_else(|| active_pers_id.clone())
            .or_else(|| summaries.iter().find(|p| p.is_default).map(|p| p.id.clone()))
            .or_else(|| summaries.first().map(|p| p.id.clone()));

        let mut passwords = monitor_dns_profile_id
            .as_deref()
            .map(|pid| self.core.passwords.list_for_profile(pid))
            .unwrap_or_default();
        if let Some(orig) = active_origin.as_deref() {
            passwords.sort_by_key(|e| if e.origin == orig { 0_u8 } else { 1_u8 });
        }
        let password_never_count = monitor_dns_profile_id
            .as_deref()
            .map(|pid| self.core.passwords.never_count(pid))
            .unwrap_or(0);
        let password_load_error = monitor_dns_profile_id
            .as_deref()
            .and_then(|pid| self.core.passwords.vault_load_error(pid));
        let site_permissions = monitor_dns_profile_id
            .as_deref()
            .map(|pid| {
                self.core
                    .site_permissions_for(pid)
                    .lock()
                    .unwrap()
                    .entries()
            })
            .unwrap_or_default();

        let bm_filter_pid = match self.bookmark_filter {
            BookmarkScopeFilter::All => None,
            BookmarkScopeFilter::ActiveProfile => active_pers_id.as_deref(),
        };
        let bookmarks = if self.bookmark_filter == BookmarkScopeFilter::ActiveProfile && bm_filter_pid.is_none() {
            Vec::new()
        } else {
            self.core.bookmarks.list(bm_filter_pid, &self.bookmark_query)
        };

        let snap = DrawerSnapshot {
            active: active_drawer,
            monitor_subtab: self.monitor_subtab,
            is_ephemeral: is_eph,
            active_tab_profile_id: active_pers_id,
            active_origin,
            monitor_dns_profile_id,
            pending_dns_profiles: self.pending_dns_profiles.clone(),
            pending_proxy_profiles: self.pending_proxy_profiles.clone(),
            passwords,
            password_never_count,
            password_load_error,
            site_permissions,
            revealed_password_id: self.revealed_password_id.clone(),
            history: self.history_rows.clone(),
            history_query: self.history_filter.clone(),
            bookmarks,
            bookmark_query: self.bookmark_query.clone(),
            bookmark_filter: self.bookmark_filter,
            bookmark_notice: self.bookmark_notice.clone(),
            action_notice: self.action_notice.clone(),
            local_tz_offset_secs: local_utc_offset_secs(),
            now_ms: unix_now_ms(),
            profiles: summaries,
            profile_query: self.profile_query.clone(),
            downloads: self.downloads.clone(),
            torrents: self.torrents.clone(),
            download_filter: self.download_filter,
            download_query: self.download_query.clone(),
            downloads_dir_display: effective_dl,
            has_custom_downloads_dir: has_custom_dl,
            workspaces,
            tabs: open_entries,
            total_memory_mb: total_mem,
            prefs,
            lock_enabled: self.core.lock.is_enabled(),
            default_browser_status: self.default_browser_status,
            default_browser_notice: self.default_browser_notice.clone(),
            update_result: self.update_result.clone(),
            update_status: self.update_status.clone(),
            update_percent: self.update_percent,
            webview2_version: self.webview2_version.clone(),
            dev_query: self.dev_query.clone(),
            dev_dual_view_active: self.active_tab().is_some_and(|t| t.split.enabled),
            dev_mobile_sim_active: self.active_tab().is_some_and(|t| t.mobile_sim.enabled),
            dev_split_config: self
                .active_tab()
                .map(|t| t.split.clone())
                .unwrap_or_default(),
            dev_desktop_zoom_pct: self
                .active_tab()
                .and_then(|t| self.active_split_layout(t))
                .map(|sl| (sl.desktop_zoom * 100.0).round() as u32)
                .unwrap_or(100),
            dev_active_config_tab: self.dev_active_config_tab,
            dev_can_devtools: self.active_tab().is_some(),
            ai_subtab: self.ai_subtab,
            ai_chat: self.ai_chat.clone(),
            ai_chat_status: self.ai_chat_status.clone(),
            ai_images: self.ai_images.clone(),
            ai_image_status: self.ai_image_status.clone(),
        };
        self.drawer_win.show_or_update(
            pt_x,
            pt_y,
            w_px,
            h_px,
            reset_scroll,
            snap,
        );
    }

    pub(super) fn repaint(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub(super) fn hit_at(&self, px: f32, py: f32) -> Option<HitAction> {
        self.hits.iter().find(|h| h.rect.contains(px, py)).map(|h| h.action.clone())
    }
}
