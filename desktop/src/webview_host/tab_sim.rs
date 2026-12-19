use super::*;
use super::helpers::{cookie_header_from_list, read_webview_user_agent};

impl TabWebView {
    /// Configures responsive mobile device emulation (viewport metrics, touch, optional User-Agent)
    /// via CDP and `ICoreWebView2Settings2` so mobile layout renders 1:1 cleanly.
    pub fn set_mobile_emulation(&self, width: u32, height: u32, use_mobile_ua: bool) {
        let orig_ua = self.capture_default_desktop_ua();
        if use_mobile_ua {
            self.set_settings_user_agent(ANDROID_MOBILE_USER_AGENT);
        } else if let Some(orig) = orig_ua {
            self.set_settings_user_agent(orig);
        }

        let metrics_json = serde_json::json!({
            "width": width.max(240),
            "height": height.max(320),
            "deviceScaleFactor": 2.0,
            "mobile": true,
            "fitWindow": false
        })
        .to_string();
        self.call_cdp("Emulation.setDeviceMetricsOverride", &metrics_json);

        let touch_json = serde_json::json!({
            "enabled": true,
            "maxTouchPoints": 5
        })
        .to_string();
        self.call_cdp("Emulation.setTouchEmulationEnabled", &touch_json);
    }

    /// Applies standalone Complete Mobile Simulation overrides via WebView2 CDP:
    /// device metrics, orientation, touch + mouse-to-touch, User-Agent + Client Hints,
    /// CSS media features, and GPS geolocation coordinates.
    pub fn apply_mobile_simulation(&self, cfg: &MobileSimConfig, scale: f32) {
        let orig_ua = self.capture_default_desktop_ua();
        self.geo_override_active.set(cfg.geo.is_overriding());

        if let Some(ov) = build_user_agent_cdp_json(cfg) {
            self.set_settings_user_agent(&ov.user_agent);
            self.call_cdp("Emulation.setUserAgentOverride", &ov.cdp_json);
        } else if let Some(orig) = orig_ua {
            self.set_settings_user_agent(orig);
            let reset_ua = serde_json::json!({ "userAgent": orig }).to_string();
            self.call_cdp("Emulation.setUserAgentOverride", &reset_ua);
        }

        self.call_cdp("Emulation.resetPageScaleFactor", "{}");
        self.call_cdp(
            "Emulation.setDeviceMetricsOverride",
            &build_device_metrics_cdp_json(cfg, scale),
        );
        self.call_cdp(
            "Emulation.setTouchEmulationEnabled",
            &serde_json::json!({ "enabled": true, "maxTouchPoints": 5 }).to_string(),
        );
        self.call_cdp(
            "Emulation.setEmitTouchEventsForMouse",
            &serde_json::json!({ "enabled": true, "configuration": "mobile" }).to_string(),
        );
        self.call_cdp(
            "Emulation.setEmulatedMedia",
            &build_emulated_media_cdp_json(cfg.color_scheme, true),
        );
        if let Some(geo_json) = build_geolocation_cdp_json(&cfg.geo) {
            self.call_cdp("Emulation.setGeolocationOverride", &geo_json);
        } else {
            self.call_cdp("Emulation.clearGeolocationOverride", "{}");
        }
    }

    /// Ensures active Mobile Sim device metrics have finished committing via CDP before
    /// reloading the page, preventing scale/clipping races on toggle OFF -> ON.
    pub fn reload_after_mobile_simulation_sync(&self, cfg: &MobileSimConfig, scale: f32) {
        let m = windows::core::HSTRING::from("Emulation.setDeviceMetricsOverride");
        let p = windows::core::HSTRING::from(build_device_metrics_cdp_json(cfg, scale));
        let core_c = self.core.clone();
        let cb = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_hr, _res| {
            unsafe {
                let _ = core_c.Reload();
            }
            Ok(())
        }));
        if unsafe { self.core.CallDevToolsProtocolMethod(&m, &p, Some(&cb)) }.is_err() {
            self.reload();
        }
    }

    /// Clears standalone Mobile Simulation CDP overrides and restores Desktop defaults.
    pub fn clear_mobile_simulation(&self) {
        self.geo_override_active.set(false);
        self.call_cdp("Emulation.resetPageScaleFactor", "{}");
        self.call_cdp("Emulation.clearDeviceMetricsOverride", "{}");
        self.call_cdp(
            "Emulation.setTouchEmulationEnabled",
            &serde_json::json!({ "enabled": false, "maxTouchPoints": 0 }).to_string(),
        );
        self.call_cdp(
            "Emulation.setEmitTouchEventsForMouse",
            &serde_json::json!({ "enabled": false }).to_string(),
        );
        self.call_cdp(
            "Emulation.setEmulatedMedia",
            &serde_json::json!({ "media": "", "features": [] }).to_string(),
        );
        self.call_cdp("Emulation.clearGeolocationOverride", "{}");
        if let Some(orig) = self.capture_default_desktop_ua() {
            self.set_settings_user_agent(orig);
            let reset_ua = serde_json::json!({ "userAgent": orig }).to_string();
            self.call_cdp("Emulation.setUserAgentOverride", &reset_ua);
        }
    }

    pub fn apply_scroll_ratio(&self, ratio: f64) {
        let src = build_apply_scroll_script(ratio);
        let script = windows::core::HSTRING::from(src);
        unsafe {
            let _ = self.core.ExecuteScript(&script, None);
        }
    }

    pub fn apply_input_sync(&self, payload_json: &str) {
        let src = build_apply_input_script(payload_json);
        let script = windows::core::HSTRING::from(src);
        unsafe {
            let _ = self.core.ExecuteScript(&script, None);
        }
    }

    pub fn apply_click_sync(&self, payload_json: &str) {
        let src = build_apply_click_script(payload_json);
        let script = windows::core::HSTRING::from(src);
        unsafe {
            let _ = self.core.ExecuteScript(&script, None);
        }
    }

    pub fn clear_browsing_data(&self) {
        unsafe {
            if let Ok(wv13) = self.core.cast::<ICoreWebView2_13>() {
                if let Ok(profile) = wv13.Profile() {
                    if let Ok(p2) = profile.cast::<ICoreWebView2Profile2>() {
                        let _ = p2.ClearBrowsingDataAll(None);
                    }
                }
            }
        }
    }

    /// Membersihkan disk/code cache WebView2 (`COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE`) tanpa menyentuh cookies/login.
    pub fn clear_disk_cache(&self, parent_hwnd: HWND, tx: Sender<AppEvent>, profile_id: String) -> bool {
        unsafe {
            let Ok(wv13) = self.core.cast::<ICoreWebView2_13>() else {
                return false;
            };
            let Ok(profile) = wv13.Profile() else {
                return false;
            };
            let Ok(p2) = profile.cast::<ICoreWebView2Profile2>() else {
                return false;
            };
            let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |_| {
                post_event(
                    parent_hwnd,
                    &tx,
                    AppEvent::DiskCacheCleared {
                        profile_id: profile_id.clone(),
                    },
                );
                Ok(())
            }));
            p2.ClearBrowsingData(COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE, &handler)
                .is_ok()
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn request_manual_download_with_session(
        &self,
        parent_hwnd: HWND,
        tx: Sender<AppEvent>,
        tab_id: String,
        profile_id: String,
        profile_name: String,
        profile_color: String,
        is_ephemeral: bool,
        url: String,
        target_dir: PathBuf,
        file_name_override: Option<String>,
        threads: u8,
        proxy_url: Option<String>,
    ) {
        let user_agent = read_webview_user_agent(&self.core);
        let cookie_sent = self
            .core
            .cast::<ICoreWebView2_2>()
            .ok()
            .and_then(|wv2| unsafe { wv2.CookieManager().ok() })
            .is_some_and(|cm| {
                let tx_c = tx.clone();
                let tid_c = tab_id.clone();
                let pid_c = profile_id.clone();
                let pname_c = profile_name.clone();
                let pcol_c = profile_color.clone();
                let url_c = url.clone();
                let dir_c = target_dir.clone();
                let f_c = file_name_override.clone();
                let ua_c = user_agent.clone();
                let px_c = proxy_url.clone();
                let handler = GetCookiesCompletedHandler::create(Box::new(move |_, list_opt| {
                    let cookie_header = cookie_header_from_list(list_opt);
                    post_event(
                        parent_hwnd,
                        &tx_c,
                        AppEvent::ManualDownloadReady {
                            tab_id: tid_c.clone(),
                            profile_id: pid_c.clone(),
                            profile_name: pname_c.clone(),
                            profile_color: pcol_c.clone(),
                            is_ephemeral,
                            url: url_c.clone(),
                            target_dir: dir_c.clone(),
                            file_name_override: f_c.clone(),
                            threads,
                            cookie_header,
                            user_agent: ua_c.clone(),
                            proxy_url: px_c.clone(),
                        },
                    );
                    Ok(())
                }));
                let url_w = windows::core::HSTRING::from(url.as_str());
                unsafe { cm.GetCookies(&url_w, &handler).is_ok() }
            });
        if !cookie_sent {
            post_event(
                parent_hwnd,
                &tx,
                AppEvent::ManualDownloadReady {
                    tab_id,
                    profile_id,
                    profile_name,
                    profile_color,
                    is_ephemeral,
                    url,
                    target_dir,
                    file_name_override,
                    threads,
                    cookie_header: None,
                    user_agent,
                    proxy_url,
                },
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn request_manual_torrent_with_session(
        &self,
        parent_hwnd: HWND,
        tx: Sender<AppEvent>,
        tab_id: String,
        profile_id: String,
        profile_name: String,
        profile_color: String,
        is_ephemeral: bool,
        url: String,
        target_dir: PathBuf,
        proxy_url: Option<String>,
        confirm_before_start: bool,
    ) {
        spawn_fetch_torrent_with_cookies(
            Some(&self.core),
            parent_hwnd,
            tx,
            tab_id,
            profile_id,
            profile_name,
            profile_color,
            is_ephemeral,
            url,
            target_dir,
            proxy_url,
            confirm_before_start,
        );
    }

    pub fn try_suspend(&self) {
        unsafe {
            let _ = self.controller.SetIsVisible(false);
            if let Ok(wv3) = self.core.cast::<ICoreWebView2_3>() {
                let handler = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
                let _ = wv3.TrySuspend(&handler);
            }
        }
    }

    pub fn resume(&self) {
        unsafe {
            if let Ok(wv3) = self.core.cast::<ICoreWebView2_3>() {
                let _ = wv3.Resume();
            }
        }
    }

    pub fn set_muted(&self, muted: bool) {
        unsafe {
            if let Ok(wv8) = self.core.cast::<ICoreWebView2_8>() {
                let _ = wv8.SetIsMuted(muted);
            }
        }
    }

    pub fn close(&self) {
        unsafe {
            let _ = self.controller.Close();
        }
    }
}
