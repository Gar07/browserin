use super::*;

pub(super) unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const PopupInner;
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let inner = &*ptr;

    match msg {
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 != HTCLIENT {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = ScreenToClient(hwnd, &mut pt);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let clickable = inner
                .hit_at(px_to_dip(pt.x, dpi), px_to_dip(pt.y, dpi))
                .is_some();
            set_pointer_cursor(clickable);
            LRESULT(1)
        }
        WM_SIZE => {
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            inner.paint();
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            let pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let dpi = GetDpiForWindow(hwnd).max(96);
            let next = inner.hit_at(px_to_dip(pt.x, dpi), px_to_dip(pt.y, dpi));
            if *inner.hover_idx.borrow() != next {
                *inner.hover_idx.borrow_mut() = next;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            if inner.hover_idx.borrow().is_some() {
                *inner.hover_idx.borrow_mut() = None;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let px_px = (lparam.0 & 0xFFFF) as i16 as i32;
            let py_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let dpi = GetDpiForWindow(hwnd).max(96);
            if let Some(idx) = inner.hit_at(px_to_dip(px_px, dpi), px_to_dip(py_px, dpi)) {
                match &*inner.content.borrow() {
                    PopupContent::Suggestions { .. } => {
                        post_event(inner.parent_hwnd, &inner.tx, AppEvent::SuggestPicked { index: idx });
                    }
                    PopupContent::Menu { rows } => {
                        if let Some(r) = rows.get(idx) {
                            post_event(
                                inner.parent_hwnd,
                                &inner.tx,
                                AppEvent::MenuPicked { id: r.id.clone() },
                            );
                        }
                    }
                    PopupContent::SavePassword { .. } => {
                        let cmd = match idx {
                            0 => "pw:never",
                            1 => "pw:later",
                            _ => "pw:save",
                        };
                        post_event(
                            inner.parent_hwnd,
                            &inner.tx,
                            AppEvent::MenuPicked { id: cmd.into() },
                        );
                    }
                    PopupContent::Tooltip { .. } | PopupContent::WarningTooltip { .. } => {}
                    PopupContent::AdblockQuick { .. } => {
                        let cmd = match idx {
                            0 => "ab:site".to_string(),
                            1 => "ab:global".to_string(),
                            2 => "ab:manage".to_string(),
                            n => format!("ab:open_popup:{}", n - 3),
                        };
                        post_event(
                            inner.parent_hwnd,
                            &inner.tx,
                            AppEvent::AdblockQuickAction(cmd),
                        );
                    }
                }
            } else if !matches!(&*inner.content.borrow(), PopupContent::SavePassword { .. }) {
                post_event(inner.parent_hwnd, &inner.tx, AppEvent::PopupDismissed);
            }
            LRESULT(0)
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Rc::from_raw(ptr));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
#[allow(dead_code)]
fn _unused_pal() {
    let _ = palette_for;
}
