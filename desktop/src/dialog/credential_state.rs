use super::*;
use super::credential::*;

impl CredModalState {
    pub(super) fn accept(&self) {
        let raw_origin = read_cred_edit(self.origin_hwnd);
        if self.mode == ThreeFieldMode::MobileCustomDevice {
            let f1 = raw_origin;
            let f2 = read_cred_edit(self.user_hwnd);
            let f3 = read_cred_edit(self.pass_hwnd);
            if let Err(err) = parse_custom_device_inputs(&f1, &f2, &f3) {
                *self.error_msg.borrow_mut() = Some(err);
                unsafe {
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
                return;
            }
            *self.out_origin.borrow_mut() = f1;
            *self.out_user.borrow_mut() = f2;
            *self.out_pass.borrow_mut() = f3;
            *self.accepted.borrow_mut() = true;
            *self.done.borrow_mut() = true;
            return;
        }
        if self.mode == ThreeFieldMode::MobileCustomCoords {
            let f1 = raw_origin;
            let f2 = read_cred_edit(self.user_hwnd);
            let f3 = read_cred_edit(self.pass_hwnd);
            if let Err(err) = parse_custom_coords_inputs(&f1, &f2, &f3) {
                *self.error_msg.borrow_mut() = Some(err);
                unsafe {
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
                return;
            }
            *self.out_origin.borrow_mut() = f1;
            *self.out_user.borrow_mut() = f2;
            *self.out_pass.borrow_mut() = f3;
            *self.accepted.borrow_mut() = true;
            *self.done.borrow_mut() = true;
            return;
        }
        if self.mode == ThreeFieldMode::ChangeBrowserLock {
            let new_pw = read_cred_edit(self.user_hwnd);
            let confirm_pw = read_cred_edit(self.pass_hwnd);
            if raw_origin.trim().is_empty() || new_pw.trim().is_empty() || confirm_pw.trim().is_empty() {
                *self.error_msg.borrow_mut() = Some("Semua kolom sandi wajib diisi.".into());
                unsafe {
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
                return;
            }
            *self.out_origin.borrow_mut() = raw_origin;
            *self.out_user.borrow_mut() = new_pw;
            *self.out_pass.borrow_mut() = confirm_pw;
            *self.accepted.borrow_mut() = true;
            *self.done.borrow_mut() = true;
            return;
        }
        let user = read_cred_edit(self.user_hwnd).trim().to_string();
        let pass = read_cred_edit(self.pass_hwnd);
        let origin = match normalize_manual_password_origin(&raw_origin) {
            Ok(o) => o,
            Err(err) => {
                *self.error_msg.borrow_mut() = Some(err);
                unsafe {
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
                return;
            }
        };
        if user.is_empty() {
            *self.error_msg.borrow_mut() = Some("Username / email wajib diisi.".into());
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
            return;
        }
        if pass.is_empty() {
            *self.error_msg.borrow_mut() = Some("Kata sandi wajib diisi.".into());
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
            return;
        }
        *self.out_origin.borrow_mut() = origin;
        *self.out_user.borrow_mut() = user;
        *self.out_pass.borrow_mut() = pass;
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
        fill_rect(&rt, LogicalRect::new(0.0, 0.0, w_dip, h_dip), pal.surface_bg);
        let (header_lbl, fields) = match &self.mode {
            ThreeFieldMode::Credential { profile_name } => (
                format!("Profil: {profile_name}"),
                [
                    ("URL Situs (https://...)", 32.0_f32, 52.0_f32),
                    ("Username / Email", 92.0, 112.0),
                    ("Kata Sandi", 152.0, 172.0),
                ],
            ),
            ThreeFieldMode::ChangeBrowserLock => (
                "Verifikasi sandi lama untuk memperbarui".to_string(),
                [
                    ("Sandi Saat Ini", 32.0_f32, 52.0_f32),
                    ("Sandi Baru (min. 4 karakter)", 92.0, 112.0),
                    ("Konfirmasi Sandi Baru", 152.0, 172.0),
                ],
            ),
            ThreeFieldMode::MobileCustomDevice => (
                "Dimensi logis viewport mobile".to_string(),
                [
                    ("Width (240..1600 px)", 32.0_f32, 52.0_f32),
                    ("Height (320..2400 px)", 92.0, 112.0),
                    ("Device Pixel Ratio (1.0..4.0)", 152.0, 172.0),
                ],
            ),
            ThreeFieldMode::MobileCustomCoords => (
                "Koordinat GPS Web Geolocation API".to_string(),
                [
                    ("Latitude (-90.0..90.0)", 32.0_f32, 52.0_f32),
                    ("Longitude (-180.0..180.0)", 92.0, 112.0),
                    ("Accuracy (1..5000 meter)", 152.0, 172.0),
                ],
            ),
        };
        draw_text(
            &rt,
            &self.factories.ui_12_bold,
            &header_lbl,
            LogicalRect::new(18.0, 10.0, w_dip - 36.0, 20.0),
            pal.text_main,
            TextAlign::Left,
        );
        for (lbl, ly, by) in fields {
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

        if let Some(err) = self.error_msg.borrow().as_deref() {
            draw_text(
                &rt,
                &self.factories.ui_11,
                err,
                LogicalRect::new(18.0, 212.0, w_dip - 36.0, 20.0),
                pal.danger,
                TextAlign::Left,
            );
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

pub(super) unsafe extern "system" fn cred_modal_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const CredModalState;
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
            let on_btns = LogicalRect::new(w_dip - 194.0, h_dip - 48.0, 80.0, 32.0).contains(px, py)
                || LogicalRect::new(w_dip - 106.0, h_dip - 48.0, 88.0, 32.0).contains(px, py);
            set_pointer_cursor(on_btns);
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
            if LogicalRect::new(w_dip - 194.0, h_dip - 48.0, 80.0, 32.0).contains(px, py) {
                *st.done.borrow_mut() = true;
                return LRESULT(0);
            }
            if LogicalRect::new(w_dip - 106.0, h_dip - 48.0, 88.0, 32.0).contains(px, py) {
                st.accept();
                return LRESULT(0);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
