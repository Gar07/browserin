use super::*;

pub(crate) struct BookmarkTargetOption {
    pub profile_id: Option<String>,
    pub label: String,
    pub badge_color: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BookmarkModalOutcome {
    Save {
        title: String,
        folder: String,
        target_profile_id: Option<String>,
        profile_only: bool,
    },
    Delete,
}

pub(super) struct BookmarkModalState {
    pub(super) hwnd: HWND,
    pub(super) title_edit_hwnd: HWND,
    pub(super) folder_edit_hwnd: HWND,
    pub(super) edit_brush: HBRUSH,
    pub(super) factories: Rc<D2dFactorySet>,
    pub(super) rt: RefCell<Option<ID2D1HwndRenderTarget>>,
    pub(super) palette: ThemePalette,
    pub(super) is_editing: bool,
    pub(super) url_preview: String,
    pub(super) targets: Vec<BookmarkTargetOption>,
    pub(super) selected_target_idx: RefCell<usize>,
    pub(super) profile_only: RefCell<bool>,
    pub(super) dropdown_open: RefCell<bool>,
    pub(super) dropdown_scroll: RefCell<usize>,
    pub(super) error_msg: RefCell<Option<String>>,
    pub(super) done: RefCell<bool>,
    pub(super) outcome: RefCell<Option<BookmarkModalOutcome>>,
}

pub(super) static REG_BOOKMARK_MODAL: OnceLock<()> = OnceLock::new();

impl BookmarkModalState {
    pub(super) fn sync_edits_for_dropdown(&self, open: bool) {
        let cmd = if open {
            windows::Win32::UI::WindowsAndMessaging::SW_HIDE
        } else {
            SW_SHOW
        };
        unsafe {
            let _ = ShowWindow(self.title_edit_hwnd, cmd);
            let _ = ShowWindow(self.folder_edit_hwnd, cmd);
        }
    }

    pub(super) fn accept(&self) {
        let mut tbuf = [0_u16; 512];
        let tlen = unsafe { GetWindowTextW(self.title_edit_hwnd, &mut tbuf) } as usize;
        let title = String::from_utf16_lossy(&tbuf[..tlen]).trim().to_string();
        if title.is_empty() {
            *self.error_msg.borrow_mut() = Some("Nama bookmark tidak boleh kosong.".into());
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
                let _ = SetFocus(Some(self.title_edit_hwnd));
            }
            return;
        }
        let mut fbuf = [0_u16; 256];
        let flen = unsafe { GetWindowTextW(self.folder_edit_hwnd, &mut fbuf) } as usize;
        let folder = String::from_utf16_lossy(&fbuf[..flen]).trim().to_string();
        let idx = (*self.selected_target_idx.borrow()).min(self.targets.len().saturating_sub(1));
        let target_profile_id = self.targets.get(idx).and_then(|t| t.profile_id.clone());
        let profile_only = *self.profile_only.borrow();
        if profile_only && target_profile_id.is_none() {
            *self.error_msg.borrow_mut() = Some("Pilih Target Profil untuk mode Hanya Untuk Profil.".into());
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
            return;
        }
        *self.outcome.borrow_mut() = Some(BookmarkModalOutcome::Save {
            title,
            folder,
            target_profile_id,
            profile_only,
        });
        *self.done.borrow_mut() = true;
    }

    pub(super) fn dropdown_box_rect(w_dip: f32) -> LogicalRect {
        LogicalRect::new(18.0, 178.0, w_dip - 36.0, 32.0)
    }

    pub(super) fn profile_only_checkbox_rect(w_dip: f32) -> LogicalRect {
        LogicalRect::new(18.0, 220.0, w_dip - 36.0, 22.0)
    }

    pub(super) fn dropdown_list_rect(&self, w_dip: f32) -> LogicalRect {
        let vis_rows = self.targets.len().clamp(1, 5) as f32;
        let h = vis_rows * 30.0 + 8.0;
        LogicalRect::new(18.0, (176.0 - h).max(40.0), w_dip - 36.0, h)
    }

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

        unsafe {
            rt.SetDpi(dpi as f32, dpi as f32);
            let _ = rt.Resize(&windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                width: w_px,
                height: h_px,
            });
            rt.BeginDraw();
        }

        let pal = self.palette;
        fill_rect(&rt, LogicalRect::new(0.0, 0.0, w_dip, h_dip), pal.surface_bg);

        draw_text(
            &rt,
            &self.factories.ui_11,
            &self.url_preview,
            LogicalRect::new(18.0, 12.0, w_dip - 36.0, 18.0),
            pal.text_muted,
            TextAlign::Left,
        );

        let dd_open = *self.dropdown_open.borrow();
        if !dd_open {
            for (lbl, ly, by) in [
                ("Nama Bookmark", 36.0_f32, 56.0_f32),
                ("Folder", 96.0, 116.0),
            ] {
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    lbl,
                    LogicalRect::new(18.0, ly, w_dip - 36.0, 18.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
                let box_r = LogicalRect::new(18.0, by, w_dip - 36.0, 32.0);
                fill_rounded(&rt, box_r, 8.0, pal.omnibox_bg);
                draw_rounded(&rt, box_r, 8.0, 1.0, pal.border);
            }
        }

        draw_text(
            &rt,
            &self.factories.ui_11,
            "Target Profil Pembuka",
            LogicalRect::new(18.0, 158.0, w_dip - 36.0, 18.0),
            pal.text_muted,
            TextAlign::Left,
        );
        let dd_r = Self::dropdown_box_rect(w_dip);
        fill_rounded(&rt, dd_r, 8.0, pal.omnibox_bg);
        draw_rounded(
            &rt,
            dd_r,
            8.0,
            1.0,
            if dd_open { pal.accent } else { pal.border },
        );
        let sel_idx = (*self.selected_target_idx.borrow()).min(self.targets.len().saturating_sub(1));
        if let Some(opt) = self.targets.get(sel_idx) {
            let mut tx = dd_r.x + 12.0;
            if let Some(hex) = &opt.badge_color {
                let c = parse_hex_color(hex, pal.accent);
                fill_rounded(&rt, LogicalRect::new(tx, dd_r.y + 11.0, 10.0, 10.0), 5.0, c);
                tx += 16.0;
            }
            draw_text(
                &rt,
                &self.factories.ui_12,
                &opt.label,
                LogicalRect::new(tx, dd_r.y, (dd_r.x + dd_r.w - tx - 28.0).max(40.0), dd_r.h),
                pal.text_main,
                TextAlign::Left,
            );
        }
        draw_icon(
            &self.factories,
            &rt,
            IconKind::ChevronDown,
            LogicalRect::new(dd_r.x + dd_r.w - 26.0, dd_r.y + 4.0, 22.0, 24.0),
            12.5,
            pal.text_muted,
        );

        if dd_open {
            let list_r = self.dropdown_list_rect(w_dip);
            fill_rounded(&rt, list_r, 8.0, pal.panel_bg);
            draw_rounded(&rt, list_r, 8.0, 1.0, pal.accent);
            let start = *self.dropdown_scroll.borrow();
            for (vis_i, (idx, opt)) in self.targets.iter().enumerate().skip(start).take(5).enumerate() {
                let row_r = LogicalRect::new(list_r.x + 4.0, list_r.y + 4.0 + vis_i as f32 * 30.0, list_r.w - 8.0, 28.0);
                if idx == sel_idx {
                    fill_rounded(&rt, row_r, 6.0, pal.selected_bg);
                }
                let mut ox = row_r.x + 10.0;
                if let Some(hex) = &opt.badge_color {
                    let c = parse_hex_color(hex, pal.accent);
                    fill_rounded(&rt, LogicalRect::new(ox, row_r.y + 9.0, 10.0, 10.0), 5.0, c);
                    ox += 16.0;
                }
                draw_text(
                    &rt,
                    &self.factories.ui_12,
                    &opt.label,
                    LogicalRect::new(ox, row_r.y, (row_r.x + row_r.w - ox - 8.0).max(40.0), row_r.h),
                    pal.text_main,
                    TextAlign::Left,
                );
            }
        }

        let chk_r = Self::profile_only_checkbox_rect(w_dip);
        let box_r = LogicalRect::new(chk_r.x, chk_r.y + 3.0, 16.0, 16.0);
        let checked = *self.profile_only.borrow();
        fill_rounded(
            &rt,
            box_r,
            4.0,
            if checked { pal.accent } else { pal.omnibox_bg },
        );
        draw_rounded(
            &rt,
            box_r,
            4.0,
            1.0,
            if checked { pal.accent } else { pal.border },
        );
        if checked {
            draw_icon(
                &self.factories,
                &rt,
                IconKind::Check,
                box_r,
                11.0,
                crate::theme::contrast_fg(pal.accent),
            );
        }
        draw_text(
            &rt,
            &self.factories.ui_12,
            "Hanya Untuk Profil",
            LogicalRect::new(box_r.x + 24.0, chk_r.y, (chk_r.w - 24.0).max(80.0), chk_r.h),
            pal.text_main,
            TextAlign::Left,
        );

        if let Some(err) = self.error_msg.borrow().as_deref() {
            draw_text(
                &rt,
                &self.factories.ui_11,
                err,
                LogicalRect::new(18.0, 248.0, w_dip - 36.0, 18.0),
                pal.danger,
                TextAlign::Left,
            );
        }

        if self.is_editing {
            let del_r = LogicalRect::new(18.0, h_dip - 48.0, 80.0, 32.0);
            fill_rounded(&rt, del_r, 8.0, pal.panel_bg);
            draw_rounded(&rt, del_r, 8.0, 1.0, pal.danger);
            draw_text(&rt, &self.factories.ui_12, "Hapus", del_r, pal.danger, TextAlign::Center);
        }

        let cancel_r = LogicalRect::new(w_dip - 194.0, h_dip - 48.0, 80.0, 32.0);
        let ok_r = LogicalRect::new(w_dip - 106.0, h_dip - 48.0, 88.0, 32.0);
        fill_rounded(&rt, cancel_r, 8.0, pal.panel_bg);
        draw_rounded(&rt, cancel_r, 8.0, 1.0, pal.border);
        draw_text(&rt, &self.factories.ui_12, "Batal", cancel_r, pal.text_main, TextAlign::Center);

        fill_rounded(&rt, ok_r, 8.0, pal.accent);
        draw_text(
            &rt,
            &self.factories.ui_12_bold,
            "Simpan",
            ok_r,
            crate::theme::contrast_fg(pal.accent),
            TextAlign::Center,
        );

        unsafe {
            if rt.EndDraw(None, None).is_err() {
                *self.rt.borrow_mut() = None;
            }
        }
    }
}
