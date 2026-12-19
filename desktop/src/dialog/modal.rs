use super::*;
use super::confirm::*;
use super::modal_state::*;

pub(super) fn dialog_outer_size_px(client_w_dip: f32, client_h_dip: f32, dpi: u32) -> (i32, i32) {
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: dip_to_px(client_w_dip, dpi),
        bottom: dip_to_px(client_h_dip, dpi),
    };
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE;
    unsafe {
        let _ = AdjustWindowRectExForDpi(&mut rc, style, false, WS_EX_DLGMODALFRAME, dpi);
    }
    (rc.right - rc.left, rc.bottom - rc.top)
}

#[derive(Clone, Debug)]

pub(super) struct ModalSpec {
    pub(super) title: String,
    pub(super) message: Option<String>,
    pub(super) is_warning: bool,
    pub(super) confirm_label: String,
    pub(super) secondary_label: Option<String>,
    pub(super) show_name_input: bool,
    pub(super) single_input: bool,
    pub(super) mask_inputs: bool,
    pub(super) single_hint: Option<String>,
    pub(super) allow_torrent_file: bool,
    pub(super) allow_empty_confirm: bool,
    pub(super) first_label: String,
    pub(super) second_label: String,
    pub(super) empty_error: String,
    pub(super) initial_name: String,
    pub(super) initial_default_url: String,
    pub(super) presets: Vec<String>,
    pub(super) selected_color: String,
    pub(super) error_msg: Option<String>,
}

pub(super) struct ModalState {
    pub(super) hwnd: HWND,
    pub(super) edit_hwnd: HWND,
    pub(super) url_edit_hwnd: HWND,
    pub(super) edit_brush: HBRUSH,
    pub(super) factories: Rc<D2dFactorySet>,
    pub(super) rt: RefCell<Option<ID2D1HwndRenderTarget>>,
    pub(super) palette: ThemePalette,
    pub(super) spec: RefCell<ModalSpec>,
    pub(super) done: RefCell<bool>,
    pub(super) accepted: RefCell<bool>,
    pub(super) secondary_accepted: RefCell<bool>,
    pub(super) result_name: RefCell<String>,
    pub(super) result_url: RefCell<String>,
}

static REG_MODAL: OnceLock<()> = OnceLock::new();

pub(super) struct ModalOutcome {
    pub(super) secondary: bool,
    pub(super) form: Option<ProfileFormResult>,
}

pub(super) fn run_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    spec: ModalSpec,
) -> Option<ProfileFormResult> {
    run_modal_inner(owner, factories, palette, spec).form
}

pub(super) fn run_modal_inner(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    spec: ModalSpec,
) -> ModalOutcome {
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None).unwrap_or_default().into() };
    REG_MODAL.get_or_init(|| unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(modal_wnd_proc),
            hInstance: hinst,
            hCursor: arrow_cursor(),
            lpszClassName: w!("BrowserinModalClass"),
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });

    let dpi = unsafe { GetDpiForWindow(owner) }.max(96);
    let (w_dip, h_dip) = if spec.show_name_input {
        if spec.presets.is_empty() {
            (430.0_f32, 232.0_f32)
        } else {
            (400.0_f32, 320.0_f32)
        }
    } else if let Some(msg) = &spec.message {
        let (est_w, _) = estimate_confirm_modal_size(msg);
        let w = if spec.secondary_label.is_some() {
            est_w.max(456.0)
        } else {
            est_w
        };
        let msg_w = (w - 86.0).max(160.0);
        let text_h = measure_wrapped_text_height(
            &factories.dwrite,
            &factories.ui_12_wrap_top,
            msg,
            msg_w,
        );
        let h = (20.0 + text_h.max(32.0) + 22.0 + 60.0).clamp(144.0, 420.0);
        (w, h)
    } else {
        (420.0_f32, 168.0_f32)
    };
    let (w_px, h_px) = dialog_outer_size_px(w_dip, h_dip, dpi);

    let mut owner_rc = RECT::default();
    unsafe {
        let _ = GetWindowRect(owner, &mut owner_rc);
    }
    let x = owner_rc.left + ((owner_rc.right - owner_rc.left) - w_px) / 2;
    let y = owner_rc.top + ((owner_rc.bottom - owner_rc.top) - h_px) / 2;

    let edit_brush = unsafe { CreateSolidBrush(palette.omnibox_bg_ref) };
    let font_h = -dip_to_px(13.0, dpi);
    let edit_font = unsafe {
        CreateFontW(
            font_h,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            FONT_OUTPUT_PRECISION(0),
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            w!("Segoe UI"),
        )
    };

    let state = Rc::new(ModalState {
        hwnd: HWND::default(),
        edit_hwnd: HWND::default(),
        url_edit_hwnd: HWND::default(),
        edit_brush,
        factories,
        rt: RefCell::new(None),
        palette,
        spec: RefCell::new(spec),
        done: RefCell::new(false),
        accepted: RefCell::new(false),
        secondary_accepted: RefCell::new(false),
        result_name: RefCell::new(String::new()),
        result_url: RefCell::new(String::new()),
    });

    let title_w = HSTRING::from(state.spec.borrow().title.as_str());
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            w!("BrowserinModalClass"),
            &title_w,
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            w_px,
            h_px,
            Some(owner),
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default()
    };

    let raw_ptr = Rc::as_ptr(&state) as isize;
    let state_mut = unsafe { &mut *(raw_ptr as *mut ModalState) };
    state_mut.hwnd = hwnd;

    unsafe {
        let dark_val: i32 = if palette.is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_ptr);
    }

    if state.spec.borrow().show_name_input {
        let init_w = HSTRING::from(state.spec.borrow().initial_name.as_str());
        let mask_inputs = state.spec.borrow().mask_inputs;
        let mut style = WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32);
        if mask_inputs {
            style |= windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_PASSWORD as u32);
        }
        let edit = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                &init_w,
                style,
                dip_to_px(24.0, dpi),
                dip_to_px(46.0, dpi),
                dip_to_px(w_dip - 48.0, dpi),
                dip_to_px(22.0, dpi),
                Some(hwnd),
                None,
                Some(hinst),
                None,
            )
            .unwrap_or_default()
        };
        let single_input = state.spec.borrow().single_input;
        let url_edit = if single_input {
            HWND::default()
        } else {
            let url_w = HSTRING::from(state.spec.borrow().initial_default_url.as_str());
            unsafe {
                CreateWindowExW(
                    Default::default(),
                    w!("EDIT"),
                    &url_w,
                    style,
                    dip_to_px(24.0, dpi),
                    dip_to_px(110.0, dpi),
                    dip_to_px(w_dip - 48.0, dpi),
                    dip_to_px(22.0, dpi),
                    Some(hwnd),
                    None,
                    Some(hinst),
                    None,
                )
                .unwrap_or_default()
            }
        };
        state_mut.edit_hwnd = edit;
        state_mut.url_edit_hwnd = url_edit;
        unsafe {
            SendMessageW(edit, WM_SETFONT, Some(WPARAM(edit_font.0 as usize)), Some(LPARAM(1)));
            attach_silent_edit_subclass(edit);
            if !url_edit.is_invalid() {
                SendMessageW(url_edit, WM_SETFONT, Some(WPARAM(edit_font.0 as usize)), Some(LPARAM(1)));
                attach_silent_edit_subclass(url_edit);
            }
            let _ = SetFocus(Some(edit));
        }
    }

    unsafe {
        let _ = EnableWindow(owner, false);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }

    let mut msg = MSG::default();
    while !*state.done.borrow() {
        let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if ret.0 <= 0 {
            break;
        }
        if msg.message == WM_KEYDOWN && msg.wParam.0 == 0x0D {
            state.accept();
            continue;
        }
        if msg.message == WM_KEYDOWN && msg.wParam.0 == 0x1B {
            *state.done.borrow_mut() = true;
            break;
        }
        unsafe {
            if !IsDialogMessageW(hwnd, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    unsafe {
        let _ = EnableWindow(owner, true);
        let _ = DestroyWindow(hwnd);
        let _ = DeleteObject(edit_brush.into());
        let _ = DeleteObject(edit_font.into());
        let _ = SetFocus(Some(owner));
    }

    let form = if *state.accepted.borrow() {
        let trim_out = !state.spec.borrow().mask_inputs;
        let name_val = state.result_name.borrow().clone();
        let url_val = state.result_url.borrow().clone();
        Some(ProfileFormResult {
            name: if trim_out { name_val.trim().to_string() } else { name_val },
            color: state.spec.borrow().selected_color.clone(),
            default_url: if trim_out { url_val.trim().to_string() } else { url_val },
        })
    } else {
        None
    };
    let secondary = *state.secondary_accepted.borrow();
    ModalOutcome {
        secondary,
        form,
    }
}

