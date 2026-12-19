use super::edit::get_edit_text;
use super::*;

pub(super) unsafe extern "system" fn drawer_edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _subclass_id: usize,
    ref_data: usize,
) -> LRESULT {
    let drawer_hwnd = HWND(ref_data as *mut _);
    let ptr = GetWindowLongPtrW(drawer_hwnd, GWLP_USERDATA) as *const DrawerInner;
    // The dedicated multi-line EDIT is the AI prompt box; that
    // alone (by window handle, no snapshot borrow) decides the
    // Enter behavior in the subclass below.
    let is_ai = !ptr.is_null() && unsafe { hwnd == (*ptr).prompt_hwnd };
    if msg == WM_CHAR && matches!(wparam.0, 0x09 | 0x1B) {
        return LRESULT(0);
    }
    // Enter inserts a newline in the multi-line AI prompt box
    // (Ctrl+Enter sends, handled on WM_KEYDOWN below); on the
    // single-line search tabs it stays swallowed.
    if msg == WM_CHAR && wparam.0 == 0x0D && !is_ai {
        return LRESULT(0);
    }
    if !ptr.is_null() && msg == WM_KEYDOWN {
        let inner = &*ptr;
        if wparam.0 == 0x0D {
            if is_ai {
                let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
                if ctrl {
                    post_event(
                        inner.parent_hwnd,
                        &inner.tx,
                        AppEvent::DrawerAction {
                            action: DrawerAction::AiSendCurrent,
                            anchor_x: 0,
                            anchor_y: 0,
                        },
                    );
                    return LRESULT(0);
                }
                // Plain Enter: new line in the prompt box.
                return DefSubclassProc(hwnd, msg, wparam, lparam);
            }
            if inner
                .snapshot
                .borrow()
                .as_ref()
                .is_some_and(|s| s.active == DrawerTab::Workspaces)
            {
                post_event(
                    inner.parent_hwnd,
                    &inner.tx,
                    AppEvent::DrawerAction {
                        action: DrawerAction::WorkspaceCreate,
                        anchor_x: 0,
                        anchor_y: 0,
                    },
                );
            }
            return LRESULT(0);
        }
        if wparam.0 == 0x1B {
            if !get_edit_text(hwnd).is_empty() {
                let _ = SetWindowTextW(hwnd, w!(""));
            } else {
                post_event(
                    inner.parent_hwnd,
                    &inner.tx,
                    AppEvent::DrawerAction {
                        action: DrawerAction::Close,
                        anchor_x: 0,
                        anchor_y: 0,
                    },
                );
            }
            return LRESULT(0);
        }
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}
pub(super) unsafe extern "system" fn drawer_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const DrawerInner;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let inner = &*ptr;

    match msg {
        WM_SETCURSOR => {
            if wparam.0 != hwnd.0 as usize || (lparam.0 & 0xFFFF) as u32 != HTCLIENT {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = ScreenToClient(hwnd, &mut pt);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let px = px_to_dip(pt.x, dpi);
            let py = px_to_dip(pt.y, dpi);
            let clickable = inner.hits.borrow().iter().any(|h| h.rect.contains(px, py));
            set_pointer_cursor(clickable);
            LRESULT(1)
        }
        WM_PARENTNOTIFY => {
            if (wparam.0 & 0xFFFF) as u32 == WM_LBUTTONDOWN {
                post_event(inner.parent_hwnd, &inner.tx, AppEvent::PopupDismissed);
            }
            LRESULT(0)
        }
        WM_SIZE => {
            inner.layout_edit();
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut _);
            let pal = inner.palette.get();
            SetBkColor(hdc, pal.omnibox_bg_ref);
            SetTextColor(hdc, pal.text_main_ref);
            LRESULT(inner.edit_brush.get().0 as isize)
        }
        WM_COMMAND => {
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let ctrl = HWND(lparam.0 as *mut _);
            if code == EN_CHANGE && ctrl == inner.edit_hwnd && !inner.suppress_edit.get() {
                if let Some(tab) = inner.snapshot.borrow().as_ref().map(|s| s.active) {
                    let q = get_edit_text(inner.edit_hwnd);
                    match tab {
                        DrawerTab::Bookmarks => {
                            inner.scroll_y.set(0.0);
                            post_event(inner.parent_hwnd, &inner.tx, AppEvent::DrawerBookmarkQuery(q));
                        }
                        DrawerTab::History => {
                            inner.scroll_y.set(0.0);
                            post_event(inner.parent_hwnd, &inner.tx, AppEvent::DrawerHistoryQuery(q));
                        }
                        DrawerTab::Profiles => {
                            inner.scroll_y.set(0.0);
                            post_event(inner.parent_hwnd, &inner.tx, AppEvent::DrawerProfileQuery(q));
                        }
                        DrawerTab::Downloads => {
                            inner.scroll_y.set(0.0);
                            post_event(inner.parent_hwnd, &inner.tx, AppEvent::DrawerDownloadQuery(q));
                        }
                        DrawerTab::DeveloperToolbox => {
                            inner.scroll_y.set(0.0);
                            post_event(inner.parent_hwnd, &inner.tx, AppEvent::DrawerDevToolsQuery(q));
                        }
                        _ => {}
                    }
                }
            }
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
            let dpi = GetDpiForWindow(hwnd).max(96);
            let px = px_to_dip((lparam.0 & 0xFFFF) as i16 as i32, dpi);
            let py = px_to_dip(((lparam.0 >> 16) & 0xFFFF) as i16 as i32, dpi);
            inner.hover_pt.set(Some((px, py)));
            inner.sync_hover_tooltip();
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            inner.hover_pt.set(None);
            inner.sync_hover_tooltip();
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let _ = ScreenToClient(hwnd, &mut pt);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let py_dip = px_to_dip(pt.y, dpi);
            let in_bottom = inner.split_y.get().is_some_and(|sy| py_dip >= sy);
            let (cell_cur, max_s) = if in_bottom {
                (&inner.bottom_scroll_y, inner.bottom_max_scroll.get())
            } else {
                (&inner.scroll_y, inner.max_scroll.get())
            };
            let cur = cell_cur.get();
            let next = clamp_drawer_scroll(cur - delta * 0.35, max_s + 1.0, 1.0);
            if (next - cur).abs() > 0.1 {
                cell_cur.set(next);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let dpi = GetDpiForWindow(hwnd).max(96);
            let px = px_to_dip((lparam.0 & 0xFFFF) as i16 as i32, dpi);
            let py = px_to_dip(((lparam.0 >> 16) & 0xFFFF) as i16 as i32, dpi);
            let hit = inner
                .hits
                .borrow()
                .iter()
                .rev()
                .find(|h| h.rect.contains(px, py))
                .cloned();
            if let Some(h) = hit {
                *inner.tooltip_key.borrow_mut() = None;
                let mut pt = POINT {
                    x: dip_to_px(h.rect.x, dpi),
                    y: dip_to_px(h.rect.y + h.rect.h + 2.0, dpi),
                };
                match &h.action {
                    DrawerAction::ProfileMenu(_) | DrawerAction::DownloadItemMenu { .. } => {
                        pt.x = dip_to_px((h.rect.x + h.rect.w - 190.0).max(8.0), dpi);
                    }
                    DrawerAction::OpenDropdown(_) => {
                        pt.x = dip_to_px(h.rect.x + h.rect.w, dpi);
                    }
                    _ => {}
                }
                let _ = ClientToScreen(hwnd, &mut pt);
                post_event(
                    inner.parent_hwnd,
                    &inner.tx,
                    AppEvent::DrawerAction {
                        action: h.action,
                        anchor_x: pt.x,
                        anchor_y: pt.y,
                    },
                );
            } else {
                post_event(inner.parent_hwnd, &inner.tx, AppEvent::PopupDismissed);
            }
            let _ = HSTRING::new();
            let _ = has_pinned_subbar;
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == 0x1B {
                post_event(
                    inner.parent_hwnd,
                    &inner.tx,
                    AppEvent::DrawerAction {
                        action: DrawerAction::Close,
                        anchor_x: 0,
                        anchor_y: 0,
                    },
                );
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_NCDESTROY => {
            let _ = DeleteObject(inner.edit_brush.get().into());
            let _ = DeleteObject(inner.edit_font.into());
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Rc::from_raw(ptr));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
