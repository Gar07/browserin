use super::*;

impl PopupInner {
    pub(super) fn paint(&self) {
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
            if let Ok(new_rt) = self.factories.create_hwnd_target(self.hwnd, w_px, h_px) {
                *self.rt.borrow_mut() = Some(new_rt);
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

        let pal = *self.palette.borrow();
        let outer = LogicalRect::new(0.5, 0.5, w_dip - 1.0, h_dip - 1.0);
        fill_rect(&rt, LogicalRect::new(0.0, 0.0, w_dip, h_dip), pal.surface_bg);
        draw_rounded(&rt, outer, 8.0, 1.0, pal.border);

        let hover = *self.hover_idx.borrow();
        let mut y = PAD;
        match &*self.content.borrow() {
            PopupContent::Suggestions { items, selected } => {
                for (idx, item) in items.iter().enumerate() {
                    let r = LogicalRect::new(PAD, y, w_dip - PAD * 2.0, ROW_H);
                    if *selected == idx as i32 {
                        fill_rounded(&rt, r, 6.0, pal.selected_bg);
                    } else if hover == Some(idx) {
                        fill_rounded(&rt, r, 6.0, pal.hover_overlay);
                    }
                    let (icon, icon_col) = if item.kind == "search" {
                        (IconKind::Search, pal.text_muted)
                    } else if item.kind == "bookmark" {
                        (IconKind::StarFilled, pal.accent)
                    } else {
                        (IconKind::History, pal.text_muted)
                    };
                    draw_icon(
                        &self.factories,
                        &rt,
                        icon,
                        LogicalRect::new(r.x + 8.0, r.y, 18.0, ROW_H),
                        13.0,
                        icon_col,
                    );
                    let title = if item.kind == "search" {
                        item.title.clone()
                    } else if item.title.trim().is_empty() {
                        item.url.clone()
                    } else {
                        item.title.clone()
                    };
                    let secondary = if item.kind == "search" {
                        "Google / URL".to_string()
                    } else {
                        item.url.clone()
                    };
                    let text_x = r.x + 32.0;
                    let avail = (r.w - 40.0).max(40.0);
                    let title_w = crate::d2d::measure_text_width(&self.factories.dwrite, &self.factories.ui_12, &title)
                        .min(avail * 0.55);
                    draw_text(
                        &rt,
                        &self.factories.ui_12,
                        &title,
                        LogicalRect::new(text_x, r.y, title_w + 4.0, ROW_H),
                        pal.text_main,
                        TextAlign::Left,
                    );
                    let sub_x = text_x + title_w + 8.0;
                    if sub_x + 20.0 < r.x + r.w {
                        draw_text(
                            &rt,
                            &self.factories.ui_11,
                            &format!("- {secondary}"),
                            LogicalRect::new(sub_x, r.y, (r.x + r.w - sub_x - 8.0).max(10.0), ROW_H),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                    }
                    y += ROW_H;
                }
            }
            PopupContent::Menu { rows } => {
                for (idx, row) in rows.iter().enumerate() {
                    if row.is_separator {
                        crate::d2d::draw_line(&rt, PAD + 6.0, y + 4.5, w_dip - PAD - 6.0, y + 4.5, 1.0, pal.border);
                        y += 9.0;
                        continue;
                    }
                    let r = LogicalRect::new(PAD, y, w_dip - PAD * 2.0, 32.0);
                    if hover == Some(idx) {
                        fill_rounded(&rt, r, 6.0, pal.hover_overlay);
                    }
                    let mut text_x = r.x + 10.0;
                    if let Some(hex) = &row.badge_color {
                        let c = parse_hex_color(hex, pal.accent);
                        fill_rounded(&rt, LogicalRect::new(text_x, r.y + 10.0, 11.0, 11.0), 5.5, c);
                        text_x += 18.0;
                    }
                    draw_text(
                        &rt,
                        &self.factories.ui_12,
                        &row.label,
                        LogicalRect::new(text_x, r.y, (r.x + r.w - text_x - 8.0).max(20.0), 32.0),
                        pal.text_main,
                        TextAlign::Left,
                    );
                    y += 32.0;
                }
            }
            PopupContent::SavePassword {
                profile_name,
                profile_color,
                origin,
                username,
            } => {
                draw_text(
                    &rt,
                    &self.factories.ui_12_bold,
                    "Simpan kata sandi?",
                    LogicalRect::new(14.0, 12.0, 170.0, 20.0),
                    pal.text_main,
                    TextAlign::Left,
                );
                let col = parse_hex_color(profile_color, pal.accent);
                let pill_w = 132.0_f32;
                let pill_x = w_dip - pill_w - 14.0;
                fill_rounded(&rt, LogicalRect::new(pill_x, 15.0, 8.0, 8.0), 4.0, col);
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    profile_name,
                    LogicalRect::new(pill_x + 12.0, 11.0, pill_w - 12.0, 18.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    origin,
                    LogicalRect::new(14.0, 36.0, w_dip - 28.0, 16.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
                draw_text(
                    &rt,
                    &self.factories.ui_12,
                    &format!("{username} | ••••••••"),
                    LogicalRect::new(14.0, 56.0, w_dip - 28.0, 20.0),
                    pal.text_main,
                    TextAlign::Left,
                );

                let btns = [
                    ("Jangan Pernah", false),
                    ("Nanti", false),
                    ("Simpan", true),
                ];
                for (idx, (lbl, primary)) in btns.into_iter().enumerate() {
                    let r = save_pw_btn_rect(idx);
                    let bg = if primary {
                        pal.accent
                    } else if hover == Some(idx) {
                        pal.hover_overlay
                    } else {
                        pal.panel_bg
                    };
                    fill_rounded(&rt, r, 8.0, bg);
                    if !primary {
                        draw_rounded(&rt, r, 8.0, 1.0, pal.border);
                    }
                    let fg = if primary {
                        crate::theme::contrast_fg(pal.accent)
                    } else {
                        pal.text_main
                    };
                    draw_text(&rt, &self.factories.ui_11, lbl, r, fg, TextAlign::Center);
                }
            }
            PopupContent::Tooltip { text } => {
                draw_rounded(&rt, outer, 6.0, 1.0, pal.border);
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    text,
                    LogicalRect::new(8.0, 0.0, (w_dip - 16.0).max(24.0), h_dip),
                    pal.text_main,
                    TextAlign::Center,
                );
            }
            PopupContent::WarningTooltip { title, body } => {
                draw_rounded(&rt, outer, 8.0, 1.25, pal.warn);
                draw_icon(
                    &self.factories,
                    &rt,
                    IconKind::Warning,
                    LogicalRect::new(10.0, 10.0, 18.0, 18.0),
                    15.0,
                    pal.warn,
                );
                draw_text(
                    &rt,
                    &self.factories.ui_12_bold,
                    title,
                    LogicalRect::new(32.0, 9.0, (w_dip - 42.0).max(40.0), 18.0),
                    pal.text_main,
                    TextAlign::Left,
                );
                draw_text(
                    &rt,
                    &self.factories.ui_12_wrap,
                    body,
                    LogicalRect::new(32.0, 29.0, (w_dip - 42.0).max(40.0), (h_dip - 36.0).max(20.0)),
                    pal.text_muted,
                    TextAlign::Left,
                );
            }
            PopupContent::AdblockQuick {
                host,
                enabled,
                whitelisted,
                is_local_bypass,
                tab_blocked,
                session_blocked,
                blocked_popups,
            } => {
                let can_site = !*is_local_bypass && !host.is_empty();
                let (ico, ico_col, status_lbl) = if !*enabled {
                    (IconKind::ShieldOff, pal.text_muted, "Nonaktif")
                } else if *is_local_bypass {
                    (IconKind::ShieldOff, pal.text_muted, "Bypass Lokal")
                } else if *whitelisted {
                    (IconKind::ShieldOff, pal.warn, "Dijeda")
                } else {
                    (IconKind::ShieldCheck, pal.ok, "Aktif")
                };

                draw_icon(
                    &self.factories,
                    &rt,
                    ico,
                    LogicalRect::new(12.0, 11.0, 18.0, 18.0),
                    15.0,
                    ico_col,
                );
                let title = if host.is_empty() { "Halaman Internal" } else { host.as_str() };
                draw_text(
                    &rt,
                    &self.factories.ui_12_bold,
                    title,
                    LogicalRect::new(34.0, 10.0, w_dip - 134.0, 20.0),
                    pal.text_main,
                    TextAlign::Left,
                );
                let badge_r = LogicalRect::new(w_dip - 96.0, 10.0, 84.0, 20.0);
                fill_rounded(&rt, badge_r, 6.0, pal.panel_bg);
                draw_rounded(&rt, badge_r, 6.0, 1.0, pal.border);
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    status_lbl,
                    badge_r,
                    ico_col,
                    TextAlign::Center,
                );

                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    &format!("Tab ini: {tab_blocked} diblokir | Sesi: {session_blocked} diblokir"),
                    LogicalRect::new(12.0, 35.0, w_dip - 24.0, 18.0),
                    pal.text_main,
                    TextAlign::Left,
                );
                let hint = if !*enabled {
                    "Pemblokir iklan sedang dimatikan secara global."
                } else if *is_local_bypass {
                    "Host lokal otomatis dikecualikan untuk QA."
                } else if *whitelisted {
                    "Situs ini dikecualikan sementara dari filter."
                } else {
                    "Request iklan dan tracker diblokir otomatis."
                };
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    hint,
                    LogicalRect::new(12.0, 54.0, w_dip - 24.0, 18.0),
                    pal.text_muted,
                    TextAlign::Left,
                );

                let site_lbl = if *whitelisted { "Aktifkan Situs" } else { "Jeda di Situs" };
                let glob_lbl = if *enabled { "Matikan Global" } else { "Nyalakan Global" };
                let btns = [
                    (site_lbl, can_site && *whitelisted),
                    (glob_lbl, !*enabled),
                    ("Kelola Whitelist", false),
                ];
                for (idx, (lbl, primary)) in btns.into_iter().enumerate() {
                    let r = adblock_btn_rect(idx, can_site);
                    if r.w <= 0.0 {
                        continue;
                    }
                    let bg = if primary {
                        pal.accent
                    } else if hover == Some(idx) {
                        pal.hover_overlay
                    } else {
                        pal.panel_bg
                    };
                    fill_rounded(&rt, r, 8.0, bg);
                    if !primary {
                        draw_rounded(&rt, r, 8.0, 1.0, pal.border);
                    }
                    let fg = if primary {
                        crate::theme::contrast_fg(pal.accent)
                    } else {
                        pal.text_main
                    };
                    draw_text(&rt, &self.factories.ui_11, lbl, r, fg, TextAlign::Center);
                }

                if !blocked_popups.is_empty() {
                    crate::d2d::draw_line(&rt, 12.0, 146.0, w_dip - 12.0, 146.0, 1.0, pal.border);
                    draw_text(
                        &rt,
                        &self.factories.ui_11,
                        "Pop-up Diblokir Terbaru",
                        LogicalRect::new(12.0, 148.0, w_dip - 24.0, 18.0),
                        pal.text_muted,
                        TextAlign::Left,
                    );
                    for (r_idx, b_url) in blocked_popups.iter().take(2).enumerate() {
                        let btn_r = adblock_open_popup_btn_rect(r_idx);
                        let lbl_r = LogicalRect::new(12.0, btn_r.y, (btn_r.x - 18.0).max(60.0), btn_r.h);
                        let short_url = b_url
                            .strip_prefix("https://")
                            .or_else(|| b_url.strip_prefix("http://"))
                            .unwrap_or(b_url);
                        draw_text(&rt, &self.factories.ui_11, short_url, lbl_r, pal.text_main, TextAlign::Left);
                        let bg = if hover == Some(3 + r_idx) {
                            pal.hover_overlay
                        } else {
                            pal.panel_bg
                        };
                        fill_rounded(&rt, btn_r, 6.0, bg);
                        draw_rounded(&rt, btn_r, 6.0, 1.0, pal.border);
                        draw_text(&rt, &self.factories.ui_11, "Buka", btn_r, pal.text_main, TextAlign::Center);
                    }
                }
            }
        }

        unsafe {
            if rt.EndDraw(None, None).is_err() {
                *self.rt.borrow_mut() = None;
            }
        }
    }
}
