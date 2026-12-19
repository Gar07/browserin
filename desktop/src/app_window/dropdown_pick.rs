use super::*;

impl BrowserWindow {
    pub(super) fn handle_mobile_sim_dropdown_pick(&mut self, kind: MobileSimDropdownKind, id: &str) {
        if !self.is_dev_mode() {
            return;
        }
        let mut open_custom_dev = false;
        let mut open_custom_geo = false;
        let mut need_reload = false;
        let active_id = self.active_tab_id.clone();
        if let Some(t) = self.active_tab_mut() {
            let prev_ua = t.mobile_sim.resolved_ua_mode();
            match kind {
                MobileSimDropdownKind::Device => {
                    if let Some(raw) = id.strip_prefix("ms_dev:").and_then(DevicePresetId::from_id) {
                        if raw == DevicePresetId::Custom {
                            open_custom_dev = true;
                        } else {
                            t.mobile_sim.preset = raw;
                            t.last_mobile_sim_sig = None;
                        }
                    }
                }
                MobileSimDropdownKind::Orientation => {
                    if let Some(raw) = id.strip_prefix("ms_ori:").and_then(MobileOrientation::from_id) {
                        t.mobile_sim.orientation = raw;
                        t.last_mobile_sim_sig = None;
                    }
                }
                MobileSimDropdownKind::UaMode => {
                    if let Some(raw) = id.strip_prefix("ms_ua:").and_then(UaPlatformMode::from_id) {
                        t.mobile_sim.ua_mode = raw;
                        t.last_mobile_sim_sig = None;
                    }
                }
                MobileSimDropdownKind::ColorScheme => {
                    if let Some(raw) = id.strip_prefix("ms_col:").and_then(ColorSchemeMode::from_id) {
                        t.mobile_sim.color_scheme = raw;
                        t.last_mobile_sim_sig = None;
                    }
                }
                MobileSimDropdownKind::Zoom => {
                    if let Some(raw) = id.strip_prefix("ms_zoom:").and_then(ZoomMode::from_id) {
                        t.mobile_sim.zoom_mode = raw;
                        t.last_mobile_sim_sig = None;
                    }
                }
                MobileSimDropdownKind::Keyboard => {
                    t.mobile_sim.virtual_keyboard = id == "ms_kb:on";
                    t.last_mobile_sim_sig = None;
                }
                MobileSimDropdownKind::GeoPreset => {
                    if let Some(raw) = id.strip_prefix("ms_geo:").and_then(GeoPresetId::from_id) {
                        if raw == GeoPresetId::Custom {
                            open_custom_geo = true;
                        } else {
                            t.mobile_sim.geo.apply_preset(raw);
                            t.last_mobile_sim_sig = None;
                        }
                    }
                }
                MobileSimDropdownKind::GeoRadius => {
                    if let Some(raw) = id.strip_prefix("ms_rad:").and_then(GeoRandomRadius::from_id) {
                        t.mobile_sim.geo.random_radius = raw;
                        if t.mobile_sim.geo.is_overriding() {
                            t.mobile_sim.geo.randomize_within_radius();
                        }
                        t.last_mobile_sim_sig = None;
                    }
                }
            }
            if t.mobile_sim.resolved_ua_mode() != prev_ua && !is_blank_url(&t.entry.url) {
                need_reload = true;
            }
        }
        if open_custom_dev {
            if let Some(tid) = active_id {
                self.pending_modal = Some(PendingModal::MobileCustomDevice(tid));
            }
            return;
        }
        if open_custom_geo {
            if let Some(tid) = active_id {
                self.pending_modal = Some(PendingModal::MobileCustomCoords(tid));
            }
            return;
        }
        self.layout_children();
        if need_reload {
            if let Some(tid) = active_id {
                if let Some(t) = self.tabs.iter().find(|x| x.entry.id == tid) {
                    let scale = self
                        .active_mobile_sim_layout(t)
                        .map(|m| m.effective_scale)
                        .unwrap_or(1.0);
                    if let Some(ctrl) = self.controllers.borrow().get(&tid) {
                        ctrl.reload_after_mobile_simulation_sync(&t.mobile_sim, scale);
                    }
                }
            }
        }
        self.repaint();
    }

    pub(super) fn handle_drawer_dropdown_pick(&mut self, kind: DropdownKind, id: &str) {
        match kind {
            DropdownKind::AppMode => self.dd_pick_appearance(kind, id),
            DropdownKind::Theme => self.dd_pick_appearance(kind, id),
            DropdownKind::Density => self.dd_pick_appearance(kind, id),
            DropdownKind::SleepMinutes => self.dd_pick_appearance(kind, id),
            DropdownKind::SaveHistory => self.dd_pick_appearance(kind, id),
            DropdownKind::HistoryRetention => self.dd_pick_appearance(kind, id),
            DropdownKind::SavePasswords => self.dd_pick_appearance(kind, id),
            DropdownKind::SearchEngine => self.dd_pick_appearance(kind, id),
            DropdownKind::SessionRestore => self.dd_pick_appearance(kind, id),
            DropdownKind::CacheLimitMb => self.dd_pick_appearance(kind, id),
            DropdownKind::AdblockEnabled => self.dd_pick_adblock_downloads(kind, id),
            DropdownKind::AdblockLevel => self.dd_pick_adblock_downloads(kind, id),
            DropdownKind::AdblockCosmetic => self.dd_pick_adblock_downloads(kind, id),
            DropdownKind::DownloadsDir => self.dd_pick_adblock_downloads(kind, id),
            DropdownKind::GroupDownloads => self.dd_pick_adblock_downloads(kind, id),
            DropdownKind::SegmentedDownloads => self.dd_pick_adblock_downloads(kind, id),
            DropdownKind::DownloadThreads => self.dd_pick_adblock_downloads(kind, id),
            DropdownKind::OpenMediaInTab => self.dd_pick_adblock_downloads(kind, id),
            DropdownKind::TorrentEnabled => self.dd_pick_adblock_downloads(kind, id),
            DropdownKind::TorrentAutoStop => self.dd_pick_adblock_downloads(kind, id),
            DropdownKind::TorrentDht => self.dd_pick_adblock_downloads(kind, id),
            DropdownKind::TorrentMaxDown => self.dd_pick_adblock_downloads(kind, id),
            DropdownKind::TorrentMaxUp => self.dd_pick_adblock_downloads(kind, id),
            DropdownKind::TorrentProxy => self.dd_pick_adblock_downloads(kind, id),
            DropdownKind::SoundMuted => self.dd_pick_system(kind, id),
            DropdownKind::SoundVolume => self.dd_pick_system(kind, id),
            DropdownKind::BrowserLockAction => self.dd_pick_system(kind, id),
            DropdownKind::AutoLockMinutes => self.dd_pick_system(kind, id),
            DropdownKind::ExternalLinkTarget => self.dd_pick_system(kind, id),
            DropdownKind::NetworkProfile => self.dd_pick_system(kind, id),
            DropdownKind::ProfileDns(_) => self.dd_pick_system(kind, id),
            DropdownKind::ProfileProxy(_) => self.dd_pick_system(kind, id),
            DropdownKind::DualViewDesktopPreset => self.dd_pick_system(kind, id),
            DropdownKind::DualViewMobilePreset => self.dd_pick_system(kind, id),
        }
    }

    pub(super) fn dd_pick_appearance(&mut self, kind: DropdownKind, id: &str) {
        match kind {
            DropdownKind::AppMode => match id {
                "mode:casual" => self.set_app_mode(AppMode::Casual),
                "mode:developer" => self.set_app_mode(AppMode::Developer),
                _ => {}
            },
            DropdownKind::Theme => {
                let next = match id {
                    "theme:system" => Some(ThemeMode::System),
                    "theme:dark" => Some(ThemeMode::Dark),
                    "theme:light" => Some(ThemeMode::Light),
                    "theme:contrast" => Some(ThemeMode::HighContrast),
                    _ => None,
                };
                if let Some(theme) = next {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.theme = theme;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                        self.palette = palette_for(&p.theme, p.accent_color.as_deref());
                    }
                    self.apply_theme_to_controls();
                    self.sync_drawer(false);
                    self.repaint();
                }
            }
            DropdownKind::Density => {
                let next = match id {
                    "dens:comfortable" => Some(UiDensity::Comfortable),
                    "dens:compact" => Some(UiDensity::Compact),
                    _ => None,
                };
                if let Some(dens) = next {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.ui_density = dens;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.layout_children();
                    self.sync_drawer(false);
                    self.repaint();
                }
            }
            DropdownKind::SleepMinutes => {
                if let Some(m) = id.strip_prefix("sleep:").and_then(|s| s.parse::<u32>().ok()) {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.sleep_idle_minutes = m;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.sync_drawer(false);
                }
            }
            DropdownKind::SaveHistory => {
                let on = id == "hist:on";
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.save_history = on;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_drawer(false);
            }
            DropdownKind::HistoryRetention => {
                if let Some(days) = id.strip_prefix("ret:").and_then(|s| s.parse::<u32>().ok()) {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.history_retention_days = days;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.core.history.set_retention_days(u64::from(days), unix_now_ms());
                    self.reload_history_rows();
                    self.sync_drawer(false);
                }
            }
            DropdownKind::SavePasswords => {
                let on = id == "pw:on";
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.save_passwords = on;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_drawer(false);
            }
            DropdownKind::SearchEngine => {
                let next = match id {
                    "search:google" => Some(SearchEngine::Google),
                    "search:bing" => Some(SearchEngine::Bing),
                    "search:duckduckgo" => Some(SearchEngine::DuckDuckGo),
                    "search:none" => Some(SearchEngine::None),
                    _ => None,
                };
                if let Some(engine) = next {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.search_engine = engine;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.action_notice = Some(format!(
                        "Mesin pencari: {}.",
                        engine.label()
                    ));
                    self.sync_drawer(false);
                }
            }
            DropdownKind::SessionRestore => {
                let on = id == "sess:on";
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.session_restore_enabled = on;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                if on {
                    self.save_session_now(false);
                    self.action_notice =
                        Some("Pulihkan sesi aktif: tab reguler akan disimpan dan ditawarkan saat dibuka berikutnya.".into());
                } else {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_SESSION_SAVE);
                    }
                    self.pending_session_restore = None;
                    clear_session_files(&self.session_path());
                    self.action_notice =
                        Some("Pulihkan sesi mati: berkas sesi dihapus.".into());
                }
                self.sync_drawer(false);
            }
            DropdownKind::CacheLimitMb => {
                if let Some(raw) = id.strip_prefix("ccl:").and_then(|s| s.parse::<u32>().ok()) {
                    let next = normalize_cache_limit_mb(raw);
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.cache_limit_mb = next;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.auto_cache_cleared_at.clear();
                    self.enforce_cache_limit_now(true);
                    self.sync_drawer(false);
                }
            }
            _ => {}
        }
    }
}
