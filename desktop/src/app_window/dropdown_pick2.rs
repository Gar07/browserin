use super::*;

impl BrowserWindow {
    pub(super) fn dd_pick_adblock_downloads(&mut self, kind: DropdownKind, id: &str) {
        match kind {
            DropdownKind::AdblockEnabled => {
                let on = id == "ab:on";
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.adblock.enabled = on;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_all_adblock_shields();
                self.layout_children();
                self.reload_active_if_web();
                self.sync_drawer(false);
                self.repaint();
            }
            DropdownKind::AdblockLevel => {
                let next = if id == "ablvl:std" {
                    AdblockLevel::Standard
                } else {
                    AdblockLevel::Aggressive
                };
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.adblock.level = next;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_all_adblock_shields();
                self.reload_active_if_web();
                self.sync_drawer(false);
                self.repaint();
            }
            DropdownKind::AdblockCosmetic => {
                let on = id == "abc:on";
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.adblock.cosmetic_enabled = on;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_all_adblock_shields();
                self.reload_active_if_web();
                self.sync_drawer(false);
                self.repaint();
            }
            DropdownKind::DownloadsDir => match id {
                "dldir:pick" => self.handle_drawer_action(DrawerAction::DownloadsPickFolder),
                "dldir:reset" => self.handle_drawer_action(DrawerAction::DownloadsResetFolder),
                _ => {}
            },
            DropdownKind::GroupDownloads => {
                let on = id == "dlgrp:on";
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.group_downloads_by_profile = on;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_drawer(false);
            }
            DropdownKind::SegmentedDownloads => {
                let on = id == "dlseg:on";
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.segmented_downloads_enabled = on;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_drawer(false);
            }
            DropdownKind::DownloadThreads => {
                if let Some(t) = id.strip_prefix("dlth:").and_then(|s| s.parse::<u8>().ok()) {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.download_threads = t.clamp(1, 8);
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.sync_drawer(false);
                }
            }
            DropdownKind::OpenMediaInTab => {
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.open_downloaded_media_in_tab = id == "openmedia:tab";
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_drawer(false);
            }
            DropdownKind::TorrentEnabled => {
                let tor_prefs = {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.torrent.enabled = id == "toren:on";
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    p.torrent.clone()
                };
                self.core.torrents.apply_preferences(tor_prefs);
                self.sync_drawer(false);
            }
            DropdownKind::TorrentAutoStop => {
                let tor_prefs = {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.torrent.auto_stop_seed = id == "torstop:on";
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    p.torrent.clone()
                };
                self.core.torrents.apply_preferences(tor_prefs);
                self.sync_drawer(false);
            }
            DropdownKind::TorrentDht => {
                let tor_prefs = {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.torrent.enable_dht = id == "tordht:on";
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    p.torrent.clone()
                };
                self.core.torrents.apply_preferences(tor_prefs);
                self.sync_drawer(false);
            }
            DropdownKind::TorrentMaxDown => {
                if let Some(k) = id.strip_prefix("tordn:").and_then(|s| s.parse::<u32>().ok()) {
                    let tor_prefs = {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.torrent.max_download_kbps = k;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                        p.torrent.clone()
                    };
                    self.core.torrents.apply_preferences(tor_prefs);
                    self.sync_drawer(false);
                }
            }
            DropdownKind::TorrentMaxUp => {
                if let Some(k) = id.strip_prefix("torup:").and_then(|s| s.parse::<u32>().ok()) {
                    let tor_prefs = {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.torrent.max_upload_kbps = k;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                        p.torrent.clone()
                    };
                    self.core.torrents.apply_preferences(tor_prefs);
                    self.sync_drawer(false);
                }
            }
            DropdownKind::TorrentProxy => match id {
                "torpx:edit" => self.handle_drawer_action(DrawerAction::EditTorrentProxy),
                "torpx:direct" => {
                    let tor_prefs = {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.torrent.socks5_proxy = None;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                        p.torrent.clone()
                    };
                    self.core.torrents.apply_preferences(tor_prefs);
                    self.sync_drawer(false);
                }
                _ => {}
            },
            _ => {}
        }
    }

    pub(super) fn dd_pick_system(&mut self, kind: DropdownKind, id: &str) {
        match kind {
            DropdownKind::SoundMuted => {
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.sound_muted = id == "sndmute:on";
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_universal_audio();
                self.layout_children();
                self.sync_drawer(false);
                self.repaint();
            }
            DropdownKind::SoundVolume => {
                if id == "sndvol:custom" {
                    let init_val = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).sound_volume.to_string();
                    self.pending_modal = Some(PendingModal::CustomSoundVolume {
                        init_val,
                        error: None,
                    });
                } else if let Some(v) = id.strip_prefix("sndvol:").and_then(|s| s.parse::<u8>().ok()) {
                    self.handle_drawer_action(DrawerAction::SetSoundVolume(v));
                }
            }
            DropdownKind::BrowserLockAction => match id {
                "lock:now" => self.handle_drawer_action(DrawerAction::LockNow),
                "lock:change" => self.handle_drawer_action(DrawerAction::LockChangeOpen),
                "lock:disable" => self.handle_drawer_action(DrawerAction::LockDisableOpen),
                "lock:setup" => self.handle_drawer_action(DrawerAction::LockSetupOpen),
                _ => {}
            },
            DropdownKind::AutoLockMinutes => {
                if let Some(m) = id.strip_prefix("alock:").and_then(|s| s.parse::<u32>().ok()) {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.auto_lock_minutes = m;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.sync_drawer(false);
                }
            }
            DropdownKind::ExternalLinkTarget => {
                let next = match id {
                    "ext:default" => Some(ExternalLinkTarget::DefaultProfile),
                    "ext:active" => Some(ExternalLinkTarget::ActiveProfile),
                    "ext:ephemeral" => Some(ExternalLinkTarget::Ephemeral),
                    _ => None,
                };
                if let Some(target) = next {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.external_link_target = target;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.sync_drawer(false);
                }
            }
            DropdownKind::NetworkProfile => {
                if let Some(pid) = id.strip_prefix("netprof:") {
                    self.monitor_dns_profile_id = Some(pid.to_string());
                    self.hide_revealed_password();
                    self.sync_drawer(false);
                }
            }
            DropdownKind::ProfileDns(pid) => match id {
                "pdns:system" => self.handle_drawer_action(DrawerAction::ProfileSetDnsPreset(pid, DnsMode::System)),
                "pdns:cf" => self.handle_drawer_action(DrawerAction::ProfileSetDnsPreset(pid, DnsMode::Cloudflare)),
                "pdns:ggl" => self.handle_drawer_action(DrawerAction::ProfileSetDnsPreset(pid, DnsMode::Google)),
                "pdns:q9" => self.handle_drawer_action(DrawerAction::ProfileSetDnsPreset(pid, DnsMode::Quad9)),
                "pdns:ag" => self.handle_drawer_action(DrawerAction::ProfileSetDnsPreset(pid, DnsMode::AdGuard)),
                "pdns:custom" => self.handle_drawer_action(DrawerAction::ProfileEditDnsCustom(pid)),
                _ => {}
            },
            DropdownKind::ProfileProxy(pid) => match id {
                "ppx:direct" => self.handle_drawer_action(DrawerAction::ProfileSetProxyDirect(pid)),
                "ppx:http" => self.handle_drawer_action(DrawerAction::ProfileEditProxy(pid, Some(ProxyMode::Http))),
                "ppx:socks5" => self.handle_drawer_action(DrawerAction::ProfileEditProxy(pid, Some(ProxyMode::Socks5))),
                _ => {}
            },
            DropdownKind::DualViewDesktopPreset => {
                if !self.is_dev_mode() {
                    return;
                }
                let next = match id {
                    "dvdesk:1280" => Some(DesktopTargetPreset::W1280),
                    "dvdesk:1440" => Some(DesktopTargetPreset::W1440),
                    "dvdesk:auto" => Some(DesktopTargetPreset::Auto),
                    _ => None,
                };
                if let (Some(preset), Some(t)) = (next, self.active_tab_mut()) {
                    t.split.desktop_preset = preset;
                    self.layout_children();
                    if self.drawer == Some(DrawerTab::DeveloperToolbox) {
                        self.sync_drawer(false);
                    }
                    self.repaint();
                }
            }
            DropdownKind::DualViewMobilePreset => {
                if !self.is_dev_mode() {
                    return;
                }
                let next = match id {
                    "dvmob:360" => Some(MobilePreset::Phone360),
                    "dvmob:390" => Some(MobilePreset::Phone390),
                    "dvmob:430" => Some(MobilePreset::Phone430),
                    _ => None,
                };
                if let (Some(preset), Some(t)) = (next, self.active_tab_mut()) {
                    t.split.mobile_preset = preset;
                    t.last_mobile_emulation = None;
                    self.layout_children();
                    if self.drawer == Some(DrawerTab::DeveloperToolbox) {
                        self.sync_drawer(false);
                    }
                    self.repaint();
                }
            }
        }
    }

            _ => {}
        }
    }
}
