use super::*;

static REG_WEBPOPUP: OnceLock<()> = OnceLock::new();

pub(super) struct WebPopupState {
    pub(super) ctrl: RefCell<Option<ICoreWebView2Controller>>,
}

unsafe extern "system" fn webpopup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WebPopupState;
    match msg {
        WM_SIZE => {
            if !ptr.is_null() {
                let st = &*ptr;
                if let Some(ctrl) = st.ctrl.borrow().as_ref() {
                    let mut cr = RECT::default();
                    let _ = GetClientRect(hwnd, &mut cr);
                    let _ = ctrl.SetBounds(cr);
                    let _ = ctrl.NotifyParentWindowPositionChanged();
                }
            }
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_NCDESTROY => {
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let boxed = Box::from_raw(ptr as *mut WebPopupState);
                let taken = boxed.ctrl.borrow_mut().take();
                if let Some(ctrl) = taken {
                    let _ = ctrl.Close();
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub(super) fn ensure_webpopup_class() {
    REG_WEBPOPUP.get_or_init(|| unsafe {
        let hinst: windows::Win32::Foundation::HINSTANCE =
            GetModuleHandleW(None).unwrap_or_default().into();
        let icon_big = LoadImageW(
            Some(hinst),
            PCWSTR(std::ptr::without_provenance::<u16>(1)),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
            LR_DEFAULTCOLOR,
        )
        .ok()
        .map(|h| HICON(h.0))
        .unwrap_or_default();
        let icon_sm = LoadImageW(
            Some(hinst),
            PCWSTR(std::ptr::without_provenance::<u16>(1)),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        )
        .ok()
        .map(|h| HICON(h.0))
        .unwrap_or(icon_big);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(webpopup_wnd_proc),
            hInstance: hinst,
            hIcon: icon_big,
            hIconSm: icon_sm,
            hCursor: crate::d2d::arrow_cursor(),
            lpszClassName: w!("BrowserinWebPopupClass"),
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}
