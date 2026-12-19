use super::*;
use super::bookmark::*;
use super::modal::*;

#[allow(clippy::too_many_arguments)]
pub(crate) fn show_bookmark_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    is_editing: bool,
    url_preview: &str,
    initial_title: &str,
    initial_folder: &str,
    targets: Vec<BookmarkTargetOption>,
    initial_target_idx: usize,
    initial_profile_only: bool,
) -> Option<BookmarkModalOutcome> {
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None).unwrap_or_default().into() };
    REG_BOOKMARK_MODAL.get_or_init(|| unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(bookmark_modal_wnd_proc),
            hInstance: hinst,
            hCursor: arrow_cursor(),
            lpszClassName: w!("BrowserinBookmarkModalClass"),
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });

    let dpi = unsafe { GetDpiForWindow(owner) }.max(96);
    let (w_dip, h_dip) = (430.0_f32, 326.0_f32);
    let (w_px, h_px) = dialog_outer_size_px(w_dip, h_dip, dpi);
    let mut owner_rc = RECT::default();
    unsafe {
        let _ = GetWindowRect(owner, &mut owner_rc);
    }
    let x = owner_rc.left + ((owner_rc.right - owner_rc.left) - w_px) / 2;
    let y = owner_rc.top + ((owner_rc.bottom - owner_rc.top) - h_px) / 2;

    let edit_brush = unsafe { CreateSolidBrush(palette.omnibox_bg_ref) };
    let edit_font = unsafe {
        CreateFontW(
            -dip_to_px(13.0, dpi),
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

    let init_idx = initial_target_idx.min(targets.len().saturating_sub(1));
    let state = Rc::new(BookmarkModalState {
        hwnd: HWND::default(),
        title_edit_hwnd: HWND::default(),
        folder_edit_hwnd: HWND::default(),
        edit_brush,
        factories,
        rt: RefCell::new(None),
        palette,
        is_editing,
        url_preview: url_preview.to_string(),
        targets,
        selected_target_idx: RefCell::new(init_idx),
        profile_only: RefCell::new(initial_profile_only),
        dropdown_open: RefCell::new(false),
        dropdown_scroll: RefCell::new(0),
        error_msg: RefCell::new(None),
        done: RefCell::new(false),
        outcome: RefCell::new(None),
    });

    let raw = Rc::into_raw(state.clone()) as isize;
    let title_str = if is_editing { "Edit Bookmark" } else { "Tambah Bookmark" };
    let title_w = HSTRING::from(title_str);
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            w!("BrowserinBookmarkModalClass"),
            &title_w,
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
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
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw);
    }

    let make_edit = |ey_dip: f32, init: &str| -> HWND {
        let init_w = HSTRING::from(init);
        let ed = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                &init_w,
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                dip_to_px(26.0, dpi),
                dip_to_px(ey_dip, dpi),
                dip_to_px(w_dip - 52.0, dpi),
                dip_to_px(18.0, dpi),
                Some(hwnd),
                None,
                Some(hinst),
                None,
            )
            .unwrap_or_default()
        };
        unsafe {
            SendMessageW(
                ed,
                WM_SETFONT,
                Some(WPARAM(edit_font.0 as usize)),
                Some(LPARAM(1)),
            );
            attach_silent_edit_subclass(ed);
        }
        ed
    };
    let title_ed = make_edit(63.0, initial_title);
    let folder_ed = make_edit(123.0, initial_folder);

    let st_mut = unsafe { &mut *(Rc::as_ptr(&state) as *mut BookmarkModalState) };
    st_mut.hwnd = hwnd;
    st_mut.title_edit_hwnd = title_ed;
    st_mut.folder_edit_hwnd = folder_ed;

    unsafe {
        let _ = EnableWindow(owner, false);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = InvalidateRect(Some(hwnd), None, false);
        let _ = SetFocus(Some(title_ed));
        SendMessageW(title_ed, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
    }

    let mut msg = MSG::default();
    while !*state.done.borrow() {
        let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if ret.0 <= 0 {
            break;
        }
        if msg.message == WM_KEYDOWN && msg.wParam.0 == 0x0D {
            if *state.dropdown_open.borrow() {
                *state.dropdown_open.borrow_mut() = false;
                state.sync_edits_for_dropdown(false);
                unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
            } else {
                state.accept();
            }
            continue;
        }
        if msg.message == WM_KEYDOWN && msg.wParam.0 == 0x1B {
            if *state.dropdown_open.borrow() {
                *state.dropdown_open.borrow_mut() = false;
                state.sync_edits_for_dropdown(false);
                unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
            } else {
                *state.done.borrow_mut() = true;
            }
            continue;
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

    let out = state.outcome.borrow_mut().take();
    out
}

unsafe extern "system" fn bookmark_modal_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const BookmarkModalState;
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
                || LogicalRect::new(w_dip - 106.0, h_dip - 48.0, 88.0, 32.0).contains(px, py)
                || (st.is_editing && LogicalRect::new(18.0, h_dip - 48.0, 80.0, 32.0).contains(px, py))
                || BookmarkModalState::dropdown_box_rect(w_dip).contains(px, py)
                || BookmarkModalState::profile_only_checkbox_rect(w_dip).contains(px, py)
                || (*st.dropdown_open.borrow() && st.dropdown_list_rect(w_dip).contains(px, py));
            set_pointer_cursor(on_btns);
            LRESULT(1)
        }
        WM_MOUSEWHEEL => {
            if *st.dropdown_open.borrow() && st.targets.len() > 5 {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
                let max_off = st.targets.len() - 5;
                let cur = *st.dropdown_scroll.borrow();
                let next = if delta < 0 {
                    (cur + 1).min(max_off)
                } else {
                    cur.saturating_sub(1)
                };
                *st.dropdown_scroll.borrow_mut() = next;
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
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

            if *st.dropdown_open.borrow() {
                let list_r = st.dropdown_list_rect(w_dip);
                if list_r.contains(px, py) {
                    let row = ((py - list_r.y - 4.0) / 30.0).floor() as isize;
                    if row >= 0 {
                        let idx = *st.dropdown_scroll.borrow() + row as usize;
                        if idx < st.targets.len() {
                            *st.selected_target_idx.borrow_mut() = idx;
                        }
                    }
                    *st.dropdown_open.borrow_mut() = false;
                    st.sync_edits_for_dropdown(false);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
                *st.dropdown_open.borrow_mut() = false;
                st.sync_edits_for_dropdown(false);
                let _ = InvalidateRect(Some(hwnd), None, false);
                if BookmarkModalState::dropdown_box_rect(w_dip).contains(px, py) {
                    return LRESULT(0);
                }
            }

            if BookmarkModalState::dropdown_box_rect(w_dip).contains(px, py) {
                let open = !*st.dropdown_open.borrow();
                *st.dropdown_open.borrow_mut() = open;
                st.sync_edits_for_dropdown(open);
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            if BookmarkModalState::profile_only_checkbox_rect(w_dip).contains(px, py) {
                let cur = *st.profile_only.borrow();
                *st.profile_only.borrow_mut() = !cur;
                *st.error_msg.borrow_mut() = None;
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            if st.is_editing && LogicalRect::new(18.0, h_dip - 48.0, 80.0, 32.0).contains(px, py) {
                *st.outcome.borrow_mut() = Some(BookmarkModalOutcome::Delete);
                *st.done.borrow_mut() = true;
                return LRESULT(0);
            }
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
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let _ = Rc::from_raw(ptr);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
