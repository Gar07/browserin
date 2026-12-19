//! Row 1: bookmark trigger + tab strip + caption buttons.
//!
//! Child of `app_window::paint`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

impl BrowserWindow {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_tab_strip(&mut self, rt: &ID2D1HwndRenderTarget, f: &D2dFactorySet, pal: ThemePalette, w_dip: f32, tab_h: f32, hover: Option<(f32, f32)>, hits: &mut Vec<HitZone>, tooltips: &mut Vec<TooltipZone>, tab_rects: &mut Vec<LogicalRect>) {
        // ---- Row 1: Top-left Bookmark Trigger + Tab Strip ----
        let strip = compute_tab_strip_layout(w_dip, tab_h, self.tabs.len(), self.tab_scroll_x);
        self.tab_scroll_x = strip.clamped_scroll_x;

        let bm_r = strip.bookmark_btn;
        let bm_active = self.drawer == Some(DrawerTab::Bookmarks);
        let bm_hovered = hover.is_some_and(|(hx, hy)| bm_r.contains(hx, hy));
        if bm_active {
            fill_rounded(rt, LogicalRect::new(bm_r.x, bm_r.y, bm_r.w, bm_r.h + 8.0), 12.0, pal.toolbar_bg);
        } else if bm_hovered {
            fill_rounded(
                rt,
                LogicalRect::new(bm_r.x + 1.0, bm_r.y + 1.0, bm_r.w - 2.0, (bm_r.h - 4.0).max(16.0)),
                8.0,
                pal.tab_hover_bg,
            );
        }
        if self.app_icon.borrow().is_none() {
            *self.app_icon.borrow_mut() = decode_png_bitmap(f, rt, APP_ICON_PNG);
        }
        let bm_ico_r = LogicalRect::new(bm_r.x + (bm_r.w - 16.0) * 0.5, bm_r.y + (bm_r.h - 16.0) * 0.5, 16.0, 16.0);
        if let Some(icon_bmp) = &*self.app_icon.borrow() {
            draw_bitmap_rect(rt, icon_bmp, bm_ico_r);
        } else {
            draw_icon(f, rt, IconKind::Bookmark, bm_r, 14.0, if bm_active { pal.accent } else { pal.text_main });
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
            a: 0.25,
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

            let tab_radius = ((tr.h - 5.0) * 0.5).clamp(6.0, 12.0);
            if is_active {
                fill_rounded(rt, LogicalRect::new(tr.x, tr.y, tr.w, tr.h + 8.0), tab_radius, pal.toolbar_bg);
                // Audit item 14: visible keyboard-focus ring on the active
                // tab while the shell window itself holds focus.
                if unsafe { GetFocus() == self.hwnd } {
                    draw_rounded(
                        rt,
                        LogicalRect::new(tr.x - 1.0, tr.y - 1.0, tr.w + 2.0, tr.h + 10.0),
                        tab_radius,
                        1.5,
                        pal.accent,
                    );
                }
            } else if hovered {
                fill_rounded(
                    rt,
                    LogicalRect::new(tr.x + 1.0, tr.y + 1.0, (tr.w - 2.0).max(8.0), (tr.h - 5.0).max(16.0)),
                    (tab_radius * 0.85).max(6.0),
                    pal.tab_hover_bg,
                );
            } else if let Some(next_tab) = self.tabs.get(i + 1) {
                let next_active = self.active_tab_id.as_deref() == Some(next_tab.entry.id.as_str());
                let next_tr = LogicalRect::new(tx + tab_w, 5.0, tab_w - 2.0, tab_h - 5.0);
                let next_hovered = hover.is_some_and(|(hx, hy)| next_tr.contains(hx, hy));
                if !next_active && !next_hovered {
                    let div_x = tr.x + tr.w + 0.5;
                    let div_h = 14.0_f32;
                    let div_y = tr.y + (tr.h - div_h) * 0.5;
                    draw_line(rt, div_x, div_y, div_x, div_y + div_h, 1.0, sep_col);
                }
            }

            // Favicon or Media/Globe icon
            let fav_r = LogicalRect::new(tr.x + 9.0, tr.y + (tr.h - 15.0) * 0.5, 15.0, 15.0);
            let media_kind = local_media_tab_kind(&t.entry.url);
            if let Some(mk) = media_kind {
                let ico_col = if is_active { pal.accent } else { pal.text_main };
                draw_icon(f, rt, media_tab_icon(mk), fav_r, 13.0, ico_col);
            } else if let Some(bmp) = &t.favicon {
                draw_bitmap_rect(rt, bmp, fav_r);
            } else {
                draw_icon(f, rt, IconKind::Globe, fav_r, 12.5, pal.text_muted);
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
                fill_rounded(rt, br, 7.5, parse_hex_color(&t.entry.profile_color, pal.accent));
                draw_text(rt, &f.ui_10_bold, &badge_txt, br, d2d_rgb(255, 255, 255), TextAlign::Center);
                br.x + br.w + 6.0
            };

            // Title + status icons + Chrome-style close button
            let show_close = is_active || hovered;
            let close_r = LogicalRect::new(tr.x + tr.w - 22.0, tr.y + (tr.h - 16.0) * 0.5, 16.0, 16.0);
            let mut right_edge = if show_close { close_r.x - 3.0 } else { tr.x + tr.w - 8.0 };
            if t.entry.is_sleeping {
                right_edge -= 14.0;
                draw_icon(f, rt, IconKind::Moon, LogicalRect::new(right_edge, tr.y, 13.0, tr.h), 10.5, pal.text_muted);
            }
            if t.entry.is_playing_audio {
                right_edge -= 14.0;
                draw_icon(f, rt, IconKind::Volume, LogicalRect::new(right_edge, tr.y, 13.0, tr.h), 10.5, pal.accent);
            }
            if t.entry.is_pinned {
                right_edge -= 14.0;
                draw_icon(f, rt, IconKind::Pin, LogicalRect::new(right_edge, tr.y, 13.0, tr.h), 10.5, pal.accent);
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
            let title_fmt = if is_active { &f.ui_tab_bold } else { &f.ui_tab };
            draw_text(rt, title_fmt, title_str, LogicalRect::new(title_x, tr.y, title_w, tr.h), title_col, TextAlign::Left);

            if show_close {
                if hover.is_some_and(|(hx, hy)| close_r.contains(hx, hy)) {
                    fill_rounded(rt, close_r, 8.0, pal.hover_overlay);
                }
                draw_icon(f, rt, IconKind::Xmark, close_r, 9.5, pal.text_main);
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
            fill_rounded(rt, new_tab_r, 13.0, pal.hover_overlay);
        }
        draw_icon(f, rt, IconKind::Plus, new_tab_r, 12.0, pal.text_main);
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
            fill_rounded(rt, ovf_r, 14.0, pal.hover_overlay);
        }
        draw_icon(f, rt, IconKind::ChevronDown, ovf_r, 11.0, pal.text_main);

        if hover.is_some_and(|(hx, hy)| min_r.contains(hx, hy)) {
            fill_rect(rt, min_r, pal.hover_overlay);
        }
        draw_icon(f, rt, IconKind::Minimize, min_r, 11.0, pal.text_main);

        if hover.is_some_and(|(hx, hy)| max_r.contains(hx, hy)) {
            fill_rect(rt, max_r, pal.hover_overlay);
        }
        let max_ico = if unsafe { IsZoomed(self.hwnd).as_bool() } { IconKind::Restore } else { IconKind::Maximize };
        draw_icon(f, rt, max_ico, max_r, 11.0, pal.text_main);

        if hover.is_some_and(|(hx, hy)| cls_r.contains(hx, hy)) {
            fill_rect(rt, cls_r, d2d_rgb(196, 43, 28));
        }
        draw_icon(f, rt, IconKind::Xmark, cls_r, 12.0, pal.text_main);

        hits.push(HitZone { rect: ovf_r, action: HitAction::OverflowTabs, in_caption_bar: true });
        hits.push(HitZone { rect: min_r, action: HitAction::WinMin, in_caption_bar: true });
        hits.push(HitZone { rect: max_r, action: HitAction::WinMax, in_caption_bar: true });
        hits.push(HitZone { rect: cls_r, action: HitAction::WinClose, in_caption_bar: true });
    }
}
