use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn wire_web_message(
    parent_hwnd: HWND,
    core: &ICoreWebView2,
    token: &mut i64,
    tx: &Sender<AppEvent>,
    params: &TabSpawnParams,
    current_top_url: &Rc<RefCell<String>>,
    dev_hooks_installed: Rc<Cell<bool>>,
    dual_view_active: Rc<Cell<bool>>,
) {
    unsafe {
        if let Ok(settings) = core.Settings() {
            let _ = settings.SetIsWebMessageEnabled(true);
            if let Ok(s4) = settings.cast::<ICoreWebView2Settings4>() {
                let _ = s4.SetIsPasswordAutosaveEnabled(false);
            }
        }
        let capture_src = roletab_core::passwords::build_login_capture_script(
            "function(m){ if (window.chrome && window.chrome.webview) window.chrome.webview.postMessage(m); }",
        );
        let capture_script = windows::core::HSTRING::from(capture_src);
        let _ = core.AddScriptToExecuteOnDocumentCreated(&capture_script, None);

        if params.install_dev_hooks {
            let (_, pane_role) = split_ctrl_key(&params.tab_id);
            let post_js = "function(m){ if (window.chrome && window.chrome.webview) window.chrome.webview.postMessage(m); }";
            let scroll_src = build_scroll_hook_script(post_js, pane_role);
            let scroll_script = windows::core::HSTRING::from(scroll_src);
            let _ = core.AddScriptToExecuteOnDocumentCreated(&scroll_script, None);

            let dom_src = build_dom_sync_hook_script(post_js, pane_role);
            let dom_script = windows::core::HSTRING::from(dom_src);
            let _ = core.AddScriptToExecuteOnDocumentCreated(&dom_script, None);
        }

        let tx_msg = tx.clone();
        let tid_msg = params.tab_id.clone();
        let core_msg = params.core.clone();
        let top_url_msg = current_top_url.clone();
        let dev_hooks_msg = dev_hooks_installed.clone();
        let dual_view_msg = dual_view_active.clone();
        let sync_bucket_msg = Rc::new(RefCell::new(BridgeTokenBucket::new(240.0, 120.0)));
        let login_bucket_msg = Rc::new(RefCell::new(BridgeTokenBucket::new(10.0, 1.0)));
        let adblock_bucket_msg = Rc::new(RefCell::new(BridgeTokenBucket::new(60.0, 20.0)));
        // Bridge threat model (audit item 6, see docs/WEBVIEW_BRIDGE.md):
        // every WebMessageReceived payload is untrusted input — any frame
        // (including ads/iframes) can post here, and claimed origins inside
        // the payload are assertions, not proof. Handlers below therefore
        // validate against shell-side state only: the current top-frame URL,
        // whether Browserin itself installed dev-hooks for this tab, whether
        // Dual-View is active for this tab, and per-kind rate limits.
        let msg_h = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut raw_msg = PWSTR::null();
            if args.TryGetWebMessageAsString(&mut raw_msg).is_err() {
                return Ok(());
            }
            let text = take_pwstr(raw_msg);
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                if val["kind"].as_str() == Some("roletab_adblock_link_intent") {
                    if adblock_bucket_msg.borrow_mut().allow(Instant::now()) {
                        let href = val["href"].as_str().unwrap_or("");
                        let now_ms = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .map(|d| d.as_millis() as u64)
                            .unwrap_or(0);
                        let (base_id, _) = split_ctrl_key(&tid_msg);
                        core_msg.adblock.record_link_intent(base_id, href, now_ms);
                    }
                } else if val["kind"].as_str() == Some("roletab_adblock_popup_blocked") {
                    if adblock_bucket_msg.borrow_mut().allow(Instant::now()) {
                        let blocked_url = val["url"].as_str().unwrap_or("");
                        let (base_id, _) = split_ctrl_key(&tid_msg);
                        let src_now = top_url_msg.borrow().clone();
                        let page_host = roletab_core::adblock::extract_http_host(&src_now).unwrap_or_default();
                        let cnt = core_msg
                            .adblock
                            .record_blocked_popup(base_id, blocked_url, &page_host);
                        post_event(
                            parent_hwnd,
                            &tx_msg,
                            AppEvent::AdblockStatsChanged {
                                tab_id: base_id.to_string(),
                                blocked_count: cnt,
                            },
                        );
                    }
                } else if val["kind"].as_str() == Some("roletab_login_capture") {
                    let origin = val["origin"].as_str().unwrap_or("").trim().to_string();
                    let username = val["username"].as_str().unwrap_or("").trim().to_string();
                    let password = val["password"].as_str().unwrap_or("").to_string();
                    if roletab_core::passwords::login_capture_matches_top_frame(
                        &origin,
                        &top_url_msg.borrow(),
                    ) && !username.is_empty()
                        && !password.is_empty()
                        && login_bucket_msg.borrow_mut().allow(Instant::now())
                    {
                        post_event(
                            parent_hwnd,
                            &tx_msg,
                            AppEvent::PasswordCaptured {
                                tab_id: split_ctrl_key(&tid_msg).0.to_string(),
                                origin,
                                username,
                                password,
                            },
                        );
                    }
                } else if val["kind"].as_str() == Some("roletab_scroll_sync") {
                    if dev_hooks_msg.get()
                        && dual_view_msg.get()
                        && sync_bucket_msg.borrow_mut().allow(Instant::now())
                    {
                        if let Some(ratio) = val["ratio"].as_f64() {
                            let (base_id, pane) = split_ctrl_key(&tid_msg);
                            post_event(
                                parent_hwnd,
                                &tx_msg,
                                AppEvent::ScrollSynced {
                                    tab_id: base_id.to_string(),
                                    pane,
                                    ratio,
                                },
                            );
                        }
                    }
                } else if val["kind"].as_str() == Some("roletab_input_sync") {
                    if dev_hooks_msg.get()
                        && dual_view_msg.get()
                        && sync_bucket_msg.borrow_mut().allow(Instant::now())
                        && !val["payload"].is_null()
                    {
                        let (base_id, pane) = split_ctrl_key(&tid_msg);
                        post_event(
                            parent_hwnd,
                            &tx_msg,
                            AppEvent::InputSynced {
                                tab_id: base_id.to_string(),
                                pane,
                                payload_json: val["payload"].to_string(),
                            },
                        );
                    }
                } else if val["kind"].as_str() == Some("roletab_click_sync")
                    && dev_hooks_msg.get()
                    && dual_view_msg.get()
                    && sync_bucket_msg.borrow_mut().allow(Instant::now())
                    && !val["payload"].is_null()
                {
                    let (base_id, pane) = split_ctrl_key(&tid_msg);
                    post_event(
                        parent_hwnd,
                        &tx_msg,
                        AppEvent::ClickSynced {
                            tab_id: base_id.to_string(),
                            pane,
                            payload_json: val["payload"].to_string(),
                        },
                    );
                } else if val["kind"].as_str() == Some("roletab_ai_page_text") {
                    // Shell-requested extraction for the AI assistant:
                    // the payload is untrusted page input, so lengths
                    // are capped here and the shell only consumes it
                    // against a pending user-initiated request that
                    // matches this tab.
                    let cap = |s: &str, n: usize| -> String { s.chars().take(n).collect() };
                    let text = cap(val["text"].as_str().unwrap_or(""), 30_000);
                    if !text.trim().is_empty() {
                        post_event(
                            parent_hwnd,
                            &tx_msg,
                            AppEvent::AiPageText {
                                tab_id: split_ctrl_key(&tid_msg).0.to_string(),
                                title: cap(val["title"].as_str().unwrap_or(""), 300),
                                url: cap(val["url"].as_str().unwrap_or(""), 1_000),
                                text,
                                has_selection: val["has_selection"].as_bool().unwrap_or(false),
                            },
                        );
                    }
                } else if val["kind"].as_str() == Some("roletab_ai_text_state") {
                    // Posted by the shell-injected poller inside the
                    // hidden text-generator controller only.
                    let cap = |s: &str, n: usize| -> String { s.chars().take(n).collect() };
                    post_event(
                        parent_hwnd,
                        &tx_msg,
                        AppEvent::AiTextState {
                            status: cap(val["status"].as_str().unwrap_or(""), 32),
                            output: cap(val["output"].as_str().unwrap_or(""), 100_000),
                            ready: val["ready"].as_bool().unwrap_or(false),
                            plugin: val["plugin"].as_bool().unwrap_or(false),
                            href: cap(val["href"].as_str().unwrap_or(""), 300),
                            public_id: cap(val["publicId"].as_str().unwrap_or(""), 64),
                            webdriver: val["webdriver"].as_bool().unwrap_or(false),
                        },
                    );
                } else if val["kind"].as_str() == Some("roletab_ai_image_state") {
                    let cap = |s: &str, n: usize| -> String { s.chars().take(n).collect() };
                    post_event(
                        parent_hwnd,
                        &tx_msg,
                        AppEvent::AiImageState {
                            status: cap(val["status"].as_str().unwrap_or(""), 32),
                            ready: val["ready"].as_bool().unwrap_or(false),
                            plugin: val["plugin"].as_bool().unwrap_or(false),
                            images: Vec::new(),
                            href: cap(val["href"].as_str().unwrap_or(""), 300),
                            public_id: cap(val["publicId"].as_str().unwrap_or(""), 64),
                            webdriver: val["webdriver"].as_bool().unwrap_or(false),
                            note: cap(val["note"].as_str().unwrap_or(""), 96),
                        },
                    );
                } else if val["kind"].as_str() == Some("roletab_ai_image_done") {
                    // Posted by the shell-injected poller after the
                    // image generator finished; data URLs are capped.
                    let cap = |s: &str, n: usize| -> String { s.chars().take(n).collect() };
                    let mut images: Vec<String> = Vec::new();
                    if let Some(arr) = val["images"].as_array() {
                        for item in arr.iter().take(8) {
                            let s = item.as_str().unwrap_or("");
                            if !s.is_empty() {
                                images.push(cap(s, 3_000_000));
                            }
                        }
                    }
                    post_event(
                        parent_hwnd,
                        &tx_msg,
                        AppEvent::AiImageDone {
                            status: cap(val["status"].as_str().unwrap_or(""), 32),
                            images,
                        },
                    );
                }
            }
            Ok(())
        }));
        let _ = core.add_WebMessageReceived(&msg_h, token);
    }
}
