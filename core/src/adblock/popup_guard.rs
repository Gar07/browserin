use super::*;

impl AdblockManager {
    /// Evaluates whether a `NewWindowRequested` popup or pop-under tab should be blocked.
    #[allow(clippy::too_many_arguments)]
    pub fn should_block_popup(
        &self,
        prefs: &AdblockPreferences,
        tab_id: &str,
        target_url: &str,
        source_url: &str,
        is_user_initiated: bool,
        has_window_features: bool,
        now_ms: u64,
    ) -> AdblockCheckResult {
        if !prefs.enabled {
            return AdblockCheckResult::allowed();
        }
        let page_host = extract_http_host(source_url).unwrap_or_default();
        if !page_host.is_empty()
            && (is_local_bypass_host(&page_host) || is_whitelisted(&page_host, &prefs.whitelist))
        {
            return AdblockCheckResult::allowed();
        }

        // 1. Block non-user-initiated script popups / pop-unders immediately.
        if !is_user_initiated {
            self.record_blocked_popup(tab_id, target_url, &page_host);
            return AdblockCheckResult {
                blocked: true,
                matched_filter: Some("popup:non_user_initiated".into()),
                exception: None,
            };
        }

        let target_host = extract_http_host(target_url).unwrap_or_default();
        if !target_host.is_empty() && is_local_bypass_host(&target_host) {
            return AdblockCheckResult::allowed();
        }

        // 2. Rapid burst popup guard (single click triggering multiple new tabs/windows).
        if !tab_id.is_empty() && now_ms > 0 {
            let last = self.last_popup_ms.lock().unwrap_or_else(|e| e.into_inner()).get(tab_id).copied();
            if last.is_some_and(|prev| now_ms.saturating_sub(prev) < 1500) {
                self.record_blocked_popup(tab_id, target_url, &page_host);
                return AdblockCheckResult {
                    blocked: true,
                    matched_filter: Some("popup:burst".into()),
                    exception: None,
                };
            }
        }

        // 3. Check bundled EasyList / EasyPrivacy rules across popup/document/script/other contexts.
        let eff_src = if !page_host.is_empty() {
            source_url
        } else {
            target_url
        };
        if !target_url.trim().is_empty() && !target_url.trim().eq_ignore_ascii_case("about:blank") {
            let eng = self.engine();
            for rtype in ["popup", "document", "script", "other"] {
                if let Ok(req) = Request::new(target_url, eff_src, rtype, "GET") {
                    let res = eng.check_network_request(&req);
                    if res.should_block() {
                        self.record_blocked_popup(tab_id, target_url, &page_host);
                        return AdblockCheckResult {
                            blocked: true,
                            matched_filter: res.filter.map(|f| format!("{f:?}")),
                            exception: res.exception.map(|e| format!("{e:?}")),
                        };
                    }
                }
            }
        }

        let cross_origin = !page_host.is_empty()
            && (target_host.is_empty() || !hosts_share_registrable_site(&page_host, &target_host));
        let auth_or_pay = is_likely_auth_or_payment_popup(&target_host, target_url);

        // 4. Block known ad-redirect URLs, empty/blank popups, and non-auth mini-windows.
        if has_ad_redirect_signature(target_url)
            || (has_window_features && !auth_or_pay)
            || (target_url.trim().is_empty() || target_url.trim().eq_ignore_ascii_case("about:blank"))
                && !page_host.is_empty()
        {
            self.record_blocked_popup(tab_id, target_url, &page_host);
            return AdblockCheckResult {
                blocked: true,
                matched_filter: Some("popup:ad_window".into()),
                exception: None,
            };
        }

        // 5. Aggressive strict cross-origin guard: block cross-origin `window.open` / hijacked new tabs
        //    unless they target Auth/Payment OR match an authentic visible `<a href>` click intent.
        if prefs.level == AdblockLevel::Aggressive
            && cross_origin
            && !auth_or_pay
            && !self.consume_or_match_link_intent(tab_id, target_url, now_ms)
        {
            self.record_blocked_popup(tab_id, target_url, &page_host);
            return AdblockCheckResult {
                blocked: true,
                matched_filter: Some("popup:strict_cross_origin".into()),
                exception: None,
            };
        }

        if !tab_id.is_empty() && now_ms > 0 {
            self.last_popup_ms
                .lock()
                .unwrap()
                .insert(tab_id.to_string(), now_ms);
        }
        AdblockCheckResult::allowed()
    }
}