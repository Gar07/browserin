use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_monitor_settings_b1(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    body_hover: Option<(f32, f32)>,
    data: &DrawerSnapshot,
    x: f32,
    card_w: f32,
    scroll_top: f32,
    clip_bottom: f32,
    hits: &mut Vec<DrawerHit>,
    tooltips: &mut Vec<DrawerTooltip>,
    mut y: f32,
    mut unscroll_h: f32,
) -> (f32, f32) {
    let ab_en_val = if data.prefs.adblock.enabled { "Aktif" } else { "Mati" };
    let ab_lvl_val = match data.prefs.adblock.level {
        roletab_core::adblock::AdblockLevel::Aggressive => "Agresif",
        roletab_core::adblock::AdblockLevel::Standard => "Standar",
    };
    let ab_cos_val = if data.prefs.adblock.cosmetic_enabled { "Aktif" } else { "Mati" };
    let ab_info = roletab_core::adblock::bundled_filter_info();
    let dl_loc_val = if data.has_custom_downloads_dir {
        compact_folder_label(&data.downloads_dir_display)
    } else {
        "Bawaan OS".to_string()
    };
    let grp_val = if data.prefs.group_downloads_by_profile { "Aktif" } else { "Mati" };
    let seg_val = if data.prefs.segmented_downloads_enabled { "Aktif" } else { "Mati" };
    let th_val = format!("{} Thread", data.prefs.download_threads.clamp(1, 8));
    let media_open_val = if data.prefs.open_downloaded_media_in_tab {
        "Tab Browserin"
    } else {
        "Aplikasi OS"
    };
    let tor_en_val = if data.prefs.torrent.enabled { "Aktif" } else { "Mati" };
    let tor_stop_val = if data.prefs.torrent.auto_stop_seed { "Ya" } else { "Tidak" };
    let has_socks = data
        .prefs
        .torrent
        .socks5_proxy
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let tor_dht_val = if has_socks {
        "Mati (SOCKS5)"
    } else if data.prefs.torrent.enable_dht {
        "Aktif"
    } else {
        "Mati"
    };
    let tor_px_val = if has_socks { "SOCKS5" } else { "Direct" };
    let fmt_limit = |kbps: u32| -> String {
        if kbps == 0 {
            "Bebas".to_string()
        } else if kbps >= 1024 && kbps.is_multiple_of(1024) {
            format!("{} MB/s", kbps / 1024)
        } else {
            format!("{kbps} KB/s")
        }
    };
    let (cur_vol, cur_eff_muted) = data.prefs.effective_audio_state();
    let sound_status_val = if data.prefs.sound_muted { "Dibisukan" } else { "Aktif" };
    let sound_vol_val = if cur_eff_muted && cur_vol == 0 {
        "0% (Bisu)".to_string()
    } else {
        format!("{cur_vol}%")
    };
    let lock_status_val = if data.lock_enabled { "Aktif" } else { "Nonaktif" };
    let auto_lock_val = if data.prefs.auto_lock_minutes == 0 {
        "Mati".to_string()
    } else {
        format!("{} menit", data.prefs.auto_lock_minutes)
    };

    // 2b. Ad Blocker & Whitelist Domain
    let h_ab = draw_setting_group_card(
        rt,
        f,
        pal,
        x,
        y,
        card_w,
        "Ad Blocker",
        Some(&format!(
            "{} aturan • SHA-256 {} • snapshot lokal kurasi, bukan daftar EasyList lengkap",
            ab_info.rule_count,
            if ab_info.hash_matches { "terverifikasi" } else { "GAGAL VERIFIKASI" }
        )),
        vec![
            SettingGroupRow {
                label: "Ad Blocker Global",
                tooltip_key: "set_ab_global",
                tooltip: "Blokir request iklan dan tracker pihak ketiga dengan filter offline.".into(),
                value: ab_en_val.into(),
                badge_color: None,
                dropdown: DropdownKind::AdblockEnabled,
            },
            SettingGroupRow {
                label: "Tingkat Blokir",
                tooltip_key: "set_ab_level",
                tooltip: "Agresif menahan tab/pop-up cross-origin liar dan scriptlet iklan di halaman.".into(),
                value: ab_lvl_val.into(),
                badge_color: None,
                dropdown: DropdownKind::AdblockLevel,
            },
            SettingGroupRow {
                label: "Cosmetic Filter",
                tooltip_key: "set_ab_cosmetic",
                tooltip: "Sembunyikan kontainer slot iklan kosong di halaman web.".into(),
                value: ab_cos_val.into(),
                badge_color: None,
                dropdown: DropdownKind::AdblockCosmetic,
            },
        ],
        scroll_top,
        clip_bottom,
        body_hover,
        &mut hits,
        &mut tooltips,
    );
    y += h_ab + 10.0;
    unscroll_h += h_ab + 10.0;

    let wl = &data.prefs.adblock.whitelist;
    let wl_h = if wl.is_empty() {
        68.0
    } else {
        40.0 + (wl.len() as f32) * 32.0 + 4.0
    };
    let wl_card = LogicalRect::new(x, y, card_w, wl_h);
    if wl_card.y + wl_card.h >= scroll_top && wl_card.y <= clip_bottom {
        fill_rounded(rt, wl_card, 8.0, pal.surface_bg);
        draw_rounded(rt, wl_card, 8.0, 1.0, pal.border);
        draw_text(
            rt,
            &f.ui_12_bold,
            "Whitelist Domain",
            LogicalRect::new(wl_card.x + 12.0, wl_card.y + 8.0, card_w - 134.0, 20.0),
            pal.text_main,
            TextAlign::Left,
        );
        let add_wl_r = LogicalRect::new(wl_card.x + card_w - 114.0, wl_card.y + 6.0, 102.0, 24.0);
        draw_btn(rt, f, pal, add_wl_r, "Tambah Domain", false, false, body_hover);
        push_clipped_hit(
            &mut hits,
            add_wl_r,
            DrawerAction::AdblockAddWhitelist,
            scroll_top,
            clip_bottom,
        );
        if wl.is_empty() {
            draw_text(
                rt,
                &f.ui_11,
                "0 domain dikecualikan",
                LogicalRect::new(wl_card.x + 12.0, wl_card.y + 38.0, card_w - 24.0, 18.0),
                pal.text_muted,
                TextAlign::Left,
            );
        } else {
            let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                a: 0.45,
                ..pal.border
            };
            for (idx, dom) in wl.iter().enumerate() {
                let ry = wl_card.y + 38.0 + (idx as f32) * 32.0;
                if idx > 0 {
                    draw_line(
                        rt,
                        wl_card.x + 12.0,
                        ry,
                        wl_card.x + card_w - 12.0,
                        ry,
                        1.0,
                        sep_col,
                    );
                }
                draw_text(
                    rt,
                    &f.ui_11,
                    dom,
                    LogicalRect::new(wl_card.x + 12.0, ry + 4.0, card_w - 84.0, 24.0),
                    pal.text_main,
                    TextAlign::Left,
                );
                let del_r = LogicalRect::new(wl_card.x + card_w - 64.0, ry + 5.0, 52.0, 22.0);
                draw_anchor_link(rt, f, pal, del_r, "Hapus", true, body_hover, TextAlign::Right);
                push_clipped_hit(
                    &mut hits,
                    del_r,
                    DrawerAction::AdblockRemoveWhitelist(dom.clone()),
                    scroll_top,
                    clip_bottom,
                );
            }
        }
    }
    y += wl_h + 10.0;
    unscroll_h += wl_h + 10.0;

    // Izin Situs (kamera/mik/geolokasi/notifikasi per origin,
    // disimpan per profil; lihat docs/WEBVIEW_BRIDGE.md)
    let sp = &data.site_permissions;
    let sp_h = if sp.is_empty() {
        68.0
    } else {
        40.0 + (sp.len() as f32) * 32.0 + 4.0
    };
    let sp_card = LogicalRect::new(x, y, card_w, sp_h);
    if sp_card.y + sp_card.h >= scroll_top && sp_card.y <= clip_bottom {
        fill_rounded(rt, sp_card, 8.0, pal.surface_bg);
        draw_rounded(rt, sp_card, 8.0, 1.0, pal.border);
        draw_text(
            rt,
            &f.ui_12_bold,
            "Izin Situs",
            LogicalRect::new(sp_card.x + 12.0, sp_card.y + 8.0, card_w - 24.0, 20.0),
            pal.text_main,
            TextAlign::Left,
        );
        if sp.is_empty() {
            draw_text(
                rt,
                &f.ui_11,
                "Belum ada izin situs yang disimpan",
                LogicalRect::new(sp_card.x + 12.0, sp_card.y + 38.0, card_w - 24.0, 18.0),
                pal.text_muted,
                TextAlign::Left,
            );
        } else {
            let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                a: 0.45,
                ..pal.border
            };
            for (idx, entry) in sp.iter().enumerate() {
                let ry = sp_card.y + 38.0 + (idx as f32) * 32.0;
                if idx > 0 {
                    draw_line(
                        rt,
                        sp_card.x + 12.0,
                        ry,
                        sp_card.x + card_w - 12.0,
                        ry,
                        1.0,
                        sep_col,
                    );
                }
                let label = format!(
                    "{} — {}: {}",
                    entry.origin,
                    roletab_core::site_permissions::site_permission_kind_label(&entry.kind),
                    entry.state.label()
                );
                draw_text(
                    rt,
                    &f.ui_11,
                    &label,
                    LogicalRect::new(sp_card.x + 12.0, ry + 4.0, card_w - 84.0, 24.0),
                    pal.text_main,
                    TextAlign::Left,
                );
                let del_r = LogicalRect::new(sp_card.x + card_w - 64.0, ry + 5.0, 52.0, 22.0);
                draw_anchor_link(rt, f, pal, del_r, "Hapus", true, body_hover, TextAlign::Right);
                push_clipped_hit(
                    &mut hits,
                    del_r,
                    DrawerAction::SitePermissionRevoke(entry.origin.clone(), entry.kind.clone()),
                    scroll_top,
                    clip_bottom,
                );
            }
        }
    }
    y += sp_h + 10.0;
    unscroll_h += sp_h + 10.0;

    // 3. Unduhan & Torrent (including Lokasi Unduhan)
    let h3 = draw_setting_group_card(
        rt,
        f,
        pal,
        x,
        y,
        card_w,
        "Unduhan & Torrent",
        None,
        vec![
            SettingGroupRow {
                label: "Lokasi Unduhan",
                tooltip_key: "set_dl_dir",
                tooltip: format!("Folder saat ini: {}", data.downloads_dir_display),
                value: dl_loc_val,
                badge_color: None,
                dropdown: DropdownKind::DownloadsDir,
            },
            SettingGroupRow {
                label: "Folder per Profil",
                tooltip_key: "set_dl_grp",
                tooltip: "Kelompokkan berkas unduhan ke subfolder sesuai nama profil.".into(),
                value: grp_val.into(),
                badge_color: None,
                dropdown: DropdownKind::GroupDownloads,
            },
            SettingGroupRow {
                label: "Unduhan Multi-Thread",
                tooltip_key: "set_dl_seg",
                tooltip: "Unduh file besar dengan beberapa koneksi paralel agar lebih cepat.".into(),
                value: seg_val.into(),
                badge_color: None,
                dropdown: DropdownKind::SegmentedDownloads,
            },
            SettingGroupRow {
                label: "Koneksi per File",
                tooltip_key: "set_dl_th",
                tooltip: "Jumlah thread paralel per file untuk pengunduh multi-thread.".into(),
                value: th_val,
                badge_color: None,
                dropdown: DropdownKind::DownloadThreads,
            },
            SettingGroupRow {
                label: "Buka Media Unduhan",
                tooltip_key: "set_dl_media",
                tooltip: "Buka file PDF, gambar, video, dan audio langsung di tab Browserin atau pakai aplikasi OS.".into(),
                value: media_open_val.into(),
                badge_color: None,
                dropdown: DropdownKind::OpenMediaInTab,
            },
            SettingGroupRow {
                label: "Engine Torrent",
                tooltip_key: "set_tor_en",
                tooltip: "Aktifkan pengunduh magnet:? dan berkas .torrent bawaan browser.".into(),
                value: tor_en_val.into(),
                badge_color: None,
                dropdown: DropdownKind::TorrentEnabled,
            },
            SettingGroupRow {
                label: "Stop Seed Otomatis",
                tooltip_key: "set_tor_stop",
                tooltip: "Hentikan seeding otomatis begitu unduhan torrent mencapai 100%.".into(),
                value: tor_stop_val.into(),
                badge_color: None,
                dropdown: DropdownKind::TorrentAutoStop,
            },
            SettingGroupRow {
                label: "Aktifkan DHT",
                tooltip_key: "set_tor_dht",
                tooltip: "Gunakan jaringan DHT untuk mencari peer (nonaktif otomatis saat SOCKS5 aktif).".into(),
                value: tor_dht_val.into(),
                badge_color: None,
                dropdown: DropdownKind::TorrentDht,
            },
            SettingGroupRow {
                label: "Batas Unduh Torrent",
                tooltip_key: "set_tor_down",
                tooltip: "Batasi kecepatan unduh maksimal engine torrent.".into(),
                value: fmt_limit(data.prefs.torrent.max_download_kbps),
                badge_color: None,
                dropdown: DropdownKind::TorrentMaxDown,
            },
            SettingGroupRow {
                label: "Batas Unggah Torrent",
                tooltip_key: "set_tor_up",
                tooltip: "Batasi kecepatan unggah maksimal saat proses torrent berjalan.".into(),
                value: fmt_limit(data.prefs.torrent.max_upload_kbps),
                badge_color: None,
                dropdown: DropdownKind::TorrentMaxUp,
            },
            SettingGroupRow {
                label: "Proxy Torrent",
                tooltip_key: "set_tor_px",
                tooltip: "Arahkan koneksi peer torrent melalui proxy SOCKS5 atau Direct.".into(),
                value: tor_px_val.into(),
                badge_color: None,
                dropdown: DropdownKind::TorrentProxy,
            },
        ],
        scroll_top,
        clip_bottom,
        body_hover,
        &mut hits,
        &mut tooltips,
    );
    y += h3 + 10.0;
    unscroll_h += h3 + 10.0;

    (y, unscroll_h)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_monitor_settings_b2(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    body_hover: Option<(f32, f32)>,
    data: &DrawerSnapshot,
    x: f32,
    card_w: f32,
    scroll_top: f32,
    clip_bottom: f32,
    hits: &mut Vec<DrawerHit>,
    tooltips: &mut Vec<DrawerTooltip>,
    mut y: f32,
    mut unscroll_h: f32,
) -> (f32, f32) {
    // 4. Suara Universal
    let h4 = draw_setting_group_card(
        rt,
        f,
        pal,
        x,
        y,
        card_w,
        "Suara Universal",
        None,
        vec![
            SettingGroupRow {
                label: "Status Suara",
                tooltip_key: "set_snd_mute",
                tooltip: "Bisukan atau aktifkan seluruh output suara tab WebView2.".into(),
                value: sound_status_val.into(),
                badge_color: None,
                dropdown: DropdownKind::SoundMuted,
            },
            SettingGroupRow {
                label: "Volume Suara",
                tooltip_key: "set_snd_vol",
                tooltip: "Atur persentase volume suara universal untuk semua profil.".into(),
                value: sound_vol_val,
                badge_color: None,
                dropdown: DropdownKind::SoundVolume,
            },
        ],
        scroll_top,
        clip_bottom,
        body_hover,
        &mut hits,
        &mut tooltips,
    );
    y += h4 + 10.0;
    unscroll_h += h4 + 10.0;

    // 5. Keamanan & Kunci Browser
    let mut sec_rows = vec![SettingGroupRow {
        label: "Kunci Browser",
        tooltip_key: "set_lock",
        tooltip: "Kunci akses membuka Browserin dan vault kata sandi dengan sandi utama.".into(),
        value: lock_status_val.into(),
        badge_color: None,
        dropdown: DropdownKind::BrowserLockAction,
    }];
    if data.lock_enabled {
        sec_rows.push(SettingGroupRow {
            label: "Kunci Otomatis",
            tooltip_key: "set_autolock",
            tooltip: "Kunci browser otomatis setelah tidak ada aktivitas selama durasi terpilih.".into(),
            value: auto_lock_val,
            badge_color: None,
            dropdown: DropdownKind::AutoLockMinutes,
        });
    }
    let h5 = draw_setting_group_card(
        rt,
        f,
        pal,
        x,
        y,
        card_w,
        "Keamanan & Kunci Browser",
        None,
        sec_rows,
        scroll_top,
        clip_bottom,
        body_hover,
        &mut hits,
        &mut tooltips,
    );
    unscroll_h += h5;
    (y, unscroll_h)
}
