use super::*;

pub(super) enum MenuContext {
    RolePicker(Vec<(String, String, bool)>),
    TabOverflow,
    TabContext(String),
    ProfileActions(String),
    BookmarkActions(String),
    DownloadItemActions { id: String, is_torrent: bool },
    PasswordPrompt(PendingPasswordSave),
    DevToolsPicker(String),
    DrawerDropdown(DropdownKind),
    MobileSimDropdown(MobileSimDropdownKind),
    AdblockQuick,
}

#[derive(Clone)]

impl BrowserWindow {
    pub(super) fn show_role_picker_menu(&mut self) {
        if self.popup.is_visible() && matches!(self.menu_ctx, Some(MenuContext::RolePicker(_))) {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
        let profiles = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def.as_deref(),
        );
        let mut rows = Vec::new();
        let mut ctx = Vec::new();
        for p in profiles {
            let id = format!("role:{}", p.id);
            ctx.push((id.clone(), p.id.clone(), false));
            rows.push(MenuRow {
                id,
                label: p.name,
                badge_color: Some(p.color),
                is_separator: false,
            });
        }
        rows.push(MenuRow {
            id: "sep".into(),
            label: "".into(),
            badge_color: None,
            is_separator: true,
        });
        rows.push(MenuRow {
            id: "eph".into(),
            label: "Tab Ephemeral Baru".into(),
            badge_color: Some(EPHEMERAL_BADGE_COLOR.into()),
            is_separator: false,
        });
        rows.push(MenuRow {
            id: "create".into(),
            label: "Buat Profil".into(),
            badge_color: None,
            is_separator: false,
        });
        self.menu_ctx = Some(MenuContext::RolePicker(ctx));
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let mut pt = POINT {
            x: dip_to_px(132.0, dpi),
            y: dip_to_px(72.0, dpi),
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut pt);
        }
        self.popup.show_menu(pt.x, pt.y, 210.0, rows);
    }

    pub(super) fn show_overflow_menu(&mut self) {
        if self.popup.is_visible() && matches!(self.menu_ctx, Some(MenuContext::TabOverflow)) {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let mut rows = Vec::new();
        for t in &self.tabs {
            let title = if t.entry.title.trim().is_empty() { &t.entry.url } else { &t.entry.title };
            rows.push(MenuRow {
                id: format!("ovf:{}", t.entry.id),
                label: format!("[{}] {}", t.entry.profile_key, title),
                badge_color: Some(t.entry.profile_color.clone()),
                is_separator: false,
            });
        }
        self.menu_ctx = Some(MenuContext::TabOverflow);
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let w_dip = px_to_dip(rc.right - rc.left, dpi);
        let mut pt = POINT {
            x: dip_to_px((w_dip - 260.0).max(20.0), dpi),
            y: dip_to_px(38.0, dpi),
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut pt);
        }
        self.popup.show_menu(pt.x, pt.y, 250.0, rows);
    }

    pub(super) fn show_tab_context_menu(&mut self, tab_id: String, screen_pt: POINT) {
        let pinned = self
            .tabs
            .iter()
            .find(|t| t.entry.id == tab_id)
            .is_some_and(|t| t.entry.is_pinned);
        let rows = vec![
            MenuRow {
                id: "ctx:pin".into(),
                label: if pinned { "Lepas Sematan" } else { "Sematkan Tab" }.into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "ctx:sleep".into(),
                label: "Sleep Tab".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "ctx:close".into(),
                label: "Tutup Tab".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "ctx:others".into(),
                label: "Tutup Lainnya".into(),
                badge_color: None,
                is_separator: false,
            },
        ];
        self.menu_ctx = Some(MenuContext::TabContext(tab_id));
        self.popup.show_menu(screen_pt.x, screen_pt.y, 170.0, rows);
    }

    pub(super) fn show_devtools_picker_menu(&mut self, tab_id: String) {
        if self.popup.is_visible()
            && matches!(&self.menu_ctx, Some(MenuContext::DevToolsPicker(cur)) if cur == &tab_id)
        {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let rows = vec![
            MenuRow {
                id: "dt:desktop".into(),
                label: "DevTools Desktop".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "dt:mobile".into(),
                label: "DevTools Mobile".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "dt:both".into(),
                label: "Buka Keduanya".into(),
                badge_color: None,
                is_separator: false,
            },
        ];
        self.menu_ctx = Some(MenuContext::DevToolsPicker(tab_id));
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let w_dip = px_to_dip((rc.right - rc.left).max(1), dpi);
        let density = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).ui_density;
        let (tab_h, bar_h) = shell_metrics(density);
        let mut pt = POINT {
            x: dip_to_px((w_dip - 188.0).max(12.0), dpi),
            y: dip_to_px(tab_h + bar_h + 2.0, dpi),
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut pt);
        }
        self.popup.show_menu(pt.x, pt.y, 178.0, rows);
    }

    pub(super) fn show_profile_actions_menu(&mut self, pid: String, screen_x: i32, screen_y: i32) {
        if self.popup.is_visible()
            && matches!(&self.menu_ctx, Some(MenuContext::ProfileActions(cur)) if cur == &pid)
        {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let is_default = find_profile_record(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            &pid,
        )
        .is_some_and(|r| r.is_default);
        let rows = vec![
            MenuRow {
                id: "pa:open".into(),
                label: "Tab Baru".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "pa:edit".into(),
                label: "Edit Profil".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "pa:dns".into(),
                label: "Atur DNS".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "pa:proxy".into(),
                label: "Atur Proxy".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "pa:default".into(),
                label: if is_default { "Hapus Default" } else { "Set Profil Default" }.into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "pa:export".into(),
                label: "Ekspor Zip".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "pa:clear_cache".into(),
                label: "Clear Cache".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "pa:clear".into(),
                label: "Bersihkan Data".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "sep".into(),
                label: String::new(),
                badge_color: None,
                is_separator: true,
            },
            MenuRow {
                id: "pa:delete".into(),
                label: "Hapus Profil".into(),
                badge_color: None,
                is_separator: false,
            },
        ];
        self.menu_ctx = Some(MenuContext::ProfileActions(pid));
        self.popup.show_menu(screen_x, screen_y, 190.0, rows);
    }
}
