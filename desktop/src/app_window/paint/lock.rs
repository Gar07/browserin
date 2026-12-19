//! Lock-screen painting (audit item 18 split).
//!
//! Child of `app_window::paint`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

impl BrowserWindow {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_lock_screen(&mut self, rt: &ID2D1HwndRenderTarget, f: &D2dFactorySet, pal: ThemePalette, w_dip: f32, h_dip: f32, tab_h: f32, hover: Option<(f32, f32)>, hits: &mut Vec<HitZone>, tooltips: &mut Vec<TooltipZone>, tab_rects: &mut Vec<LogicalRect>) -> bool {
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
        self.hits = std::mem::take(hits);
        self.tooltips = std::mem::take(tooltips);
        self.tab_rects = std::mem::take(tab_rects);
        return true;
    }
    false
    }
}
