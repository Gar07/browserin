use super::*;

impl BrowserWindow {
    pub(super) fn is_dev_mode(&self) -> bool {
        let mode = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).app_mode;
        feature_allowed_in_mode(mode, DevFeature::DeveloperToolbox)
    }

    pub(super) fn set_app_mode(&mut self, next_mode: AppMode) {
        let prev_mode = {
            let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            let old = p.app_mode;
            if old == next_mode {
                return;
            }
            p.app_mode = next_mode;
            if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
            old
        };
        if prev_mode == AppMode::Developer && next_mode == AppMode::Casual {
            let mut restored_desktops = Vec::new();
            let mut close_mobile_keys = Vec::new();
            let mut clear_sim_ids = Vec::new();
            for t in &mut self.tabs {
                if t.split.enabled {
                    t.split.enabled = false;
                    t.last_mobile_emulation = None;
                    t.sync_guard.reset();
                    close_mobile_keys.push(mobile_ctrl_key(&t.entry.id));
                    restored_desktops.push((t.entry.id.clone(), t.entry.zoom_factor));
                }
                if t.mobile_sim.enabled {
                    t.mobile_sim.enabled = false;
                    t.last_mobile_sim_sig = None;
                    clear_sim_ids.push((t.entry.id.clone(), t.entry.zoom_factor));
                }
            }
            {
                let mut ctrls = self.controllers.borrow_mut();
                for mkey in close_mobile_keys {
                    if let Some(mc) = ctrls.remove(&mkey) {
                        mc.close();
                    }
                }
                for (did, z) in restored_desktops {
                    if let Some(dc) = ctrls.get(&did) {
                        dc.set_zoom(z);
                    }
                }
                for (sid, z) in clear_sim_ids {
                    if let Some(sc) = ctrls.get(&sid) {
                        sc.clear_mobile_simulation();
                        sc.set_zoom(z);
                    }
                }
            }
            if self.drawer == Some(DrawerTab::DeveloperToolbox) {
                self.drawer = None;
                self.drawer_win.hide();
            }
            self.dev_query.clear();
        } else if next_mode == AppMode::Developer {
            for t in &self.tabs {
                if let Some(dc) = self.controllers.borrow().get(&t.entry.id) {
                    dc.ensure_dev_hooks(PaneRole::Desktop);
                }
            }
        }
        self.layout_children();
        self.sync_drawer(false);
        self.repaint();
    }

    pub(super) fn active_mobile_sim_layout(&self, t: &LocalTab) -> Option<MobileStageLayout> {
        if !self.is_dev_mode() || !t.mobile_sim.enabled || self.html_fullscreen_ctrl.is_some() {
            return None;
        }
        let container = compute_mobile_sim_stage_container(self.viewport_rect_dip, self.drawer);
        Some(compute_stage_layout(container, &t.mobile_sim))
    }

    pub(super) fn set_active_mobile_sim_enabled(&mut self, enable: bool) {
        if enable && !self.is_dev_mode() {
            return;
        }
        if enable && self.active_tab().is_some_and(|t| t.split.enabled) {
            self.set_active_split_enabled(false);
        }
        let Some(id) = self.active_tab_id.clone() else {
            return;
        };
        let mut restore_zoom = None;
        let mut need_reload = false;
        if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == id) {
            if t.mobile_sim.enabled == enable {
                return;
            }
            t.mobile_sim.enabled = enable;
            t.last_mobile_sim_sig = None;
            if enable {
                need_reload = !is_blank_url(&t.entry.url);
            } else {
                restore_zoom = Some(t.entry.zoom_factor);
            }
        }
        if !enable {
            if let Some(ctrl) = self.controllers.borrow().get(&id) {
                ctrl.clear_mobile_simulation();
                if let Some(z) = restore_zoom {
                    ctrl.set_zoom(z);
                }
            }
        }
        if self.drawer == Some(DrawerTab::DeveloperToolbox) {
            self.sync_drawer(false);
        }
        self.layout_children();
        if need_reload {
            if let Some(t) = self.tabs.iter().find(|x| x.entry.id == id) {
                let scale = self
                    .active_mobile_sim_layout(t)
                    .map(|m| m.effective_scale)
                    .unwrap_or(1.0);
                if let Some(ctrl) = self.controllers.borrow().get(&id) {
                    ctrl.reload_after_mobile_simulation_sync(&t.mobile_sim, scale);
                }
            }
        }
        self.repaint();
    }

    pub(super) fn active_split_layout(&self, t: &LocalTab) -> Option<SplitLayout> {
        if !t.split.enabled {
            return None;
        }
        Some(compute_split_layout(
            self.viewport_rect_dip.x,
            self.viewport_rect_dip.y,
            self.viewport_rect_dip.w,
            self.viewport_rect_dip.h,
            &t.split,
        ))
    }

    pub(super) fn set_active_split_enabled(&mut self, enable: bool) {
        if enable && !self.is_dev_mode() {
            return;
        }
        if enable && self.active_tab().is_some_and(|t| t.mobile_sim.enabled) {
            self.set_active_mobile_sim_enabled(false);
        }
        let Some(id) = self.active_tab_id.clone() else {
            return;
        };
        let mut need_spawn_mobile = false;
        let mut restore_zoom = None;
        let mut current_url = None;
        if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == id) {
            if t.split.enabled == enable {
                return;
            }
            t.split.enabled = enable;
            t.last_mobile_emulation = None;
            t.sync_guard.reset();
            if enable {
                t.sync_guard.note_shared_navigation(&t.entry.url, unix_now_ms());
                need_spawn_mobile = !is_blank_url(&t.entry.url)
                    && !t.entry.is_sleeping
                    && t.entry.crash_kind.is_none();
                current_url = Some(t.entry.url.clone());
            } else {
                restore_zoom = Some(t.entry.zoom_factor);
            }
        }
        if !enable {
            let mobile_key = mobile_ctrl_key(&id);
            if let Some(mc) = self.controllers.borrow_mut().remove(&mobile_key) {
                mc.close();
            }
            if let Some(z) = restore_zoom {
                if let Some(dc) = self.controllers.borrow().get(&id) {
                    dc.set_zoom(z);
                }
            }
        } else if need_spawn_mobile {
            if let Some(dc) = self.controllers.borrow().get(&id) {
                dc.ensure_dev_hooks(PaneRole::Desktop);
            }
            self.spawn_mobile_webview_for(&id);
            let _ = current_url;
        } else if enable {
            if let Some(dc) = self.controllers.borrow().get(&id) {
                dc.ensure_dev_hooks(PaneRole::Desktop);
            }
        }
        if self.drawer == Some(DrawerTab::DeveloperToolbox) {
            self.sync_drawer(false);
        }
        self.layout_children();
        self.repaint();
    }

    pub(super) fn active_tab(&self) -> Option<&LocalTab> {
        let id = self.active_tab_id.as_deref()?;
        self.tabs.iter().find(|t| t.entry.id == id)
    }

    pub(super) fn active_tab_mut(&mut self) -> Option<&mut LocalTab> {
        let id = self.active_tab_id.clone()?;
        self.tabs.iter_mut().find(|t| t.entry.id == id)
    }

    pub(super) fn activate_tab_by_id(&mut self, tab_id: &str) {
        if self
            .html_fullscreen_ctrl
            .as_deref()
            .is_some_and(|fs| split_ctrl_key(fs).0 != tab_id)
        {
            self.clear_html_fullscreen(true);
        }
        self.popup.hide();
        self.url_dirty = false;
        self.active_tab_id = Some(tab_id.to_string());
        self.mark_session_dirty();
        let mut wake_pending_dns: Option<String> = None;
        if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == tab_id) {
            t.entry.last_active_at = unix_now_secs();
            if !t.entry.is_ephemeral {
                self.monitor_dns_profile_id = Some(t.entry.profile_id.clone());
            }
            if t.entry.is_sleeping {
                t.entry.is_sleeping = false;
                let split_on = t.split.enabled && !is_blank_url(&t.entry.url);
                if !t.entry.is_ephemeral
                    && (self.pending_dns_profiles.contains(&t.entry.profile_id)
                        || self.pending_proxy_profiles.contains(&t.entry.profile_id))
                {
                    wake_pending_dns = Some(t.entry.profile_id.clone());
                } else if let Some(ctrl) = self.controllers.borrow().get(tab_id) {
                    ctrl.resume();
                    if split_on {
                        if let Some(mctrl) = self.controllers.borrow().get(&mobile_ctrl_key(tab_id)) {
                            mctrl.resume();
                        } else {
                            self.spawn_mobile_webview_for(tab_id);
                        }
                    }
                } else {
                    if !t.entry.is_ephemeral && !self.env_cache.is_live(&t.data_dir) {
                        let profile_id = t.entry.profile_id.clone();
                        self.write_profile_dns_to_disk(&profile_id);
                    }
                    self.spawn_webview_for(tab_id);
                }
            }
        }
        if let Some(pid) = wake_pending_dns {
            self.flush_pending_dns_and_spawn(&pid, tab_id);
            return;
        }
        self.sync_url_edit();
        self.layout_children();
        if self.drawer == Some(DrawerTab::History) {
            self.reload_history_rows();
        }
        if self.drawer.is_some() {
            self.sync_drawer(false);
        }
        self.repaint();
    }

    pub(super) fn close_tab_by_id(&mut self, tab_id: &str) {
        let Some(idx) = self.tabs.iter().position(|t| t.entry.id == tab_id) else {
            return;
        };
        if self
            .html_fullscreen_ctrl
            .as_deref()
            .is_some_and(|fs| split_ctrl_key(fs).0 == tab_id)
        {
            self.clear_html_fullscreen(false);
        }
        let is_eph = self.tabs[idx].entry.is_ephemeral;
        let data_dir = self.tabs[idx].data_dir.clone();
        // Audit item 15: remember regular tabs for Ctrl+Shift+T reopen.
        // Ephemeral tabs are deliberately never recorded.
        if !is_eph && !self.tabs[idx].entry.url.trim().is_empty() {
            let e = &self.tabs[idx].entry;
            self.closed_tabs.push(ClosedTab {
                profile_id: e.profile_id.clone(),
                url: e.url.clone(),
                title: e.title.clone(),
                is_pinned: e.is_pinned,
            });
            if self.closed_tabs.len() > 20 {
                self.closed_tabs.remove(0);
            }
        }
        {
            let mut ctrls = self.controllers.borrow_mut();
            if let Some(ctrl) = ctrls.remove(tab_id) {
                ctrl.close();
            }
            if let Some(mctrl) = ctrls.remove(&mobile_ctrl_key(tab_id)) {
                mctrl.close();
            }
        }
        self.tabs.remove(idx);
        self.core.adblock.remove_tab_stats(tab_id);

        if is_eph {
            std::thread::spawn(move || {
                let _ = delete_dir_with_retry(&PathBuf::from(data_dir), 5, std::time::Duration::from_millis(80));
            });
        }

        if self.tabs.is_empty() {
            let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
            let list = sync_profiles_store(
                &self.core.profiles_dir,
                &self.core.profiles_store_path,
                &self.core.profile_names_path,
                def.as_deref(),
            );
            if let Some(p) = list.iter().find(|r| r.is_default).or(list.first()) {
                self.open_tab(p.id.clone(), false, None);
            } else {
                self.open_tab("ephemeral".into(), true, None);
            }
            return;
        }

        if self.active_tab_id.as_deref() == Some(tab_id) {
            let next_idx = idx.min(self.tabs.len() - 1);
            let next_id = self.tabs[next_idx].entry.id.clone();
            self.activate_tab_by_id(&next_id);
        } else {
            self.repaint();
        }
        self.mark_session_dirty();
    }

    pub(super) fn sleep_tab(&mut self, tab_id: &str) {
        let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == tab_id) else {
            return;
        };
        if t.entry.is_sleeping {
            return;
        }
        t.entry.is_sleeping = true;
        t.entry.is_loading = false;
        t.entry.is_playing_audio = false;
        t.entry.memory_mb = None;
        if let Some(ctrl) = self.controllers.borrow().get(tab_id) {
            ctrl.try_suspend();
        }
        if let Some(mctrl) = self.controllers.borrow().get(&mobile_ctrl_key(tab_id)) {
            mctrl.try_suspend();
        }
        self.layout_children();
        self.repaint();
    }

    pub(super) fn navigate_active(&mut self, raw: &str) {
        let search_engine = self
            .core
            .preferences
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .search_engine;
        let url = match normalize_address_input_with_engine(raw, search_engine) {
            Ok(u) => u,
            Err(e) => {
                // Audit item 19: surface why navigation did not happen
                // (e.g. search disabled) instead of silently doing nothing.
                self.action_notice = Some(e);
                if self.drawer.is_some() {
                    self.sync_drawer(false);
                }
                return;
            }
        };
        let url_str = url.to_string();
        let Some(id) = self.active_tab_id.clone() else {
            return;
        };
        let mut spawn_mobile_after = false;
        let now_ms = unix_now_ms();
        if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == id) {
            t.entry.url = url_str.clone();
            t.entry.crash_kind = None;
            t.sync_guard.note_shared_navigation(&url_str, now_ms);
            if t.entry.is_sleeping {
                t.entry.is_sleeping = false;
                if let Some(ctrl) = self.controllers.borrow().get(&id) {
                    ctrl.resume();
                }
                if t.split.enabled {
                    if let Some(mctrl) = self.controllers.borrow().get(&mobile_ctrl_key(&id)) {
                        mctrl.resume();
                    }
                }
            }
            if t.split.enabled && !is_blank_url(&url_str) {
                spawn_mobile_after = true;
            }
        }
        self.url_dirty = false;
        self.popup.hide();
        self.sync_url_edit();
        self.layout_children();
        if let Some(ctrl) = self.controllers.borrow().get(&id).cloned() {
            ctrl.navigate(&url_str);
            ctrl.focus();
        }
        if spawn_mobile_after {
            let mkey = mobile_ctrl_key(&id);
            if let Some(mctrl) = self.controllers.borrow().get(&mkey).cloned() {
                mctrl.navigate(&url_str);
            } else {
                self.spawn_mobile_webview_for(&id);
            }
        }
        self.action_notice = None;
        self.mark_session_dirty();
        self.repaint();
    }

    pub(super) fn focus_url_bar_select_all(&self) {
        if self.core.lock.is_locked() || self.is_fullscreen() {
            return;
        }
        unsafe {
            let _ = SetFocus(Some(self.url_edit));
            SendMessageW(
                self.url_edit,
                EM_SETSEL,
                Some(WPARAM(0)),
                Some(LPARAM(isize::MAX)),
            );
        }
    }

    pub(super) fn sync_url_edit(&mut self) {
        if self.url_dirty {
            return;
        }
        let text = match self.active_tab() {
            Some(t) if t.entry.url != "about:blank" => t.entry.url.clone(),
            _ => String::new(),
        };
        if get_edit_text(self.url_edit) == text {
            return;
        }
        self.suppress_edit = true;
        let w = HSTRING::from(text);
        unsafe {
            let _ = SetWindowTextW(self.url_edit, &w);
            if GetFocus() == self.url_edit {
                SendMessageW(
                    self.url_edit,
                    EM_SETSEL,
                    Some(WPARAM(0)),
                    Some(LPARAM(isize::MAX)),
                );
            }
        }
        self.suppress_edit = false;
    }
}
