use super::*;

impl BrowserWindow {
    pub(super) fn handle_action(&mut self, action: HitAction) {
        if self.core.lock.is_locked() {
            match action {
                HitAction::WinMin => { self.pending_win_cmd = Some(PendingWinCmd::Minimize); }
                HitAction::WinMax => { self.pending_win_cmd = Some(PendingWinCmd::ToggleMaximize); }
                HitAction::WinClose => { self.pending_win_cmd = Some(PendingWinCmd::Close); }
                HitAction::LockUnlockSubmit => self.try_unlock_browser(),
                _ => {}
            }
            return;
        }
        match action {
            HitAction::TabSelect(i) => {
                if let Some(t) = self.tabs.get(i) {
                    let id = t.entry.id.clone();
                    self.activate_tab_by_id(&id);
                }
            }
            HitAction::TabClose(i) => {
                if let Some(t) = self.tabs.get(i) {
                    let id = t.entry.id.clone();
                    self.close_tab_by_id(&id);
                }
            }
            HitAction::NewTab => {
                if let Some(t) = self.active_tab() {
                    let key = if t.entry.is_ephemeral { "ephemeral".into() } else { t.entry.profile_id.clone() };
                    let eph = t.entry.is_ephemeral;
                    self.open_tab(key, eph, None);
                }
            }
            HitAction::ActiveRolePill => self.show_role_picker_menu(),
            HitAction::OverflowTabs => self.show_overflow_menu(),
            HitAction::WinMin => { self.pending_win_cmd = Some(PendingWinCmd::Minimize); },
            HitAction::WinMax => { self.pending_win_cmd = Some(PendingWinCmd::ToggleMaximize); },
            HitAction::WinClose => { self.pending_win_cmd = Some(PendingWinCmd::Close); },
            HitAction::NavBack => {
                if let Some(id) = &self.active_tab_id {
                    if let Some(c) = self.controllers.borrow().get(id) { c.go_back(); }
                }
            }
            HitAction::NavFwd => {
                if let Some(id) = &self.active_tab_id {
                    if let Some(c) = self.controllers.borrow().get(id) { c.go_forward(); }
                }
            }
            HitAction::NavReload => {
                if let Some(id) = self.active_tab_id.clone() {
                    let info = self.tabs.iter().find(|t| t.entry.id == id).map(|t| {
                        (
                            t.entry.is_loading,
                            t.entry.is_ephemeral,
                            t.entry.profile_id.clone(),
                            t.split.enabled,
                        )
                    });
                    if let Some((loading, is_eph, pid, split_on)) = info {
                        let ctrls = self.controllers.borrow();
                        if loading {
                            if let Some(c) = ctrls.get(&id) {
                                c.stop();
                            }
                            if split_on {
                                if let Some(mc) = ctrls.get(&mobile_ctrl_key(&id)) {
                                    mc.stop();
                                }
                            }
                        } else if !is_eph
                            && (self.pending_dns_profiles.contains(&pid)
                                || self.pending_proxy_profiles.contains(&pid))
                        {
                            drop(ctrls);
                            self.flush_pending_dns_and_spawn(&pid, &id);
                        } else {
                            if let Some(c) = ctrls.get(&id) {
                                c.reload();
                            }
                            if split_on {
                                if let Some(mc) = ctrls.get(&mobile_ctrl_key(&id)) {
                                    mc.reload();
                                }
                            }
                        }
                    }
                }
            }
            HitAction::NavHome => {
                let target = self
                    .active_tab()
                    .filter(|t| !t.entry.is_ephemeral)
                    .and_then(|t| {
                        find_profile_record(
                            &self.core.profiles_dir,
                            &self.core.profiles_store_path,
                            &self.core.profile_names_path,
                            &t.entry.profile_id,
                        )
                    })
                    .and_then(|r| r.default_url)
                    .unwrap_or_else(|| "about:blank".to_string());
                self.navigate_active(&target);
            }
            HitAction::OmniboxZoom => self.adjust_active_zoom(None),
            HitAction::OmniboxAudioMute => self.handle_drawer_action(DrawerAction::ToggleSoundMuted),
            HitAction::OmniboxBookmark => self.prompt_bookmark_for_active_tab(),
            HitAction::OmniboxAdblock(rect) => self.show_adblock_quick_popup(rect),
            HitAction::OmniboxGo => {
                let text = get_edit_text(self.url_edit);
                self.navigate_active(&text);
            }
            HitAction::LockUnlockSubmit => self.try_unlock_browser(),
            HitAction::UpdatePill => {
                self.monitor_subtab = MonitorSubTab::Info;
                self.toggle_drawer(DrawerTab::Monitor);
            }
            HitAction::ToggleDrawer(dt) => self.toggle_drawer(dt),
            HitAction::SplitDropdownDesktop(rect) => {
                if !self.is_dev_mode() {
                    return;
                }
                let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
                let mut pt = POINT {
                    x: dip_to_px(rect.x + rect.w, dpi),
                    y: dip_to_px(rect.y + rect.h + 2.0, dpi),
                };
                unsafe {
                    let _ = ClientToScreen(self.hwnd, &mut pt);
                }
                self.show_drawer_dropdown_menu(DropdownKind::DualViewDesktopPreset, pt.x, pt.y);
            }
            HitAction::SplitDropdownMobile(rect) => {
                if !self.is_dev_mode() {
                    return;
                }
                let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
                let mut pt = POINT {
                    x: dip_to_px(rect.x + rect.w, dpi),
                    y: dip_to_px(rect.y + rect.h + 2.0, dpi),
                };
                unsafe {
                    let _ = ClientToScreen(self.hwnd, &mut pt);
                }
                self.show_drawer_dropdown_menu(DropdownKind::DualViewMobilePreset, pt.x, pt.y);
            }
            HitAction::SplitToggleSyncScroll => {
                if !self.is_dev_mode() {
                    return;
                }
                if let Some(t) = self.active_tab_mut() {
                    t.split.sync_scroll = !t.split.sync_scroll;
                }
                if self.drawer == Some(DrawerTab::DeveloperToolbox) {
                    self.sync_drawer(false);
                }
                self.repaint();
            }
            HitAction::SplitToggleSyncInput => {
                if !self.is_dev_mode() {
                    return;
                }
                if let Some(t) = self.active_tab_mut() {
                    t.split.sync_input = !t.split.sync_input;
                }
                if self.drawer == Some(DrawerTab::DeveloperToolbox) {
                    self.sync_drawer(false);
                }
                self.repaint();
            }
            HitAction::SplitToggleSyncClick => {
                if !self.is_dev_mode() {
                    return;
                }
                self.tooltip_key = None;
                self.popup.hide();
                let mut ask_id = None;
                if let Some(t) = self.active_tab_mut() {
                    if t.split.sync_click {
                        t.split.sync_click = false;
                    } else {
                        ask_id = Some(t.entry.id.clone());
                    }
                }
                if let Some(tid) = ask_id {
                    self.pending_modal = Some(PendingModal::ConfirmSyncClick(tid));
                }
                if self.drawer == Some(DrawerTab::DeveloperToolbox) {
                    self.sync_drawer(false);
                }
                self.repaint();
            }
            HitAction::SplitToggleMobileUa => {
                if !self.is_dev_mode() {
                    return;
                }
                let mut reload_mobile_key = None;
                if let Some(t) = self.active_tab_mut() {
                    t.split.mobile_ua = !t.split.mobile_ua;
                    t.last_mobile_emulation = None;
                    if t.split.enabled {
                        reload_mobile_key = Some(mobile_ctrl_key(&t.entry.id));
                    }
                }
                self.layout_children();
                if let Some(mkey) = reload_mobile_key {
                    if let Some(mc) = self.controllers.borrow().get(&mkey) {
                        mc.reload();
                    }
                }
                if self.drawer == Some(DrawerTab::DeveloperToolbox) {
                    self.sync_drawer(false);
                }
                self.repaint();
            }
            HitAction::SplitClose => self.set_active_split_enabled(false),
            HitAction::MobileSimDropdown(kind, rect) => {
                if !self.is_dev_mode() {
                    return;
                }
                let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
                let mut pt = POINT {
                    x: dip_to_px(rect.x + rect.w, dpi),
                    y: dip_to_px(rect.y + rect.h + 2.0, dpi),
                };
                unsafe {
                    let _ = ClientToScreen(self.hwnd, &mut pt);
                }
                self.show_mobile_sim_dropdown_menu(kind, pt.x, pt.y);
            }
            HitAction::MobileSimClose => self.set_active_mobile_sim_enabled(false),
            HitAction::MobileSimRotate => {
                if !self.is_dev_mode() {
                    return;
                }
                if let Some(t) = self.active_tab_mut() {
                    t.mobile_sim.orientation = t.mobile_sim.orientation.toggled();
                    t.last_mobile_sim_sig = None;
                }
                self.layout_children();
                self.repaint();
            }
            HitAction::MobileSimToggleKeyboard => {
                if !self.is_dev_mode() {
                    return;
                }
                if let Some(t) = self.active_tab_mut() {
                    t.mobile_sim.virtual_keyboard = !t.mobile_sim.virtual_keyboard;
                    t.last_mobile_sim_sig = None;
                }
                self.layout_children();
                self.repaint();
            }
            HitAction::MobileSimOpenCustomDevice => {
                if let Some(id) = self.active_tab_id.clone() {
                    self.pending_modal = Some(PendingModal::MobileCustomDevice(id));
                }
            }
            HitAction::MobileSimOpenCustomCoords => {
                if let Some(id) = self.active_tab_id.clone() {
                    self.pending_modal = Some(PendingModal::MobileCustomCoords(id));
                }
            }
            HitAction::MobileSimRandomizeGeo => {
                if !self.is_dev_mode() {
                    return;
                }
                if let Some(t) = self.active_tab_mut() {
                    t.mobile_sim.geo.randomize_within_radius();
                    t.last_mobile_sim_sig = None;
                }
                self.layout_children();
                self.repaint();
            }
            HitAction::MobileSimResetGeo => {
                if !self.is_dev_mode() {
                    return;
                }
                if let Some(t) = self.active_tab_mut() {
                    t.mobile_sim.geo.apply_preset(GeoPresetId::System);
                    t.last_mobile_sim_sig = None;
                }
                self.layout_children();
                self.repaint();
            }
            HitAction::MobileSimReload => {
                if let Some(id) = self.active_tab_id.clone() {
                    if let Some(c) = self.controllers.borrow().get(&id) {
                        c.reload();
                    }
                }
            }
            HitAction::DevTools => {
                if !self.is_dev_mode() {
                    return;
                }
                if let Some(t) = self.active_tab() {
                    let id = t.entry.id.clone();
                    if t.split.enabled && !is_blank_url(&t.entry.url) {
                        self.show_devtools_picker_menu(id);
                    } else if let Some(c) = self.controllers.borrow().get(&id) {
                        c.open_devtools();
                    }
                }
            }
            HitAction::FindNext => {
                let q = get_edit_text(self.find_edit);
                if let Some(id) = &self.active_tab_id {
                    if let Some(c) = self.controllers.borrow().get(id) { c.find_in_page(&q); }
                }
            }
            HitAction::FindClose => {
                self.find_open = false;
                self.layout_children();
                self.repaint();
            }
            HitAction::WakeTab | HitAction::RecoverTab => {
                if let Some(id) = self.active_tab_id.clone() {
                    let pending_pid = self
                        .tabs
                        .iter()
                        .find(|x| x.entry.id == id)
                        .filter(|x| {
                            !x.entry.is_ephemeral
                                && (self.pending_dns_profiles.contains(&x.entry.profile_id)
                                    || self.pending_proxy_profiles.contains(&x.entry.profile_id))
                        })
                        .map(|x| x.entry.profile_id.clone());
                    if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == id) {
                        t.entry.crash_kind = None;
                        t.entry.is_sleeping = false;
                    }
                    if let Some(pid) = pending_pid {
                        self.flush_pending_dns_and_spawn(&pid, &id);
                        return;
                    }
                    if !self.controllers.borrow().contains_key(&id) {
                        self.spawn_webview_for(&id);
                    } else {
                        let split_on = self
                            .tabs
                            .iter()
                            .find(|x| x.entry.id == id)
                            .is_some_and(|x| x.split.enabled && !is_blank_url(&x.entry.url));
                        if let Some(c) = self.controllers.borrow().get(&id) {
                            c.resume();
                            c.reload();
                        }
                        if split_on {
                            let mkey = mobile_ctrl_key(&id);
                            if let Some(mc) = self.controllers.borrow().get(&mkey) {
                                mc.resume();
                                mc.reload();
                            } else {
                                self.spawn_mobile_webview_for(&id);
                            }
                        }
                    }
                    self.layout_children();
                    self.repaint();
                }
            }
            HitAction::FocusOmnibox => self.focus_url_bar_select_all(),
            HitAction::OpenTabInProfile { profile_id, is_ephemeral } => {
                self.open_tab(profile_id, is_ephemeral, None);
            }
            HitAction::OpenCreateProfileModal => {
                self.pending_modal = Some(PendingModal::CreateProfile);
            }
        }
    }

    pub(super) fn target_monitor_profile_id(&self) -> Option<String> {
        let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
        let list = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def.as_deref(),
        );
        self.monitor_dns_profile_id
            .clone()
            .filter(|pid| list.iter().any(|p| &p.id == pid))
            .or_else(|| {
                self.active_tab()
                    .filter(|t| !t.entry.is_ephemeral)
                    .map(|t| t.entry.profile_id.clone())
            })
            .or_else(|| list.iter().find(|p| p.is_default).map(|p| p.id.clone()))
            .or_else(|| list.first().map(|p| p.id.clone()))
    }

    pub(super) fn toggle_drawer(&mut self, dt: DrawerTab) {
        if dt == DrawerTab::DeveloperToolbox && !self.is_dev_mode() {
            return;
        }
        if self.is_fullscreen() {
            self.exit_fullscreen(true);
        }
        self.hide_revealed_password();
        if self.drawer == Some(dt) {
            self.drawer = None;
            self.drawer_win.hide();
        } else {
            self.drawer = Some(dt);
            self.history_filter.clear();
            self.bookmark_query.clear();
            self.bookmark_notice = None;
            self.profile_query.clear();
            self.download_query.clear();
            self.dev_query.clear();
            if dt == DrawerTab::History {
                self.reload_history_rows();
            }
            self.sync_drawer(true);
        }
        self.layout_children();
        self.repaint();
    }
}
