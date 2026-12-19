use super::*;

impl BrowserWindow {
    pub(super) fn update_edit_font_for_dpi(&self, dpi: u32) {
        let new_font = create_ui_font(dpi.max(96), 14.0);
        let old_font = self.edit_font.get();
        self.edit_font.set(new_font);
        unsafe {
            for ed in [self.url_edit, self.find_edit, self.lock_edit] {
                SendMessageW(
                    ed,
                    WM_SETFONT,
                    Some(WPARAM(new_font.0 as usize)),
                    Some(LPARAM(1)),
                );
            }
            if !old_font.is_invalid() {
                let _ = DeleteObject(old_font.into());
            }
        }
    }

    pub(super) fn apply_theme_to_controls(&mut self) {
        self.popup.set_palette(self.palette);
        self.drawer_win.set_palette(self.palette);
        let (r, g, b) = palette_bg_rgb(&self.palette);
        for ctrl in self.controllers.borrow().values() {
            ctrl.set_background_color(r, g, b);
        }
        unsafe {
            let _ = DeleteObject(self.edit_brush.get().into());
        }
        let b = unsafe { CreateSolidBrush(self.palette.omnibox_bg_ref) };
        self.edit_brush.set(b);
        for ed in [self.url_edit, self.find_edit, self.lock_edit] {
            unsafe {
                let _ = InvalidateRect(Some(ed), None, true);
            }
        }
    }

    pub(super) fn open_local_path_in_tab_or_os(
        &mut self,
        path: &std::path::Path,
        is_torrent: bool,
        force_os: bool,
    ) {
        if !path.exists() {
            self.pending_modal = Some(PendingModal::InfoNotice {
                title: "Berkas Tidak Ditemukan".into(),
                message: format!("Berkas tidak lagi tersedia di disk:\n{}", path.display()),
            });
            return;
        }
        let open_in_tab = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).open_downloaded_media_in_tab;
        if !force_os && open_in_tab {
            let candidate = if is_torrent {
                resolve_torrent_media_targets(path).into_iter().next()
            } else if classify_local_media_file(path).is_some_and(LocalMediaKind::is_rich_media) {
                Some(path.to_path_buf())
            } else {
                None
            };
            if let Some(media_path) = candidate {
                if let Ok(file_url) = local_path_to_file_url(&media_path) {
                    self.open_tab("ephemeral".into(), true, Some(&file_url));
                    return;
                }
            }
        }
        let w = HSTRING::from(path.display().to_string());
        unsafe {
            let _ = ShellExecuteW(None, w!("open"), &w, None, None, SW_SHOWNORMAL);
        }
    }

    pub(super) fn sync_bundle_edit_colors(bundle: &WindowBundle) {
        if let Ok(bw) = bundle.state.try_borrow() {
            bundle.edit_colors.set((
                bw.palette.omnibox_bg_ref,
                bw.palette.text_main_ref,
                bw.edit_brush.get(),
            ));
        }
    }

    pub(super) fn adjust_active_zoom(&mut self, delta: Option<f64>) {
        let Some(t) = self.active_tab_mut() else {
            return;
        };
        if t.split.enabled {
            return;
        }
        t.entry.zoom_factor = compute_next_zoom(t.entry.zoom_factor, delta);
        let z = t.entry.zoom_factor;
        let id = t.entry.id.clone();
        if let Some(c) = self.controllers.borrow().get(&id) {
            c.set_zoom(z);
        }
        self.layout_children();
        self.repaint();
    }

    pub(super) fn handle_shortcut(&mut self, action: &str) {
        if self.core.lock.is_locked() {
            return;
        }
        self.core.lock.touch_activity(unix_now_secs());
        match action {
            "lock_browser" => self.lock_browser_now(),
            "new_tab" => self.handle_action(HitAction::NewTab),
            "close_tab" => {
                if let Some(id) = self.active_tab_id.clone() {
                    self.close_tab_by_id(&id);
                }
            }
            "new_ephemeral_tab" => self.open_tab("ephemeral".into(), true, None),
            "reopen_closed_tab" => self.reopen_closed_tab(),
            "nav_back" => self.handle_action(HitAction::NavBack),
            "nav_forward" => self.handle_action(HitAction::NavFwd),
            "focus_address_bar" => {
                if self.is_fullscreen() {
                    self.exit_fullscreen(true);
                }
                self.focus_url_bar_select_all();
            }
            "reload_tab" => self.handle_action(HitAction::NavReload),
            "toggle_fullscreen" => {
                if self.is_fullscreen() {
                    self.exit_fullscreen(true);
                } else {
                    self.manual_fullscreen = true;
                    self.sync_fullscreen_window_state();
                    self.layout_children();
                    self.repaint();
                }
            }
            "toggle_devtools" => self.handle_action(HitAction::DevTools),
            "toggle_mobile_sim" => {
                if self.is_dev_mode() {
                    let cur = self.active_tab().is_some_and(|t| t.mobile_sim.enabled);
                    self.set_active_mobile_sim_enabled(!cur);
                }
            }
            "find_in_page" => {
                if self.is_fullscreen() {
                    self.exit_fullscreen(true);
                }
                self.find_open = true;
                self.layout_children();
                unsafe {
                    let _ = SetFocus(Some(self.find_edit));
                    SendMessageW(self.find_edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(isize::MAX)));
                }
                self.repaint();
            }
            "open_history" => self.toggle_drawer(DrawerTab::History),
            "toggle_bookmark_modal" => self.prompt_bookmark_for_active_tab(),
            "toggle_bookmarks_drawer" => self.toggle_drawer(DrawerTab::Bookmarks),
            "next_tab" | "prev_tab" if self.tabs.len() > 1 => {
                let cur = self
                    .active_tab_id
                    .as_deref()
                    .and_then(|id| self.tabs.iter().position(|t| t.entry.id == id))
                    .unwrap_or(0);
                let next = if action == "next_tab" {
                    (cur + 1) % self.tabs.len()
                } else {
                    (cur + self.tabs.len() - 1) % self.tabs.len()
                };
                let nid = self.tabs[next].entry.id.clone();
                self.activate_tab_by_id(&nid);
            }
            "zoom_in" => self.adjust_active_zoom(Some(0.1)),
            "zoom_out" => self.adjust_active_zoom(Some(-0.1)),
            "zoom_reset" => self.adjust_active_zoom(None),
            _ => {}
        }
    }

    pub(super) fn run_sleep_tick(&mut self) {
        let now = unix_now_secs();
        let auto_lock_mins = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).auto_lock_minutes;
        if self.core.lock.check_auto_lock(auto_lock_mins, now) {
            self.lock_browser_now();
            return;
        }
        for t in &mut self.tabs {
            if let Some(pid) = t.entry.browser_pid {
                if !t.entry.is_sleeping {
                    t.entry.memory_mb = read_process_memory_mb(pid);
                }
            }
        }
        let mins = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).sleep_idle_minutes;
        let threshold = if mins == 0 { None } else { Some(u64::from(mins) * 60) };
        let entries: Vec<TabEntry> = self.tabs.iter().map(|t| t.entry.clone()).collect();
        let active_ids: Vec<String> = self.active_tab_id.iter().cloned().collect();
        let sleep_ids = compute_idle_sleep_candidates(
            &entries,
            &active_ids,
            &self.downloads,
            unix_now_secs(),
            threshold,
        );
        for id in sleep_ids {
            self.sleep_tab(&id);
        }
        self.enforce_cache_limit_now(false);
        if self.drawer == Some(DrawerTab::Monitor) {
            self.sync_drawer(false);
        }
    }

    pub(super) fn clear_cache_for_profile(&mut self, profile_id: &str) -> u64 {
        let ctrls = self.controllers.borrow();
        let mut live_dispatched = false;
        for t in &self.tabs {
            if !t.entry.is_ephemeral && t.entry.profile_id == profile_id {
                if let Some(c) = ctrls.get(&t.entry.id) {
                    if c.clear_disk_cache(self.hwnd, self.tx.clone(), profile_id.to_string()) {
                        live_dispatched = true;
                        break;
                    }
                }
            }
        }
        drop(ctrls);

        let pdir = profile_data_dir(&self.core.profiles_dir, profile_id);
        let stats = clear_profile_cache_dirs(&pdir);
        if stats.had_locked_files || live_dispatched {
            self.pending_cache_clear_profiles.insert(profile_id.to_string());
        } else {
            self.pending_cache_clear_profiles.remove(profile_id);
        }
        stats.freed_bytes
    }

    pub(super) fn clear_cache_for_all_profiles(&mut self) -> u64 {
        let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
        let profiles = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def.as_deref(),
        );
        let mut freed = 0_u64;
        for prof in profiles {
            freed = freed.saturating_add(self.clear_cache_for_profile(&prof.id));
        }
        freed
    }

    pub(super) fn enforce_cache_limit_now(&mut self, ignore_cooldown: bool) {
        let (limit_mb, def) = {
            let p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            (normalize_cache_limit_mb(p.cache_limit_mb), p.default_profile.clone())
        };
        if limit_mb == 0 {
            return;
        }
        let profiles = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def.as_deref(),
        );
        let now = unix_now_secs();
        let mut cleared_any = false;
        for prof in profiles {
            let has_open_tab = self
                .tabs
                .iter()
                .any(|t| !t.entry.is_ephemeral && t.entry.profile_id == prof.id);
            if !ignore_cooldown && has_open_tab {
                if let Some(&last_ts) = self.auto_cache_cleared_at.get(&prof.id) {
                    if now.saturating_sub(last_ts) < 120 {
                        continue;
                    }
                }
            }
            let pdir = profile_data_dir(&self.core.profiles_dir, &prof.id);
            let total_bytes = dir_size_bytes(&pdir);
            let cache_bytes = profile_cache_size_bytes(&pdir);
            if should_auto_clear_profile_cache(total_bytes, cache_bytes, limit_mb) {
                self.clear_cache_for_profile(&prof.id);
                self.auto_cache_cleared_at.insert(prof.id.clone(), now);
                cleared_any = true;
            }
        }
        if cleared_any && self.drawer == Some(DrawerTab::Profiles) {
            self.sync_drawer(false);
        }
    }
}
}
