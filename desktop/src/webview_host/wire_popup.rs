use super::*;
use super::create::create_controller_with_options;
use super::popup::{ensure_webpopup_class, WebPopupState};

pub(super) fn wire_new_window(
    parent_hwnd: HWND,
    core: &ICoreWebView2,
    env: &ICoreWebView2Environment,
    token: &mut i64,
    tx: &Sender<AppEvent>,
    params: &TabSpawnParams,
    current_top_url: &Rc<RefCell<String>>,
) {
    // NewWindowRequested (OAuth popup vs target="_blank" tab, gated by Ad Blocker)
    let tx_nw = tx.clone();
    let tid_nw = params.tab_id.clone();
    let pname_nw = params.profile_name.clone();
    let env_nw = env.clone();
    let core_nw = params.core.clone();
    let dp_nw = params.download_prefs_provider.clone();
    let in_private_nw = params.is_ephemeral;
    let top_url_nw = current_top_url.clone();
    let nw_h = NewWindowRequestedEventHandler::create(Box::new(move |wv, args| unsafe {
        let Some(args) = args else { return Ok(()) };
        let mut raw_uri = PWSTR::null();
        let uri = if args.Uri(&mut raw_uri).is_ok() {
            take_pwstr(raw_uri)
        } else {
            String::new()
        };

        let mut is_user_init = BOOL::default();
        let _ = args.IsUserInitiated(&mut is_user_init);

        let mut is_popup = false;
        let mut width = 540_u32;
        let mut height = 680_u32;
        if let Ok(feat) = args.WindowFeatures() {
            let mut has_sz = BOOL::default();
            let mut has_pos = BOOL::default();
            let _ = feat.HasSize(&mut has_sz);
            let _ = feat.HasPosition(&mut has_pos);
            is_popup = has_sz.as_bool() || has_pos.as_bool();
            if has_sz.as_bool() {
                let _ = feat.Width(&mut width);
                let _ = feat.Height(&mut height);
            }
        }

        let src_url = wv
            .and_then(|w| {
                let mut raw_src = PWSTR::null();
                if w.Source(&mut raw_src).is_ok() {
                    Some(take_pwstr(raw_src))
                } else {
                    None
                }
            })
            .filter(|s| !s.is_empty() && s != "about:blank")
            .unwrap_or_else(|| top_url_nw.borrow().clone());
        let (base_id, _) = split_ctrl_key(&tid_nw);
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let ab_prefs = core_nw.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
        if core_nw
            .adblock
            .should_block_popup(
                &ab_prefs,
                base_id,
                &uri,
                &src_url,
                is_user_init.as_bool(),
                is_popup,
                now_ms,
            )
            .blocked
        {
            let _ = args.SetHandled(true);
            let cnt = core_nw.adblock.tab_stats(base_id, &src_url, &ab_prefs).blocked_count;
            post_event(
                parent_hwnd,
                &tx_nw,
                AppEvent::AdblockStatsChanged {
                    tab_id: base_id.to_string(),
                    blocked_count: cnt,
                },
            );
            return Ok(());
        }

        // Scheme policy (audit item 8) also applies to new windows/popups:
        // magnet links keep their existing torrent hand-off, `file:` opened
        // from page content is always dropped (a window.open is never a
        // Browserin UI navigation), dangerous schemes are dropped, and
        // other external schemes need user confirmation before hand-off.
        if dp_nw(&pname_nw).torrent_enabled && roletab_core::torrent::is_magnet_uri(&uri) {
            let _ = args.SetHandled(true);
            post_event(
                parent_hwnd,
                &tx_nw,
                AppEvent::TorrentMagnetRequested {
                    tab_id: tid_nw.clone(),
                    uri,
                },
            );
            return Ok(());
        }
        match roletab_core::navigation_policy::decide_top_frame_navigation(&uri, false, false) {
            roletab_core::navigation_policy::TopFrameDecision::Allow => {}
            roletab_core::navigation_policy::TopFrameDecision::Cancel => {
                let _ = args.SetHandled(true);
                return Ok(());
            }
            roletab_core::navigation_policy::TopFrameDecision::ExternalPrompt => {
                let _ = args.SetHandled(true);
                post_event(
                    parent_hwnd,
                    &tx_nw,
                    AppEvent::ExternalSchemeRequested { url: uri },
                );
                return Ok(());
            }
        }

        if is_popup {
            let Ok(def) = args.GetDeferral() else {
                return Ok(());
            };
            ensure_webpopup_class();
            let hinst: windows::Win32::Foundation::HINSTANCE =
                GetModuleHandleW(None).unwrap_or_default().into();
            let title = windows::core::HSTRING::from(format!("Browserin - {pname_nw}"));
            let popup_hwnd = CreateWindowExW(
                Default::default(),
                w!("BrowserinWebPopupClass"),
                &title,
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                160,
                100,
                width.clamp(380, 1280) as i32,
                height.clamp(420, 920) as i32,
                Some(parent_hwnd),
                None,
                Some(hinst),
                None,
            )
            .unwrap_or_default();
            if popup_hwnd.is_invalid() {
                let _ = def.Complete();
                return Ok(());
            }
            let state_ptr = Box::into_raw(Box::new(WebPopupState {
                ctrl: RefCell::new(None),
            }));
            SetWindowLongPtrW(popup_hwnd, GWLP_USERDATA, state_ptr as isize);
            let _ = ShowWindow(popup_hwnd, SW_SHOW);
            let args_c = args.clone();
            let def_c = def.clone();
            let ch = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, c_opt| {
                if hr.is_ok() {
                    if let Some(ctrl) = c_opt {
                        if !IsWindow(Some(popup_hwnd)).as_bool() {
                            let _ = ctrl.Close();
                            let _ = def_c.Complete();
                            return Ok(());
                        }
                        let mut cr = RECT::default();
                        let _ = GetClientRect(popup_hwnd, &mut cr);
                        let _ = ctrl.SetBounds(cr);
                        let _ = ctrl.SetIsVisible(true);
                        if let Ok(core_p) = ctrl.CoreWebView2() {
                            let _ = args_c.SetNewWindow(&core_p);
                            let _ = args_c.SetHandled(true);
                            let mut wt = 0_i64;
                            let close_h = webview2_com::WindowCloseRequestedEventHandler::create(Box::new(
                                move |_, _| {
                                    let _ = PostMessageW(Some(popup_hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                                    Ok(())
                                },
                            ));
                            let _ = core_p.add_WindowCloseRequested(&close_h, &mut wt);
                        }
                        let ptr = GetWindowLongPtrW(popup_hwnd, GWLP_USERDATA) as *const WebPopupState;
                        if !ptr.is_null() {
                            *(*ptr).ctrl.borrow_mut() = Some(ctrl);
                        }
                    }
                }
                let _ = def_c.Complete();
                Ok(())
            }));
            if create_controller_with_options(&env_nw, popup_hwnd, &ch, in_private_nw).is_err() {
                let _ = DestroyWindow(popup_hwnd);
                let _ = def.Complete();
            }
            return Ok(());
        }

        let _ = args.SetHandled(true);
        post_event(
            parent_hwnd,
            &tx_nw,
            AppEvent::NewTabRequested {
                source_tab_id: tid_nw.clone(),
                url: uri,
            },
        );
        Ok(())
    }));
    unsafe {
        let _ = core.add_NewWindowRequested(&nw_h, &mut token);
    }
}

pub(super) fn wire_context_menu(
    parent_hwnd: HWND,
    core: &ICoreWebView2,
    token: &mut i64,
    tx: &Sender<AppEvent>,
    profiles_provider: Rc<dyn Fn() -> Vec<(String, String, bool)>>,
) {
    // Right-click link -> "Buka Link di Profil"
    if let Ok(wv11) = core.cast::<ICoreWebView2_11>() {
        let tx_ctx = tx.clone();
        let ctx_h = ContextMenuRequestedEventHandler::create(Box::new(move |wv, args| unsafe {
            let (Some(wv), Some(args)) = (wv, args) else {
                return Ok(());
            };
            let Ok(target) = args.ContextMenuTarget() else {
                return Ok(());
            };
            let mut has_link = BOOL::default();
            let _ = target.HasLinkUri(&mut has_link);
            if !has_link.as_bool() {
                return Ok(());
            }
            let mut raw_link = PWSTR::null();
            if target.LinkUri(&mut raw_link).is_err() {
                return Ok(());
            }
            let link_url = take_pwstr(raw_link);
            if link_url.trim().is_empty() {
                return Ok(());
            }
            let Ok(wv2) = wv.cast::<ICoreWebView2_2>() else { return Ok(()) };
            let Ok(env) = wv2.Environment() else { return Ok(()) };
            let Ok(env9) = env.cast::<ICoreWebView2Environment9>() else { return Ok(()) };
            let Ok(items) = args.MenuItems() else { return Ok(()) };
            let Ok(submenu) = env9.CreateContextMenuItem(
                w!("Buka Link di Profil"),
                None,
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU,
            ) else {
                return Ok(());
            };
            let Ok(children) = submenu.Children() else { return Ok(()) };

            let mut list = profiles_provider();
            list.push(("ephemeral".to_string(), "Ephemeral".to_string(), true));

            for (idx, (pid, label, is_eph)) in list.into_iter().enumerate() {
                let mut wide: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
                if let Ok(item) = env9.CreateContextMenuItem(
                    PCWSTR(wide.as_mut_ptr()),
                    None,
                    COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                ) {
                    let tx_s = tx_ctx.clone();
                    let u = link_url.clone();
                    let sel_h = CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                        post_event(
                            parent_hwnd,
                            &tx_s,
                            AppEvent::OpenLinkInProfile {
                                profile_id: pid.clone(),
                                is_ephemeral: is_eph,
                                url: u.clone(),
                            },
                        );
                        Ok(())
                    }));
                    let mut tok = 0_i64;
                    let _ = item.add_CustomItemSelected(&sel_h, &mut tok);
                    let _ = children.InsertValueAtIndex(idx as u32, &item);
                }
            }
            if let Ok(sep) = env9.CreateContextMenuItem(
                w!(""),
                None,
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
            ) {
                let _ = items.InsertValueAtIndex(0, &submenu);
                let _ = items.InsertValueAtIndex(1, &sep);
            }
            Ok(())
        }));
        unsafe {
            let _ = wv11.add_ContextMenuRequested(&ctx_h, &mut token);
        }
    }
}
