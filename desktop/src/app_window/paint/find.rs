//! Row 3: find bar.
//!
//! Child of `app_window::paint`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

impl BrowserWindow {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_find_bar(&mut self, rt: &ID2D1HwndRenderTarget, f: &D2dFactorySet, pal: ThemePalette, w_dip: f32, tab_h: f32, bar_h: f32, hits: &mut Vec<HitZone>) {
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
}
