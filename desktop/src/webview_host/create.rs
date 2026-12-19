use super::*;
use super::wire::wire_events;

pub(crate) fn create_tab_webview(
    parent_hwnd: HWND,
    tx: Sender<AppEvent>,
    env_cache: Rc<EnvCache>,
    controllers: Rc<RefCell<HashMap<String, TabWebView>>>,
    profiles_provider: Rc<dyn Fn() -> Vec<(String, String, bool)>>,
    params: TabSpawnParams,
) {
    let key = format!("{}|{}", params.data_dir, params.proxy_url.as_deref().unwrap_or(""));
    let cached_env = env_cache.envs.borrow().get(&key).cloned();
    if let Some(env) = cached_env {
        create_controller_with_env(
            parent_hwnd,
            tx,
            env_cache,
            env,
            controllers,
            profiles_provider,
            params,
        );
        return;
    }

    let data_w = windows::core::HSTRING::from(params.data_dir.as_str());
    let opts: Option<ICoreWebView2EnvironmentOptions> = params.proxy_url.as_ref().map(|proxy| {
        let o = CoreWebView2EnvironmentOptions::default();
        unsafe {
            o.set_additional_browser_arguments(format!("--proxy-server={proxy}"));
        }
        o.into()
    });

    let env_cache_c = env_cache.clone();
    let tx_err = tx.clone();
    let tab_id_err = params.tab_id.clone();
    let tx_cb_err = tx_err.clone();
    let tab_cb_err = tab_id_err.clone();

    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env_opt| {
        if hr.is_err() || env_opt.is_none() {
            post_event(
                parent_hwnd,
                &tx_cb_err,
                AppEvent::WebViewInitFailed {
                    tab_id: tab_cb_err.clone(),
                    error: format!("Gagal membuat environment WebView2: {hr:?}"),
                },
            );
            return Ok(());
        }
        let env = env_opt.unwrap();
        let data_dir_exit = params.data_dir.clone();
        unsafe {
            if let Ok(env5) = env.cast::<ICoreWebView2Environment5>() {
                if !env_cache_c.closing_envs.borrow().contains_key(&data_dir_exit) {
                    let tx_exit = tx.clone();
                    let dd = data_dir_exit.clone();
                    let exit_h = BrowserProcessExitedEventHandler::create(Box::new(move |_, _| {
                        post_event(
                            parent_hwnd,
                            &tx_exit,
                            AppEvent::EnvProcessExited {
                                data_dir: dd.clone(),
                            },
                        );
                        Ok(())
                    }));
                    let mut token = 0_i64;
                    if env5.add_BrowserProcessExited(&exit_h, &mut token).is_ok() {
                        env_cache_c
                            .closing_envs
                            .borrow_mut()
                            .insert(data_dir_exit.clone(), (env.clone(), token));
                        env_cache_c.live_dirs.borrow_mut().insert(data_dir_exit);
                    }
                }
            }
        }
        env_cache_c.envs.borrow_mut().insert(key.clone(), env.clone());
        create_controller_with_env(
            parent_hwnd,
            tx.clone(),
            env_cache_c.clone(),
            env,
            controllers.clone(),
            profiles_provider.clone(),
            params.clone(),
        );
        Ok(())
    }));

    unsafe {
        if let Err(e) = CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &data_w,
            opts.as_ref(),
            &handler,
        ) {
            post_event(
                parent_hwnd,
                &tx_err,
                AppEvent::WebViewInitFailed {
                    tab_id: tab_id_err,
                    error: e.to_string(),
                },
            );
        }
    }
}

/// Creates a WebView2 controller, honouring ephemeral in-private mode.
///
/// In-private mode is a *controller* option (`SetIsInPrivateModeEnabled`
/// via `ICoreWebView2Environment10::CreateCoreWebView2ControllerOptions`),
/// not an environment option. When in-private is requested but the
/// environment10 cast fails we fail closed instead of silently falling
/// back to a persistent controller that would write session data to disk.
pub(super) fn create_controller_with_options(
    env: &ICoreWebView2Environment,
    hwnd: HWND,
    handler: &ICoreWebView2CreateCoreWebView2ControllerCompletedHandler,
    in_private: bool,
) -> windows::core::Result<()> {
    unsafe {
        match env.cast::<ICoreWebView2Environment10>() {
            Ok(env10) => {
                let opts = env10.CreateCoreWebView2ControllerOptions()?;
                opts.SetIsInPrivateModeEnabled(in_private)?;
                env10.CreateCoreWebView2ControllerWithOptions(hwnd, &opts, handler)
            }
            Err(_) => {
                if in_private {
                    Err(windows::core::Error::from(E_FAIL))
                } else {
                    env.CreateCoreWebView2Controller(hwnd, handler)
                }
            }
        }
    }
}

fn create_controller_with_env(
    parent_hwnd: HWND,
    tx: Sender<AppEvent>,
    env_cache: Rc<EnvCache>,
    env: ICoreWebView2Environment,
    controllers: Rc<RefCell<HashMap<String, TabWebView>>>,
    profiles_provider: Rc<dyn Fn() -> Vec<(String, String, bool)>>,
    params: TabSpawnParams,
) {
    let env_for_popup = env.clone();
    let tx_done = tx.clone();
    let tab_done = params.tab_id.clone();
    let tab_err_id = params.tab_id.clone();
    let is_ephemeral = params.is_ephemeral;

    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, ctrl_opt| {
        if hr.is_err() || ctrl_opt.is_none() {
            post_event(
                parent_hwnd,
                &tx_done,
                AppEvent::WebViewInitFailed {
                    tab_id: tab_done.clone(),
                    error: format!("Gagal membuat controller WebView2: {hr:?}"),
                },
            );
            return Ok(());
        }
        let controller = ctrl_opt.unwrap();
        let Ok(core) = (unsafe { controller.CoreWebView2() }) else {
            return Ok(());
        };

        if let Ok(c2) = controller.cast::<ICoreWebView2Controller2>() {
            let (r, g, b) = params.bg_color;
            let _ = unsafe {
                c2.SetDefaultBackgroundColor(webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_COLOR {
                    A: 255,
                    R: r,
                    G: g,
                    B: b,
                })
            };
        }

        let geo_flag = Rc::new(Cell::new(
            params.mobile_sim.as_ref().is_some_and(|m| m.enabled && m.geo.is_overriding()),
        ));
        let twv = TabWebView {
            controller: controller.clone(),
            core: core.clone(),
            dev_hooks_installed: Rc::new(Cell::new(params.install_dev_hooks)),
            dual_view_active: Rc::new(Cell::new(false)),
            user_nav_expected: Rc::new(RefCell::new(HashSet::new())),
            adblock_script_id: Rc::new(RefCell::new(None)),
            geo_override_active: geo_flag.clone(),
        };
        twv.set_bounds(params.bounds, params.visible);
        if let Some((mw, mh, use_ua)) = params.mobile_emulation {
            twv.set_mobile_emulation(mw, mh, use_ua);
        }
        if let Some(ref msim) = params.mobile_sim {
            if msim.enabled {
                twv.apply_mobile_simulation(msim, 1.0);
            }
        }
        if (params.zoom_factor - 1.0).abs() > 0.001 {
            twv.set_zoom(params.zoom_factor);
        }
        controllers.borrow_mut().insert(tab_done.clone(), twv.clone());

        let mut pid = 0_u32;
        unsafe {
            let _ = core.BrowserProcessId(&mut pid);
        }
        post_event(
            parent_hwnd,
            &tx_done,
            AppEvent::WebViewCreated {
                tab_id: tab_done.clone(),
                pid,
            },
        );

        // Hidden AI helper controllers only ever load Perchance
        // generator/embed origins; keep them entirely out of the
        // adblock paths (network interception + cosmetic shield)
        // so a filter rule can never break their generation flow.
        if params.tab_id != AI_TEXT_CTRL_ID && params.tab_id != AI_IMAGE_CTRL_ID {
            let init_ab_prefs = params.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
            twv.sync_adblock_shield(&init_ab_prefs);
        }

        let site_permissions = if params.is_ephemeral {
            Arc::new(Mutex::new(
                roletab_core::site_permissions::SitePermissionsStore::in_memory(),
            ))
        } else {
            params.core.site_permissions_for(&params.profile_id)
        };
        wire_events(
            parent_hwnd,
            &controller,
            &core,
            &env_for_popup,
            &env_cache,
            &tx_done,
            profiles_provider.clone(),
            &params,
            geo_flag,
            twv.dev_hooks_installed.clone(),
            twv.dual_view_active.clone(),
            twv.user_nav_expected.clone(),
            site_permissions,
        );

        if !params.initial_url.is_empty() && params.initial_url != "about:blank" {
            twv.navigate(&params.initial_url);
        }
        Ok(())
    }));

    if let Err(e) = create_controller_with_options(&env, parent_hwnd, &handler, is_ephemeral) {
        post_event(
            parent_hwnd,
            &tx,
            AppEvent::WebViewInitFailed {
                tab_id: tab_err_id,
                error: e.to_string(),
            },
        );
    }
}
