use super::*;
use super::env::{map_webview_resource_type, TRANSPARENT_GIF};

pub(super) fn wire_web_resource_requested(
    parent_hwnd: HWND,
    core: &ICoreWebView2,
    env: &ICoreWebView2Environment,
    token: &mut i64,
    tx: &Sender<AppEvent>,
    params: &TabSpawnParams,
    current_top_url: &Rc<RefCell<String>>,
) {
    // Ad Blocker network request interception (`WebResourceRequested`)
    if unsafe { core.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL) }.is_ok() {
        let tx_ab = tx.clone();
        let tid_ab = params.tab_id.clone();
        let core_ab = params.core.clone();
        let env_ab = env.clone();
        let top_url_ab = current_top_url.clone();
        let last_emit = Rc::new(Cell::new(Instant::now()));
        let wr_h = WebResourceRequestedEventHandler::create(Box::new(move |wv, args| unsafe {
            let Some(args) = args else { return Ok(()) };
            if tid_ab == AI_TEXT_CTRL_ID || tid_ab == AI_IMAGE_CTRL_ID {
                return Ok(());
            }
            let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
            if args.ResourceContext(&mut ctx).is_err()
                || ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
            {
                return Ok(());
            }
            let Ok(req) = args.Request() else { return Ok(()) };
            let mut raw_uri = PWSTR::null();
            if req.Uri(&mut raw_uri).is_err() {
                return Ok(());
            }
            let req_url = take_pwstr(raw_uri);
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
                .unwrap_or_else(|| top_url_ab.borrow().clone());

            let (base_id, _) = split_ctrl_key(&tid_ab);
            let ab_prefs = core_ab.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
            let rtype = map_webview_resource_type(ctx);
            let check = core_ab
                .adblock
                .should_block_request(&ab_prefs, base_id, &req_url, &src_url, rtype);
            if check.blocked {
                let resp = if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE {
                    let stream = SHCreateMemStream(Some(&TRANSPARENT_GIF));
                    env_ab.CreateWebResourceResponse(
                        stream.as_ref(),
                        200,
                        w!("OK"),
                        w!("Content-Type: image/gif\r\nCache-Control: no-store"),
                    )
                } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT {
                    let stream = SHCreateMemStream(Some(b"/* blocked */"));
                    env_ab.CreateWebResourceResponse(
                        stream.as_ref(),
                        200,
                        w!("OK"),
                        w!("Content-Type: application/javascript; charset=utf-8\r\nCache-Control: no-store"),
                    )
                } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET {
                    let stream = SHCreateMemStream(Some(b""));
                    env_ab.CreateWebResourceResponse(
                        stream.as_ref(),
                        200,
                        w!("OK"),
                        w!("Content-Type: text/css; charset=utf-8\r\nCache-Control: no-store"),
                    )
                } else {
                    env_ab.CreateWebResourceResponse(
                        None::<&IStream>,
                        204,
                        w!("No Content"),
                        w!("Cache-Control: no-store"),
                    )
                };
                if let Ok(resp) = resp {
                    let _ = args.SetResponse(&resp);
                }
                let cnt = core_ab.adblock.tab_stats(base_id, &src_url, &ab_prefs).blocked_count;
                let now = Instant::now();
                if cnt <= 1 || now.duration_since(last_emit.get()).as_millis() >= 120 {
                    last_emit.set(now);
                    post_event(
                        parent_hwnd,
                        &tx_ab,
                        AppEvent::AdblockStatsChanged {
                            tab_id: base_id.to_string(),
                            blocked_count: cnt,
                        },
                    );
                }
            }
            Ok(())
        }));
        unsafe {
            let _ = core.add_WebResourceRequested(&wr_h, &mut token);
        }
    }
}

pub(super) fn wire_navigation_completed(
    parent_hwnd: HWND,
    core: &ICoreWebView2,
    token: &mut i64,
    tx: &Sender<AppEvent>,
    params: &TabSpawnParams,
) {
    // NavigationCompleted
    let tx_done = tx.clone();
    let tid_done = params.tab_id.clone();
    let core_done = params.core.clone();
    let done_h = NavigationCompletedEventHandler::create(Box::new(move |wv, args| unsafe {
        let mut url = String::new();
        let mut back = BOOL::default();
        let mut fwd = BOOL::default();
        let mut pid = 0_u32;
        let mut is_ok = true;
        let mut cert_warn = false;
        if let Some(args) = args {
            let mut s = BOOL::default();
            let mut ws = COREWEBVIEW2_WEB_ERROR_STATUS::default();
            let _ = args.IsSuccess(&mut s);
            let _ = args.WebErrorStatus(&mut ws);
            is_ok = s.as_bool();
            cert_warn = !is_ok && (1..=5).contains(&ws.0);
        }
        if let Some(wv) = wv {
            let mut raw = PWSTR::null();
            if wv.Source(&mut raw).is_ok() {
                url = take_pwstr(raw);
            }
            let _ = wv.CanGoBack(&mut back);
            let _ = wv.CanGoForward(&mut fwd);
            let _ = wv.BrowserProcessId(&mut pid);
            if is_ok {
                if url.starts_with("file:///") {
                    if let Some(mk) = roletab_core::media_viewer::classify_local_media_url(&url) {
                        let theme_mode = core_done.preferences.lock().unwrap_or_else(|e| e.into_inner()).theme.clone();
                        let is_dark = crate::theme::palette_for(&theme_mode, None).is_dark;
                        let viewer_js = match mk {
                            roletab_core::media_viewer::LocalMediaKind::Image => {
                                Some(roletab_core::media_viewer::build_local_image_viewer_script(is_dark))
                            }
                            roletab_core::media_viewer::LocalMediaKind::Video => {
                                Some(roletab_core::media_viewer::build_local_media_player_script(is_dark, true))
                            }
                            roletab_core::media_viewer::LocalMediaKind::Audio => {
                                Some(roletab_core::media_viewer::build_local_media_player_script(is_dark, false))
                            }
                            roletab_core::media_viewer::LocalMediaKind::Pdf
                            | roletab_core::media_viewer::LocalMediaKind::Html => None,
                        };
                        if let Some(js) = viewer_js {
                            let w_js = windows::core::HSTRING::from(js);
                            let _ = wv.ExecuteScript(&w_js, None);
                        }
                    }
                } else if url.starts_with("http://") || url.starts_with("https://") {
                    let ab_prefs = core_done.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
                    if ab_prefs.enabled {
                        let host = roletab_core::adblock::extract_http_host(&url).unwrap_or_default();
                        let local_bypass = roletab_core::adblock::is_local_bypass_host(&host);
                        let site_wl = !host.is_empty()
                            && roletab_core::adblock::is_whitelisted(&host, &ab_prefs.whitelist);
                        if !local_bypass && !site_wl {
                            let css_opt = core_done.adblock.cosmetic_css_for_url(&ab_prefs, &url);
                            if css_opt.is_some() || ab_prefs.cosmetic_enabled {
                                let js = AdblockManager::build_cosmetic_inject_script(
                                    css_opt.as_deref().unwrap_or(""),
                                );
                                let w_js = windows::core::HSTRING::from(js);
                                let _ = wv.ExecuteScript(&w_js, None);
                            }
                        }
                    }
                    let (base_id, _) = split_ctrl_key(&tid_done);
                    let final_cnt = core_done.adblock.tab_stats(base_id, &url, &ab_prefs).blocked_count;
                    post_event(
                        parent_hwnd,
                        &tx_done,
                        AppEvent::AdblockStatsChanged {
                            tab_id: base_id.to_string(),
                            blocked_count: final_cnt,
                        },
                    );
                }
            }
        }
        post_event(
            parent_hwnd,
            &tx_done,
            AppEvent::NavCompleted {
                tab_id: tid_done.clone(),
                url,
                can_back: back.as_bool(),
                can_fwd: fwd.as_bool(),
                pid,
                success: is_ok,
                cert_warning: cert_warn,
            },
        );
        Ok(())
    }));
    unsafe {
        let _ = core.add_NavigationCompleted(&done_h, &mut token);
    }
}
