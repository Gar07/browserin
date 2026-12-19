use super::*;

impl AdblockManager {
    pub fn should_block_request(
        &self,
        prefs: &AdblockPreferences,
        tab_id: &str,
        request_url: &str,
        source_url: &str,
        resource_type: &str,
    ) -> AdblockCheckResult {
        if !prefs.enabled || resource_type == "document" {
            return AdblockCheckResult::allowed();
        }
        let Some(req_host) = extract_http_host(request_url) else {
            return AdblockCheckResult::allowed();
        };
        if is_local_bypass_host(&req_host) {
            return AdblockCheckResult::allowed();
        }
        let page_host = extract_http_host(source_url).unwrap_or_else(|| req_host.clone());
        if is_local_bypass_host(&page_host) || is_whitelisted(&page_host, &prefs.whitelist) {
            return AdblockCheckResult::allowed();
        }

        let effective_src = if extract_http_host(source_url).is_some() {
            source_url
        } else {
            request_url
        };
        let Ok(req) = Request::new(request_url, effective_src, resource_type, "GET") else {
            return AdblockCheckResult::allowed();
        };
        let res = self.engine().check_network_request(&req);
        if res.should_block() {
            self.record_block_hit(tab_id, &page_host);
            AdblockCheckResult {
                blocked: true,
                matched_filter: res.filter.map(|f| format!("{f:?}")),
                exception: res.exception.map(|e| format!("{e:?}")),
            }
        } else {
            AdblockCheckResult::allowed()
        }
    }
}