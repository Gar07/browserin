use super::*;
use super::modal::*;
use super::credential_state::*;

pub(crate) struct CredentialModalResult {
    pub origin: String,
    pub username: String,
    pub password: String,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum ThreeFieldMode {
    Credential { profile_name: String },
    ChangeBrowserLock,
    MobileCustomDevice,
    MobileCustomCoords,
}

pub(super) struct CredModalState {
    pub(super) hwnd: HWND,
    pub(super) origin_hwnd: HWND,
    pub(super) user_hwnd: HWND,
    pub(super) pass_hwnd: HWND,
    pub(super) edit_brush: HBRUSH,
    pub(super) factories: Rc<D2dFactorySet>,
    pub(super) rt: RefCell<Option<ID2D1HwndRenderTarget>>,
    pub(super) palette: ThemePalette,
    pub(super) mode: ThreeFieldMode,
    pub(super) error_msg: RefCell<Option<String>>,
    pub(super) done: RefCell<bool>,
    pub(super) accepted: RefCell<bool>,
    pub(super) out_origin: RefCell<String>,
    pub(super) out_user: RefCell<String>,
    pub(super) out_pass: RefCell<String>,
}

static REG_CRED_MODAL: OnceLock<()> = OnceLock::new();

/// Focused 3-input dialog (`URL Situs`, `Username`, `Kata Sandi`) for manual vault entry (`<= 3` inputs).
pub(crate) fn show_credential_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    profile_name: &str,
    initial_origin: &str,
    initial_user: &str,
    error_msg: Option<&str>,
) -> Option<CredentialModalResult> {
    run_three_field_modal(
        owner,
        factories,
        palette,
        ThreeFieldMode::Credential {
            profile_name: profile_name.to_string(),
        },
        &format!("Tambah Akun - {profile_name}"),
        initial_origin,
        initial_user,
        "",
        error_msg,
    )
}

/// Focused 3-input dialog (`Sandi Lama`, `Sandi Baru`, `Konfirmasi`) for changing Browser Password.
pub(crate) fn show_change_browser_lock_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    error_msg: Option<&str>,
) -> Option<(String, String, String)> {
    run_three_field_modal(
        owner,
        factories,
        palette,
        ThreeFieldMode::ChangeBrowserLock,
        "Ubah Sandi Browser",
        "",
        "",
        "",
        error_msg,
    )
    .map(|r| (r.origin, r.username, r.password))
}

/// Focused 3-input dialog (`Width`, `Height`, `DPR`) for Custom Mobile Device viewport.
pub(crate) fn show_mobile_custom_device_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    init_w: u32,
    init_h: u32,
    init_dpr: f32,
) -> Option<(u32, u32, f32)> {
    let res = run_three_field_modal(
        owner,
        factories,
        palette,
        ThreeFieldMode::MobileCustomDevice,
        "Ukuran Perangkat Custom",
        &init_w.to_string(),
        &init_h.to_string(),
        &format!("{init_dpr:.2}"),
        None,
    )?;
    parse_custom_device_inputs(&res.origin, &res.username, &res.password).ok()
}

/// Focused 3-input dialog (`Latitude`, `Longitude`, `Accuracy`) for Custom GPS Coordinates.
pub(crate) fn show_mobile_custom_coords_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    init_lat: f64,
    init_lon: f64,
    init_acc: f64,
) -> Option<(f64, f64, f64)> {
    let res = run_three_field_modal(
        owner,
        factories,
        palette,
        ThreeFieldMode::MobileCustomCoords,
        "Koordinat GPS Custom",
        &format!("{init_lat:.6}"),
        &format!("{init_lon:.6}"),
        &format!("{}", init_acc.round() as i64),
        None,
    )?;
    parse_custom_coords_inputs(&res.origin, &res.username, &res.password).ok()
}

#[allow(clippy::too_many_arguments)]
fn run_three_field_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    mode: ThreeFieldMode,
    window_title: &str,
    initial_origin: &str,
    initial_user: &str,
    initial_pass: &str,
    error_msg: Option<&str>,
) -> Option<CredentialModalResult> {
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None).unwrap_or_default().into() };
    REG_CRED_MODAL.get_or_init(|| unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(cred_modal_wnd_proc),
            hInstance: hinst,
            hCursor: arrow_cursor(),
            lpszClassName: w!("BrowserinCredModalClass"),
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });

    let dpi = unsafe { GetDpiForWindow(owner) }.max(96);
    let w_dip = 400.0_f32;
    let h_dip = 304.0_f32;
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

    let state = Rc::new(CredModalState {
        hwnd: HWND::default(),
        origin_hwnd: HWND::default(),
        user_hwnd: HWND::default(),
        pass_hwnd: HWND::default(),
        edit_brush,
        factories,
        rt: RefCell::new(None),
        palette,
        mode: mode.clone(),
        error_msg: RefCell::new(error_msg.map(str::to_string)),
        done: RefCell::new(false),
        accepted: RefCell::new(false),
        out_origin: RefCell::new(String::new()),
        out_user: RefCell::new(String::new()),
        out_pass: RefCell::new(String::new()),
    });

    let title_w = HSTRING::from(window_title);
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            w!("BrowserinCredModalClass"),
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
    let state_mut = unsafe { &mut *(raw_ptr as *mut CredModalState) };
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

    let base_style = WS_CHILD
        | WS_VISIBLE
        | WS_TABSTOP
        | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32);
    let pw_style = base_style
        | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_PASSWORD as u32);
    let mask_all = mode == ThreeFieldMode::ChangeBrowserLock;
    let first_style = if mask_all { pw_style } else { base_style };
    let third_style = match mode {
        ThreeFieldMode::Credential { .. } | ThreeFieldMode::ChangeBrowserLock => pw_style,
        ThreeFieldMode::MobileCustomDevice | ThreeFieldMode::MobileCustomCoords => base_style,
    };
    let orig_w = HSTRING::from(initial_origin);
    let user_w = HSTRING::from(initial_user);
    let pass_w = HSTRING::from(initial_pass);
    let orig_h = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            &orig_w,
            first_style,
            dip_to_px(24.0, dpi),
            dip_to_px(58.0, dpi),
            dip_to_px(w_dip - 48.0, dpi),
            dip_to_px(22.0, dpi),
            Some(hwnd),
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default()
    };
    let user_h = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            &user_w,
            first_style,
            dip_to_px(24.0, dpi),
            dip_to_px(118.0, dpi),
            dip_to_px(w_dip - 48.0, dpi),
            dip_to_px(22.0, dpi),
            Some(hwnd),
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default()
    };
    let pass_h = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            &pass_w,
            third_style,
            dip_to_px(24.0, dpi),
            dip_to_px(178.0, dpi),
            dip_to_px(w_dip - 48.0, dpi),
            dip_to_px(22.0, dpi),
            Some(hwnd),
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default()
    };
    state_mut.origin_hwnd = orig_h;
    state_mut.user_hwnd = user_h;
    state_mut.pass_hwnd = pass_h;

    unsafe {
        for ed in [orig_h, user_h, pass_h] {
            SendMessageW(
                ed,
                WM_SETFONT,
                Some(WPARAM(edit_font.0 as usize)),
                Some(LPARAM(1)),
            );
            attach_silent_edit_subclass(ed);
        }
        let _ = SetFocus(Some(if initial_origin.is_empty() { orig_h } else { user_h }));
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
        Some(CredentialModalResult {
            origin: state.out_origin.borrow().clone(),
            username: state.out_user.borrow().clone(),
            password: state.out_pass.borrow().clone(),
        })
    } else {
        None
    }
}

pub(super) fn read_cred_edit(hwnd: HWND) -> String {
    if hwnd.is_invalid() {
        return String::new();
    }
    let mut buf = [0_u16; 1024];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..len])
}

