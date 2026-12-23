use super::*;

pub(super) struct ClosedTab {
    pub(super) profile_id: String,
    pub(super) url: String,
    pub(super) title: String,
    pub(super) is_pinned: bool,
}


impl BrowserWindow {
    pub(super) fn viewport_px_rect(&self) -> RECT {
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        RECT {
            left: dip_to_px(self.viewport_rect_dip.x, dpi),
            top: dip_to_px(self.viewport_rect_dip.y, dpi),
            right: dip_to_px(self.viewport_rect_dip.x + self.viewport_rect_dip.w, dpi),
            bottom: dip_to_px(self.viewport_rect_dip.y + self.viewport_rect_dip.h, dpi),
        }
    }

    pub(super) fn sync_universal_audio(&self) {
        let (vol, eff_muted) = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).effective_audio_state();
        for ctrl in self.controllers.borrow().values() {
            ctrl.set_muted(eff_muted);
        }
        let pids: Vec<u32> = self
            .tabs
            .iter()
            .filter_map(|t| t.entry.browser_pid)
            .filter(|&p| p != 0)
            .collect();
        apply_universal_audio(&pids, vol, eff_muted);
    }

    pub(super) fn is_fullscreen(&self) -> bool {
        !self.core.lock.is_locked()
            && (self.manual_fullscreen || self.html_fullscreen_ctrl.is_some())
    }

    pub(super) fn sync_fullscreen_window_state(&mut self) {
        let want_fs = self.is_fullscreen();
        unsafe {
            if want_fs && self.fullscreen_saved_win.is_none() {
                let style = GetWindowLongPtrW(self.hwnd, GWL_STYLE);
                let mut placement = WINDOWPLACEMENT {
                    length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                    ..Default::default()
                };
                let _ = GetWindowPlacement(self.hwnd, &mut placement);
                self.fullscreen_saved_win = Some(FullscreenSavedWindow { style, placement });

                self.popup.hide();
                self.menu_ctx = None;
                self.tooltip_key = None;
                self.drawer = None;
                self.drawer_win.hide();
                self.find_open = false;

                let fs_style = (WS_POPUP | WS_CLIPCHILDREN | WS_VISIBLE).0 as isize;
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, fs_style);
                let zero_margins = MARGINS::default();
                let _ = DwmExtendFrameIntoClientArea(self.hwnd, &zero_margins);

                let hmon = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    let mr = mi.rcMonitor;
                    let _ = SetWindowPos(
                        self.hwnd,
                        Some(HWND_TOP),
                        mr.left,
                        mr.top,
                        (mr.right - mr.left).max(320),
                        (mr.bottom - mr.top).max(240),
                        SWP_FRAMECHANGED | SWP_NOOWNERZORDER | SWP_NOACTIVATE,
                    );
                } else {
                    let _ = SetWindowPos(
                        self.hwnd,
                        Some(HWND_TOP),
                        0,
                        0,
                        0,
                        0,
                        SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER | SWP_NOACTIVATE,
                    );
                }
            } else if !want_fs {
                if let Some(saved) = self.fullscreen_saved_win.take() {
                    SetWindowLongPtrW(self.hwnd, GWL_STYLE, saved.style);
                    let _ = SetWindowPlacement(self.hwnd, &saved.placement);
                    if saved.placement.showCmd == SW_SHOWMAXIMIZED.0 as u32 {
                        let _ = ShowWindow(self.hwnd, SW_SHOWMAXIMIZED);
                    }
                    let margins = MARGINS {
                        cxLeftWidth: 0,
                        cxRightWidth: 0,
                        cyTopHeight: 1,
                        cyBottomHeight: 0,
                    };
                    let _ = DwmExtendFrameIntoClientArea(self.hwnd, &margins);
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }

    pub(super) fn clear_html_fullscreen(&mut self, exit_dom_js: bool) {
        if let Some(fs_key) = self.html_fullscreen_ctrl.take() {
            if exit_dom_js {
                if let Some(ctrl) = self.controllers.borrow().get(&fs_key) {
                    ctrl.exit_dom_fullscreen();
                }
            }
            self.sync_fullscreen_window_state();
            self.layout_children();
            self.repaint();
        }
    }

    pub(super) fn exit_fullscreen(&mut self, exit_dom_js: bool) {
        let had_any = self.manual_fullscreen
            || self.html_fullscreen_ctrl.is_some()
            || self.fullscreen_saved_win.is_some();
        if !had_any {
            return;
        }
        if let Some(fs_key) = self.html_fullscreen_ctrl.take() {
            if exit_dom_js {
                if let Some(ctrl) = self.controllers.borrow().get(&fs_key) {
                    ctrl.exit_dom_fullscreen();
                }
            }
        }
        self.manual_fullscreen = false;
        self.sync_fullscreen_window_state();
        self.layout_children();
        self.repaint();
    }

    /// Hides any revealed vault password and cancels its auto-hide timer
    /// (audit item 10).
    pub(super) fn hide_revealed_password(&mut self) {
        self.revealed_password_id = None;
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_PASSWORD_REVEAL);
        }
    }

    /// Reveals a vault password and schedules its automatic re-hide.
    pub(super) fn show_revealed_password(&mut self, entry_id: String) {
        self.revealed_password_id = Some(entry_id);
        unsafe {
            let _ = SetTimer(
                Some(self.hwnd),
                TIMER_PASSWORD_REVEAL,
                (PASSWORD_REVEAL_SECS * 1000) as u32,
                None,
            );
        }
    }

    // ---- Session restore (audit item 15) ----

    pub(super) fn session_path(&self) -> PathBuf {
        session_path_for(&self.core.profiles_store_path)
    }

    pub(super) fn session_restore_enabled(&self) -> bool {
        self.core
            .preferences
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .session_restore_enabled
    }

    /// Schedules a debounced session save (no-op while restore is off).
    pub(super) fn mark_session_dirty(&self) {
        if self.session_restore_enabled() {
            unsafe {
                let _ = SetTimer(Some(self.hwnd), TIMER_SESSION_SAVE, 1_000, None);
            }
        }
    }

    pub(super) fn save_session_now(&self, clean_shutdown: bool) {
        let path = self.session_path();
        if !self.session_restore_enabled() {
            clear_session_files(&path);
            return;
        }
        // Closing App Lock before a decision must not erase the previous session.
        if self.pending_session_restore.is_some() || self.pending_startup_tab.is_some() {
            return;
        }
        let inputs: Vec<SessionTabInput> = self
            .tabs
            .iter()
            .map(|t| SessionTabInput {
                profile_id: t.entry.profile_id.clone(),
                url: t.entry.url.clone(),
                title: t.entry.title.clone(),
                is_pinned: t.entry.is_pinned,
                is_ephemeral: t.entry.is_ephemeral,
            })
            .collect();
        let active_idx = self
            .active_tab_id
            .as_deref()
            .and_then(|id| self.tabs.iter().position(|t| t.entry.id == id));
        let session = build_saved_session(&inputs, active_idx, clean_shutdown, unix_now_secs());
        if session.tabs.is_empty() {
            clear_session_files(&path);
            return;
        }
        if let Err(e) = save_session(&path, &session) {
            eprintln!("ERROR menyimpan sesi: {e}");
        }
    }

    /// Moves a loaded startup session into the pending-modal slot and wakes
    /// the message loop so the prompt executes promptly.
    pub(super) fn queue_session_restore_modal(&mut self) {
        if let Some(session) = self.pending_session_restore.take() {
            self.pending_modal = Some(PendingModal::RestoreSession { session });
            let tx = self.tx.clone();
            post_event(self.hwnd, &tx, AppEvent::DownloadListChanged);
        }
    }

    /// Closes every tab without recording closed-tab history or opening a
    /// replacement tab (used when restored tabs replace the startup tab).
    pub(super) fn close_all_tabs_silent(&mut self) {
        let old_tabs: Vec<LocalTab> = std::mem::take(&mut self.tabs);
        for t in &old_tabs {
            {
                let mut ctrls = self.controllers.borrow_mut();
                if let Some(ctrl) = ctrls.remove(&t.entry.id) {
                    ctrl.close();
                }
                if let Some(mctrl) = ctrls.remove(&mobile_ctrl_key(&t.entry.id)) {
                    mctrl.close();
                }
            }
            self.core.adblock.remove_tab_stats(&t.entry.id);
            if t.entry.is_ephemeral {
                let data_dir = t.data_dir.clone();
                std::thread::spawn(move || {
                    let _ = delete_dir_with_retry(
                        &PathBuf::from(data_dir),
                        5,
                        std::time::Duration::from_millis(80),
                    );
                });
            }
        }
        self.active_tab_id = None;
    }

    pub(super) fn session_profiles(&self) -> HashMap<String, ProfileRecord> {
        match roletab_core::profile::load_profiles_store_result(&self.core.profiles_store_path) {
            Ok(profiles) => profiles.into_iter().map(|p| (p.id.clone(), p)).collect(),
            Err(error) => {
                eprintln!("Gagal memeriksa profil untuk pemulihan sesi: {error}");
                HashMap::new()
            }
        }
    }

    pub(super) fn restore_session_tabs(&mut self, mut session: SavedSession) {
        // Profiles may have changed while the prompt or App Lock was visible.
        let profiles = self.session_profiles();
        session.retain_profiles(|id| profiles.contains_key(id));
        if session.tabs.is_empty() {
            return;
        }
        self.pending_startup_tab = None;
        self.close_all_tabs_silent();
        for t in &session.tabs {
            self.append_tab(Some(profiles[&t.profile_id].clone()), Some(&t.url), true);
            if let Some(last) = self.tabs.last_mut() {
                last.entry.is_pinned = t.is_pinned;
                if !t.title.is_empty() {
                    last.entry.title = t.title.clone();
                }
            }
        }
        let id = self.tabs[session.active_index.unwrap_or(0)].entry.id.clone();
        self.activate_tab_by_id(&id);
    }

    pub(super) fn finish_startup(&mut self) {
        if let Some((pk, eph, u)) = self.pending_startup_tab.take() {
            self.open_tab(pk, eph, u.as_deref());
        }
        for url in std::mem::take(&mut self.pending_external_urls) {
            self.open_external_launch_target(&url);
        }
    }

    /// Reopens the most recently closed regular tab (Ctrl+Shift+T).
    pub(super) fn reopen_closed_tab(&mut self) {
        let profiles = self.session_profiles();
        self.closed_tabs.retain(|tab| profiles.contains_key(&tab.profile_id));
        let Some(closed) = self.closed_tabs.pop() else {
            self.action_notice =
                Some("Tidak ada tab tertutup yang dapat dibuka kembali.".to_string());
            if self.drawer.is_some() {
                self.sync_drawer(false);
            }
            return;
        };
        self.append_tab(Some(profiles[&closed.profile_id].clone()), Some(&closed.url), false);
        if let Some(last) = self.tabs.last_mut() {
            last.entry.is_pinned = closed.is_pinned;
            if !closed.title.is_empty() {
                last.entry.title = closed.title.clone();
            }
        }
        let label = if closed.title.trim().is_empty() {
            closed.url.clone()
        } else {
            closed.title.clone()
        };
        self.action_notice = Some(format!("Tab dibuka kembali: {label}"));
    }

    pub(super) fn lock_browser_now(&mut self) {
        if !self.core.lock.lock() {
            return;
        }
        self.exit_fullscreen(true);
        self.core.passwords.clear_memory_cache();
        self.hide_revealed_password();
        self.lock_error = None;
        self.drawer = None;
        self.drawer_win.hide();
        self.popup.hide();
        self.menu_ctx = None;
        self.tooltip_key = None;
        self.find_open = false;
        unsafe {
            let _ = SetWindowTextW(self.lock_edit, w!(""));
        }
        self.layout_children();
        unsafe {
            let _ = SetFocus(Some(self.lock_edit));
        }
        self.repaint();
    }

    pub(super) fn try_unlock_browser(&mut self) {
        let pw = get_edit_text(self.lock_edit);
        unsafe {
            let _ = SetWindowTextW(self.lock_edit, w!(""));
        }
        match self.core.lock.verify_and_unlock(&pw, unix_now_secs()) {
            Ok(()) => {
                self.lock_error = None;
                unsafe {
                    let _ = ShowWindow(self.lock_edit, SW_HIDE);
                    let _ = ShowWindow(self.url_edit, SW_SHOW);
                }
                // Audit item 15: offer session restore right after unlock.
                if self.pending_session_restore.is_some() {
                    self.queue_session_restore_modal();
                } else {
                    self.finish_startup();
                }
                self.sync_url_edit();
                self.layout_children();
                self.sync_universal_audio();
                if let Some(id) = self.active_tab_id.clone() {
                    if let Some(ctrl) = self.controllers.borrow().get(&id).cloned() {
                        ctrl.focus();
                    }
                } else {
                    unsafe {
                        let _ = SetFocus(Some(self.url_edit));
                    }
                }
                self.repaint();
            }
            Err(err) => {
                self.lock_error = Some(err);
                unsafe {
                    let _ = SetFocus(Some(self.lock_edit));
                }
                self.repaint();
            }
        }
    }

    /// Publishes each tab's Dual-View state to its WebView2 controllers so
    /// the bridge handler can reject sync messages unless Dual-View is
    /// actually active for that tab (audit item 6).
    pub(super) fn refresh_sync_bridge_flags(&self) {
        let flags: Vec<(String, bool)> = self
            .tabs
            .iter()
            .map(|t| (t.entry.id.clone(), t.split.enabled))
            .collect();
        let ctrls = self.controllers.borrow();
        for (tab_id, enabled) in &flags {
            if let Some(c) = ctrls.get(tab_id) {
                c.set_dual_view_active(*enabled);
            }
            let mkey = mobile_ctrl_key(tab_id);
            if let Some(c) = ctrls.get(&mkey) {
                c.set_dual_view_active(*enabled);
            }
        }
    }
}
