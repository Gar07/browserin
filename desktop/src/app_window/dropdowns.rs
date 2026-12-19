use super::*;

impl BrowserWindow {
    pub(super) fn show_drawer_dropdown_menu(
        &mut self,
        kind: DropdownKind,
        anchor_right_x: i32,
        anchor_y: i32,
    ) {
        if self.popup.is_visible()
            && matches!(&self.menu_ctx, Some(MenuContext::DrawerDropdown(cur)) if cur == &kind)
        {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let (prefs, lock_enabled, dot_hex) = {
            let p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            let dot = p.accent_color.clone().unwrap_or_else(|| "#3B82F6".to_string());
            (p.clone(), self.core.lock.is_enabled(), dot)
        };
        let opt = |id: &str, label: &str, active: bool| MenuRow {
            id: id.into(),
            label: label.into(),
            badge_color: if active { Some(dot_hex.clone()) } else { None },
            is_separator: false,
        };
        let rows: Vec<MenuRow> = match &kind {
            DropdownKind::AppMode => vec![
                opt("mode:casual", "Kasual", prefs.app_mode == AppMode::Casual),
                opt("mode:developer", "Developer", prefs.app_mode == AppMode::Developer),
            ],
            DropdownKind::Theme => vec![
                opt("theme:system", "Sistem", prefs.theme == ThemeMode::System),
                opt("theme:dark", "Gelap", prefs.theme == ThemeMode::Dark),
                opt("theme:light", "Terang", prefs.theme == ThemeMode::Light),
                opt("theme:contrast", "Kontras Tinggi", prefs.theme == ThemeMode::HighContrast),
            ],
            DropdownKind::Density => vec![
                opt("dens:comfortable", "Nyaman", prefs.ui_density == UiDensity::Comfortable),
                opt("dens:compact", "Ringkas", prefs.ui_density == UiDensity::Compact),
            ],
            DropdownKind::SleepMinutes => [0_u32, 5, 15, 30, 60]
                .into_iter()
                .map(|m| {
                    let lbl = if m == 0 { "Mati".into() } else { format!("{m} menit") };
                    opt(&format!("sleep:{m}"), &lbl, prefs.sleep_idle_minutes == m)
                })
                .collect(),
            DropdownKind::SaveHistory => vec![
                opt("hist:on", "Aktif", prefs.save_history),
                opt("hist:off", "Mati", !prefs.save_history),
            ],
            DropdownKind::HistoryRetention => [7_u32, 30, 90, 0]
                .into_iter()
                .map(|d| {
                    let lbl = if d == 0 { "Selamanya".into() } else { format!("{d} Hari") };
                    opt(&format!("ret:{d}"), &lbl, prefs.history_retention_days == d)
                })
                .collect(),
            DropdownKind::SavePasswords => vec![
                opt("pw:on", "Aktif", prefs.save_passwords),
                opt("pw:off", "Mati", !prefs.save_passwords),
            ],
            DropdownKind::CacheLimitMb => [0_u32, 64, 128, 256, 512]
                .into_iter()
                .map(|mb| opt(&format!("ccl:{mb}"), &format_cache_limit_label(mb), normalize_cache_limit_mb(prefs.cache_limit_mb) == mb))
                .collect(),
            DropdownKind::AdblockEnabled => vec![
                opt("ab:on", "Aktif", prefs.adblock.enabled),
                opt("ab:off", "Mati", !prefs.adblock.enabled),
            ],
            DropdownKind::AdblockLevel => vec![
                opt(
                    "ablvl:aggr",
                    "Agresif (Rekomendasi)",
                    prefs.adblock.level == AdblockLevel::Aggressive,
                ),
                opt(
                    "ablvl:std",
                    "Standar",
                    prefs.adblock.level == AdblockLevel::Standard,
                ),
            ],
            DropdownKind::AdblockCosmetic => vec![
                opt("abc:on", "Aktif", prefs.adblock.cosmetic_enabled),
                opt("abc:off", "Mati", !prefs.adblock.cosmetic_enabled),
            ],
            DropdownKind::DownloadsDir => vec![
                opt("dldir:pick", "Pilih Folder", prefs.downloads_dir.is_some()),
                opt("dldir:reset", "Bawaan OS", prefs.downloads_dir.is_none()),
            ],
            DropdownKind::GroupDownloads => vec![
                opt("dlgrp:on", "Aktif", prefs.group_downloads_by_profile),
                opt("dlgrp:off", "Mati", !prefs.group_downloads_by_profile),
            ],
            DropdownKind::SegmentedDownloads => vec![
                opt("dlseg:on", "Aktif", prefs.segmented_downloads_enabled),
                opt("dlseg:off", "Mati", !prefs.segmented_downloads_enabled),
            ],
            DropdownKind::DownloadThreads => [1_u8, 4, 8]
                .into_iter()
                .map(|t| opt(&format!("dlth:{t}"), &format!("{t} Thread"), prefs.download_threads == t))
                .collect(),
            DropdownKind::OpenMediaInTab => vec![
                opt("openmedia:tab", "Tab Browserin", prefs.open_downloaded_media_in_tab),
                opt("openmedia:os", "Aplikasi OS", !prefs.open_downloaded_media_in_tab),
            ],
            DropdownKind::TorrentEnabled => vec![
                opt("toren:on", "Aktif", prefs.torrent.enabled),
                opt("toren:off", "Mati", !prefs.torrent.enabled),
            ],
            DropdownKind::TorrentAutoStop => vec![
                opt("torstop:on", "Ya", prefs.torrent.auto_stop_seed),
                opt("torstop:off", "Tidak", !prefs.torrent.auto_stop_seed),
            ],
            DropdownKind::TorrentDht => {
                let has_socks = prefs
                    .torrent
                    .socks5_proxy
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty());
                let eff_on = prefs.torrent.enable_dht && !has_socks;
                vec![
                    opt("tordht:on", "Aktif", eff_on),
                    opt("tordht:off", "Mati", !eff_on),
                ]
            }
            DropdownKind::TorrentMaxDown => [
                (0_u32, "Bebas"),
                (512, "512 KB/s"),
                (1024, "1 MB/s"),
                (5120, "5 MB/s"),
                (10240, "10 MB/s"),
            ]
            .into_iter()
            .map(|(k, lbl)| opt(&format!("tordn:{k}"), lbl, prefs.torrent.max_download_kbps == k))
            .collect(),
            DropdownKind::TorrentMaxUp => [
                (0_u32, "Bebas"),
                (128, "128 KB/s"),
                (512, "512 KB/s"),
                (1024, "1 MB/s"),
            ]
            .into_iter()
            .map(|(k, lbl)| opt(&format!("torup:{k}"), lbl, prefs.torrent.max_upload_kbps == k))
            .collect(),
            DropdownKind::TorrentProxy => {
                let has_socks = prefs
                    .torrent
                    .socks5_proxy
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty());
                vec![
                    opt("torpx:edit", "Atur SOCKS5", has_socks),
                    opt("torpx:direct", "Direct", !has_socks),
                ]
            }
            DropdownKind::SoundMuted => vec![
                opt("sndmute:off", "Aktif", !prefs.sound_muted),
                opt("sndmute:on", "Dibisukan", prefs.sound_muted),
            ],
            DropdownKind::SoundVolume => {
                let presets = [0_u8, 25, 50, 75, 100];
                let is_custom = !presets.contains(&prefs.sound_volume);
                let mut rows: Vec<MenuRow> = presets
                    .into_iter()
                    .map(|v| {
                        let lbl = if v == 0 { "0% (Bisu)".into() } else { format!("{v}%") };
                        opt(&format!("sndvol:{v}"), &lbl, prefs.sound_volume == v)
                    })
                    .collect();
                let custom_lbl = if is_custom {
                    format!("Custom ({}%)", prefs.sound_volume)
                } else {
                    "Custom...".to_string()
                };
                rows.push(opt("sndvol:custom", &custom_lbl, is_custom));
                rows
            }
            DropdownKind::BrowserLockAction => {
                if lock_enabled {
                    vec![
                        opt("lock:now", "Kunci Sekarang", false),
                        opt("lock:change", "Ganti Sandi", false),
                        opt("lock:disable", "Nonaktifkan Kunci", false),
                    ]
                } else {
                    vec![opt("lock:setup", "Aktifkan Kunci", false)]
                }
            }
            DropdownKind::AutoLockMinutes => [0_u32, 5, 15, 30, 60]
                .into_iter()
                .map(|m| {
                    let lbl = if m == 0 { "Mati".into() } else { format!("{m} menit") };
                    opt(&format!("alock:{m}"), &lbl, prefs.auto_lock_minutes == m)
                })
                .collect(),
            DropdownKind::ExternalLinkTarget => [
                ("ext:default", ExternalLinkTarget::DefaultProfile),
                ("ext:active", ExternalLinkTarget::ActiveProfile),
                ("ext:ephemeral", ExternalLinkTarget::Ephemeral),
            ]
            .into_iter()
            .map(|(id, t)| opt(id, t.label(), prefs.external_link_target == t))
            .collect(),
            DropdownKind::NetworkProfile => {
                let list = sync_profiles_store(
                    &self.core.profiles_dir,
                    &self.core.profiles_store_path,
                    &self.core.profile_names_path,
                    prefs.default_profile.as_deref(),
                );
                list.into_iter()
                    .map(|p| MenuRow {
                        id: format!("netprof:{}", p.id),
                        label: p.name,
                        badge_color: Some(p.color),
                        is_separator: false,
                    })
                    .collect()
            }
            DropdownKind::ProfileDns(pid) => {
                let cur = find_profile_record(
                    &self.core.profiles_dir,
                    &self.core.profiles_store_path,
                    &self.core.profile_names_path,
                    pid,
                )
                .map(|r| r.dns_mode)
                .unwrap_or(DnsMode::System);
                vec![
                    opt("pdns:system", "Sistem", cur == DnsMode::System),
                    opt("pdns:cf", "Cloudflare", cur == DnsMode::Cloudflare),
                    opt("pdns:ggl", "Google", cur == DnsMode::Google),
                    opt("pdns:q9", "Quad9", cur == DnsMode::Quad9),
                    opt("pdns:ag", "AdGuard", cur == DnsMode::AdGuard),
                    opt("pdns:custom", "Custom URL", cur == DnsMode::Custom),
                ]
            }
            DropdownKind::ProfileProxy(pid) => {
                let cur = find_profile_record(
                    &self.core.profiles_dir,
                    &self.core.profiles_store_path,
                    &self.core.profile_names_path,
                    pid,
                )
                .map(|r| r.proxy_mode)
                .unwrap_or(ProxyMode::Direct);
                vec![
                    opt("ppx:direct", "Direct", cur == ProxyMode::Direct),
                    opt("ppx:http", "HTTP", cur == ProxyMode::Http),
                    opt("ppx:socks5", "SOCKS5", cur == ProxyMode::Socks5),
                ]
            }
            DropdownKind::SearchEngine => SearchEngine::all()
                .into_iter()
                .map(|e| {
                    let id = match e {
                        SearchEngine::Google => "search:google",
                        SearchEngine::Bing => "search:bing",
                        SearchEngine::DuckDuckGo => "search:duckduckgo",
                        SearchEngine::None => "search:none",
                    };
                    opt(id, e.label(), prefs.search_engine == e)
                })
                .collect(),
            DropdownKind::SessionRestore => vec![
                opt("sess:on", "Aktif", prefs.session_restore_enabled),
                opt("sess:off", "Mati", !prefs.session_restore_enabled),
            ],
            DropdownKind::DualViewDesktopPreset => {
                let cur = self
                    .active_tab()
                    .map(|t| t.split.desktop_preset)
                    .unwrap_or_default();
                vec![
                    opt("dvdesk:1280", "1280 px", cur == DesktopTargetPreset::W1280),
                    opt("dvdesk:1440", "1440 px", cur == DesktopTargetPreset::W1440),
                    opt("dvdesk:auto", "Auto", cur == DesktopTargetPreset::Auto),
                ]
            }
            DropdownKind::DualViewMobilePreset => {
                let cur = self
                    .active_tab()
                    .map(|t| t.split.mobile_preset)
                    .unwrap_or_default();
                vec![
                    opt("dvmob:360", "360 px", cur == MobilePreset::Phone360),
                    opt("dvmob:390", "390 px", cur == MobilePreset::Phone390),
                    opt("dvmob:430", "430 px", cur == MobilePreset::Phone430),
                ]
            }
        };
        self.open_popup_menu(MenuContext::DrawerDropdown(kind), rows, anchor_right_x, anchor_y);
    }

    pub(super) fn open_popup_menu(&mut self, ctx: MenuContext, rows: Vec<MenuRow>, anchor_right_x: i32, anchor_y: i32) {
        if rows.is_empty() {
            return;
        }
        let max_lbl_w = rows
            .iter()
            .map(|r| measure_text_width(&self.factories.dwrite, &self.factories.ui_12, &r.label))
            .fold(90.0_f32, f32::max);
        let menu_w = (max_lbl_w + 48.0).clamp(150.0, 224.0);
        let mut wr = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut wr);
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let menu_w_px = dip_to_px(menu_w, dpi);
        let est_h_px = dip_to_px((rows.len() as f32) * 32.0 + 16.0, dpi);
        let x = (anchor_right_x - menu_w_px)
            .clamp(wr.left + 8, (wr.right - menu_w_px - 8).max(wr.left + 8));
        let y = if anchor_y + est_h_px > wr.bottom - 8 {
            (anchor_y - est_h_px - dip_to_px(30.0, dpi)).max(wr.top + 8)
        } else {
            anchor_y
        };
        self.tooltip_key = None;
        self.menu_ctx = Some(ctx);
        self.popup.show_menu(x, y, menu_w, rows);
    }

    pub(super) fn show_mobile_sim_dropdown_menu(
        &mut self,
        kind: MobileSimDropdownKind,
        anchor_right_x: i32,
        anchor_y: i32,
    ) {
        if self.popup.is_visible()
            && matches!(self.menu_ctx, Some(MenuContext::MobileSimDropdown(cur)) if cur == kind)
        {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let Some(cfg) = self.active_tab().map(|t| t.mobile_sim.clone()) else {
            return;
        };
        let dot_hex = {
            let p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            p.accent_color.clone().unwrap_or_else(|| "#3B82F6".to_string())
        };
        let mk_row = |id: String, label: &str, active: bool| MenuRow {
            id,
            label: label.into(),
            badge_color: if active { Some(dot_hex.clone()) } else { None },
            is_separator: false,
        };
        let rows = match kind {
            MobileSimDropdownKind::Device => DevicePresetId::ALL
                .into_iter()
                .map(|p| mk_row(format!("ms_dev:{}", p.id_str()), p.label(), cfg.preset == p))
                .collect(),
            MobileSimDropdownKind::Orientation => [
                MobileOrientation::Portrait,
                MobileOrientation::Landscape,
            ]
            .into_iter()
            .map(|o| mk_row(format!("ms_ori:{}", o.id_str()), o.label(), cfg.orientation == o))
            .collect(),
            MobileSimDropdownKind::UaMode => UaPlatformMode::ALL
                .into_iter()
                .map(|u| mk_row(format!("ms_ua:{}", u.id_str()), u.label(), cfg.ua_mode == u))
                .collect(),
            MobileSimDropdownKind::ColorScheme => ColorSchemeMode::ALL
                .into_iter()
                .map(|c| mk_row(format!("ms_col:{}", c.id_str()), c.label(), cfg.color_scheme == c))
                .collect(),
            MobileSimDropdownKind::Zoom => ZoomMode::ALL
                .into_iter()
                .map(|z| mk_row(format!("ms_zoom:{}", z.id_str()), z.label(), cfg.zoom_mode == z))
                .collect(),
            MobileSimDropdownKind::Keyboard => vec![
                mk_row("ms_kb:off".into(), "Tersembunyi", !cfg.virtual_keyboard),
                mk_row("ms_kb:on".into(), "Tampil", cfg.virtual_keyboard),
            ],
            MobileSimDropdownKind::GeoPreset => GeoPresetId::ALL
                .into_iter()
                .map(|g| mk_row(format!("ms_geo:{}", g.id_str()), g.label(), cfg.geo.preset == g))
                .collect(),
            MobileSimDropdownKind::GeoRadius => GeoRandomRadius::ALL
                .into_iter()
                .map(|r| mk_row(format!("ms_rad:{}", r.id_str()), r.label(), cfg.geo.random_radius == r))
                .collect(),
        };
        self.open_popup_menu(MenuContext::MobileSimDropdown(kind), rows, anchor_right_x, anchor_y);
    }
}
