use super::*;

impl TabWebView {
    pub fn set_bounds(&self, rect: RECT, visible: bool) {
        unsafe {
            let _ = self.controller.SetBounds(rect);
            let _ = self.controller.SetIsVisible(visible);
            if visible {
                let _ = self.controller.NotifyParentWindowPositionChanged();
            }
        }
    }

    pub fn set_background_color(&self, r: u8, g: u8, b: u8) {
        if let Ok(c2) = self.controller.cast::<ICoreWebView2Controller2>() {
            let _ = unsafe {
                c2.SetDefaultBackgroundColor(webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_COLOR {
                    A: 255,
                    R: r,
                    G: g,
                    B: b,
                })
            };
        }
    }

    pub fn focus(&self) {
        unsafe {
            let _ = self.controller.MoveFocus(
                webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC,
            );
        }
    }

    pub fn navigate(&self, url: &str) {
        // `file:` navigations requested by Browserin's own UI (omnibox,
        // Open File menu, local media) are recorded so the NavigationStarting
        // policy can distinguish them from page-initiated `file:` loads
        // (audit item 8). Entries are consumed by that handler.
        if roletab_core::navigation_policy::scheme_of(url).as_deref() == Some("file") {
            self.user_nav_expected.borrow_mut().insert(url.to_string());
        }
        let w = windows::core::HSTRING::from(url);
        unsafe {
            let _ = self.core.Navigate(&w);
        }
    }

    pub fn set_dual_view_active(&self, active: bool) {
        self.dual_view_active.set(active);
    }

    pub fn go_back(&self) {
        unsafe {
            let _ = self.core.GoBack();
        }
    }

    pub fn go_forward(&self) {
        unsafe {
            let _ = self.core.GoForward();
        }
    }

    pub fn reload(&self) {
        unsafe {
            let _ = self.core.Reload();
        }
    }

    pub fn stop(&self) {
        unsafe {
            let _ = self.core.Stop();
        }
    }

    pub fn open_devtools(&self) {
        unsafe {
            let _ = self.core.OpenDevToolsWindow();
        }
    }

    pub fn exit_dom_fullscreen(&self) {
        let script = windows::core::HSTRING::from(
            "if (document.fullscreenElement && document.exitFullscreen) { document.exitFullscreen().catch(function(){}); }",
        );
        unsafe {
            let _ = self.core.ExecuteScript(&script, None);
        }
    }

    pub fn sync_adblock_shield(&self, prefs: &roletab_core::adblock::AdblockPreferences) {
        if let Some(old_id) = self.adblock_script_id.borrow_mut().take() {
            let old_w = windows::core::HSTRING::from(old_id);
            unsafe {
                let _ = self.core.RemoveScriptToExecuteOnDocumentCreated(&old_w);
            }
        }
        let shield_src = AdblockManager::build_popup_shield_script(prefs);
        let shield_w = windows::core::HSTRING::from(shield_src);
        let id_slot = self.adblock_script_id.clone();
        let done_h = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |hr, id| {
            if hr.is_ok() {
                let s = id.to_string();
                if !s.is_empty() {
                    *id_slot.borrow_mut() = Some(s);
                }
            }
            Ok(())
        }));
        let cfg_json = serde_json::json!({
            "enabled": prefs.enabled,
            "aggressive": prefs.level == roletab_core::adblock::AdblockLevel::Aggressive,
            "whitelist": prefs.whitelist,
        })
        .to_string();
        let update_w = windows::core::HSTRING::from(format!(
            "if (typeof window.__brAbUpdate === 'function') window.__brAbUpdate({cfg_json});"
        ));
        unsafe {
            let _ = self.core.AddScriptToExecuteOnDocumentCreated(&shield_w, &done_h);
            let _ = self.core.ExecuteScript(&update_w, None);
        }
    }

    pub fn ensure_dev_hooks(&self, pane_role: PaneRole) {
        if self.dev_hooks_installed.get() {
            return;
        }
        self.dev_hooks_installed.set(true);
        let post_js = "function(m){ if (window.chrome && window.chrome.webview) window.chrome.webview.postMessage(m); }";
        let scroll_src = build_scroll_hook_script(post_js, pane_role);
        let dom_src = build_dom_sync_hook_script(post_js, pane_role);
        let scroll_script = windows::core::HSTRING::from(scroll_src);
        let dom_script = windows::core::HSTRING::from(dom_src);
        unsafe {
            let _ = self.core.AddScriptToExecuteOnDocumentCreated(&scroll_script, None);
            let _ = self.core.AddScriptToExecuteOnDocumentCreated(&dom_script, None);
            let _ = self.core.ExecuteScript(&scroll_script, None);
            let _ = self.core.ExecuteScript(&dom_script, None);
        }
    }

    pub fn set_zoom(&self, factor: f64) {
        unsafe {
            let _ = self.controller.SetZoomFactor(factor);
        }
    }

    pub fn find_in_page(&self, query: &str) {
        if query.is_empty() {
            return;
        }
        let escaped = serde_json::to_string(query).unwrap_or_else(|_| "\"\"".into());
        let script = windows::core::HSTRING::from(format!("window.find({escaped}, false, false, true);"));
        unsafe {
            let _ = self.core.ExecuteScript(&script, None);
        }
    }

    /// Fire-and-forget script execution in the top frame (results, if
    /// needed, come back through the WebMessageReceived bridge).
    pub fn execute_script(&self, src: &str) {
        let script = windows::core::HSTRING::from(src);
        unsafe {
            let _ = self.core.ExecuteScript(&script, None);
        }
    }

    /// Registers `src` to run at document creation on every future
    /// navigation of this controller (before any page script).
    pub fn install_document_script(&self, src: &str) {
        let script = windows::core::HSTRING::from(src);
        unsafe {
            let _ = self.core.AddScriptToExecuteOnDocumentCreated(&script, None);
        }
    }

    /// Enables Chromium focus emulation on this controller: the
    /// page behaves as focused/visible for timer-throttling,
    /// requestAnimationFrame and IntersectionObserver purposes
    /// even though the controller is a hidden 1x1 surface. The
    /// hidden AI controllers need this — the text-to-image
    /// plugin polls its generation job with page timers, which
    /// Chromium otherwise throttles to near-stillness in an
    /// occluded 1x1 WebView2, leaving image generation stuck
    /// at "generating" forever.
    pub fn enable_focus_emulation(&self) {
        self.call_cdp(
            "Emulation.setFocusEmulationEnabled",
            r#"{"enabled":true}"#,
        );
    }

    /// Runs `src` and posts the parsed JSON result back as an
    /// `AiTextState`/`AiImageState` event (selected by the result's
    /// `kind` field). Used by the shell-side AI poller: driving the
    /// poll from the shell (Win32 timer) instead of an in-page
    /// `setInterval` keeps status flowing even when Chromium
    /// throttles timers in the hidden 1x1 AI controllers.
    pub fn execute_script_with_result(&self, src: &str, hwnd: HWND, tx: Sender<AppEvent>) {
        let script = windows::core::HSTRING::from(src);
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |_hr, result| {
            // webview2-com delivers the script result as a String
            // (already converted from the native PWSTR).
            let text = result;
            // ExecuteScript results are JSON: a returned string is a
            // quoted JSON string; a returned object is raw JSON text.
            let outer: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
            let inner = match outer.as_str() {
                Some(s) => serde_json::from_str::<serde_json::Value>(s).unwrap_or(serde_json::Value::Null),
                None => outer,
            };
            let cap = |s: &str, n: usize| -> String { s.chars().take(n).collect() };
            match inner["kind"].as_str() {
                Some("ai_text_poll") => {
                    post_event(
                        hwnd,
                        &tx,
                        AppEvent::AiTextState {
                            status: cap(inner["status"].as_str().unwrap_or(""), 32),
                            output: cap(inner["output"].as_str().unwrap_or(""), 100_000),
                            ready: inner["ready"].as_bool().unwrap_or(false),
                            plugin: inner["plugin"].as_bool().unwrap_or(false),
                            href: cap(inner["href"].as_str().unwrap_or(""), 300),
                            public_id: cap(inner["publicId"].as_str().unwrap_or(""), 64),
                            webdriver: inner["webdriver"].as_bool().unwrap_or(false),
                        },
                    );
                }
                Some("ai_image_poll") => {
                    let mut images: Vec<String> = Vec::new();
                    if let Some(arr) = inner["images"].as_array() {
                        for item in arr.iter().take(8) {
                            let s = item.as_str().unwrap_or("");
                            if !s.is_empty() {
                                images.push(cap(s, 3_000_000));
                            }
                        }
                    }
                    post_event(
                        hwnd,
                        &tx,
                        AppEvent::AiImageState {
                            status: cap(inner["status"].as_str().unwrap_or(""), 32),
                            ready: inner["ready"].as_bool().unwrap_or(false),
                            plugin: inner["plugin"].as_bool().unwrap_or(false),
                            images,
                            href: cap(inner["href"].as_str().unwrap_or(""), 300),
                            public_id: cap(inner["publicId"].as_str().unwrap_or(""), 64),
                            webdriver: inner["webdriver"].as_bool().unwrap_or(false),
                            note: cap(inner["note"].as_str().unwrap_or(""), 96),
                        },
                    );
                }
                _ => {}
            }
            Ok(())
        }));
        unsafe {
            let _ = self.core.ExecuteScript(&script, Some(&handler));
        }
    }

    /// Autofills saved credentials strictly when `location.origin` matches `expected_origin`.
    pub fn fill_credentials(&self, expected_origin: &str, username: &str, password: &str) {
        let script_src = roletab_core::passwords::build_autofill_script(
            expected_origin,
            username,
            password,
        );
        let script = windows::core::HSTRING::from(script_src);
        unsafe {
            let _ = self.core.ExecuteScript(&script, None);
        }
    }

    pub(super) fn call_cdp(&self, method: &str, params_json: &str) {
        let m = windows::core::HSTRING::from(method);
        let p = windows::core::HSTRING::from(params_json);
        let _ = unsafe { self.core.CallDevToolsProtocolMethod(&m, &p, None) };
    }

    pub(super) fn capture_default_desktop_ua(&self) -> Option<&'static str> {
        static DEFAULT_DESKTOP_UA: OnceLock<String> = OnceLock::new();
        if let Some(cached) = DEFAULT_DESKTOP_UA.get() {
            return Some(cached.as_str());
        }
        if let Ok(settings) = unsafe { self.core.Settings() } {
            if let Ok(s2) = settings.cast::<ICoreWebView2Settings2>() {
                let mut raw_ua = PWSTR::null();
                if unsafe { s2.UserAgent(&mut raw_ua) }.is_ok() && !raw_ua.is_null() {
                    let current = take_pwstr(raw_ua);
                    if !current.is_empty() && current != ANDROID_MOBILE_USER_AGENT {
                        let _ = DEFAULT_DESKTOP_UA.set(current);
                    }
                }
            }
        }
        DEFAULT_DESKTOP_UA.get().map(String::as_str)
    }

    pub(super) fn set_settings_user_agent(&self, ua: &str) {
        if let Ok(settings) = unsafe { self.core.Settings() } {
            if let Ok(s2) = settings.cast::<ICoreWebView2Settings2>() {
                let w = windows::core::HSTRING::from(ua);
                let _ = unsafe { s2.SetUserAgent(&w) };
            }
        }
    }
}
