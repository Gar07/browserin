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


mod find;
mod lock;
mod nav;
mod overlays;
mod strip;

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
        let factories = self.factories.clone();
        let density = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).ui_density;
        let (tab_h, bar_h) = shell_metrics(density);
        let hover = self.hover_pt;
        let mut hits: Vec<HitZone> = Vec::new();
        let mut tooltips: Vec<TooltipZone> = Vec::new();
        let mut tab_rects: Vec<LogicalRect> = Vec::new();

        // Background frame
        fill_rect(&rt, LogicalRect::new(0.0, 0.0, w_dip, h_dip), pal.frame_bg);
        if self.paint_lock_screen(&rt, &factories, pal, w_dip, h_dip, tab_h, hover, &mut hits, &mut tooltips, &mut tab_rects) {
            return;
        }

        let in_fullscreen = self.is_fullscreen();
        if !in_fullscreen {
            self.paint_tab_strip(&rt, &factories, pal, w_dip, tab_h, hover, &mut hits, &mut tooltips, &mut tab_rects);
            self.paint_nav_bar(&rt, &factories, pal, w_dip, tab_h, bar_h, hover, &mut hits, &mut tooltips);
            self.paint_find_bar(&rt, &factories, pal, w_dip, tab_h, bar_h, &mut hits);
        }

        self.paint_viewport_overlays(&rt, &factories, pal, hover, &mut hits, &mut tooltips);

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
