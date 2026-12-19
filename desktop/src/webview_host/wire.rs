use super::*;
use super::helpers::classify_crash;
use super::wire_adblock::{wire_navigation_completed, wire_web_resource_requested};
use super::wire_bridge::wire_web_message;
use super::wire_downloads::wire_download_starting;
use super::wire_popup::{wire_context_menu, wire_new_window};

#[implement(ICoreWebView2GetFaviconCompletedHandler)]
struct FaviconBytesHandler {
    tab_id: String,
    uri: Option<String>,
    hwnd: HWND,
    tx: Sender<AppEvent>,
}

impl webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2GetFaviconCompletedHandler_Impl
    for FaviconBytesHandler_Impl
{
    fn Invoke(
        &self,
        error_code: windows::core::HRESULT,
        favicon_stream: windows::core::Ref<'_, IStream>,
    ) -> windows::core::Result<()> {
        if error_code.is_err() {
            return Ok(());
        }
        let Some(stream) = favicon_stream.as_ref() else {
            return Ok(());
        };
        let mut bytes = Vec::new();
        unsafe {
            let mut stat = STATSTG::default();
            if stream.Stat(&mut stat, STATFLAG_NONAME).is_ok() {
                let len = (stat.cbSize as usize).min(512 * 1024);
                bytes.resize(len, 0);
                let mut read = 0_u32;
                let _ = stream.Read(bytes.as_mut_ptr() as *mut _, len as u32, Some(&mut read)).ok();
                bytes.truncate(read as usize);
            }
        }
        if !bytes.is_empty() {
            post_event(
                self.hwnd,
                &self.tx,
                AppEvent::FaviconBytes {
                    tab_id: self.tab_id.clone(),
                    uri: self.uri.clone(),
                    png: bytes,
                },
            );
        }
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn wire_events(
    parent_hwnd: HWND,
    controller: &ICoreWebView2Controller,
    core: &ICoreWebView2,
    env: &ICoreWebView2Environment,
    env_cache: &Rc<EnvCache>,
    tx: &Sender<AppEvent>,
    profiles_provider: Rc<dyn Fn() -> Vec<(String, String, bool)>>,
    params: &TabSpawnParams,
    geo_override_active: Rc<Cell<bool>>,
    dev_hooks_installed: Rc<Cell<bool>>,
    dual_view_active: Rc<Cell<bool>>,
    user_nav_expected: Rc<RefCell<HashSet<String>>>,
    site_permissions: Arc<Mutex<roletab_core::site_permissions::SitePermissionsStore>>,
) {
    let mut token: i64 = 0;
    let current_top_url = Rc::new(RefCell::new(params.initial_url.clone()));
    // Accelerator keys
    let tx_key = tx.clone();
    let key_handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| unsafe {
        let Some(args) = args else { return Ok(()) };
        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
        args.KeyEventKind(&mut kind)?;
        if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
            && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
        {
            return Ok(());
        }
        let mut vk = 0_u32;
        args.VirtualKey(&mut vk)?;
        let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
        let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
        let alt = GetKeyState(VK_MENU.0 as i32) < 0;
        if let Some(action) = map_accelerator_key(vk, ctrl, shift, alt) {
            let _ = args.SetHandled(true);
            post_event(
                parent_hwnd,
                &tx_key,
                AppEvent::Accelerator {
                    action: action.to_string(),
                },
            );
        }
        Ok(())
    }));
    unsafe {
        let _ = controller.add_AcceleratorKeyPressed(&key_handler, &mut token);
    }
    // Dismiss floating menus when user clicks inside WebView2 content
    let tx_focus = tx.clone();
    let focus_h = FocusChangedEventHandler::create(Box::new(move |_, _| {
        post_event(parent_hwnd, &tx_focus, AppEvent::PopupDismissed);
        Ok(())
    }));
    unsafe {
        let _ = controller.add_GotFocus(&focus_h, &mut token);
    }

    // NavigationStarting
    let tx_start = tx.clone();
    let tid_start = params.tab_id.clone();
    let pname_start = params.profile_name.clone();
    let dp_nav = params.download_prefs_provider.clone();
    let core_nav = params.core.clone();
    let top_url_nav = current_top_url.clone();
    let user_nav_start = user_nav_expected.clone();
    let start_h = NavigationStartingEventHandler::create(Box::new(move |_, args| unsafe {
        if let Some(args) = args {
            let mut raw_uri = PWSTR::null();
            if args.Uri(&mut raw_uri).is_ok() {
                let uri = take_pwstr(raw_uri);
                if dp_nav(&pname_start).torrent_enabled
                    && roletab_core::torrent::is_magnet_uri(&uri)
                {
                    let _ = args.SetCancel(true);
                    post_event(
                        parent_hwnd,
                        &tx_start,
                        AppEvent::TorrentMagnetRequested {
                            tab_id: tid_start.clone(),
                            uri,
                        },
                    );
                    return Ok(());
                }
                // Scheme policy (audit item 8): web pages may only navigate
                // the top frame to http/https/about/blob. `file:` requires a
                // user gesture or a Browserin-UI-initiated navigation (recorded
                // in `TabWebView::navigate`); data:/javascript:/... are always
                // cancelled; other external schemes need user confirmation.
                let mut is_user_init = BOOL::default();
                let _ = args.IsUserInitiated(&mut is_user_init);
                let is_expected = user_nav_start.borrow_mut().remove(&uri);
                match roletab_core::navigation_policy::decide_top_frame_navigation(
                    &uri,
                    is_user_init.as_bool(),
                    is_expected,
                ) {
                    roletab_core::navigation_policy::TopFrameDecision::Allow => {}
                    roletab_core::navigation_policy::TopFrameDecision::Cancel => {
                        let _ = args.SetCancel(true);
                        return Ok(());
                    }
                    roletab_core::navigation_policy::TopFrameDecision::ExternalPrompt => {
                        let _ = args.SetCancel(true);
                        post_event(
                            parent_hwnd,
                            &tx_start,
                            AppEvent::ExternalSchemeRequested { url: uri },
                        );
                        return Ok(());
                    }
                }
                *top_url_nav.borrow_mut() = uri.clone();
                let mut is_redir = BOOL::default();
                let _ = args.IsRedirected(&mut is_redir);
                let (base_id, pane_role) = split_ctrl_key(&tid_start);
                if pane_role == PaneRole::Desktop && !is_redir.as_bool() {
                    let ab = core_nav.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
                    core_nav.adblock.set_tab_context(base_id, &uri, &ab);
                    post_event(
                        parent_hwnd,
                        &tx_start,
                        AppEvent::AdblockStatsChanged {
                            tab_id: base_id.to_string(),
                            blocked_count: 0,
                        },
                    );
                }
            }
        }
        post_event(parent_hwnd, &tx_start, AppEvent::NavStarting { tab_id: tid_start.clone() });
        Ok(())
    }));
    unsafe {
        let _ = core.add_NavigationStarting(&start_h, &mut token);
    }
    wire_web_resource_requested(parent_hwnd, core, env, &mut token, tx, params, &current_top_url);

    // SourceChanged (captures both standard navigations AND SPA pushState URL changes)
    let tx_src = tx.clone();
    let tid_src = params.tab_id.clone();
    let src_h = SourceChangedEventHandler::create(Box::new(move |wv, _| unsafe {
        if let Some(wv) = wv {
            let mut raw = PWSTR::null();
            let mut back = BOOL::default();
            let mut fwd = BOOL::default();
            let _ = wv.CanGoBack(&mut back);
            let _ = wv.CanGoForward(&mut fwd);
            if wv.Source(&mut raw).is_ok() {
                post_event(
                    parent_hwnd,
                    &tx_src,
                    AppEvent::SourceChanged {
                        tab_id: tid_src.clone(),
                        url: take_pwstr(raw),
                        can_back: back.as_bool(),
                        can_fwd: fwd.as_bool(),
                    },
                );
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = core.add_SourceChanged(&src_h, &mut token);
    }

    // HistoryChanged
    let tx_hist = tx.clone();
    let tid_hist = params.tab_id.clone();
    let hist_h = HistoryChangedEventHandler::create(Box::new(move |wv, _| unsafe {
        if let Some(wv) = wv {
            let mut back = BOOL::default();
            let mut fwd = BOOL::default();
            let _ = wv.CanGoBack(&mut back);
            let _ = wv.CanGoForward(&mut fwd);
            post_event(
                parent_hwnd,
                &tx_hist,
                AppEvent::HistoryChanged {
                    tab_id: tid_hist.clone(),
                    can_back: back.as_bool(),
                    can_fwd: fwd.as_bool(),
                },
            );
        }
        Ok(())
    }));
    unsafe {
        let _ = core.add_HistoryChanged(&hist_h, &mut token);
    }

    // ContainsFullScreenElementChanged (HTML5 video/DOM fullscreen)
    let tx_fs = tx.clone();
    let tid_fs = params.tab_id.clone();
    let fs_h = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |wv, _| unsafe {
        if let Some(wv) = wv {
            let mut is_fs = BOOL::default();
            if wv.ContainsFullScreenElement(&mut is_fs).is_ok() {
                post_event(
                    parent_hwnd,
                    &tx_fs,
                    AppEvent::FullScreenChanged {
                        ctrl_key: tid_fs.clone(),
                        is_fullscreen: is_fs.as_bool(),
                    },
                );
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = core.add_ContainsFullScreenElementChanged(&fs_h, &mut token);
    }
    wire_navigation_completed(parent_hwnd, core, &mut token, tx, params);

    // DocumentTitleChanged
    let tx_title = tx.clone();
    let tid_title = params.tab_id.clone();
    let title_h = DocumentTitleChangedEventHandler::create(Box::new(move |wv, _| unsafe {
        if let Some(wv) = wv {
            let mut raw = PWSTR::null();
            if wv.DocumentTitle(&mut raw).is_ok() {
                post_event(
                    parent_hwnd,
                    &tx_title,
                    AppEvent::TitleChanged {
                        tab_id: tid_title.clone(),
                        title: take_pwstr(raw),
                    },
                );
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = core.add_DocumentTitleChanged(&title_h, &mut token);
    }

    // ProcessFailed
    let tx_crash = tx.clone();
    let tid_crash = params.tab_id.clone();
    let crash_h = ProcessFailedEventHandler::create(Box::new(move |_, args| unsafe {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        if let Some(args) = args {
            let _ = args.ProcessFailedKind(&mut kind);
        }
        post_event(
            parent_hwnd,
            &tx_crash,
            AppEvent::ProcessFailed {
                tab_id: tid_crash.clone(),
                kind: classify_crash(kind.0),
            },
        );
        Ok(())
    }));
    unsafe {
        let _ = core.add_ProcessFailed(&crash_h, &mut token);
    }

    // Site permissions (audit item 9): prompt per request, remember the
    // choice per origin per profile. Allow-once is never persisted, and a
    // geolocation grant caused by the Mobile Sim GPS spoof is allowed
    // without being recorded as the origin's real permission.
    let geo_flag_perm = geo_override_active;
    let site_perm_store = site_permissions;
    let top_url_perm = current_top_url.clone();
    let perm_h = PermissionRequestedEventHandler::create(Box::new(move |_, args| unsafe {
        if let Some(args) = args {
            let mut pkind = COREWEBVIEW2_PERMISSION_KIND::default();
            if args.PermissionKind(&mut pkind).is_err() {
                let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                return Ok(());
            }
            let kind_key = if pkind == COREWEBVIEW2_PERMISSION_KIND_CAMERA {
                "camera"
            } else if pkind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE {
                "microphone"
            } else if pkind == COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION {
                "geolocation"
            } else if pkind == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS {
                "notifications"
            } else {
                let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                return Ok(());
            };
            if pkind == COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION && geo_flag_perm.get() {
                let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW);
                return Ok(());
            }
            let mut req_uri = String::new();
            if let Ok(args2) = args.cast::<ICoreWebView2PermissionRequestedEventArgs2>() {
                let mut raw_uri = PWSTR::null();
                if args2.Uri(&mut raw_uri).is_ok() {
                    req_uri = take_pwstr(raw_uri);
                }
            }
            if req_uri.trim().is_empty() {
                req_uri = top_url_perm.borrow().clone();
            }
            let origin = match roletab_core::passwords::normalize_password_origin(&req_uri) {
                Some(o) => o,
                None => {
                    let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                    return Ok(());
                }
            };
            let stored = site_perm_store.lock().unwrap_or_else(|e| e.into_inner()).decision(&origin, kind_key);
            match stored {
                Some(roletab_core::site_permissions::SitePermissionState::Allow) => {
                    let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW);
                    return Ok(());
                }
                Some(roletab_core::site_permissions::SitePermissionState::Block) => {
                    let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                    return Ok(());
                }
                None => {}
            }
            let label = roletab_core::site_permissions::site_permission_kind_label(kind_key);
            let body = windows::core::HSTRING::from(format!(
                "Situs {origin} meminta izin {label}.\n\nYa = selalu izinkan\nTidak = blokir situs ini\nBatal = izinkan sekali ini saja"
            ));
            let res = MessageBoxW(
                Some(parent_hwnd),
                &body,
                w!("Browserin - Izin Situs"),
                MB_YESNOCANCEL | MB_ICONQUESTION,
            );
            if res == IDYES {
                if let Err(e) = site_perm_store.lock().unwrap_or_else(|e| e.into_inner()).record(
                    &origin,
                    kind_key,
                    roletab_core::site_permissions::SitePermissionState::Allow,
                ) {
                    eprintln!("ERROR menyimpan izin situs: {e}");
                }
                let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW);
            } else if res == IDNO {
                if let Err(e) = site_perm_store.lock().unwrap_or_else(|e| e.into_inner()).record(
                    &origin,
                    kind_key,
                    roletab_core::site_permissions::SitePermissionState::Block,
                ) {
                    eprintln!("ERROR menyimpan izin situs: {e}");
                }
                let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
            } else {
                let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW);
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = core.add_PermissionRequested(&perm_h, &mut token);
    }

    // Audio indicator
    if let Ok(wv8) = core.cast::<ICoreWebView2_8>() {
        let tx_a = tx.clone();
        let tid_a = params.tab_id.clone();
        let audio_h = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |wv, _| unsafe {
            if let Some(wv) = wv {
                if let Ok(i8) = wv.cast::<ICoreWebView2_8>() {
                    let mut p = BOOL::default();
                    if i8.IsDocumentPlayingAudio(&mut p).is_ok() {
                        post_event(
                            parent_hwnd,
                            &tx_a,
                            AppEvent::AudioChanged {
                                tab_id: tid_a.clone(),
                                playing: p.as_bool(),
                            },
                        );
                    }
                }
            }
            Ok(())
        }));
        unsafe {
            let _ = wv8.add_IsDocumentPlayingAudioChanged(&audio_h, &mut token);
        }
    }

    // FaviconChanged -> GetFavicon PNG bytes
    if let Ok(wv15) = core.cast::<ICoreWebView2_15>() {
        let tx_fav = tx.clone();
        let tid_fav = params.tab_id.clone();
        let fav_h = FaviconChangedEventHandler::create(Box::new(move |wv, _| unsafe {
            if let Some(wv) = wv {
                if let Ok(i15) = wv.cast::<ICoreWebView2_15>() {
                    let mut raw = PWSTR::null();
                    let uri = if i15.FaviconUri(&mut raw).is_ok() {
                        let u = take_pwstr(raw);
                        if u.trim().is_empty() { None } else { Some(u) }
                    } else {
                        None
                    };
                    let cb: ICoreWebView2GetFaviconCompletedHandler = FaviconBytesHandler {
                        tab_id: tid_fav.clone(),
                        uri: uri.clone(),
                        hwnd: parent_hwnd,
                        tx: tx_fav.clone(),
                    }
                    .into();
                    let _ = i15.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &cb);
                }
            }
            Ok(())
        }));
        unsafe {
            let _ = wv15.add_FaviconChanged(&fav_h, &mut token);
        }
    }
    wire_download_starting(parent_hwnd, core, &mut token, tx, params, env_cache);
    wire_new_window(parent_hwnd, core, env, &mut token, tx, params, &current_top_url);
    wire_context_menu(parent_hwnd, core, &mut token, tx, profiles_provider);
    wire_web_message(parent_hwnd, core, &mut token, tx, params, &current_top_url, dev_hooks_installed, dual_view_active);

    let _ = (E_FAIL, HWND_TOP, SetWindowPos, SWP_NOACTIVATE, SWP_SHOWWINDOW);
}
