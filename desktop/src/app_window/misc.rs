use super::*;

impl BrowserWindow {
    pub(super) fn reload_history_rows(&mut self) {
        let Some(t) = self.active_tab() else {
            self.history_rows.clear();
            return;
        };
        if t.entry.is_ephemeral {
            self.history_rows.clear();
            return;
        }
        self.history_rows = self.core.history.list(
            &t.entry.profile_id,
            &self.history_filter,
            0,
            200,
            unix_now_ms(),
        );
    }

    pub(super) fn refresh_suggestions(&mut self) {
        let Some(t) = self.active_tab() else {
            return;
        };
        let bm = if self.typed_query.trim().is_empty() {
            Vec::new()
        } else {
            let bm_pid = if t.entry.is_ephemeral {
                None
            } else {
                Some(t.entry.profile_id.as_str())
            };
            self.core
                .bookmarks
                .search_suggestions(bm_pid, t.entry.is_ephemeral, &self.typed_query, 4)
        };
        let hist = if t.entry.is_ephemeral {
            Vec::new()
        } else {
            self.core.history.search(&t.entry.profile_id, &self.typed_query, 7, unix_now_ms())
        };
        self.suggestions = build_suggestions_with_bookmarks(&self.typed_query, bm, hist);
        self.suggest_sel = -1;
        if self.suggestions.is_empty() {
            self.popup.hide();
            return;
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let mut pt = POINT {
            x: dip_to_px(self.omnibox_rect.x, dpi),
            y: dip_to_px(self.omnibox_rect.y + self.omnibox_rect.h + 2.0, dpi),
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut pt);
        }
        self.popup
            .show_suggestions(pt.x, pt.y, self.omnibox_rect.w, self.suggestions.clone(), -1);
    }

    pub(super) fn handle_drawer_tooltip_changed(&mut self, tooltip: Option<(String, String, i32, i32)>) {
        if self.menu_ctx.is_some() {
            return;
        }
        match tooltip {
            Some((key, text, center_x, top_y)) => {
                let text_w = measure_text_width(&self.factories.dwrite, &self.factories.ui_11, &text);
                let tip_w = (text_w + 18.0).clamp(54.0, 260.0);
                let mut wr = RECT::default();
                unsafe {
                    let _ = GetWindowRect(self.hwnd, &mut wr);
                }
                let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
                let tip_w_px = dip_to_px(tip_w, dpi);
                let x = (center_x - tip_w_px / 2)
                    .clamp(wr.left + 8, (wr.right - tip_w_px - 8).max(wr.left + 8));
                self.tooltip_key = Some(key);
                self.popup.show_tooltip(x, top_y, tip_w, text);
            }
            None => {
                self.tooltip_key = None;
                self.popup.hide();
            }
        }
    }

    pub(super) fn omnibox_adblock_chip_width(&self, ab: &roletab_core::adblock::AdblockPreferences, omni_w: f32) -> f32 {
        if !ab.enabled {
            return 0.0;
        }
        let active_url = self.active_tab().map(|t| t.entry.url.as_str()).unwrap_or("");
        let host = extract_http_host(active_url).unwrap_or_default();
        let local_bypass = !host.is_empty() && is_local_bypass_host(&host);
        let site_wl = !host.is_empty() && is_whitelisted(&host, &ab.whitelist);
        let blocked = self.active_tab().map(|t| t.adblock_blocked).unwrap_or(0);
        let show_count = !local_bypass && !site_wl && blocked > 0;
        compute_omnibox_adblock_chip_w(omni_w, true, show_count)
    }

    pub(super) fn reload_active_if_web(&self) {
        let Some(t) = self.active_tab() else {
            return;
        };
        if is_blank_url(&t.entry.url) || t.entry.is_sleeping {
            return;
        }
        let id = t.entry.id.clone();
        let split_on = t.split.enabled;
        let ctrls = self.controllers.borrow();
        if let Some(c) = ctrls.get(&id) {
            c.reload();
        }
        if split_on {
            if let Some(mc) = ctrls.get(&mobile_ctrl_key(&id)) {
                mc.reload();
            }
        }
    }

    pub(super) fn sync_all_adblock_shields(&self) {
        let ab = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
        for (id, ctrl) in self.controllers.borrow().iter() {
            if id.as_str() == AI_TEXT_CTRL_ID || id.as_str() == AI_IMAGE_CTRL_ID {
                continue;
            }
            ctrl.sync_adblock_shield(&ab);
        }
    }

    pub(super) fn show_adblock_quick_popup(&mut self, rect: LogicalRect) {
        if self.popup.is_visible() && matches!(self.menu_ctx, Some(MenuContext::AdblockQuick)) {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let ab_prefs = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
        let (tab_id, url, tab_blocked) = self
            .active_tab()
            .map(|t| (t.entry.id.clone(), t.entry.url.clone(), t.adblock_blocked))
            .unwrap_or_default();
        let host = extract_http_host(&url).unwrap_or_default();
        let is_local = !host.is_empty() && is_local_bypass_host(&host);
        let whitelisted = !host.is_empty() && is_whitelisted(&host, &ab_prefs.whitelist);
        let stats = self.core.adblock.tab_stats(&tab_id, &url, &ab_prefs);
        let eff_tab_blocked = tab_blocked.max(stats.blocked_count);
        let session_blocked = self.core.adblock.session_blocked_total();
        let blocked_popups = self.core.adblock.recent_blocked_popups(&tab_id);

        let mut wr = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut wr);
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let mut pt = POINT {
            x: dip_to_px(rect.x + rect.w, dpi),
            y: dip_to_px(rect.y + rect.h + 4.0, dpi),
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut pt);
        }
        let pop_w_px = dip_to_px(328.0, dpi);
        let x = (pt.x - pop_w_px).clamp(wr.left + 8, (wr.right - pop_w_px - 8).max(wr.left + 8));

        self.tooltip_key = None;
        self.menu_ctx = Some(MenuContext::AdblockQuick);
        self.popup.show_adblock_quick(
            x,
            pt.y,
            host,
            ab_prefs.enabled,
            whitelisted,
            is_local,
            eff_tab_blocked,
            session_blocked,
            blocked_popups,
        );
    }

    pub(super) fn sync_hover_tooltip(&mut self) {
        if self.menu_ctx.is_some() {
            self.tooltip_key = None;
            return;
        }
        let target = self
            .hover_pt
            .and_then(|(hx, hy)| self.tooltips.iter().find(|tz| tz.rect.contains(hx, hy)).cloned());

        if let Some(tz) = target {
            if self.tooltip_key.as_deref() == Some(tz.key) {
                return;
            }
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(self.hwnd, &mut rc);
            }
            let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
            let w_dip = px_to_dip((rc.right - rc.left).max(1), dpi);

            if let Some(warn_title) = tz.warning_title {
                let tip_w = 316.0_f32;
                let mut pt = POINT {
                    x: dip_to_px(tz.rect.x.min((w_dip - tip_w - 8.0).max(8.0)), dpi),
                    y: dip_to_px(tz.rect.y + tz.rect.h + 4.0, dpi),
                };
                unsafe {
                    let _ = ClientToScreen(self.hwnd, &mut pt);
                }
                self.tooltip_key = Some(tz.key.to_string());
                self.popup.show_warning_tooltip(
                    pt.x,
                    pt.y,
                    tip_w,
                    warn_title.into(),
                    tz.text,
                );
            } else {
                let text_w = measure_text_width(&self.factories.dwrite, &self.factories.ui_11, &tz.text);
                let tip_w = (text_w + 18.0).clamp(54.0, 260.0);
                let raw_x = tz.rect.x + (tz.rect.w - tip_w) * 0.5;
                let mut pt = POINT {
                    x: dip_to_px(raw_x.clamp(8.0, (w_dip - tip_w - 8.0).max(8.0)), dpi),
                    y: dip_to_px(tz.rect.y + tz.rect.h + 4.0, dpi),
                };
                unsafe {
                    let _ = ClientToScreen(self.hwnd, &mut pt);
                }
                self.tooltip_key = Some(tz.key.to_string());
                self.popup.show_tooltip(pt.x, pt.y, tip_w, tz.text);
            }
        } else if self.tooltip_key.take().is_some() {
            self.popup.hide();
        }
    }
}

pub(super) fn measure_font_line_height_px(hwnd: HWND, font: HFONT, fallback_px: i32) -> i32 {
    unsafe {
        let hdc = GetDC(Some(hwnd));
        if hdc.is_invalid() {
            return fallback_px;
        }
        let old = SelectObject(hdc, font.into());
        let mut tm = TEXTMETRICW::default();
        let ok = GetTextMetricsW(hdc, &mut tm).as_bool();
        let _ = SelectObject(hdc, old);
        let _ = ReleaseDC(Some(hwnd), hdc);
        if ok && tm.tmHeight > 0 {
            tm.tmHeight + 2
        } else {
            fallback_px
        }
    }
}

pub(crate) fn compute_centered_edit_box(omni_y_px: i32, omni_h_px: i32, text_h_px: i32) -> (i32, i32) {
    let max_h = (omni_h_px - 4).max(16);
    let ed_h = text_h_px.clamp(16, max_h);
    let ed_y = omni_y_px + ((omni_h_px - ed_h) / 2);
    (ed_y, ed_h)
}

#[allow(dead_code)]
pub(super) fn _unused_helpers() {
    let _ = (IsIconic, WM_APP);
}

pub(super) fn copy_text_to_clipboard(hwnd: HWND, text: &str) {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide.len() * std::mem::size_of::<u16>();
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        // Audit item 10: keep copied vault passwords out of clipboard
        // monitors/history. This helper's only caller copies vault
        // passwords, so the exclusion applies to everything written here.
        let excl_fmt = RegisterClipboardFormatW(
            w!("ExcludeClipboardContentsFromMonitorProcessing"),
        );
        if excl_fmt != 0 {
            let _ = SetClipboardData(excl_fmt, None);
        }
        let no_hist_fmt = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        if no_hist_fmt != 0 {
            if let Ok(hmem2) = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of::<u32>()) {
                let ptr2 = GlobalLock(hmem2) as *mut u32;
                if ptr2.is_null() {
                    let _ = GlobalFree(Some(hmem2));
                } else {
                    *ptr2 = 0;
                    let _ = GlobalUnlock(hmem2);
                    if SetClipboardData(no_hist_fmt, Some(HANDLE(hmem2.0))).is_err() {
                        let _ = GlobalFree(Some(hmem2));
                    }
                }
            }
        }
        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) else {
            let _ = CloseClipboard();
            return;
        };
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            let _ = GlobalFree(Some(hmem));
            let _ = CloseClipboard();
            return;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(hmem);
        if SetClipboardData(13, Some(HANDLE(hmem.0))).is_err() {
            let _ = GlobalFree(Some(hmem));
        }
        let _ = CloseClipboard();
    }
}

pub(super) fn read_clipboard_text(hwnd: HWND) -> Option<String> {
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return None;
        }
        let handle = GetClipboardData(13).ok();
        let text = handle.and_then(|h| {
            let ptr = GlobalLock(HGLOBAL(h.0)) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0_usize;
            while len < 8192 && *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let s = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(HGLOBAL(h.0));
            Some(s)
        });
        let _ = CloseClipboard();
        text
    }
}

/// Empties the clipboard only when it still holds exactly `expected`
/// (audit item 10 auto-clear); newer clipboard content is left untouched.
pub(super) fn clear_clipboard_if_matches(hwnd: HWND, expected: &str) {
    if read_clipboard_text(hwnd).as_deref() != Some(expected) {
        return;
    }
    unsafe {
        if OpenClipboard(Some(hwnd)).is_ok() {
            let _ = EmptyClipboard();
            let _ = CloseClipboard();
        }
    }
}

pub(super) fn local_media_tab_kind(url: &str) -> Option<LocalMediaKind> {
    classify_local_media_url(url).filter(|k| k.is_rich_media())
}

pub(super) fn media_tab_icon(kind: LocalMediaKind) -> IconKind {
    match kind {
        LocalMediaKind::Pdf => IconKind::FilePdf,
        LocalMediaKind::Image => IconKind::Image,
        LocalMediaKind::Video => IconKind::Video,
        LocalMediaKind::Audio => IconKind::Audio,
        LocalMediaKind::Html => IconKind::Globe,
    }
}


pub(super) fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(super) fn unix_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(super) fn local_utc_offset_secs() -> i64 {
    use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    unsafe {
        let mut tzi = TIME_ZONE_INFORMATION::default();
        let state = GetTimeZoneInformation(&mut tzi);
        let bias_mins = match state {
            1 => tzi.Bias + tzi.StandardBias,
            2 => tzi.Bias + tzi.DaylightBias,
            _ => tzi.Bias,
        };
        -i64::from(bias_mins) * 60
    }
}


pub(crate) fn compute_tab_width(avail_width_dip: f32, count: usize) -> f32 {
    if count == 0 {
        return 190.0;
    }
    (avail_width_dip / count as f32).clamp(112.0, 214.0)
}
