use super::*;

impl BrowserWindow {
    pub(super) fn da_g4(&mut self, da: DrawerAction) {
        match da {
            DrawerAction::WorkspaceCreate => {
                let name = self.drawer_win.read_edit_text();
                let entries: Vec<TabEntry> = self.tabs.iter().map(|t| t.entry.clone()).collect();
                let specs = specs_from_open_tabs(&entries);
                match create_workspace_preset(&self.core.workspaces_path, &name, specs, None) {
                    Ok(_) => {
                        self.drawer_win.clear_edit();
                        self.action_notice = Some("Workspace dibuat.".into());
                    }
                    Err(e) => {
                        self.action_notice = Some(format!("Gagal membuat workspace: {e}"));
                    }
                }
                self.sync_drawer(false);
            }
            DrawerAction::WorkspaceLaunch(ws_id) => {
                if let Some(ws) = load_workspaces(&self.core.workspaces_path).into_iter().find(|w| w.id == ws_id) {
                    for s in ws.tabs {
                        let key = if s.is_ephemeral { "ephemeral".into() } else { s.profile_id };
                        self.open_tab(key, s.is_ephemeral, Some(&s.url));
                    }
                }
            }
            DrawerAction::WorkspaceDelete(ws_id) => {
                if let Err(e) = delete_workspace_preset(&self.core.workspaces_path, &ws_id) {
                    self.action_notice = Some(format!("Gagal menghapus workspace: {e}"));
                } else {
                    self.action_notice = Some("Workspace dihapus.".into());
                }
                self.sync_drawer(false);
            }
            DrawerAction::TabSleep(tid) => {
                self.sleep_tab(&tid);
                self.sync_drawer(false);
            }
            DrawerAction::ProfileSetDnsPreset(pid, mode) => {
                if let Err(e) = self.apply_profile_dns_update(&pid, mode, None) {
                    self.action_notice = Some(format!("Gagal menerapkan DNS profil: {e}"));
                }
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::ProfileEditDnsCustom(pid) => {
                self.pending_modal = Some(PendingModal::EditProfileDns {
                    profile_id: pid,
                    force_custom: true,
                });
            }
            DrawerAction::ProfileSetProxyDirect(pid) => {
                if let Err(e) = self.apply_profile_proxy_update(&pid, ProxyMode::Direct, None) {
                    self.action_notice = Some(format!("Gagal menerapkan proxy profil: {e}"));
                }
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::ProfileEditProxy(pid, force_mode) => {
                self.pending_modal = Some(PendingModal::EditProfileProxy {
                    profile_id: pid,
                    force_mode,
                });
            }
            DrawerAction::PasswordAddOpen(pid) => {
                self.pending_modal = Some(PendingModal::AddCredential(pid));
            }
            DrawerAction::PasswordFill(entry_id) => {
                if let (Some(pid), Some(tab)) = (self.target_monitor_profile_id(), self.active_tab()) {
                    let tab_id = tab.entry.id.clone();
                    if !tab.entry.is_ephemeral && tab.entry.profile_id == pid {
                        if let Some(entry) = self
                            .core
                            .passwords
                            .list_for_profile(&pid)
                            .into_iter()
                            .find(|e| e.id == entry_id)
                        {
                            if let Some(ctrl) = self.controllers.borrow().get(&tab_id) {
                                ctrl.fill_credentials(&entry.origin, &entry.username, &entry.password);
                            }
                        }
                    }
                }
            }
            DrawerAction::PasswordToggleReveal(entry_id) => {
                if self.revealed_password_id.as_deref() == Some(entry_id.as_str()) {
                    self.hide_revealed_password();
                } else {
                    self.show_revealed_password(entry_id);
                }
                self.sync_drawer(false);
            }
            DrawerAction::PasswordCopy(entry_id) => {
                if let Some(pid) = self.target_monitor_profile_id() {
                    if let Some(entry) = self
                        .core
                        .passwords
                        .list_for_profile(&pid)
                        .into_iter()
                        .find(|e| e.id == entry_id)
                    {
                        copy_text_to_clipboard(self.hwnd, &entry.password);
                        // Audit item 10: schedule auto-clear; the timer only
                        // empties the clipboard if it still holds this text.
                        self.clipboard_secret = Some(entry.password.clone());
                        unsafe {
                            let _ = SetTimer(
                                Some(self.hwnd),
                                TIMER_CLIPBOARD_CLEAR,
                                (CLIPBOARD_SECRET_SECS * 1000) as u32,
                                None,
                            );
                        }
                    }
                }
            }
            DrawerAction::PasswordDelete(pid, entry_id) => {
                // Audit item 10: deletion requires explicit confirmation.
                if let Some(entry) = self
                    .core
                    .passwords
                    .list_for_profile(&pid)
                    .into_iter()
                    .find(|e| e.id == entry_id)
                {
                    self.pending_modal = Some(PendingModal::ConfirmDeletePassword {
                        profile_id: pid,
                        entry_id: entry.id.clone(),
                        origin: entry.origin.clone(),
                        username: entry.username.clone(),
                    });
                }
            }
            DrawerAction::PasswordVaultReset(pid) => {
                match self.core.passwords.reset_vault(&pid) {
                    Ok(()) => {
                        self.hide_revealed_password();
                        self.action_notice = Some("Brankas sandi direset.".into());
                    }
                    Err(e) => {
                        eprintln!("ERROR reset brankas sandi: {e}");
                        self.action_notice = Some(format!("Gagal mereset brankas sandi: {e}"));
                    }
                }
                self.sync_drawer(false);
            }
            DrawerAction::PasswordResetNever(pid) => {
                match self.core.passwords.clear_never_origins(&pid) {
                    Ok(()) => {
                        self.action_notice =
                            Some("Daftar origin tidak-pernah-simpan dibersihkan.".into());
                    }
                    Err(e) => {
                        self.action_notice =
                            Some(format!("Gagal membersihkan daftar never-save: {e}"));
                    }
                }
                self.sync_drawer(false);
            }
            _ => {}
        }
    }

    pub(super) fn da_g5(&mut self, da: DrawerAction) {
        match da {
            DrawerAction::ToggleSoundMuted => {
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.sound_muted = !p.sound_muted;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_universal_audio();
                self.layout_children();
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::SetSoundVolume(vol) => {
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.set_sound_volume(vol);
                    if vol > 0 && p.sound_muted {
                        p.sound_muted = false;
                    }
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_universal_audio();
                self.layout_children();
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::LockSetupOpen => {
                self.pending_modal = Some(PendingModal::LockSetup(None));
            }
            DrawerAction::LockNow => {
                self.lock_browser_now();
            }
            DrawerAction::LockChangeOpen => {
                self.pending_modal = Some(PendingModal::LockChange(None));
            }
            DrawerAction::LockDisableOpen => {
                self.pending_modal = Some(PendingModal::LockDisable(None));
            }
            DrawerAction::DefaultBrowserOpenSettings => {
                match open_windows_default_apps_settings() {
                    Ok(()) => {
                        self.default_browser_status = query_default_browser_status();
                        self.default_browser_notice =
                            Some("Pilih Browserin di Setelan Windows yang terbuka.".into());
                    }
                    Err(e) => {
                        self.default_browser_notice = Some(e);
                    }
                }
                self.sync_drawer(false);
            }
            DrawerAction::DefaultBrowserUnregister => {
                self.pending_modal = Some(PendingModal::ConfirmDefaultBrowserUnregister);
            }
            DrawerAction::OpenDropdown(_) => {}
            DrawerAction::AdblockAddWhitelist => {
                self.pending_modal = Some(PendingModal::AddAdblockWhitelist(None));
            }
            DrawerAction::AdblockRemoveWhitelist(dom) => {
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    if remove_whitelist(&mut p.adblock.whitelist, &dom) {
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                }
                self.sync_all_adblock_shields();
                self.reload_active_if_web();
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::SitePermissionRevoke(origin, kind) => {
                let pid = self
                    .monitor_dns_profile_id
                    .clone()
                    .filter(|pid| !pid.trim().is_empty())
                    .or_else(|| {
                        self.active_tab().and_then(|t| {
                            if t.entry.is_ephemeral {
                                None
                            } else {
                                Some(t.entry.profile_id.clone())
                            }
                        })
                    });
                if let Some(pid) = pid {
                    if let Err(e) = self
                        .core
                        .site_permissions_for(&pid)
                        .lock()
                        .unwrap()
                        .revoke(&origin, &kind)
                    {
                        eprintln!("ERROR mencabut izin situs: {e}");
                    }
                }
                self.sync_drawer(false);
                self.repaint();
            }
            _ => {}
        }
    }

    pub(super) fn da_g6(&mut self, da: DrawerAction) {
        match da {
            DrawerAction::DevClearQuery => {
                self.drawer_win.clear_edit();
                self.dev_query.clear();
                self.sync_drawer(false);
            }
            DrawerAction::DevToggleTool(tid) => {
                if !self.is_dev_mode() {
                    return;
                }
                match tid {
                    DevToolId::DualView => {
                        let cur = self.active_tab().is_some_and(|t| t.split.enabled);
                        self.set_active_split_enabled(!cur);
                        if !cur {
                            self.dev_active_config_tab = DevToolId::DualView;
                        }
                        self.sync_drawer(false);
                    }
                    DevToolId::MobileSimulator => {
                        let cur = self.active_tab().is_some_and(|t| t.mobile_sim.enabled);
                        self.set_active_mobile_sim_enabled(!cur);
                    }
                    DevToolId::DevTools => {
                        self.handle_action(HitAction::DevTools);
                    }
                }
            }
            DrawerAction::DevSelectConfigTab(tid) => {
                self.dev_active_config_tab = tid;
                self.sync_drawer(false);
            }
            DrawerAction::DevSplitToggleSyncScroll => {
                self.handle_action(HitAction::SplitToggleSyncScroll);
            }
            DrawerAction::DevSplitToggleSyncInput => {
                self.handle_action(HitAction::SplitToggleSyncInput);
            }
            DrawerAction::DevSplitToggleSyncClick => {
                self.handle_action(HitAction::SplitToggleSyncClick);
            }
            DrawerAction::DevSplitToggleMobileUa => {
                self.handle_action(HitAction::SplitToggleMobileUa);
            }
            DrawerAction::DevOpenDevTools => {
                self.handle_action(HitAction::DevTools);
            }
            DrawerAction::CheckUpdate => {
                self.update_status = "Memeriksa pembaruan...".into();
                self.update_percent = None;
                check_github_release_async(env!("CARGO_PKG_VERSION").into(), self.hwnd, self.tx.clone());
                self.sync_drawer(false);
            }
            DrawerAction::InstallUpdate => {
                if let Some(up) = &self.update_result {
                    if let Some(url) = &up.download_url {
                        let name = up.asset_name.clone().unwrap_or_else(|| "Browserin-update.zip".into());
                        let checksums_url = up.checksums_url.clone();
                        self.update_status = "Mengunduh pembaruan...".into();
                        self.update_percent = Some(0);
                        download_update_async(url.clone(), name, checksums_url, self.hwnd, self.tx.clone());
                        self.sync_drawer(false);
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn da_g7(&mut self, da: DrawerAction) {
        match da {
            DrawerAction::AiAskAboutActivePage => {
                self.request_ai_page_context(AiContextMode::Text);
            }
            DrawerAction::AiImageFromActivePage => {
                self.request_ai_page_context(AiContextMode::Image);
            }
            DrawerAction::SelectAiTab(sub) => {
                self.ai_subtab = sub;
                self.sync_drawer(false);
            }
            DrawerAction::AiSendCurrent => {
                let prompt = self.drawer_win.read_edit_text();
                let prompt = prompt.trim().to_string();
                if prompt.is_empty() {
                    self.action_notice =
                        Some("Tulis prompt dulu di kotak atas.".into());
                } else {
                    self.drawer_win.clear_edit();
                    match self.ai_subtab {
                        AiSubTab::Chat => self.ai_send_chat(&prompt),
                        AiSubTab::Image => self.ai_send_image(&prompt),
                    }
                }
                self.sync_drawer(false);
            }
            DrawerAction::AiStopCurrent => {
                self.ai_stop_current();
                self.sync_drawer(false);
            }
            DrawerAction::AiOpenGeneratorTab => {
                // Manual fallback: open the generator as a visible
                // tab (e.g. when the hidden controller path fails),
                // carrying the last prompt when it fits in a URL.
                let (pid, eph) = self.ai_profile_pair();
                let url = match self.ai_subtab {
                    AiSubTab::Chat => {
                        let last = self.ai_chat.iter().rev().find(|e| e.user).map(|e| e.text.clone());
                        match last {
                            Some(p) if p.chars().count() <= 3000 => build_ai_text_url(&p),
                            _ => AI_TEXT_GENERATOR_URL.to_string(),
                        }
                    }
                    AiSubTab::Image => {
                        if self.ai_last_image_prompt.is_empty() {
                            AI_IMAGE_GENERATOR_URL.to_string()
                        } else {
                            build_ai_image_url(&self.ai_last_image_prompt.clone())
                        }
                    }
                };
                self.drawer = None;
                self.drawer_win.hide();
                self.layout_children();
                self.open_tab(pid, eph, Some(&url));
            }
            DrawerAction::AiOpenImageFile(path) => {
                let p = PathBuf::from(&path);
                match local_path_to_file_url(&p) {
                    Ok(file_url) => {
                        self.drawer = None;
                        self.drawer_win.hide();
                        self.layout_children();
                        self.open_tab("ephemeral".to_string(), true, Some(&file_url));
                    }
                    Err(e) => {
                        eprintln!("AI image: gagal membuka berkas hasil: {e}");
                        self.action_notice =
                            Some(format!("Gagal membuka gambar hasil: {e}"));
                        self.sync_drawer(false);
                    }
                }
            }
        }
    }

            _ => {}
        }
    }

}
