use super::*;

impl BrowserWindow {
    pub(super) fn write_profile_dns_to_disk(&self, pid: &str) {
        if let Some(rec) = find_profile_record(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            pid,
        ) {
            let dir = profile_data_dir(&self.core.profiles_dir, &rec.id);
            let tpl = resolve_profile_dns_template(&rec.dns_mode, rec.dns_template.as_deref())
                .ok()
                .flatten();
            let _ = write_profile_local_state_dns(&dir, tpl.as_deref());
        }
    }

    pub(super) fn apply_profile_dns_update(
        &mut self,
        pid: &str,
        mode: DnsMode,
        custom_tpl: Option<&str>,
    ) -> Result<(), String> {
        let updated = update_profile_dns_record(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            pid,
            mode,
            custom_tpl,
        )?;
        let dir = profile_data_dir(&self.core.profiles_dir, &updated.id)
            .display()
            .to_string();
        let has_live_ctrl = self.tabs.iter().any(|t| {
            !t.entry.is_ephemeral
                && t.entry.profile_id == updated.id
                && self.controllers.borrow().contains_key(&t.entry.id)
        });
        if !has_live_ctrl && !self.env_cache.is_live(&dir) {
            self.env_cache.invalidate(&dir);
            let tpl = resolve_profile_dns_template(&updated.dns_mode, updated.dns_template.as_deref())
                .ok()
                .flatten();
            let _ = write_profile_local_state_dns(&PathBuf::from(&dir), tpl.as_deref());
            self.pending_dns_profiles.remove(&updated.id);
        } else {
            self.pending_dns_profiles.insert(updated.id);
        }
        Ok(())
    }

    pub(super) fn apply_profile_proxy_update(
        &mut self,
        pid: &str,
        mode: ProxyMode,
        raw_addr: Option<&str>,
    ) -> Result<(), String> {
        let existing = find_profile_record(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            pid,
        )
        .ok_or_else(|| "Profil tidak ditemukan".to_string())?;
        let updated = update_profile_record(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            pid,
            &existing.name,
            None,
            None,
            Some(mode),
            Some(raw_addr.unwrap_or("").to_string()),
        )?;
        let next_proxy = build_profile_proxy_url(&updated.proxy_mode, updated.proxy_address.as_deref())
            .ok()
            .flatten()
            .map(|u| u.to_string());
        for t in &mut self.tabs {
            if !t.entry.is_ephemeral && t.entry.profile_id == updated.id {
                t.proxy_url = next_proxy.clone();
            }
        }
        let dir = profile_data_dir(&self.core.profiles_dir, &updated.id)
            .display()
            .to_string();
        let has_live_ctrl = self.tabs.iter().any(|t| {
            !t.entry.is_ephemeral
                && t.entry.profile_id == updated.id
                && self.controllers.borrow().contains_key(&t.entry.id)
        });
        if !has_live_ctrl && !self.env_cache.is_live(&dir) {
            self.env_cache.invalidate(&dir);
            self.pending_proxy_profiles.remove(&updated.id);
        } else {
            self.pending_proxy_profiles.insert(updated.id);
        }
        Ok(())
    }

    pub(super) fn flush_pending_dns_and_spawn(&mut self, pid: &str, target_tab_id: &str) {
        let dir = profile_data_dir(&self.core.profiles_dir, pid)
            .display()
            .to_string();
        let mut affected_tabs = Vec::new();
        for t in &mut self.tabs {
            if !t.entry.is_ephemeral && t.entry.profile_id == pid {
                affected_tabs.push(t.entry.id.clone());
                if t.entry.id != target_tab_id {
                    t.entry.is_sleeping = true;
                    t.entry.is_loading = false;
                    t.entry.is_playing_audio = false;
                } else {
                    t.entry.is_sleeping = false;
                    t.entry.crash_kind = None;
                }
            }
        }
        {
            let mut ctrls = self.controllers.borrow_mut();
            for tid in affected_tabs {
                if let Some(c) = ctrls.remove(&tid) {
                    c.close();
                }
                if let Some(mc) = ctrls.remove(&mobile_ctrl_key(&tid)) {
                    mc.close();
                }
            }
        }
        self.env_cache.invalidate(&dir);
        if !self.env_cache.is_live(&dir) {
            self.write_profile_dns_to_disk(pid);
            self.pending_dns_profiles.remove(pid);
            self.pending_proxy_profiles.remove(pid);
            self.spawn_webview_for(target_tab_id);
        } else if !self
            .pending_dns_respawns
            .iter()
            .any(|(_, _, tid)| tid == target_tab_id)
        {
            self.pending_dns_respawns
                .push((dir, pid.to_string(), target_tab_id.to_string()));
        }
        self.layout_children();
        self.sync_drawer(false);
        self.repaint();
    }

    pub(super) fn is_tab_webview_visible(&self, entry: &TabEntry) -> bool {
        self.active_tab_id.as_deref() == Some(entry.id.as_str())
            && !entry.is_sleeping
            && entry.crash_kind.is_none()
            && !is_blank_url(&entry.url)
    }

    pub(super) fn spawn_webview_for(&self, tab_id: &str) {
        let Some(t) = self.tabs.iter().find(|x| x.entry.id == tab_id) else {
            return;
        };
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let (bounds, zoom_factor) = if let Some(sl) = self.active_split_layout(t) {
            (
                logical_to_px_rect(split_rect_to_logical(sl.desktop), dpi),
                sl.desktop_zoom,
            )
        } else {
            (self.viewport_px_rect(), t.entry.zoom_factor)
        };
        let download_prefs_provider = self.make_download_prefs_provider();
        let core_ref = self.core.clone();
        let provider: Rc<dyn Fn() -> Vec<(String, String, bool)>> = Rc::new(move || {
            let def = core_ref.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
            sync_profiles_store(
                &core_ref.profiles_dir,
                &core_ref.profiles_store_path,
                &core_ref.profile_names_path,
                def.as_deref(),
            )
            .into_iter()
            .map(|p| (p.id, p.name, false))
            .collect()
        });

        create_tab_webview(
            self.hwnd,
            self.tx.clone(),
            self.env_cache.clone(),
            self.controllers.clone(),
            provider,
            TabSpawnParams {
                tab_id: t.entry.id.clone(),
                profile_id: t.entry.profile_id.clone(),
                profile_name: t.entry.profile_key.clone(),
                profile_color: t.entry.profile_color.clone(),
                is_ephemeral: t.entry.is_ephemeral,
                data_dir: t.data_dir.clone(),
                proxy_url: t.proxy_url.clone(),
                initial_url: t.entry.url.clone(),
                download_prefs_provider,
                bounds,
                visible: self.is_tab_webview_visible(&t.entry),
                zoom_factor,
                bg_color: palette_bg_rgb(&self.palette),
                mobile_emulation: None,
                mobile_sim: if self.is_dev_mode() && t.mobile_sim.enabled {
                    Some(t.mobile_sim.clone())
                } else {
                    None
                },
                install_dev_hooks: self.is_dev_mode(),
                core: self.core.clone(),
            },
        );

        if self.is_dev_mode() && t.split.enabled && !is_blank_url(&t.entry.url) {
            self.spawn_mobile_webview_for(tab_id);
        }
    }

    pub(super) fn make_download_prefs_provider(&self) -> Arc<dyn Fn(&str) -> DownloadDispatchPrefs> {
        let core_dl = self.core.clone();
        Arc::new(move |profile_name: &str| {
            let base = core_dl.effective_downloads_dir();
            let prefs = core_dl.preferences.lock().unwrap_or_else(|e| e.into_inner());
            let target_dir = resolve_download_target_dir(
                &base,
                profile_name,
                prefs.group_downloads_by_profile,
            );
            DownloadDispatchPrefs {
                target_dir,
                segmented_enabled: prefs.segmented_downloads_enabled,
                threads: prefs.download_threads,
                torrent_enabled: prefs.torrent.enabled,
            }
        })
    }

    pub(super) fn download_notifier(&self) -> Arc<dyn Fn() + Send + Sync> {
        let hwnd_raw = self.hwnd.0 as isize;
        let tx = self.tx.clone();
        Arc::new(move || {
            post_event(
                HWND(hwnd_raw as *mut _),
                &tx,
                AppEvent::DownloadListChanged,
            );
        })
    }

    pub(super) fn configured_download_threads(&self) -> u8 {
        let p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
        if p.segmented_downloads_enabled {
            p.download_threads.max(1)
        } else {
            1
        }
    }

    pub(super) fn resolve_download_target_context(
        &self,
        tab_id: Option<&str>,
    ) -> (String, String, String, String, bool, Option<String>, PathBuf, u8) {
        let tab = tab_id
            .and_then(|id| self.tabs.iter().find(|t| t.entry.id == id))
            .or_else(|| self.active_tab());
        let (tid, profile_id, profile_name, profile_color, is_ephemeral, proxy_url) =
            if let Some(t) = tab {
                (
                    t.entry.id.clone(),
                    t.entry.profile_id.clone(),
                    t.entry.profile_key.clone(),
                    t.entry.profile_color.clone(),
                    t.entry.is_ephemeral,
                    t.proxy_url.clone(),
                )
            } else {
                let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
                let rec = sync_profiles_store(
                    &self.core.profiles_dir,
                    &self.core.profiles_store_path,
                    &self.core.profile_names_path,
                    def.as_deref(),
                )
                .into_iter()
                .next();
                if let Some(p) = rec {
                    let px = build_profile_proxy_url(&p.proxy_mode, p.proxy_address.as_deref())
                        .ok()
                        .flatten()
                        .map(|u| u.to_string());
                    (String::new(), p.id, p.name, p.color, false, px)
                } else {
                    (
                        String::new(),
                        "ephemeral".into(),
                        "Ephemeral".to_string(),
                        EPHEMERAL_BADGE_COLOR.into(),
                        true,
                        None,
                    )
                }
            };
        let base = self.core.effective_downloads_dir();
        let prefs = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
        let dir = resolve_download_target_dir(&base, &profile_name, prefs.group_downloads_by_profile);
        let th = if prefs.segmented_downloads_enabled {
            prefs.download_threads.max(1)
        } else {
            1
        };
        (
            tid,
            profile_id,
            profile_name,
            profile_color,
            is_ephemeral,
            proxy_url,
            dir,
            th,
        )
    }

    pub(super) fn restart_download_entry(&mut self, entry: DownloadEntry, reuse_id: bool) {
        if !(entry.url.starts_with("http://") || entry.url.starts_with("https://")) {
            return;
        }
        let proxy_url = self.profile_proxy_url_string(&entry.profile_id, entry.is_ephemeral);
        let threads = self.configured_download_threads();
        let target_dir = PathBuf::from(&entry.path)
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| {
                let base = self.core.effective_downloads_dir();
                let g = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).group_downloads_by_profile;
                resolve_download_target_dir(&base, &entry.profile_name, g)
            });
        let old_id = entry.id.clone();
        self.core.downloads.remove_entry(&old_id);
        let _dl_id = self.core.downloads.start_segmented_download(
            SegmentedDownloadRequest {
                dl_id: reuse_id.then_some(old_id),
                tab_id: entry.tab_id,
                profile_id: entry.profile_id,
                profile_name: entry.profile_name,
                profile_color: entry.profile_color,
                is_ephemeral: entry.is_ephemeral,
                url: entry.url,
                target_dir,
                file_name_override: Some(entry.file_name),
                total_bytes: None,
                supports_range: false,
                threads,
                cookie_header: None,
                user_agent: None,
                proxy_url,
                probe_before_start: true,
            },
            self.download_notifier(),
        );
    }

    pub(super) fn profile_proxy_url_string(&self, profile_id: &str, is_ephemeral: bool) -> Option<String> {
        if is_ephemeral {
            return None;
        }
        let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
        let rec = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def.as_deref(),
        )
        .into_iter()
        .find(|p| p.id == profile_id)?;
        build_profile_proxy_url(&rec.proxy_mode, rec.proxy_address.as_deref())
            .ok()
            .flatten()
            .map(|u| u.to_string())
    }

    pub(super) fn spawn_mobile_webview_for(&self, tab_id: &str) {
        let Some(t) = self.tabs.iter().find(|x| x.entry.id == tab_id) else {
            return;
        };
        if !t.split.enabled {
            return;
        }
        let mobile_key = mobile_ctrl_key(&t.entry.id);
        if self.controllers.borrow().contains_key(&mobile_key) {
            return;
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let sl = compute_split_layout(
            self.viewport_rect_dip.x,
            self.viewport_rect_dip.y,
            self.viewport_rect_dip.w,
            self.viewport_rect_dip.h,
            &t.split,
        );
        let bounds = logical_to_px_rect(split_rect_to_logical(sl.mobile), dpi);
        let mw = sl.mobile.w.round().max(240.0) as u32;
        let mh = sl.mobile.h.round().max(320.0) as u32;
        let download_prefs_provider = self.make_download_prefs_provider();
        let core_ref = self.core.clone();
        let provider: Rc<dyn Fn() -> Vec<(String, String, bool)>> = Rc::new(move || {
            let def = core_ref.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
            sync_profiles_store(
                &core_ref.profiles_dir,
                &core_ref.profiles_store_path,
                &core_ref.profile_names_path,
                def.as_deref(),
            )
            .into_iter()
            .map(|p| (p.id, p.name, false))
            .collect()
        });

        create_tab_webview(
            self.hwnd,
            self.tx.clone(),
            self.env_cache.clone(),
            self.controllers.clone(),
            provider,
            TabSpawnParams {
                tab_id: mobile_key,
                profile_id: t.entry.profile_id.clone(),
                profile_name: t.entry.profile_key.clone(),
                profile_color: t.entry.profile_color.clone(),
                is_ephemeral: t.entry.is_ephemeral,
                data_dir: t.data_dir.clone(),
                proxy_url: t.proxy_url.clone(),
                initial_url: t.entry.url.clone(),
                download_prefs_provider,
                bounds,
                visible: self.is_tab_webview_visible(&t.entry),
                zoom_factor: 1.0,
                bg_color: palette_bg_rgb(&self.palette),
                mobile_emulation: Some((mw, mh, t.split.mobile_ua)),
                mobile_sim: None,
                install_dev_hooks: self.is_dev_mode(),
                core: self.core.clone(),
            },
        );
    }
}
