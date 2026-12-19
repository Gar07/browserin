use super::*;
use super::modal::*;

pub struct DnsModalResult {
    pub mode: DnsMode,
    pub template: String,
}

#[derive(Clone, Debug)]
pub struct ProxyModalResult {
    pub mode: ProxyMode,
    pub address: String,
}

pub(super) const DNS_MODES: [DnsMode; 6] = [
    DnsMode::System,
    DnsMode::Cloudflare,
    DnsMode::Google,
    DnsMode::Quad9,
    DnsMode::AdGuard,
    DnsMode::Custom,
];

pub(super) const PROXY_MODES: [ProxyMode; 3] = [ProxyMode::Direct, ProxyMode::Http, ProxyMode::Socks5];

pub(super) struct ChipOption {
    pub(super) label: String,
    pub(super) preview: Option<String>,
    pub(super) shows_edit: bool,
}

#[allow(clippy::type_complexity)]
pub(super) struct ChipModalSpec {
    pub(super) title: String,
    pub(super) profile_name: String,
    pub(super) mode_heading: String,
    pub(super) input_heading: String,
    pub(super) hint_text: String,
    pub(super) options: Vec<ChipOption>,
    pub(super) as_radio: bool,
    pub(super) initial_selected: usize,
    pub(super) initial_input: String,
    pub(super) error_msg: Option<String>,
    pub(super) validate: Box<dyn Fn(usize, &str) -> Result<(), String>>,
}

pub(super) fn chip_item_rect(idx: usize, w_dip: f32) -> LogicalRect {
    let col = (idx % 3) as f32;
    let row = (idx / 3) as f32;
    let col_gap = 12.0_f32;
    let col_w = ((w_dip - 36.0 - 2.0 * col_gap) / 3.0).max(80.0);
    LogicalRect::new(18.0 + col * (col_w + col_gap), 62.0 + row * 36.0, col_w, 28.0)
}

pub(super) struct ChipModalState {
    pub(super) hwnd: HWND,
    pub(super) url_edit_hwnd: HWND,
    pub(super) edit_brush: HBRUSH,
    pub(super) factories: Rc<D2dFactorySet>,
    pub(super) rt: RefCell<Option<ID2D1HwndRenderTarget>>,
    pub(super) palette: ThemePalette,
    pub(super) spec: ChipModalSpec,
    pub(super) selected_idx: RefCell<usize>,
    pub(super) input_value: RefCell<String>,
    pub(super) error_msg: RefCell<Option<String>>,
    pub(super) done: RefCell<bool>,
    pub(super) accepted: RefCell<bool>,
}

pub(super) static REG_CHIP_MODAL: OnceLock<()> = OnceLock::new();

impl ChipModalState {
    pub(super) fn input_top(&self) -> f32 {
        let rows = self.spec.options.len().div_ceil(3).max(1) as f32;
        62.0 + rows * 36.0 + 24.0
    }

    pub(super) fn sync_edit_visibility(&self) {
        let idx = *self.selected_idx.borrow();
        let show = self.spec.options.get(idx).is_some_and(|o| o.shows_edit);
        unsafe {
            let _ = ShowWindow(
                self.url_edit_hwnd,
                if show {
                    SW_SHOW
                } else {
                    windows::Win32::UI::WindowsAndMessaging::SW_HIDE
                },
            );
            if show {
                let _ = SetFocus(Some(self.url_edit_hwnd));
            }
        }
    }

    pub(super) fn accept(&self) {
        let idx = *self.selected_idx.borrow();
        let show = self.spec.options.get(idx).is_some_and(|o| o.shows_edit);
        let raw_val = if show && !self.url_edit_hwnd.is_invalid() {
            let mut ubuf = [0_u16; 1024];
            let ulen = unsafe { GetWindowTextW(self.url_edit_hwnd, &mut ubuf) } as usize;
            String::from_utf16_lossy(&ubuf[..ulen]).trim().to_string()
        } else {
            String::new()
        };
        if let Err(err) = (self.spec.validate)(idx, &raw_val) {
            *self.error_msg.borrow_mut() = Some(err);
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
            return;
        }
        *self.input_value.borrow_mut() = raw_val;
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
        let cur_idx = *self.selected_idx.borrow();
        fill_rect(&rt, LogicalRect::new(0.0, 0.0, w_dip, h_dip), pal.surface_bg);

        draw_text(
            &rt,
            &self.factories.ui_12_bold,
            &format!("Profil: {}", self.spec.profile_name),
            LogicalRect::new(18.0, 12.0, w_dip - 36.0, 20.0),
            pal.text_main,
            TextAlign::Left,
        );
        draw_text(
            &rt,
            &self.factories.ui_11,
            &self.spec.mode_heading,
            LogicalRect::new(18.0, 40.0, w_dip - 36.0, 18.0),
            pal.text_muted,
            TextAlign::Left,
        );

        for (idx, opt) in self.spec.options.iter().enumerate() {
            let r = chip_item_rect(idx, w_dip);
            let active = idx == cur_idx;
            if self.spec.as_radio {
                let circle_r = LogicalRect::new(r.x, r.y + (r.h - 16.0) * 0.5, 16.0, 16.0);
                draw_rounded(
                    &rt,
                    circle_r,
                    8.0,
                    1.5,
                    if active { pal.accent } else { pal.border },
                );
                if active {
                    let dot_r = LogicalRect::new(circle_r.x + 4.0, circle_r.y + 4.0, 8.0, 8.0);
                    fill_rounded(&rt, dot_r, 4.0, pal.accent);
                }
                let lbl_r = LogicalRect::new(circle_r.x + 24.0, r.y, (r.w - 24.0).max(20.0), r.h);
                let fmt = if active {
                    &self.factories.ui_12_bold
                } else {
                    &self.factories.ui_12
                };
                draw_text(&rt, fmt, &opt.label, lbl_r, pal.text_main, TextAlign::Left);
            } else {
                fill_rounded(&rt, r, 8.0, if active { pal.accent } else { pal.panel_bg });
                if !active {
                    draw_rounded(&rt, r, 8.0, 1.0, pal.border);
                }
                let fg = if active {
                    crate::theme::contrast_fg(pal.accent)
                } else {
                    pal.text_main
                };
                draw_text(&rt, &self.factories.ui_11, &opt.label, r, fg, TextAlign::Center);
            }
        }

        let inp_y = self.input_top();
        draw_text(
            &rt,
            &self.factories.ui_11,
            &self.spec.input_heading,
            LogicalRect::new(18.0, inp_y - 22.0, w_dip - 36.0, 18.0),
            pal.text_muted,
            TextAlign::Left,
        );
        let url_r = LogicalRect::new(18.0, inp_y, w_dip - 36.0, 34.0);
        fill_rounded(&rt, url_r, 8.0, pal.omnibox_bg);
        draw_rounded(&rt, url_r, 8.0, 1.0, pal.border);
        if let Some(opt) = self.spec.options.get(cur_idx) {
            if !opt.shows_edit {
                if let Some(preview) = opt.preview.as_deref() {
                    draw_text(
                        &rt,
                        &self.factories.ui_11,
                        preview,
                        LogicalRect::new(url_r.x + 10.0, url_r.y, url_r.w - 20.0, url_r.h),
                        pal.text_muted,
                        TextAlign::Left,
                    );
                }
            }
        }

        draw_text(
            &rt,
            &self.factories.ui_11,
            &self.spec.hint_text,
            LogicalRect::new(18.0, inp_y + 42.0, w_dip - 36.0, 18.0),
            pal.text_muted,
            TextAlign::Left,
        );

        if let Some(err) = self.error_msg.borrow().as_deref() {
            draw_text(
                &rt,
                &self.factories.ui_11,
                err,
                LogicalRect::new(18.0, inp_y + 62.0, w_dip - 36.0, 20.0),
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
