use super::*;

pub(super) unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCALCSIZE && wparam.0 != 0 {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        if (style & WS_CAPTION.0) == 0 {
            return LRESULT(0);
        }
        let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
        let orig_top = params.rgrc[0].top;
        let _ = DefWindowProcW(hwnd, msg, wparam, lparam);
        params.rgrc[0].top = orig_top;
        if IsZoomed(hwnd).as_bool() {
            let dpi = GetDpiForWindow(hwnd).max(96);
            let pad = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi)
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            params.rgrc[0].top += pad;
        }
        return LRESULT(0);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowBundle;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let bundle = &*ptr;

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
            let clickable = bundle
                .state
                .try_borrow()
                .ok()
                .is_some_and(|bw| bw.hit_at(px, py).is_some());
            set_pointer_cursor(clickable);
            LRESULT(1)
        }
        WM_PARENTNOTIFY => {
            if (wparam.0 & 0xFFFF) as u32 == WM_LBUTTONDOWN {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.popup.hide();
                    bw.menu_ctx = None;
                }
            }
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let def_hit = DefWindowProcW(hwnd, msg, wparam, lparam);
            if def_hit != LRESULT(HTCLIENT as isize) {
                return def_hit;
            }
            let mut pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let _ = ScreenToClient(hwnd, &mut pt);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let edge = dip_to_px(7.0, dpi);
            if !IsZoomed(hwnd).as_bool() && pt.y < edge {
                if pt.x < edge {
                    return LRESULT(HTTOPLEFT as isize);
                }
                if pt.x >= rc.right - edge {
                    return LRESULT(HTTOPRIGHT as isize);
                }
                return LRESULT(HTTOP as isize);
            }

            let px = px_to_dip(pt.x, dpi);
            let py = px_to_dip(pt.y, dpi);
            let Ok(bw) = bundle.state.try_borrow() else {
                return LRESULT(HTCLIENT as isize);
            };
            if bw.is_fullscreen() {
                return LRESULT(HTCLIENT as isize);
            }
            let density = bw.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).ui_density;
            let (tab_h, _) = shell_metrics(density);
            if py < tab_h {
                if bw.hits.iter().any(|h| h.in_caption_bar && h.rect.contains(px, py)) {
                    return LRESULT(HTCLIENT as isize);
                }
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) == 0 {
                if let Ok(bw) = bundle.state.try_borrow() {
                    bw.popup.hide();
                }
            } else if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                let next_status = query_default_browser_status();
                let status_changed = bw.default_browser_status != next_status;
                bw.default_browser_status = next_status;
                if next_status == DefaultBrowserStatus::Default {
                    bw.default_browser_notice = None;
                }
                bw.reposition_drawer();
                if status_changed && bw.drawer == Some(DrawerTab::Monitor) {
                    bw.sync_drawer(false);
                }
            }
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let dpi = GetDpiForWindow(hwnd).max(96);
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            mmi.ptMinTrackSize.x = dip_to_px(460.0, dpi);
            mmi.ptMinTrackSize.y = dip_to_px(320.0, dpi);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam.0 & 0xFFFF) as u32).max(96);
            let suggested = &*(lparam.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.update_edit_font_for_dpi(new_dpi);
                bw.layout_children();
                bw.repaint();
            }
            LRESULT(0)
        }
        WM_MOVE => {
            if let Ok(bw) = bundle.state.try_borrow() {
                bw.popup.hide();
            }
            LRESULT(0)
        }
        WM_SIZE => {
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.popup.hide();
                bw.layout_children();
                bw.repaint();
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut _);
            let (bg, fg, br) = bundle.edit_colors.get();
            SetBkColor(hdc, bg);
            SetTextColor(hdc, fg);
            LRESULT(br.0 as isize)
        }
        WM_COMMAND => {
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let ctrl = HWND(lparam.0 as *mut _);
            if code == EN_CHANGE {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    if ctrl == bw.url_edit && !bw.suppress_edit {
                        bw.url_dirty = true;
                        bw.typed_query = get_edit_text(bw.url_edit);
                        let _ = SetTimer(Some(hwnd), TIMER_SUGGEST, 80, None);
                    }
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            let tid = wparam.0;
            if tid == TIMER_SUGGEST {
                let _ = KillTimer(Some(hwnd), TIMER_SUGGEST);
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.refresh_suggestions();
                }
            } else if tid == TIMER_HISTORY_FLUSH {
                let _ = KillTimer(Some(hwnd), TIMER_HISTORY_FLUSH);
                if let Ok(bw) = bundle.state.try_borrow() {
                    let core = bw.core.clone();
                    std::thread::spawn(move || core.history.flush_dirty());
                }
            } else if tid == TIMER_SLEEP_TICK {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.run_sleep_tick();
                }
            } else if tid == TIMER_PASSWORD_REVEAL {
                let _ = KillTimer(Some(hwnd), TIMER_PASSWORD_REVEAL);
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.hide_revealed_password();
                    bw.sync_drawer(false);
                    bw.repaint();
                }
            } else if tid == TIMER_CLIPBOARD_CLEAR {
                let _ = KillTimer(Some(hwnd), TIMER_CLIPBOARD_CLEAR);
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    if let Some(expected) = bw.clipboard_secret.take() {
                        clear_clipboard_if_matches(bw.hwnd, &expected);
                    }
                }
            } else if tid == TIMER_SESSION_SAVE {
                let _ = KillTimer(Some(hwnd), TIMER_SESSION_SAVE);
                if let Ok(bw) = bundle.state.try_borrow() {
                    bw.save_session_now(false);
                }
            } else if tid == TIMER_AI_WATCHDOG {
                let _ = KillTimer(Some(hwnd), TIMER_AI_WATCHDOG);
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.ai_watchdog_tick();
                }
            } else if tid == TIMER_AI_POLL {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.ai_poll_tick();
                }
            }
            LRESULT(0)
        }
        WM_APP_EVENT => {
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.drain_events();
            }
            BrowserWindow::sync_bundle_edit_colors(bundle);
            exec_pending_modal(bundle);
            exec_pending_win_cmd(bundle);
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

            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.hover_pt = Some((px, py));
                bw.sync_hover_tooltip();
                if let Some(drag_i) = bw.dragging_tab_idx {
                    if (px - bw.drag_start_x).abs() > 8.0 {
                        bw.is_dragging_tab = true;
                        if let Some(target_i) = bw.tab_rects.iter().position(|r| px >= r.x && px <= r.x + r.w) {
                            if target_i != drag_i && target_i < bw.tabs.len() {
                                let item = bw.tabs.remove(drag_i);
                                bw.tabs.insert(target_i, item);
                                bw.dragging_tab_idx = Some(target_i);
                            }
                        }
                    }
                }
                bw.repaint();
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.hover_pt = None;
                bw.sync_hover_tooltip();
                bw.repaint();
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let dpi = GetDpiForWindow(hwnd).max(96);
            let px = px_to_dip((lparam.0 & 0xFFFF) as i16 as i32, dpi);
            let py = px_to_dip(((lparam.0 >> 16) & 0xFFFF) as i16 as i32, dpi);
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.core.lock.touch_activity(unix_now_secs());
                let hit = bw.hit_at(px, py);
                let is_toggle_menu = matches!(
                    hit,
                    Some(HitAction::ActiveRolePill) | Some(HitAction::OverflowTabs)
                );
                if !is_toggle_menu {
                    bw.tooltip_key = None;
                    bw.popup.hide();
                    bw.menu_ctx = None;
                }
                if let Some(HitAction::TabSelect(i)) = hit {
                    bw.dragging_tab_idx = Some(i);
                    bw.drag_start_x = px;
                    bw.is_dragging_tab = false;
                    bw.handle_action(HitAction::TabSelect(i));
                } else if let Some(act) = hit {
                    bw.handle_action(act);
                }
            }
            BrowserWindow::sync_bundle_edit_colors(bundle);
            exec_pending_modal(bundle);
            exec_pending_win_cmd(bundle);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.dragging_tab_idx = None;
                bw.is_dragging_tab = false;
            }
            LRESULT(0)
        }
        WM_MBUTTONDOWN => {
            let dpi = GetDpiForWindow(hwnd).max(96);
            let px = px_to_dip((lparam.0 & 0xFFFF) as i16 as i32, dpi);
            let py = px_to_dip(((lparam.0 >> 16) & 0xFFFF) as i16 as i32, dpi);
            let close_idx = bundle
                .state
                .try_borrow()
                .ok()
                .filter(|bw| !bw.core.lock.is_locked())
                .and_then(|bw| match bw.hit_at(px, py) {
                    Some(HitAction::TabSelect(i)) => Some(i),
                    _ => None,
                });
            if let Some(i) = close_idx {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.handle_action(HitAction::TabClose(i));
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let dpi = GetDpiForWindow(hwnd).max(96);
            let pt_client = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let px = px_to_dip(pt_client.x, dpi);
            let py = px_to_dip(pt_client.y, dpi);
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                if !bw.core.lock.is_locked() {
                    if let Some(HitAction::TabSelect(i)) = bw.hit_at(px, py) {
                        if let Some(t) = bw.tabs.get(i) {
                            let tid = t.entry.id.clone();
                            let mut pt_scr = pt_client;
                            let _ = ClientToScreen(hwnd, &mut pt_scr);
                            bw.show_tab_context_menu(tid, pt_scr);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as f32;
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                if !bw.core.lock.is_locked() {
                    let dpi = GetDpiForWindow(hwnd).max(96);
                    let mut pt = POINT {
                        x: (lparam.0 & 0xFFFF) as i16 as i32,
                        y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                    };
                    let _ = ScreenToClient(hwnd, &mut pt);
                    let py = px_to_dip(pt.y, dpi);
                    let density = bw.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).ui_density;
                    let (tab_h, _) = shell_metrics(density);
                    if py < tab_h {
                        bw.tab_scroll_x = (bw.tab_scroll_x - delta * 0.4).max(0.0);
                        bw.repaint();
                    }
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u32;
            let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
            let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
            let alt = GetKeyState(VK_MENU.0 as i32) < 0;
            if let Some(act) = crate::webview_host::map_accelerator_key(vk, ctrl, shift, alt) {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.handle_shortcut(act);
                }
                exec_pending_modal(bundle);
                exec_pending_win_cmd(bundle);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.paint();
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), TIMER_SLEEP_TICK);
            {
                let bw = bundle.state.borrow();
                // Audit item 15: graceful exit rewrites the session clean.
                bw.save_session_now(true);
                bw.core.history.flush_dirty();
                bw.core.passwords.clear_memory_cache();
                bw.core
                    .torrents
                    .shutdown_graceful(std::time::Duration::from_millis(450));
                for c in bw.controllers.borrow().values() {
                    c.close();
                }
                bw.controllers.borrow_mut().clear();
                bw.env_cache.clear_all();
                let _ = DeleteObject(bw.edit_brush.get().into());
                let _ = DeleteObject(bw.edit_font.get().into());
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Rc::from_raw(ptr));
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

