use super::*;
use super::confirm::*;
use super::modal::*;

impl ModalState {
    pub(super) fn accept(&self) {
        let mask_inputs = self.spec.borrow().mask_inputs;
        if !self.edit_hwnd.is_invalid() {
            let mut buf = [0_u16; 4096];
            let len = unsafe { GetWindowTextW(self.edit_hwnd, &mut buf) } as usize;
            let raw = String::from_utf16_lossy(&buf[..len]);
            let text = if mask_inputs { raw } else { raw.trim().to_string() };
            if text.trim().is_empty() && !self.spec.borrow().allow_empty_confirm {
                let err_txt = self.spec.borrow().empty_error.clone();
                self.spec.borrow_mut().error_msg = Some(err_txt);
                unsafe {
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
                return;
            }
            *self.result_name.borrow_mut() = text;
        }
        if !self.url_edit_hwnd.is_invalid() {
            let mut ubuf = [0_u16; 4096];
            let ulen = unsafe { GetWindowTextW(self.url_edit_hwnd, &mut ubuf) } as usize;
            let raw_u = String::from_utf16_lossy(&ubuf[..ulen]);
            *self.result_url.borrow_mut() = if mask_inputs { raw_u } else { raw_u.trim().to_string() };
        }
        *self.accepted.borrow_mut() = true;
        *self.done.borrow_mut() = true;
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
        let spec = self.spec.borrow();
        fill_rect(&rt, LogicalRect::new(0.0, 0.0, w_dip, h_dip), pal.surface_bg);

        if spec.show_name_input {
            draw_text(
                &rt,
                &self.factories.ui_11,
                &spec.first_label,
                LogicalRect::new(18.0, 14.0, w_dip - 36.0, 20.0),
                pal.text_muted,
                TextAlign::Left,
            );
            let box_r = LogicalRect::new(18.0, 38.0, w_dip - 36.0, 34.0);
            fill_rounded(&rt, box_r, 8.0, pal.omnibox_bg);
            draw_rounded(&rt, box_r, 8.0, 1.0, pal.border);

            if spec.allow_torrent_file {
                let pick_r = LogicalRect::new(18.0, 88.0, 96.0, 30.0);
                fill_rounded(&rt, pick_r, 8.0, pal.panel_bg);
                draw_rounded(&rt, pick_r, 8.0, 1.0, pal.border);
                draw_text(&rt, &self.factories.ui_12, "Pilih File", pick_r, pal.text_main, TextAlign::Center);
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    "Atau pilih berkas .torrent lokal",
                    LogicalRect::new(124.0, 88.0, w_dip - 142.0, 30.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
            } else if spec.single_input {
                if let Some(hint) = &spec.single_hint {
                    draw_text(
                        &rt,
                        &self.factories.ui_11,
                        hint,
                        LogicalRect::new(18.0, 84.0, w_dip - 36.0, 22.0),
                        pal.text_muted,
                        TextAlign::Left,
                    );
                }
            } else {
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    &spec.second_label,
                    LogicalRect::new(18.0, 79.0, w_dip - 36.0, 20.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
                let url_r = LogicalRect::new(18.0, 102.0, w_dip - 36.0, 34.0);
                fill_rounded(&rt, url_r, 8.0, pal.omnibox_bg);
                draw_rounded(&rt, url_r, 8.0, 1.0, pal.border);
            }

            if !spec.presets.is_empty() {
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    "Warna Role",
                    LogicalRect::new(18.0, 146.0, 200.0, 20.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
                for (i, hex) in spec.presets.iter().enumerate() {
                    let sx = 18.0 + i as f32 * 34.0;
                    let sr = LogicalRect::new(sx, 172.0, 26.0, 26.0);
                    fill_rounded(&rt, sr, 13.0, parse_hex_color(hex, pal.accent));
                    if hex.eq_ignore_ascii_case(&spec.selected_color) {
                        draw_rounded(&rt, sr, 13.0, 2.0, pal.text_main);
                    }
                }
            }
        } else if let Some(msg) = &spec.message {
            let msg_w = (w_dip - 86.0).max(80.0);
            let text_h = measure_wrapped_text_height(
                &self.factories.dwrite,
                &self.factories.ui_12_wrap_top,
                msg,
                msg_w,
            );
            let lay = compute_confirm_message_layout(w_dip, h_dip, text_h);
            fill_rounded(&rt, lay.icon_box, 8.0, pal.panel_bg);
            draw_rounded(&rt, lay.icon_box, 8.0, 1.0, pal.border);
            let (ico_kind, ico_col) = if spec.is_warning {
                (IconKind::Warning, pal.warn)
            } else {
                (IconKind::Info, pal.accent)
            };
            draw_icon(&self.factories, &rt, ico_kind, lay.icon_box, 17.0, ico_col);
            draw_text(
                &rt,
                &self.factories.ui_12_wrap_top,
                msg,
                lay.text_box,
                pal.text_main,
                TextAlign::Left,
            );
        }

        if let Some(err) = &spec.error_msg {
            draw_text(
                &rt,
                &self.factories.ui_11,
                err,
                LogicalRect::new(18.0, h_dip - 82.0, w_dip - 36.0, 20.0),
                pal.danger,
                TextAlign::Left,
            );
        }

        let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
            a: 0.45,
            ..pal.border
        };
        draw_line(&rt, 0.0, h_dip - 60.0, w_dip, h_dip - 60.0, 1.0, sep_col);

        let (cancel_r, sec_r, ok_r) =
            confirm_modal_button_rects(w_dip, h_dip, spec.secondary_label.is_some());
        fill_rounded(&rt, cancel_r, 8.0, pal.panel_bg);
        draw_rounded(&rt, cancel_r, 8.0, 1.0, pal.border);
        draw_text(&rt, &self.factories.ui_12, "Batal", cancel_r, pal.text_main, TextAlign::Center);

        if let (Some(sr), Some(sec_lbl)) = (sec_r, &spec.secondary_label) {
            fill_rounded(&rt, sr, 8.0, pal.panel_bg);
            draw_rounded(&rt, sr, 8.0, 1.0, pal.border);
            draw_text(&rt, &self.factories.ui_12, sec_lbl, sr, pal.text_main, TextAlign::Center);
        }

        fill_rounded(&rt, ok_r, 8.0, pal.accent);
        draw_text(
            &rt,
            &self.factories.ui_12_bold,
            &spec.confirm_label,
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

pub(super) unsafe extern "system" fn modal_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const ModalState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &*ptr;
    match msg {
        WM_CLOSE => {
            *st.done.borrow_mut() = true;
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut _);
            SetBkColor(hdc, st.palette.omnibox_bg_ref);
            SetTextColor(hdc, st.palette.text_main_ref);
            LRESULT(st.edit_brush.0 as isize)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            st.paint();
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if wparam.0 != hwnd.0 as usize || (lparam.0 & 0xFFFF) as u32 != HTCLIENT {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let w_dip = px_to_dip(rc.right - rc.left, dpi);
            let h_dip = px_to_dip(rc.bottom - rc.top, dpi);
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = ScreenToClient(hwnd, &mut pt);
            let px = px_to_dip(pt.x, dpi);
            let py = px_to_dip(pt.y, dpi);
            let (cancel_r, sec_r, ok_r) = confirm_modal_button_rects(
                w_dip,
                h_dip,
                st.spec.borrow().secondary_label.is_some(),
            );
            let on_btns = cancel_r.contains(px, py)
                || sec_r.is_some_and(|r| r.contains(px, py))
                || ok_r.contains(px, py);
            let on_swatch = st.spec.borrow().presets.iter().enumerate().any(|(i, _)| {
                LogicalRect::new(18.0 + i as f32 * 34.0, 172.0, 26.0, 26.0).contains(px, py)
            });
            let on_pick = st.spec.borrow().allow_torrent_file
                && LogicalRect::new(18.0, 88.0, 96.0, 30.0).contains(px, py);
            set_pointer_cursor(on_btns || on_swatch || on_pick);
            LRESULT(1)
        }
        WM_LBUTTONDOWN => {
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let w_dip = px_to_dip(rc.right - rc.left, dpi);
            let h_dip = px_to_dip(rc.bottom - rc.top, dpi);
            let pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let px = px_to_dip(pt.x, dpi);
            let py = px_to_dip(pt.y, dpi);

            let (cancel_r, sec_r, ok_r) = confirm_modal_button_rects(
                w_dip,
                h_dip,
                st.spec.borrow().secondary_label.is_some(),
            );
            if cancel_r.contains(px, py) {
                *st.done.borrow_mut() = true;
                return LRESULT(0);
            }
            if sec_r.is_some_and(|r| r.contains(px, py)) {
                *st.secondary_accepted.borrow_mut() = true;
                *st.done.borrow_mut() = true;
                return LRESULT(0);
            }
            if ok_r.contains(px, py) {
                st.accept();
                return LRESULT(0);
            }
            let picked_hex = {
                let spec = st.spec.borrow();
                spec.presets.iter().enumerate().find_map(|(i, hex)| {
                    let sr = LogicalRect::new(18.0 + i as f32 * 34.0, 172.0, 26.0, 26.0);
                    sr.contains(px, py).then(|| hex.clone())
                })
            };
            if let Some(hex) = picked_hex {
                st.spec.borrow_mut().selected_color = hex;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            if st.spec.borrow().allow_torrent_file
                && LogicalRect::new(18.0, 88.0, 96.0, 30.0).contains(px, py)
            {
                if let Some(p) = pick_open_torrent(hwnd) {
                    let path_w = HSTRING::from(p.display().to_string());
                    unsafe {
                        let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(
                            st.edit_hwnd,
                            &path_w,
                        );
                        let _ = SetFocus(Some(st.edit_hwnd));
                    }
                    st.spec.borrow_mut().error_msg = None;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                return LRESULT(0);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
