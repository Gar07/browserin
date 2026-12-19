use super::*;
use super::chip::*;
use super::modal::*;

fn run_chip_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    spec: ChipModalSpec,
) -> Option<(usize, String)> {
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None).unwrap_or_default().into() };
    REG_CHIP_MODAL.get_or_init(|| unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(chip_modal_wnd_proc),
            hInstance: hinst,
            hCursor: arrow_cursor(),
            lpszClassName: w!("BrowserinChipModalClass"),
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });

    let rows = spec.options.len().div_ceil(3).max(1) as f32;
    let dpi = unsafe { GetDpiForWindow(owner) }.max(96);
    let w_dip = 420.0_f32;
    let h_dip = 62.0 + rows * 36.0 + 166.0;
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

    let init_idx = spec.initial_selected.min(spec.options.len().saturating_sub(1));
    let init_show = spec.options.get(init_idx).is_some_and(|o| o.shows_edit);
    let init_input = spec.initial_input.clone();
    let title_w = HSTRING::from(spec.title.as_str());
    let init_err = spec.error_msg.clone();

    let state = Rc::new(ChipModalState {
        hwnd: HWND::default(),
        url_edit_hwnd: HWND::default(),
        edit_brush,
        factories,
        rt: RefCell::new(None),
        palette,
        spec,
        selected_idx: RefCell::new(init_idx),
        input_value: RefCell::new(init_input.clone()),
        error_msg: RefCell::new(init_err),
        done: RefCell::new(false),
        accepted: RefCell::new(false),
    });

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            w!("BrowserinChipModalClass"),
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
    let state_mut = unsafe { &mut *(raw_ptr as *mut ChipModalState) };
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

    let style = WS_CHILD
        | WS_TABSTOP
        | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32);
    let inp_y = state.input_top();
    let init_w = HSTRING::from(init_input.as_str());
    let url_edit = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            &init_w,
            style,
            dip_to_px(26.0, dpi),
            dip_to_px(inp_y + 8.0, dpi),
            dip_to_px(w_dip - 52.0, dpi),
            dip_to_px(18.0, dpi),
            Some(hwnd),
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default()
    };
    state_mut.url_edit_hwnd = url_edit;
    unsafe {
        SendMessageW(
            url_edit,
            WM_SETFONT,
            Some(WPARAM(edit_font.0 as usize)),
            Some(LPARAM(1)),
        );
        attach_silent_edit_subclass(url_edit);
        if init_show {
            let _ = ShowWindow(url_edit, SW_SHOW);
            let _ = SetFocus(Some(url_edit));
        }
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

    if *state.accepted.borrow() {
        Some((*state.selected_idx.borrow(), state.input_value.borrow().clone()))
    } else {
        None
    }
}

unsafe extern "system" fn chip_modal_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const ChipModalState;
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
            let on_chip = (0..st.spec.options.len()).any(|i| chip_item_rect(i, w_dip).contains(px, py));
            set_pointer_cursor(on_btns || on_chip);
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
            for idx in 0..st.spec.options.len() {
                if chip_item_rect(idx, w_dip).contains(px, py) {
                    *st.selected_idx.borrow_mut() = idx;
                    *st.error_msg.borrow_mut() = None;
                    st.sync_edit_visibility();
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Displays a focused per-profile DNS configuration dialog (`<= 2` inputs per `modal-usage.md`).
pub(crate) fn show_profile_dns_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    profile_name: &str,
    initial_mode: DnsMode,
    initial_template: &str,
    error_msg: Option<&str>,
) -> Option<DnsModalResult> {
    let init_idx = DNS_MODES.iter().position(|m| *m == initial_mode).unwrap_or(0);
    let options = DNS_MODES
        .iter()
        .map(|m| ChipOption {
            label: m.label().to_string(),
            preview: Some(
                m.preset_template()
                    .unwrap_or("Mengikuti DNS sistem (Windows)")
                    .to_string(),
            ),
            shows_edit: *m == DnsMode::Custom,
        })
        .collect();
    let spec = ChipModalSpec {
        title: format!("Atur DNS - {profile_name}"),
        profile_name: profile_name.to_string(),
        mode_heading: "Mode DNS".into(),
        input_heading: "Server DoH (https://...)".into(),
        hint_text: "Berlaku pada tab baru atau saat refresh manual.".into(),
        options,
        as_radio: false,
        initial_selected: init_idx,
        initial_input: initial_template.to_string(),
        error_msg: error_msg.map(str::to_string),
        validate: Box::new(|idx, txt| {
            resolve_profile_dns_template(&DNS_MODES[idx], Some(txt)).map(|_| ())
        }),
    };
    run_chip_modal(owner, factories, palette, spec).map(|(idx, template)| DnsModalResult {
        mode: DNS_MODES[idx].clone(),
        template,
    })
}

/// Displays a focused per-profile Proxy configuration dialog (`Direct`, `HTTP`, `SOCKS5`).
pub(crate) fn show_profile_proxy_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    profile_name: &str,
    initial_mode: ProxyMode,
    initial_address: &str,
    error_msg: Option<&str>,
) -> Option<ProxyModalResult> {
    let init_idx = PROXY_MODES.iter().position(|m| *m == initial_mode).unwrap_or(0);
    let options = vec![
        ChipOption {
            label: "Direct".into(),
            preview: Some("Koneksi langsung tanpa proxy".into()),
            shows_edit: false,
        },
        ChipOption {
            label: "HTTP".into(),
            preview: None,
            shows_edit: true,
        },
        ChipOption {
            label: "SOCKS5".into(),
            preview: None,
            shows_edit: true,
        },
    ];
    let spec = ChipModalSpec {
        title: format!("Atur Proxy - {profile_name}"),
        profile_name: profile_name.to_string(),
        mode_heading: "Mode Proxy".into(),
        input_heading: "Alamat Proxy (host:port)".into(),
        hint_text: "Berlaku pada tab baru atau saat refresh manual.".into(),
        options,
        as_radio: true,
        initial_selected: init_idx,
        initial_input: initial_address.to_string(),
        error_msg: error_msg.map(str::to_string),
        validate: Box::new(|idx, txt| {
            build_profile_proxy_url(&PROXY_MODES[idx], Some(txt)).map(|_| ())
        }),
    };
    run_chip_modal(owner, factories, palette, spec).map(|(idx, address)| ProxyModalResult {
        mode: PROXY_MODES[idx].clone(),
        address,
    })
}

