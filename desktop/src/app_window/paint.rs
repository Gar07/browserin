//! Main-window painting extracted from `app_window` (audit item 18).
//!
//! Child module of `app_window`: reaches shell state/helpers via
//! `super::*`. Behavior is unchanged by the move.

use super::*;

pub(super) struct HitZone {
    pub(super) rect: LogicalRect,
    pub(super) action: HitAction,
    pub(super) in_caption_bar: bool,
}

#[derive(Clone)]
pub(super) struct TooltipZone {
    pub(super) rect: LogicalRect,
    pub(super) key: &'static str,
    pub(super) text: String,
    pub(super) warning_title: Option<&'static str>,
}

#[derive(Clone)]

impl BrowserWindow {
    pub(super) fn paint(&mut self) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let w_px = (rc.right - rc.left).max(1) as u32;
        let h_px = (rc.bottom - rc.top).max(1) as u32;
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let w_dip = px_to_dip(w_px as i32, dpi);
        let h_dip = px_to_dip(h_px as i32, dpi);

        if self.rt.borrow().is_none() {
            if let Ok(rt) = self.factories.create_hwnd_target(self.hwnd, w_px, h_px) {
                *self.rt.borrow_mut() = Some(rt);
            }
        }
        let Some(rt) = self.rt.borrow().clone() else {
            return;
        };

        unsafe {
            rt.SetDpi(dpi as f32, dpi as f32);
            let _ = rt.Resize(&windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                width: w_px,
                height: h_px,
            });
            rt.BeginDraw();
        }

        let pal = self.palette;
        let f = &self.factories;
        let density = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).ui_density;
        let (tab_h, bar_h) = shell_metrics(density);
        let hover = self.hover_pt;
        let mut hits: Vec<HitZone> = Vec::new();
        let mut tooltips: Vec<TooltipZone> = Vec::new();
        let mut tab_rects: Vec<LogicalRect> = Vec::new();

        // Background frame
        fill_rect(&rt, LogicalRect::new(0.0, 0.0, w_dip, h_dip), pal.frame_bg);

        if self.core.lock.is_locked() {
            let min_r = LogicalRect::new(w_dip - 132.0, 0.0, 44.0, tab_h);
            let max_r = LogicalRect::new(w_dip - 88.0, 0.0, 44.0, tab_h);
            let cls_r = LogicalRect::new(w_dip - 44.0, 0.0, 44.0, tab_h);

            if hover.is_some_and(|(hx, hy)| min_r.contains(hx, hy)) {
                fill_rect(&rt, min_r, pal.hover_overlay);
            }
            draw_icon(f, &rt, IconKind::Minimize, min_r, 11.0, pal.text_main);
            if hover.is_some_and(|(hx, hy)| max_r.contains(hx, hy)) {
                fill_rect(&rt, max_r, pal.hover_overlay);
            }
            let max_ico = if unsafe { IsZoomed(self.hwnd).as_bool() } { IconKind::Restore } else { IconKind::Maximize };
            draw_icon(f, &rt, max_ico, max_r, 11.0, pal.text_main);
            if hover.is_some_and(|(hx, hy)| cls_r.contains(hx, hy)) {
                fill_rect(&rt, cls_r, d2d_rgb(196, 43, 28));
            }
            draw_icon(f, &rt, IconKind::Xmark, cls_r, 12.0, pal.text_main);
            hits.push(HitZone { rect: min_r, action: HitAction::WinMin, in_caption_bar: true });
            hits.push(HitZone { rect: max_r, action: HitAction::WinMax, in_caption_bar: true });
            hits.push(HitZone { rect: cls_r, action: HitAction::WinClose, in_caption_bar: true });

            let card_w = (w_dip - 48.0).clamp(260.0, 400.0);
            let card_h = 248.0;
            let card_x = (w_dip - card_w) * 0.5;
            let card_y = tab_h + ((h_dip - tab_h - card_h) * 0.5).max(16.0);
            let card_r = LogicalRect::new(card_x, card_y, card_w, card_h);
            fill_rounded(&rt, card_r, 12.0, pal.surface_bg);
            draw_rounded(&rt, card_r, 12.0, 1.0, pal.border);

            draw_icon(
                f,
                &rt,
                IconKind::Lock,
                LogicalRect::new(card_x + (card_w - 36.0) * 0.5, card_y + 18.0, 36.0, 36.0),
                24.0,
                pal.accent,
            );
            draw_text(
                &rt,
                &f.ui_14_bold,
                "Browserin Terkunci",
                LogicalRect::new(card_x + 20.0, card_y + 60.0, card_w - 40.0, 24.0),
                pal.text_main,
                TextAlign::Center,
            );
            draw_text(
                &rt,
                &f.ui_11,
                "Masukkan sandi browser untuk membuka sesi dan kata sandi.",
                LogicalRect::new(card_x + 20.0, card_y + 84.0, card_w - 40.0, 20.0),
                pal.text_muted,
                TextAlign::Center,
            );

            let box_r = LogicalRect::new(card_x + 20.0, card_y + 116.0, card_w - 40.0, 34.0);
            fill_rounded(&rt, box_r, 8.0, pal.omnibox_bg);
            let lock_focused = unsafe { GetFocus() == self.lock_edit };
            draw_rounded(
                &rt,
                box_r,
                8.0,
                1.0,
                if lock_focused { pal.accent } else { pal.border },
            );

            if let Some(err) = self.lock_error.as_deref() {
                draw_text(
                    &rt,
                    &f.ui_11,
                    err,
                    LogicalRect::new(card_x + 20.0, card_y + 156.0, card_w - 40.0, 22.0),
                    pal.danger,
                    TextAlign::Center,
                );
            }

            let btn_r = LogicalRect::new(card_x + (card_w - 136.0) * 0.5, card_y + 190.0, 136.0, 34.0);
            fill_rounded(&rt, btn_r, 8.0, pal.accent);
            draw_text(
                &rt,
                &f.ui_12_bold,
                "Buka Kunci",
                btn_r,
                contrast_fg(pal.accent),
                TextAlign::Center,
            );
            hits.push(HitZone {
                rect: btn_r,
                action: HitAction::LockUnlockSubmit,
                in_caption_bar: false,
            });

            unsafe {
                let _ = rt.EndDraw(None, None);
            }
            self.hits = hits;
            self.tooltips = tooltips;
            self.tab_rects = tab_rects;
            return;
        }

        let in_fullscreen = self.is_fullscreen();
        if !in_fullscreen {
        // ---- Row 1: Top-left Bookmark Trigger + Tab Strip ----
        let strip = compute_tab_strip_layout(w_dip, tab_h, self.tabs.len(), self.tab_scroll_x);
        self.tab_scroll_x = strip.clamped_scroll_x;

        let bm_r = strip.bookmark_btn;
        let bm_active = self.drawer == Some(DrawerTab::Bookmarks);
        let bm_hovered = hover.is_some_and(|(hx, hy)| bm_r.contains(hx, hy));
        if bm_active {
            fill_rounded(&rt, LogicalRect::new(bm_r.x, bm_r.y, bm_r.w, bm_r.h + 8.0), 8.0, pal.toolbar_bg);
        } else if bm_hovered {
            fill_rounded(
                &rt,
                LogicalRect::new(bm_r.x + 1.0, bm_r.y + 1.0, bm_r.w - 2.0, (bm_r.h - 4.0).max(16.0)),
                7.0,
                pal.tab_hover_bg,
            );
        }
        if self.app_icon.borrow().is_none() {
            *self.app_icon.borrow_mut() = decode_png_bitmap(f, &rt, APP_ICON_PNG);
        }
        let bm_ico_r = LogicalRect::new(bm_r.x + (bm_r.w - 16.0) * 0.5, bm_r.y + (bm_r.h - 16.0) * 0.5, 16.0, 16.0);
        if let Some(icon_bmp) = &*self.app_icon.borrow() {
            draw_bitmap_rect(&rt, icon_bmp, bm_ico_r);
        } else {
            draw_icon(f, &rt, IconKind::Bookmark, bm_r, 14.0, if bm_active { pal.accent } else { pal.text_main });
        }
        hits.push(HitZone {
            rect: bm_r,
            action: HitAction::ToggleDrawer(DrawerTab::Bookmarks),
            in_caption_bar: true,
        });
        tooltips.push(TooltipZone {
            rect: bm_r,
            key: "top_bookmark",
            text: "Bookmark (Ctrl+Shift+B)".into(),
            warning_title: None,
        });

        let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
            a: 0.35,
            ..pal.text_muted
        };
        let avail_tabs_w = strip.avail_tabs_w;
        let tab_w = strip.tab_w;
        let mut tx = strip.tabs_start_x - self.tab_scroll_x;
        unsafe {
            rt.PushAxisAlignedClip(
                &LogicalRect::new(strip.tabs_start_x, 0.0, avail_tabs_w, tab_h).to_d2d(),
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
        for (i, t) in self.tabs.iter().enumerate() {
            let tr = LogicalRect::new(tx, 5.0, tab_w - 2.0, tab_h - 5.0);
            tab_rects.push(tr);
            let is_active = self.active_tab_id.as_deref() == Some(t.entry.id.as_str());
            let hovered = hover.is_some_and(|(hx, hy)| tr.contains(hx, hy));

            if is_active {
                fill_rounded(&rt, LogicalRect::new(tr.x, tr.y, tr.w, tr.h + 8.0), 8.0, pal.toolbar_bg);
                // Audit item 14: visible keyboard-focus ring on the active
                // tab while the shell window itself holds focus.
                if unsafe { GetFocus() == self.hwnd } {
                    draw_rounded(
                        &rt,
                        LogicalRect::new(tr.x - 1.0, tr.y - 1.0, tr.w + 2.0, tr.h + 10.0),
                        8.0,
                        2.0,
                        pal.accent,
                    );
                }
            } else if hovered {
                fill_rounded(
                    &rt,
                    LogicalRect::new(tr.x + 1.0, tr.y + 1.0, (tr.w - 2.0).max(8.0), (tr.h - 5.0).max(16.0)),
                    7.0,
                    pal.tab_hover_bg,
                );
            } else if let Some(next_tab) = self.tabs.get(i + 1) {
                let next_active = self.active_tab_id.as_deref() == Some(next_tab.entry.id.as_str());
                let next_tr = LogicalRect::new(tx + tab_w, 5.0, tab_w - 2.0, tab_h - 5.0);
                let next_hovered = hover.is_some_and(|(hx, hy)| next_tr.contains(hx, hy));
                if !next_active && !next_hovered {
                    let div_x = tr.x + tr.w + 0.5;
                    let div_h = 16.0_f32;
                    let div_y = tr.y + (tr.h - div_h) * 0.5;
                    draw_line(&rt, div_x, div_y, div_x, div_y + div_h, 1.0, sep_col);
                }
            }

            // Favicon or Media/Globe icon
            let fav_r = LogicalRect::new(tr.x + 9.0, tr.y + (tr.h - 15.0) * 0.5, 15.0, 15.0);
            let media_kind = local_media_tab_kind(&t.entry.url);
            if let Some(mk) = media_kind {
                let ico_col = if is_active { pal.accent } else { pal.text_main };
                draw_icon(f, &rt, media_tab_icon(mk), fav_r, 13.0, ico_col);
            } else if let Some(bmp) = &t.favicon {
                draw_bitmap_rect(&rt, bmp, fav_r);
            } else {
                draw_icon(f, &rt, IconKind::Globe, fav_r, 12.5, pal.text_muted);
            }

            // Compact Solid Role Badge (hidden for Ephemeral local media tabs)
            let hide_eph_badge = t.entry.is_ephemeral && media_kind.is_some();
            let title_x = if hide_eph_badge {
                fav_r.x + fav_r.w + 6.0
            } else {
                let badge_txt = if t.entry.is_ephemeral {
                    "Eph".to_string()
                } else {
                    t.entry.profile_key.chars().take(6).collect()
                };
                let bw = (measure_text_width(&f.dwrite, &f.ui_10_bold, &badge_txt) + 8.0)
                    .clamp(24.0, 54.0);
                let br = LogicalRect::new(tr.x + 28.0, tr.y + (tr.h - 15.0) * 0.5, bw, 15.0);
                fill_rounded(&rt, br, 4.0, parse_hex_color(&t.entry.profile_color, pal.accent));
                draw_text(&rt, &f.ui_10_bold, &badge_txt, br, d2d_rgb(255, 255, 255), TextAlign::Center);
                br.x + br.w + 6.0
            };

            // Title + status icons + Chrome-style close button
            let show_close = is_active || hovered;
            let close_r = LogicalRect::new(tr.x + tr.w - 22.0, tr.y + (tr.h - 16.0) * 0.5, 16.0, 16.0);
            let mut right_edge = if show_close { close_r.x - 3.0 } else { tr.x + tr.w - 8.0 };
            if t.entry.is_sleeping {
                right_edge -= 14.0;
                draw_icon(f, &rt, IconKind::Moon, LogicalRect::new(right_edge, tr.y, 13.0, tr.h), 10.5, pal.text_muted);
            }
            if t.entry.is_playing_audio {
                right_edge -= 14.0;
                draw_icon(f, &rt, IconKind::Volume, LogicalRect::new(right_edge, tr.y, 13.0, tr.h), 10.5, pal.accent);
            }
            if t.entry.is_pinned {
                right_edge -= 14.0;
                draw_icon(f, &rt, IconKind::Pin, LogicalRect::new(right_edge, tr.y, 13.0, tr.h), 10.5, pal.accent);
            }
            let title_w = (right_edge - title_x - 3.0).max(8.0);
            let title_str = if t.entry.title.trim().is_empty() || t.entry.url == "about:blank" {
                "Tab Baru"
            } else {
                t.entry.title.as_str()
            };
            let title_col = if t.entry.is_sleeping {
                pal.text_muted
            } else if show_close {
                pal.text_main
            } else {
                windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                    a: 0.85,
                    ..pal.text_main
                }
            };
            draw_text(&rt, &f.ui_tab, title_str, LogicalRect::new(title_x, tr.y, title_w, tr.h), title_col, TextAlign::Left);

            if show_close {
                if hover.is_some_and(|(hx, hy)| close_r.contains(hx, hy)) {
                    fill_rounded(&rt, close_r, 8.0, pal.hover_overlay);
                }
                draw_icon(f, &rt, IconKind::Xmark, close_r, 9.5, pal.text_main);
                hits.push(HitZone { rect: close_r, action: HitAction::TabClose(i), in_caption_bar: true });
            }
            hits.push(HitZone { rect: tr, action: HitAction::TabSelect(i), in_caption_bar: true });

            tx += tab_w;
        }
        unsafe {
            rt.PopAxisAlignedClip();
        }

        // '+' New Tab button glued right after last visible tab
        let add_x = strip.add_x;
        let new_tab_r = LogicalRect::new(add_x, (tab_h - 26.0) * 0.5 + 2.0, 26.0, 26.0);
        if hover.is_some_and(|(hx, hy)| new_tab_r.contains(hx, hy)) {
            fill_rounded(&rt, new_tab_r, 6.0, pal.hover_overlay);
        }
        draw_icon(f, &rt, IconKind::Plus, new_tab_r, 12.0, pal.text_main);
        hits.push(HitZone { rect: new_tab_r, action: HitAction::NewTab, in_caption_bar: true });
        tooltips.push(TooltipZone {
            rect: new_tab_r,
            key: "new_tab",
            text: "Tab Baru (Ctrl+T)".into(),
            warning_title: None,
        });

        // Overflow + Window Caption Buttons (Right)
        let ovf_r = LogicalRect::new(w_dip - 166.0, (tab_h - 28.0) * 0.5, 28.0, 28.0);
        let min_r = LogicalRect::new(w_dip - 132.0, 0.0, 44.0, tab_h);
        let max_r = LogicalRect::new(w_dip - 88.0, 0.0, 44.0, tab_h);
        let cls_r = LogicalRect::new(w_dip - 44.0, 0.0, 44.0, tab_h);

        if hover.is_some_and(|(hx, hy)| ovf_r.contains(hx, hy)) {
            fill_rounded(&rt, ovf_r, 6.0, pal.hover_overlay);
        }
        draw_icon(f, &rt, IconKind::ChevronDown, ovf_r, 11.0, pal.text_main);

        if hover.is_some_and(|(hx, hy)| min_r.contains(hx, hy)) {
            fill_rect(&rt, min_r, pal.hover_overlay);
        }
        draw_icon(f, &rt, IconKind::Minimize, min_r, 11.0, pal.text_main);

        if hover.is_some_and(|(hx, hy)| max_r.contains(hx, hy)) {
            fill_rect(&rt, max_r, pal.hover_overlay);
        }
        let max_ico = if unsafe { IsZoomed(self.hwnd).as_bool() } { IconKind::Restore } else { IconKind::Maximize };
        draw_icon(f, &rt, max_ico, max_r, 11.0, pal.text_main);

        if hover.is_some_and(|(hx, hy)| cls_r.contains(hx, hy)) {
            fill_rect(&rt, cls_r, d2d_rgb(196, 43, 28));
        }
        draw_icon(f, &rt, IconKind::Xmark, cls_r, 12.0, pal.text_main);

        hits.push(HitZone { rect: ovf_r, action: HitAction::OverflowTabs, in_caption_bar: true });
        hits.push(HitZone { rect: min_r, action: HitAction::WinMin, in_caption_bar: true });
        hits.push(HitZone { rect: max_r, action: HitAction::WinMax, in_caption_bar: true });
        hits.push(HitZone { rect: cls_r, action: HitAction::WinClose, in_caption_bar: true });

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

        // ---- Row 3: Find Bar ----
        if self.find_open {
            let fy = tab_h + bar_h;
            fill_rect(&rt, LogicalRect::new(0.0, fy, w_dip, 38.0), pal.toolbar_bg);
            draw_line(&rt, 0.0, fy + 38.0, w_dip, fy + 38.0, 1.0, pal.border);
            let f_box = LogicalRect::new((w_dip - 308.0).max(8.0), fy + 4.0, 224.0, 30.0);
            fill_rounded(&rt, f_box, 8.0, pal.omnibox_bg);
            draw_rounded(&rt, f_box, 8.0, 1.0, pal.border);
            let nxt = LogicalRect::new(f_box.x + f_box.w + 6.0, fy + 5.0, 46.0, 28.0);
            let cls = LogicalRect::new(nxt.x + 50.0, fy + 5.0, 28.0, 28.0);
            fill_rounded(&rt, nxt, 8.0, pal.surface_bg);
            draw_rounded(&rt, nxt, 8.0, 1.0, pal.border);
            draw_text(&rt, &f.ui_11, "Cari", nxt, pal.text_main, TextAlign::Center);
            draw_icon(f, &rt, IconKind::Xmark, cls, 12.0, pal.text_main);
            hits.push(HitZone { rect: nxt, action: HitAction::FindNext, in_caption_bar: false });
            hits.push(HitZone { rect: cls, action: HitAction::FindClose, in_caption_bar: false });
        }
        }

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

        self.hits = hits;
        self.tooltips = tooltips;
        self.tab_rects = tab_rects;

        unsafe {
            if rt.EndDraw(None, None).is_err() {
                *self.rt.borrow_mut() = None;
                *self.app_icon.borrow_mut() = None;
            }
        }
    }
}
