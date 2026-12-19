use super::*;

pub(super) unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass_id: usize,
    ref_data: usize,
) -> LRESULT {
    let parent = HWND(ref_data as *mut _);
    let ptr = GetWindowLongPtrW(parent, GWLP_USERDATA) as *const WindowBundle;
    if !ptr.is_null() {
        let bundle = &*ptr;
        match (subclass_id, msg) {
            (1, WM_LBUTTONDOWN) => {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    if bw.menu_ctx.is_some() {
                        bw.popup.hide();
                        bw.menu_ctx = None;
                    }
                }
                if GetFocus() != hwnd {
                    let _ = SetFocus(Some(hwnd));
                    SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(isize::MAX)));
                    if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                        if get_edit_text(hwnd).trim().is_empty() {
                            bw.typed_query.clear();
                            bw.refresh_suggestions();
                        }
                    }
                    return LRESULT(0);
                }
            }
            (1, WM_SETFOCUS) => {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    if bw.menu_ctx.is_some() {
                        bw.popup.hide();
                        bw.menu_ctx = None;
                    }
                }
            }
            (1, WM_KILLFOCUS) => {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.url_dirty = false;
                    bw.popup.hide();
                    bw.repaint();
                }
            }
            (1 | 2, WM_KEYDOWN) if wparam.0 == 0x7A => {
                let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
                let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                if !ctrl && !shift {
                    if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                        bw.handle_shortcut("toggle_fullscreen");
                    }
                    return LRESULT(0);
                }
            }
            (1, WM_KEYDOWN) => {
                let vk = wparam.0 as u32;
                let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                if vk == 0x0D {
                    if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                        let picked_bm = if bw.popup.is_visible() && bw.suggest_sel >= 0 {
                            bw.suggestions.get(bw.suggest_sel as usize).cloned()
                        } else {
                            None
                        };
                        if let Some(s) = picked_bm {
                            if s.kind == "bookmark" {
                                bw.open_bookmark_url_with_binding(
                                    &s.url,
                                    s.target_profile_id.as_deref(),
                                    false,
                                );
                            } else {
                                bw.navigate_active(&s.url);
                            }
                        } else {
                            let target = get_edit_text(hwnd);
                            bw.navigate_active(&target);
                        }
                    }
                    return LRESULT(0);
                } else if vk == 0x1B {
                    if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                        if bw.popup.is_visible() {
                            bw.popup.hide();
                            bw.suppress_edit = true;
                            let w = HSTRING::from(bw.typed_query.as_str());
                            let _ = SetWindowTextW(hwnd, &w);
                            bw.suppress_edit = false;
                        } else {
                            bw.url_dirty = false;
                            bw.sync_url_edit();
                            bw.repaint();
                            let ctrl = bw
                                .active_tab_id
                                .as_ref()
                                .and_then(|id| bw.controllers.borrow().get(id).cloned());
                            drop(bw);
                            if let Some(c) = ctrl {
                                c.focus();
                            }
                        }
                    }
                    return LRESULT(0);
                } else if vk == 0x28 || vk == 0x26 {
                    if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                        if bw.popup.is_visible() && !bw.suggestions.is_empty() {
                            let n = bw.suggestions.len() as i32;
                            bw.suggest_sel = if vk == 0x28 {
                                if bw.suggest_sel + 1 >= n { -1 } else { bw.suggest_sel + 1 }
                            } else if bw.suggest_sel < 0 {
                                n - 1
                            } else {
                                bw.suggest_sel - 1
                            };
                            let preview = if bw.suggest_sel >= 0 {
                                bw.suggestions[bw.suggest_sel as usize].url.clone()
                            } else {
                                bw.typed_query.clone()
                            };
                            bw.suppress_edit = true;
                            let w = HSTRING::from(preview.as_str());
                            let _ = SetWindowTextW(hwnd, &w);
                            SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(preview.len())), Some(LPARAM(preview.len() as isize)));
                            bw.suppress_edit = false;
                            let dpi = GetDpiForWindow(parent).max(96);
                            let mut pt = POINT {
                                x: dip_to_px(bw.omnibox_rect.x, dpi),
                                y: dip_to_px(bw.omnibox_rect.y + bw.omnibox_rect.h + 2.0, dpi),
                            };
                            let _ = ClientToScreen(parent, &mut pt);
                            bw.popup.show_suggestions(
                                pt.x,
                                pt.y,
                                bw.omnibox_rect.w,
                                bw.suggestions.clone(),
                                bw.suggest_sel,
                            );
                            return LRESULT(0);
                        }
                    }
                } else if vk == 0x2E && shift {
                    if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                        if bw.popup.is_visible() && bw.suggest_sel >= 0 {
                            if let Some(item) = bw.suggestions.get(bw.suggest_sel as usize).cloned() {
                                if item.kind == "history" {
                                    if let Some(t) = bw.active_tab() {
                                        bw.core.history.delete(&t.entry.profile_id, &item.url, unix_now_ms());
                                        bw.refresh_suggestions();
                                    }
                                }
                            }
                            return LRESULT(0);
                        }
                    }
                }
            }
            (2, WM_KEYDOWN) if wparam.0 == 0x0D => {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.handle_action(HitAction::FindNext);
                }
                return LRESULT(0);
            }
            (2, WM_KEYDOWN) if wparam.0 == 0x1B => {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.handle_action(HitAction::FindClose);
                }
                return LRESULT(0);
            }
            (3, WM_KEYDOWN) if wparam.0 == 0x0D => {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.try_unlock_browser();
                }
                return LRESULT(0);
            }
            (1..=3, WM_CHAR) if matches!(wparam.0, 0x09 | 0x0D | 0x1B) => {
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}
