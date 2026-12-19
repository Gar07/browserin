use super::*;

impl BrowserWindow {
    pub fn open_tab(&mut self, profile_key: String, is_ephemeral: bool, target_url: Option<&str>) {
        let tab_id = format!("tab-{}", uuid::Uuid::new_v4().simple());
        let (prof_id, display_name, color, data_dir, proxy_url, default_url, effective_ephemeral) = if is_ephemeral {
            // The ephemeral *controller* runs in WebView2 in-private mode, so
            // session data (cookies, storage, cache) lives in memory and is
            // never written to disk. `data_dir` remains only as the
            // environment cache key / lifecycle handle; the folder is
            // deliberately NOT pre-created here (audit item 7).
            let dir = self.core.ephemeral_dir.join(&tab_id);
            (
                format!("ephemeral-{tab_id}"),
                "Ephemeral".to_string(),
                EPHEMERAL_BADGE_COLOR.to_string(),
                dir.display().to_string(),
                None,
                None,
                true,
            )
        } else {
            // Audit item 19: an unknown profile key must NEVER silently
            // create a new profile (or panic). Fall back to the existing
            // default/first profile; only a genuine first run (empty
            // store) bootstraps "Default", and if even that fails the tab
            // opens ephemeral instead of unwrapping a panic.
            let rec_opt = match find_profile_record(
                &self.core.profiles_dir,
                &self.core.profiles_store_path,
                &self.core.profile_names_path,
                &profile_key,
            ) {
                Some(r) => Some(r),
                None => {
                    let def_pref = self
                        .core
                        .preferences
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .default_profile
                        .clone();
                    let list = sync_profiles_store(
                        &self.core.profiles_dir,
                        &self.core.profiles_store_path,
                        &self.core.profile_names_path,
                        def_pref.as_deref(),
                    );
                    if let Some(r) = list.iter().find(|r| r.is_default).or(list.first()).cloned() {
                        eprintln!(
                            "Profil untuk kunci '{profile_key}' tidak ditemukan; memakai profil existing '{}'.",
                            r.name
                        );
                        Some(r)
                    } else {
                        match create_profile_record(
                            &self.core.profiles_dir,
                            &self.core.profiles_store_path,
                            &self.core.profile_names_path,
                            "Default",
                            None,
                            None,
                        ) {
                            Ok(r) => Some(r),
                            Err(e) => {
                                eprintln!("Gagal membuat profil bootstrap Default: {e}");
                                None
                            }
                        }
                    }
                }
            };
            match rec_opt {
                Some(rec) => {
                    let dir = profile_data_dir(&self.core.profiles_dir, &rec.id);
                    let _ = std::fs::create_dir_all(&dir);
                    let proxy = build_profile_proxy_url(&rec.proxy_mode, rec.proxy_address.as_deref())
                        .ok()
                        .flatten()
                        .map(|u| u.to_string());
                    touch_profile_last_used(&self.core.profiles_store_path, &rec.id);
                    (
                        rec.id,
                        rec.name,
                        rec.color,
                        dir.display().to_string(),
                        proxy,
                        rec.default_url,
                        false,
                    )
                }
                None => {
                    let dir = self.core.ephemeral_dir.join(&tab_id);
                    (
                        format!("ephemeral-{tab_id}"),
                        "Ephemeral".to_string(),
                        EPHEMERAL_BADGE_COLOR.to_string(),
                        dir.display().to_string(),
                        None,
                        None,
                        true,
                    )
                }
            }
        };

        let search_engine = self
            .core
            .preferences
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .search_engine;
        let url = target_url
            .and_then(|u| normalize_address_input_with_engine(u, search_engine).ok())
            .map(|u| u.to_string())
            .or(default_url)
            .unwrap_or_else(|| "about:blank".to_string());

        let initial_title = if is_ai_text_url(&url) {
            "AI Assistant".into()
        } else if is_ai_image_url(&url) {
            "AI Image".into()
        } else if local_media_tab_kind(&url).is_some() {
            extract_local_media_display_title(&url).unwrap_or_else(|| "Media".into())
        } else {
            "Tab Baru".into()
        };

        let entry = TabEntry {
            id: tab_id.clone(),
            window_label: "main".into(),
            profile_id: prof_id.clone(),
            profile_key: display_name.clone(),
            profile_color: color.clone(),
            is_ephemeral: effective_ephemeral,
            is_sleeping: false,
            is_pinned: false,
            is_playing_audio: false,
            browser_pid: None,
            memory_mb: None,
            zoom_factor: 1.0,
            crash_kind: None,
            last_active_at: unix_now_secs(),
            can_go_back: false,
            can_go_forward: false,
            is_loading: false,
            has_cert_warning: false,
            favicon_url: None,
            title: initial_title,
            url: url.clone(),
        };

        self.tabs.push(LocalTab {
            entry,
            data_dir: data_dir.clone(),
            proxy_url: proxy_url.clone(),
            favicon: None,
            split: ResponsiveSplitConfig::default(),
            sync_guard: UrlSyncGuard::default(),
            last_mobile_emulation: None,
            mobile_sim: MobileSimConfig::default(),
            last_mobile_sim_sig: None,
            adblock_blocked: 0,
        });
        if !effective_ephemeral && self.monitor_dns_profile_id.is_none() {
            self.monitor_dns_profile_id = Some(prof_id.clone());
        }
        self.activate_tab_by_id(&tab_id);
        if !effective_ephemeral && (self.pending_dns_profiles.contains(&prof_id) || self.pending_proxy_profiles.contains(&prof_id)) {
            self.flush_pending_dns_and_spawn(&prof_id, &tab_id);
        } else {
            if !effective_ephemeral && !self.env_cache.is_live(&data_dir) {
                self.write_profile_dns_to_disk(&prof_id);
            }
            self.spawn_webview_for(&tab_id);
        }
        if target_url.is_none() {
            self.focus_url_bar_select_all();
        }
        self.mark_session_dirty();
    }

    pub(super) fn open_external_launch_target(&mut self, url: &str) {
        if local_media_tab_kind(url).is_some() {
            self.open_tab("ephemeral".into(), true, Some(url));
            return;
        }
        let (target, def_pref) = {
            let p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            (p.external_link_target, p.default_profile.clone())
        };
        let list = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def_pref.as_deref(),
        );
        let default_pair = if let Some(p) = list.iter().find(|r| r.is_default).or(list.first()) {
            (p.id.clone(), false)
        } else {
            ("ephemeral".to_string(), true)
        };
        let active_pair = self.active_tab().map(|t| {
            if t.entry.is_ephemeral {
                ("ephemeral".to_string(), true)
            } else {
                (t.entry.profile_id.clone(), false)
            }
        });
        let (dest_id, dest_eph) = resolve_external_link_profile(target, default_pair, active_pair);
        self.open_tab(dest_id, dest_eph, Some(url));
    }

    /// Profile pair for AI tabs: the active tab's profile (so an
    /// ephemeral session stays ephemeral), else the default profile.
}
