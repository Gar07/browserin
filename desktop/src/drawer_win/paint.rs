use super::*;

impl DrawerInner {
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
            if let Ok(rt) = self.factories.create_hwnd_target(self.hwnd, w_px, h_px) {
                *self.rt.borrow_mut() = Some(rt);
            }
        }
        let Some(rt) = self.rt.borrow().clone() else {
            return;
        };
        let Ok(snap_guard) = self.snapshot.try_borrow() else {
            return;
        };
        let Some(snap) = snap_guard.as_ref() else {
            return;
        };

        // Clamp scroll before painting so items cannot remain off-screen after deletes/resizes
        let prev_max = self.max_scroll.get();
        let clamped_pre = self.scroll_y.get().clamp(0.0, prev_max.max(0.0));
        self.scroll_y.set(clamped_pre);
        let prev_bmax = self.bottom_max_scroll.get();
        let clamped_bpre = self.bottom_scroll_y.get().clamp(0.0, prev_bmax.max(0.0));
        self.bottom_scroll_y.set(clamped_bpre);

        // Decode AI result images before BeginDraw so the first
        // paint that shows a new image does no file I/O or WIC
        // work mid-draw; paint_drawer then only hits the cache.
        if snap.active == DrawerTab::AiAssistant {
            let mut cache = self.ai_image_cache.borrow_mut();
            for img in &snap.ai_images {
                if let Some(path) = &img.file_path {
                    if !cache.contains_key(path) {
                        let decoded = std::fs::read(path)
                            .ok()
                            .and_then(|bytes| decode_png_bitmap(&self.factories, &rt, &bytes));
                        cache.insert(path.clone(), decoded);
                    }
                }
            }
        }

        unsafe {
            rt.SetDpi(dpi as f32, dpi as f32);
            let _ = rt.Resize(&windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                width: w_px,
                height: h_px,
            });
            rt.BeginDraw();
        }

        let mut ai_cache = self.ai_image_cache.borrow_mut();
        let out = paint_drawer(
            &rt,
            &self.factories,
            self.palette.get(),
            LogicalRect::new(0.0, 0.0, w_dip, h_dip),
            self.hover_pt.get(),
            self.scroll_y.get(),
            self.bottom_scroll_y.get(),
            snap,
            &mut ai_cache,
        );
        self.max_scroll.set(out.max_scroll);
        self.bottom_max_scroll.set(out.bottom_max_scroll);
        self.split_y.set(out.split_y);
        *self.hits.borrow_mut() = out.hits;
        *self.tooltips.borrow_mut() = out.tooltips;

        unsafe {
            if rt.EndDraw(None, None).is_err() {
                *self.rt.borrow_mut() = None;
            }
        }

        // If content height just shrank (e.g. deleted last history rows), clamp & schedule 1 repaint
        let clamped_post = self.scroll_y.get().clamp(0.0, out.max_scroll);
        let clamped_bpost = self.bottom_scroll_y.get().clamp(0.0, out.bottom_max_scroll);
        if (clamped_post - self.scroll_y.get()).abs() > 0.5
            || (clamped_bpost - self.bottom_scroll_y.get()).abs() > 0.5
        {
            self.scroll_y.set(clamped_post);
            self.bottom_scroll_y.set(clamped_bpost);
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
        self.sync_hover_tooltip();
    }
    pub(super) fn sync_hover_tooltip(&self) {
        let target = self
            .hover_pt
            .get()
            .and_then(|(hx, hy)| self.tooltips.borrow().iter().find(|tz| tz.rect.contains(hx, hy)).cloned());
        if let Some(tz) = target {
            if self.tooltip_key.borrow().as_deref() == Some(tz.key) {
                return;
            }
            let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
            let mut pt = POINT {
                x: dip_to_px(tz.rect.x + tz.rect.w * 0.5, dpi),
                y: dip_to_px(tz.rect.y + tz.rect.h + 4.0, dpi),
            };
            unsafe {
                let _ = ClientToScreen(self.hwnd, &mut pt);
            }
            *self.tooltip_key.borrow_mut() = Some(tz.key.to_string());
            post_event(
                self.parent_hwnd,
                &self.tx,
                AppEvent::DrawerTooltipChanged {
                    tooltip: Some((tz.key.to_string(), tz.text, pt.x, pt.y)),
                },
            );
        } else if self.tooltip_key.borrow_mut().take().is_some() {
            post_event(
                self.parent_hwnd,
                &self.tx,
                AppEvent::DrawerTooltipChanged { tooltip: None },
            );
        }
    }
}
