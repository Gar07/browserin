//! Viewport overlays (mobile-sim stage, split bar, sleeping/crashed/blank states).
//!
//! Child of `app_window::paint`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

impl BrowserWindow {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_viewport_overlays(&mut self, rt: &ID2D1HwndRenderTarget, f: &D2dFactorySet, pal: ThemePalette, hover: Option<(f32, f32)>, mut hits: &mut Vec<HitZone>, mut tooltips: &mut Vec<TooltipZone>) {
        // ---- Viewport overlays (Mobile Sim stage, split bar, sleeping, crashed, or clean Start Screen when blank) ----
        if let Some(t) = self.active_tab() {
            let mut vp = self.viewport_rect_dip;
            let active_msim = self.active_mobile_sim_layout(t);
            if !t.entry.is_sleeping && t.entry.crash_kind.is_none() {
                if let Some(ref msl) = active_msim {
                    draw_mobile_sim_stage(
                        &rt,
                        f,
                        &pal,
                        hover,
                        t,
                        msl,
                        is_blank_url(&t.entry.url),
                        &mut hits,
                        &mut tooltips,
                    );
                } else if let Some(sl) = self
                    .active_split_layout(t)
                    .filter(|_| self.html_fullscreen_ctrl.is_none())
                {
                    let sbr = compute_split_bar_rects(sl.bar);
                    if sbr.sync_click_btn.w > 0.0 {
                        tooltips.push(TooltipZone {
                            rect: sbr.sync_click_btn,
                            key: "sync_click",
                            text: "Meniru klik ke pane kedua berisiko memicu double POST, double upload file, atau popup ganda.".into(),
                            warning_title: Some("Peringatan Sync Click"),
                        });
                    }
                    fill_rect(&rt, sbr.bar, pal.toolbar_bg);
                    draw_line(&rt, sbr.bar.x, sbr.bar.y + sbr.bar.h, sbr.bar.x + sbr.bar.w, sbr.bar.y + sbr.bar.h, 1.0, pal.border);

                    if let Some(lbl) = sbr.desktop_lbl {
                        draw_text(&rt, &f.ui_11, "Desktop", lbl, pal.text_muted, TextAlign::Left);
                    }
                    let d_hov = hover.is_some_and(|(hx, hy)| sbr.desktop_btn.contains(hx, hy));
                    fill_rounded(&rt, sbr.desktop_btn, 6.0, if d_hov { pal.hover_overlay } else { pal.surface_bg });
                    draw_rounded(&rt, sbr.desktop_btn, 6.0, 1.0, pal.border);
                    let d_txt = format!("{} - {}%", t.split.desktop_preset.label(), (sl.desktop_zoom * 100.0).round());
                    draw_text(
                        &rt,
                        &f.ui_11,
                        &d_txt,
                        LogicalRect::new(sbr.desktop_btn.x + 8.0, sbr.desktop_btn.y, (sbr.desktop_btn.w - 24.0).max(20.0), sbr.desktop_btn.h),
                        pal.text_main,
                        TextAlign::Left,
                    );
                    draw_icon(
                        f,
                        &rt,
                        IconKind::ChevronDown,
                        LogicalRect::new(sbr.desktop_btn.x + sbr.desktop_btn.w - 18.0, sbr.desktop_btn.y, 14.0, sbr.desktop_btn.h),
                        10.0,
                        pal.text_muted,
                    );
                    hits.push(HitZone { rect: sbr.desktop_btn, action: HitAction::SplitDropdownDesktop(sbr.desktop_btn), in_caption_bar: false });

                    for (cb_rect, checked, label, act) in [
                        (sbr.sync_scroll_btn, t.split.sync_scroll, "Sync Scroll", HitAction::SplitToggleSyncScroll),
                        (sbr.sync_input_btn, t.split.sync_input, "Sync Input", HitAction::SplitToggleSyncInput),
                        (sbr.sync_click_btn, t.split.sync_click, "Sync Click", HitAction::SplitToggleSyncClick),
                        (sbr.mobile_ua_btn, t.split.mobile_ua, "Mobile UA", HitAction::SplitToggleMobileUa),
                    ] {
                        if cb_rect.w <= 0.0 {
                            continue;
                        }
                        if hover.is_some_and(|(hx, hy)| cb_rect.contains(hx, hy)) {
                            fill_rounded(&rt, cb_rect, 6.0, pal.hover_overlay);
                        }
                        let box_r = LogicalRect::new(cb_rect.x + 4.0, cb_rect.y + 5.0, 14.0, 14.0);
                        if checked {
                            fill_rounded(&rt, box_r, 4.0, pal.accent);
                            draw_icon(f, &rt, IconKind::Check, box_r, 11.0, contrast_fg(pal.accent));
                        } else {
                            fill_rounded(&rt, box_r, 4.0, pal.omnibox_bg);
                            draw_rounded(&rt, box_r, 4.0, 1.0, pal.border);
                        }
                        let lbl_r = LogicalRect::new(box_r.x + 18.0, cb_rect.y, (cb_rect.w - 22.0).max(0.0), cb_rect.h);
                        draw_text(&rt, &f.ui_11, label, lbl_r, pal.text_main, TextAlign::Left);
                        hits.push(HitZone { rect: cb_rect, action: act, in_caption_bar: false });
                    }

                    if let Some(lbl) = sbr.mobile_lbl {
                        draw_text(&rt, &f.ui_11, "Mobile", lbl, pal.text_muted, TextAlign::Right);
                    }
                    let m_hov = hover.is_some_and(|(hx, hy)| sbr.mobile_btn.contains(hx, hy));
                    fill_rounded(&rt, sbr.mobile_btn, 6.0, if m_hov { pal.hover_overlay } else { pal.surface_bg });
                    draw_rounded(&rt, sbr.mobile_btn, 6.0, 1.0, pal.border);
                    draw_text(
                        &rt,
                        &f.ui_11,
                        t.split.mobile_preset.label(),
                        LogicalRect::new(sbr.mobile_btn.x + 8.0, sbr.mobile_btn.y, (sbr.mobile_btn.w - 24.0).max(20.0), sbr.mobile_btn.h),
                        pal.text_main,
                        TextAlign::Left,
                    );
                    draw_icon(
                        f,
                        &rt,
                        IconKind::ChevronDown,
                        LogicalRect::new(sbr.mobile_btn.x + sbr.mobile_btn.w - 18.0, sbr.mobile_btn.y, 14.0, sbr.mobile_btn.h),
                        10.0,
                        pal.text_muted,
                    );
                    hits.push(HitZone { rect: sbr.mobile_btn, action: HitAction::SplitDropdownMobile(sbr.mobile_btn), in_caption_bar: false });

                    if hover.is_some_and(|(hx, hy)| sbr.close_btn.contains(hx, hy)) {
                        fill_rounded(&rt, sbr.close_btn, 6.0, pal.hover_overlay);
                    }
                    draw_icon(f, &rt, IconKind::Xmark, sbr.close_btn, 12.0, pal.text_main);
                    hits.push(HitZone { rect: sbr.close_btn, action: HitAction::SplitClose, in_caption_bar: false });

                    if !is_blank_url(&t.entry.url) {
                        draw_split_device_frames(&rt, &pal, &sl);
                    } else {
                        vp = LogicalRect::new(vp.x, sbr.bar.y + sbr.bar.h, vp.w, (vp.h - sbr.bar.h).max(40.0));
                    }
                }
            }
            if t.entry.is_sleeping {
                fill_rect(&rt, vp, pal.frame_bg);
                let cx = vp.x + vp.w * 0.5;
                let cy = vp.y + vp.h * 0.5 - 30.0;
                draw_icon(f, &rt, IconKind::Moon, LogicalRect::new(cx - 24.0, cy - 36.0, 48.0, 36.0), 28.0, pal.text_muted);
                draw_text(&rt, &f.ui_14_bold, "Tab dalam mode Sleep", LogicalRect::new(cx - 160.0, cy + 8.0, 320.0, 24.0), pal.text_main, TextAlign::Center);
                let wake_r = LogicalRect::new(cx - 64.0, cy + 44.0, 128.0, 32.0);
                fill_rounded(&rt, wake_r, 8.0, pal.accent);
                draw_text(&rt, &f.ui_12_bold, "Bangunkan Tab", wake_r, contrast_fg(pal.accent), TextAlign::Center);
                hits.push(HitZone { rect: wake_r, action: HitAction::WakeTab, in_caption_bar: false });
            } else if let Some(kind) = &t.entry.crash_kind {
                fill_rect(&rt, vp, pal.frame_bg);
                let cx = vp.x + vp.w * 0.5;
                let cy = vp.y + vp.h * 0.5 - 30.0;
                draw_icon(f, &rt, IconKind::Warning, LogicalRect::new(cx - 24.0, cy - 36.0, 48.0, 36.0), 28.0, pal.warn);
                draw_text(&rt, &f.ui_14_bold, "Halaman berhenti merespons", LogicalRect::new(cx - 180.0, cy + 8.0, 360.0, 24.0), pal.text_main, TextAlign::Center);
                draw_text(&rt, &f.ui_11, &format!("{kind:?}"), LogicalRect::new(cx - 180.0, cy + 32.0, 360.0, 20.0), pal.text_muted, TextAlign::Center);
                let rec_r = LogicalRect::new(cx - 64.0, cy + 60.0, 128.0, 32.0);
                fill_rounded(&rt, rec_r, 8.0, pal.accent);
                draw_text(&rt, &f.ui_12_bold, "Pulihkan Tab", rec_r, contrast_fg(pal.accent), TextAlign::Center);
                hits.push(HitZone { rect: rec_r, action: HitAction::RecoverTab, in_caption_bar: false });
            } else if active_msim.is_none() && is_blank_url(&t.entry.url) {
                fill_rect(&rt, vp, pal.toolbar_bg);
                let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
                let profiles = sync_profiles_store(
                    &self.core.profiles_dir,
                    &self.core.profiles_store_path,
                    &self.core.profile_names_path,
                    def.as_deref(),
                );
                let active_prof_id = t.entry.profile_id.clone();
                let active_is_eph = t.entry.is_ephemeral;
                let active_name = t.entry.profile_key.clone();

                let cw = (vp.w - 40.0).clamp(240.0, 580.0);
                let cx = vp.x + vp.w * 0.5;
                let cols = if cw >= 480.0 { 3 } else if cw >= 320.0 { 2 } else { 1 };
                let shown_profiles = profiles.len().min(9);
                let grid_rows = shown_profiles.div_ceil(cols).max(1);
                let total_h = 200.0 + grid_rows as f32 * 52.0;
                let top_y = (vp.y + (vp.h - total_h) * 0.4).max(vp.y + 20.0);

                if self.app_icon.borrow().is_none() {
                    *self.app_icon.borrow_mut() = decode_png_bitmap(f, &rt, APP_ICON_PNG);
                }
                if let Some(icon_bmp) = &*self.app_icon.borrow() {
                    draw_bitmap_rect(&rt, icon_bmp, LogicalRect::new(cx - 28.0, top_y, 56.0, 56.0));
                }
                draw_text(
                    &rt,
                    &f.ui_20_bold,
                    "Browserin",
                    LogicalRect::new(cx - 140.0, top_y + 62.0, 280.0, 28.0),
                    pal.text_main,
                    TextAlign::Center,
                );
                let role_meta = if active_is_eph {
                    "Mode Ephemeral | Sesi InPrivate (memori saja, tidak ditulis ke disk)".to_string()
                } else {
                    format!("Profil aktif: {active_name} | Sesi terisolasi")
                };
                draw_text(
                    &rt,
                    &f.ui_12,
                    &role_meta,
                    LogicalRect::new(cx - cw * 0.5, top_y + 92.0, cw, 20.0),
                    pal.text_muted,
                    TextAlign::Center,
                );

                // Quick actions row (<= 3 words each)
                let gap = 8.0_f32;
                let btn_w = ((cw - gap * 2.0) / 3.0).clamp(84.0, 134.0);
                let row_w = btn_w * 3.0 + gap * 2.0;
                let btn_x0 = cx - row_w * 0.5;
                let btn_y = top_y + 124.0;
                let actions = [
                    ("Fokus Omnibox", true, HitAction::FocusOmnibox),
                    ("Tab Ephemeral", false, HitAction::OpenTabInProfile { profile_id: "ephemeral".into(), is_ephemeral: true }),
                    ("Buat Profil", false, HitAction::OpenCreateProfileModal),
                ];
                for (bi, (label, primary, act)) in actions.into_iter().enumerate() {
                    let br = LogicalRect::new(btn_x0 + bi as f32 * (btn_w + gap), btn_y, btn_w, 32.0);
                    let hov = hover.is_some_and(|(hx, hy)| br.contains(hx, hy));
                    if primary {
                        fill_rounded(&rt, br, 8.0, pal.accent);
                        if hov {
                            fill_rounded(&rt, br, 8.0, pal.hover_overlay);
                        }
                        let fg = contrast_fg(pal.accent);
                        draw_text(&rt, &f.ui_12_bold, label, br, fg, TextAlign::Center);
                    } else {
                        fill_rounded(&rt, br, 8.0, if hov { pal.hover_overlay } else { pal.surface_bg });
                        draw_rounded(&rt, br, 8.0, 1.0, pal.border);
                        draw_text(&rt, &f.ui_12, label, br, pal.text_main, TextAlign::Center);
                    }
                    hits.push(HitZone { rect: br, action: act, in_caption_bar: false });
                }

                // Real Profile Picker Grid
                let grid_top = btn_y + 46.0;
                draw_text(
                    &rt,
                    &f.ui_11,
                    "Pilih Profil",
                    LogicalRect::new(cx - cw * 0.5, grid_top, cw, 18.0),
                    pal.text_muted,
                    TextAlign::Center,
                );
                let cell_gap = 10.0_f32;
                let cell_w = (cw - cell_gap * (cols as f32 - 1.0)) / cols as f32;
                let grid_y0 = grid_top + 24.0;
                for (pi, prof) in profiles.into_iter().take(shown_profiles).enumerate() {
                    let row = pi / cols;
                    let col = pi % cols;
                    let cr = LogicalRect::new(
                        cx - cw * 0.5 + col as f32 * (cell_w + cell_gap),
                        grid_y0 + row as f32 * 52.0,
                        cell_w,
                        42.0,
                    );
                    if cr.y + cr.h > vp.y + vp.h - 8.0 {
                        break;
                    }
                    let is_cur = !active_is_eph && prof.id == active_prof_id;
                    let hov = hover.is_some_and(|(hx, hy)| cr.contains(hx, hy));
                    let pcol = parse_hex_color(&prof.color, pal.accent);
                    fill_rounded(&rt, cr, 10.0, if hov { pal.hover_overlay } else { pal.surface_bg });
                    draw_rounded(&rt, cr, 10.0, if is_cur { 1.5 } else { 1.0 }, if is_cur { pcol } else { pal.border });
                    fill_rounded(&rt, LogicalRect::new(cr.x + 12.0, cr.y + 16.0, 10.0, 10.0), 5.0, pcol);
                    let tag = if is_cur { "Aktif" } else { "Buka Tab" };
                    let tag_w = if cell_w >= 148.0 { 56.0 } else { 0.0 };
                    draw_text(
                        &rt,
                        &f.ui_12_bold,
                        &prof.name,
                        LogicalRect::new(cr.x + 28.0, cr.y, (cr.w - 36.0 - tag_w).max(30.0), cr.h),
                        pal.text_main,
                        TextAlign::Left,
                    );
                    if tag_w > 0.0 {
                        draw_text(
                            &rt,
                            &f.ui_10_bold,
                            tag,
                            LogicalRect::new(cr.x + cr.w - tag_w - 8.0, cr.y, tag_w, cr.h),
                            if is_cur { pcol } else { pal.text_muted },
                            TextAlign::Right,
                        );
                    }
                    let action = if is_cur {
                        HitAction::FocusOmnibox
                    } else {
                        HitAction::OpenTabInProfile { profile_id: prof.id, is_ephemeral: false }
                    };
                    hits.push(HitZone { rect: cr, action, in_caption_bar: false });
                }
            }
        }
    }
}
