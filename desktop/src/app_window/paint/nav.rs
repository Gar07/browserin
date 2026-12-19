//! Row 2: navigation toolbar + omnibox + right tools.
//!
//! Child of `app_window::paint`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

impl BrowserWindow {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_nav_bar(&mut self, rt: &ID2D1HwndRenderTarget, f: &D2dFactorySet, pal: ThemePalette, w_dip: f32, tab_h: f32, bar_h: f32, hover: Option<(f32, f32)>, hits: &mut Vec<HitZone>, tooltips: &mut Vec<TooltipZone>) {
        // ---- Row 2: Navigation Toolbar + Omnibox ----
        let bar_r = LogicalRect::new(0.0, tab_h, w_dip, bar_h);
        fill_rect(&rt, bar_r, pal.toolbar_bg);
        draw_line(&rt, 0.0, tab_h + bar_h, w_dip, tab_h + bar_h, 1.0, pal.border);

        let (role_name, role_col) = self
            .active_tab()
            .map(|t| (t.entry.profile_key.clone(), parse_hex_color(&t.entry.profile_color, pal.accent)))
            .unwrap_or_else(|| ("Role".into(), pal.accent));
        let role_name_w = measure_text_width(&f.dwrite, &f.ui_11, &role_name);
        let has_update = self.update_result.as_ref().is_some_and(|u| u.available);
        let app_mode = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).app_mode;
        let nav = compute_nav_layout(w_dip, tab_h, bar_h, role_name_w, has_update, app_mode);
        self.omnibox_rect = nav.omnibox_rect;

        let is_loading = self.active_tab().is_some_and(|t| t.entry.is_loading);
        let nav_btns = [
            (nav.nav_xs[0], IconKind::ArrowLeft, HitAction::NavBack, self.active_tab().is_some_and(|t| t.entry.can_go_back), "nav_back", "Kembali"),
            (nav.nav_xs[1], IconKind::ArrowRight, HitAction::NavFwd, self.active_tab().is_some_and(|t| t.entry.can_go_forward), "nav_fwd", "Maju"),
            (nav.nav_xs[2], if is_loading { IconKind::Xmark } else { IconKind::Reload }, HitAction::NavReload, true, if is_loading { "nav_stop" } else { "nav_reload" }, if is_loading { "Hentikan Muat" } else { "Muat Ulang (F5)" }),
            (nav.nav_xs[3], IconKind::House, HitAction::NavHome, true, "nav_home", "Beranda Profil"),
        ];
        for (nx, ico, act, enabled, tip_key, tip_text) in nav_btns {
            let r = LogicalRect::new(nx, nav.nav_y, 28.0, 28.0);
            if enabled && hover.is_some_and(|(hx, hy)| r.contains(hx, hy)) {
                fill_rounded(&rt, r, 6.0, pal.hover_overlay);
            }
            let col = if enabled { pal.text_main } else { pal.text_muted };
            draw_icon(f, &rt, ico, r, 15.5, col);
            if enabled {
                hits.push(HitZone { rect: r, action: act, in_caption_bar: false });
            }
            tooltips.push(TooltipZone {
                rect: r,
                key: tip_key,
                text: tip_text.into(),
                warning_title: None,
            });
        }

        // Active Role Pill
        let role_r = nav.role_rect;
        fill_rounded(&rt, role_r, 8.0, role_col);
        if nav.role_compact_icon_only {
            draw_icon(f, &rt, IconKind::UserShield, role_r, 13.0, d2d_rgb(255, 255, 255));
        } else {
            draw_icon(f, &rt, IconKind::UserShield, LogicalRect::new(role_r.x + 6.0, role_r.y, 14.0, 24.0), 12.0, d2d_rgb(255, 255, 255));
            draw_text(&rt, &f.ui_11, &role_name, LogicalRect::new(role_r.x + 22.0, role_r.y, (role_r.w - 28.0).max(8.0), 24.0), d2d_rgb(255, 255, 255), TextAlign::Left);
        }
        hits.push(HitZone { rect: role_r, action: HitAction::ActiveRolePill, in_caption_bar: false });
        tooltips.push(TooltipZone {
            rect: role_r,
            key: "role_pill",
            text: "Buka Tab di Profil Lain".into(),
            warning_title: None,
        });

        // Omnibox background & focus border (audit item 14: thicker accent
        // outline while the address bar has keyboard focus).
        fill_rounded(&rt, self.omnibox_rect, 8.0, pal.omnibox_bg);
        let edit_focused = unsafe { GetFocus() == self.url_edit };
        let omni_border = if edit_focused { pal.accent } else { pal.border };
        draw_rounded(
            &rt,
            self.omnibox_rect,
            8.0,
            if edit_focused { 2.0 } else { 1.0 },
            omni_border,
        );

        let (proto_ico, proto_col) = match self.active_tab() {
            Some(t) if t.entry.has_cert_warning => (IconKind::Warning, pal.danger),
            Some(t) if t.entry.url.starts_with("https://") => (IconKind::Lock, pal.ok),
            _ => (IconKind::Compass, pal.text_muted),
        };
        draw_icon(
            f,
            &rt,
            proto_ico,
            LogicalRect::new(self.omnibox_rect.x + 6.0, self.omnibox_rect.y, 20.0, self.omnibox_rect.h),
            13.5,
            proto_col,
        );

        let go_r = LogicalRect::new(self.omnibox_rect.x + self.omnibox_rect.w - 26.0, self.omnibox_rect.y + 2.0, 24.0, 24.0);
        if hover.is_some_and(|(hx, hy)| go_r.contains(hx, hy)) {
            fill_rounded(&rt, go_r, 6.0, pal.hover_overlay);
        }
        draw_icon(f, &rt, IconKind::ArrowRight, go_r, 13.5, pal.text_main);
        hits.push(HitZone { rect: go_r, action: HitAction::OmniboxGo, in_caption_bar: false });
        tooltips.push(TooltipZone {
            rect: go_r,
            key: "omnibox_go",
            text: "Buka Alamat".into(),
            warning_title: None,
        });

        let ab_prefs = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
        let ab_w = self.omnibox_adblock_chip_width(&ab_prefs, self.omnibox_rect.w);
        if ab_w > 0.0 {
            let active_url = self.active_tab().map(|t| t.entry.url.as_str()).unwrap_or("");
            let host = extract_http_host(active_url).unwrap_or_default();
            let local_bypass = !host.is_empty() && is_local_bypass_host(&host);
            let site_wl = !host.is_empty() && is_whitelisted(&host, &ab_prefs.whitelist);
            let blocked_cnt = self.active_tab().map(|t| t.adblock_blocked).unwrap_or(0);
            let chip_rect_w = (ab_w - 4.0).max(22.0);
            let abr = LogicalRect::new(
                go_r.x - chip_rect_w - 2.0,
                self.omnibox_rect.y + 3.0,
                chip_rect_w,
                22.0,
            );
            let hovered = hover.is_some_and(|(hx, hy)| abr.contains(hx, hy));
            if !ab_prefs.enabled || local_bypass || site_wl {
                if hovered {
                    fill_rounded(&rt, abr, 6.0, pal.hover_overlay);
                }
                let col = if site_wl { pal.warn } else { pal.text_muted };
                draw_icon(f, &rt, IconKind::ShieldOff, abr, 13.5, col);
            } else if blocked_cnt > 0 {
                fill_rounded(&rt, abr, 6.0, if hovered { pal.hover_overlay } else { pal.surface_bg });
                draw_rounded(&rt, abr, 6.0, 1.0, pal.border);
                draw_icon(
                    f,
                    &rt,
                    IconKind::ShieldCheck,
                    LogicalRect::new(abr.x + 4.0, abr.y + 3.0, 16.0, 16.0),
                    12.5,
                    pal.ok,
                );
                let cnt_lbl = if blocked_cnt > 99 {
                    "99+".to_string()
                } else {
                    blocked_cnt.to_string()
                };
                draw_text(
                    &rt,
                    &f.ui_10_bold,
                    &cnt_lbl,
                    LogicalRect::new(abr.x + 19.0, abr.y, (abr.w - 22.0).max(12.0), abr.h),
                    pal.text_main,
                    TextAlign::Center,
                );
            } else {
                if hovered {
                    fill_rounded(&rt, abr, 6.0, pal.hover_overlay);
                }
                draw_icon(f, &rt, IconKind::ShieldCheck, abr, 13.5, pal.text_muted);
            }
            let tip_txt = if !ab_prefs.enabled {
                "Ad Blocker nonaktif".to_string()
            } else if local_bypass {
                "Bypass lokal aktif untuk QA".to_string()
            } else if site_wl {
                "Ad Blocker dijeda di situs ini".to_string()
            } else if blocked_cnt > 0 {
                format!("Ad Blocker aktif | {blocked_cnt} diblokir")
            } else {
                "Ad Blocker aktif".to_string()
            };
            hits.push(HitZone {
                rect: abr,
                action: HitAction::OmniboxAdblock(abr),
                in_caption_bar: false,
            });
            tooltips.push(TooltipZone {
                rect: abr,
                key: "omnibox_adblock",
                text: tip_txt,
                warning_title: None,
            });
        }

        let mut zoom_w = 0.0_f32;
        if let Some(t) = self.active_tab() {
            if !t.split.enabled && !t.mobile_sim.enabled && (t.entry.zoom_factor - 1.0).abs() > 0.01 && self.omnibox_rect.w > 130.0 {
                zoom_w = 48.0;
                let zr = LogicalRect::new(go_r.x - ab_w - 46.0, self.omnibox_rect.y + 4.0, 42.0, 20.0);
                fill_rounded(&rt, zr, 6.0, pal.surface_bg);
                draw_text(&rt, &f.ui_11, &format!("{}%", (t.entry.zoom_factor * 100.0).round()), zr, pal.text_main, TextAlign::Center);
                hits.push(HitZone { rect: zr, action: HitAction::OmniboxZoom, in_caption_bar: false });
                tooltips.push(TooltipZone {
                    rect: zr,
                    key: "omnibox_zoom",
                    text: "Reset Zoom (Ctrl+0)".into(),
                    warning_title: None,
                });
            }
        }
        let (audio_vol, audio_eff_muted) = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).effective_audio_state();
        let show_audio_chip = (audio_eff_muted || self.active_tab().is_some_and(|t| t.entry.is_playing_audio))
            && self.omnibox_rect.w > 150.0;
        let audio_w = if show_audio_chip { 26.0 } else { 0.0 };
        if show_audio_chip {
            let ar = LogicalRect::new(go_r.x - ab_w - zoom_w - 26.0, self.omnibox_rect.y + 2.0, 24.0, 24.0);
            if hover.is_some_and(|(hx, hy)| ar.contains(hx, hy)) {
                fill_rounded(&rt, ar, 6.0, pal.hover_overlay);
            }
            draw_icon(
                f,
                &rt,
                if audio_eff_muted { IconKind::VolumeMute } else { IconKind::Volume },
                ar,
                13.5,
                if audio_eff_muted { pal.danger } else { pal.text_main },
            );
            hits.push(HitZone { rect: ar, action: HitAction::OmniboxAudioMute, in_caption_bar: false });
            tooltips.push(TooltipZone {
                rect: ar,
                key: "omnibox_audio",
                text: if audio_eff_muted {
                    format!("Suara Dibisukan ({audio_vol}%)")
                } else {
                    format!("Bisukan Suara ({audio_vol}%)")
                },
                warning_title: None,
            });
        }
        if self.omnibox_rect.w > 110.0 {
            let star_r = LogicalRect::new(go_r.x - ab_w - zoom_w - audio_w - 26.0, self.omnibox_rect.y + 2.0, 24.0, 24.0);
            let active_url = self.active_tab().map(|t| t.entry.url.as_str()).unwrap_or("");
            let can_bm = normalize_bookmark_url(active_url).is_ok();
            let is_bm = can_bm && self.core.bookmarks.is_bookmarked(active_url);
            if can_bm && hover.is_some_and(|(hx, hy)| star_r.contains(hx, hy)) {
                fill_rounded(&rt, star_r, 6.0, pal.hover_overlay);
            }
            draw_icon(
                f,
                &rt,
                if is_bm { IconKind::StarFilled } else { IconKind::Star },
                star_r,
                13.5,
                if is_bm { pal.accent } else { pal.text_muted },
            );
            if can_bm {
                hits.push(HitZone {
                    rect: star_r,
                    action: HitAction::OmniboxBookmark,
                    in_caption_bar: false,
                });
            }
            tooltips.push(TooltipZone {
                rect: star_r,
                key: "omnibox_bookmark",
                text: if !can_bm {
                    "Buka halaman web untuk mem-bookmark".into()
                } else if is_bm {
                    "Edit Bookmark (Ctrl+D)".into()
                } else {
                    "Simpan Bookmark (Ctrl+D)".into()
                },
                warning_title: None,
            });
        }

        // Right Toolbar Icons (always clamped inside window bounds)
        if let (Some(ur), Some(up)) = (nav.update_rect, &self.update_result) {
            fill_rounded(&rt, ur, 8.0, pal.surface_bg);
            draw_rounded(&rt, ur, 8.0, 1.0, pal.ok);
            draw_icon(f, &rt, IconKind::Update, LogicalRect::new(ur.x + 6.0, ur.y, 14.0, 24.0), 12.0, pal.ok);
            let u_txt = self
                .update_percent
                .map(|p| format!("{p}%"))
                .unwrap_or_else(|| format!("v{}", up.latest_version.as_deref().unwrap_or("")));
            draw_text(&rt, &f.ui_11, &u_txt, LogicalRect::new(ur.x + 22.0, ur.y, ur.w - 26.0, 24.0), pal.ok, TextAlign::Left);
            hits.push(HitZone { rect: ur, action: HitAction::UpdatePill, in_caption_bar: false });
            tooltips.push(TooltipZone {
                rect: ur,
                key: "update_pill",
                text: "Pembaruan Tersedia".into(),
                warning_title: None,
            });
        }

        let split_active = self.active_tab().is_some_and(|t| t.split.enabled);
        let mobile_sim_active = self.active_tab().is_some_and(|t| t.mobile_sim.enabled && self.is_dev_mode());
        let mut tool_btns = vec![
            (IconKind::Sparkles, HitAction::ToggleDrawer(DrawerTab::AiAssistant), self.drawer == Some(DrawerTab::AiAssistant), "tool_ai", "AI Assistant"),
            (IconKind::History, HitAction::ToggleDrawer(DrawerTab::History), self.drawer == Some(DrawerTab::History), "tool_history", "Riwayat Penelusuran (Ctrl+H)"),
            (IconKind::Download, HitAction::ToggleDrawer(DrawerTab::Downloads), self.drawer == Some(DrawerTab::Downloads), "tool_downloads", "Unduhan"),
            (IconKind::Layers, HitAction::ToggleDrawer(DrawerTab::Workspaces), self.drawer == Some(DrawerTab::Workspaces), "tool_workspaces", "Workspace Sesi"),
            (IconKind::Users, HitAction::ToggleDrawer(DrawerTab::Profiles), self.drawer == Some(DrawerTab::Profiles), "tool_profiles", "Kelola Profil"),
            (IconKind::Sliders, HitAction::ToggleDrawer(DrawerTab::Monitor), self.drawer == Some(DrawerTab::Monitor), "tool_monitor", "Monitor & Setelan"),
        ];
        if nav.tool_count > 6 {
            tool_btns.push((
                IconKind::Toolbox,
                HitAction::ToggleDrawer(DrawerTab::DeveloperToolbox),
                self.drawer == Some(DrawerTab::DeveloperToolbox),
                "tool_toolbox",
                "Developer Toolbox",
            ));
        }
        for (i, (ico, act, active, tip_key, tip_text)) in tool_btns.into_iter().enumerate() {
            let r = nav.tool_rects[i];
            if active || hover.is_some_and(|(hx, hy)| r.contains(hx, hy)) {
                fill_rounded(&rt, r, 6.0, pal.hover_overlay);
            }
            let col = if active { pal.accent } else { pal.text_main };
            draw_icon(f, &rt, ico, r, if r.w < 26.0 { 13.5 } else { 15.5 }, col);
            let show_dot = (matches!(ico, IconKind::Download)
                && (self.downloads.iter().any(|d| d.status == DownloadStatus::InProgress)
                    || self.torrents.iter().any(|t| {
                        matches!(
                            t.state,
                            TorrentState::Initializing
                                | TorrentState::Downloading
                                | TorrentState::Seeding
                        )
                    })))
                || (matches!(ico, IconKind::Toolbox) && (split_active || mobile_sim_active));
            if show_dot {
                fill_rounded(
                    &rt,
                    LogicalRect::new(r.x + r.w - 8.5, r.y + r.h - 8.5, 6.0, 6.0),
                    3.0,
                    pal.accent,
                );
            }
            hits.push(HitZone { rect: r, action: act, in_caption_bar: false });
            tooltips.push(TooltipZone {
                rect: r,
                key: tip_key,
                text: tip_text.into(),
                warning_title: None,
            });
        }
    }
}
