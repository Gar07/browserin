use super::*;

impl AdblockManager {
    pub fn new(cache_path: Option<PathBuf>) -> Self {
        let engine = Arc::new(OnceLock::new());
        let bg_engine = Arc::clone(&engine);
        let bg_cache = cache_path.clone();
        std::thread::spawn(move || {
            let _ = bg_engine.get_or_init(|| build_engine_from_bundled(bg_cache.as_ref()));
        });
        Self {
            cache_path,
            engine,
            tab_stats: Mutex::new(HashMap::new()),
            last_popup_ms: Mutex::new(HashMap::new()),
            link_intents: Mutex::new(HashMap::new()),
            blocked_popups: Mutex::new(HashMap::new()),
            session_blocked: AtomicU64::new(0),
        }
    }

    pub(super) fn engine(&self) -> &Engine {
        self.engine
            .get_or_init(|| build_engine_from_bundled(self.cache_path.as_ref()))
    }

    pub fn set_tab_context(&self, tab_id: &str, url: &str, prefs: &AdblockPreferences) {
        let host = extract_http_host(url).unwrap_or_default();
        let whitelisted = !host.is_empty()
            && (is_local_bypass_host(&host) || is_whitelisted(&host, &prefs.whitelist));
        let mut map = self.tab_stats.lock().unwrap_or_else(|e| e.into_inner());
        map.insert(
            tab_id.to_string(),
            AdblockTabStats {
                tab_id: tab_id.to_string(),
                host,
                blocked_count: 0,
                whitelisted,
            },
        );
        self.link_intents.lock().unwrap_or_else(|e| e.into_inner()).remove(tab_id);
        self.blocked_popups.lock().unwrap_or_else(|e| e.into_inner()).remove(tab_id);
    }

    pub fn remove_tab_stats(&self, tab_id: &str) {
        self.tab_stats.lock().unwrap_or_else(|e| e.into_inner()).remove(tab_id);
        self.last_popup_ms.lock().unwrap_or_else(|e| e.into_inner()).remove(tab_id);
        self.link_intents.lock().unwrap_or_else(|e| e.into_inner()).remove(tab_id);
        self.blocked_popups.lock().unwrap_or_else(|e| e.into_inner()).remove(tab_id);
    }

    /// Records an authentic visible `<a href="...">` click from DOM capture listeners.
    pub fn record_link_intent(&self, tab_id: &str, href: &str, now_ms: u64) {
        let trimmed = href.trim();
        if tab_id.is_empty() || extract_http_host(trimmed).is_none() {
            return;
        }
        let mut map = self.link_intents.lock().unwrap_or_else(|e| e.into_inner());
        let list = map.entry(tab_id.to_string()).or_default();
        list.retain(|(_, ts)| now_ms.saturating_sub(*ts) <= 3_000);
        list.push((trimmed.to_string(), now_ms));
        if list.len() > 8 {
            let excess = list.len() - 8;
            list.drain(..excess);
        }
    }

    pub(super) fn consume_or_match_link_intent(&self, tab_id: &str, target_url: &str, now_ms: u64) -> bool {
        if tab_id.is_empty() {
            return false;
        }
        let target_norm = target_url.trim().trim_end_matches('/');
        let target_host = extract_http_host(target_url).unwrap_or_default();
        let mut map = self.link_intents.lock().unwrap_or_else(|e| e.into_inner());
        let Some(list) = map.get_mut(tab_id) else {
            return false;
        };
        list.retain(|(_, ts)| now_ms.saturating_sub(*ts) <= 2_500);
        let found = list.iter().rposition(|(href, _)| {
            let href_norm = href.trim().trim_end_matches('/');
            href_norm == target_norm
                || (!target_host.is_empty()
                    && extract_http_host(href).is_some_and(|h| hosts_share_registrable_site(&h, &target_host)))
        });
        if let Some(idx) = found {
            list.remove(idx);
            true
        } else {
            false
        }
    }

    /// Records a blocked popup/tab hit and keeps up to 3 recent `http(s)` URLs so users can open one manually if needed.
    pub fn record_blocked_popup(&self, tab_id: &str, target_url: &str, page_host: &str) -> u64 {
        self.record_block_hit(tab_id, page_host);
        let trimmed = target_url.trim();
        if !tab_id.is_empty()
            && extract_http_host(trimmed).is_some()
            && !trimmed.eq_ignore_ascii_case("about:blank")
        {
            let mut map = self.blocked_popups.lock().unwrap_or_else(|e| e.into_inner());
            let list = map.entry(tab_id.to_string()).or_default();
            list.retain(|u| u != trimmed);
            list.insert(0, trimmed.to_string());
            list.truncate(3);
        }
        self.tab_stats
            .lock()
            .unwrap()
            .get(tab_id)
            .map(|s| s.blocked_count)
            .unwrap_or(1)
    }

    pub fn recent_blocked_popups(&self, tab_id: &str) -> Vec<String> {
        self.blocked_popups
            .lock()
            .unwrap()
            .get(tab_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn remove_blocked_popup(&self, tab_id: &str, url: &str) {
        if let Some(list) = self.blocked_popups.lock().unwrap_or_else(|e| e.into_inner()).get_mut(tab_id) {
            list.retain(|u| u != url);
        }
    }

    pub(super) fn record_block_hit(&self, tab_id: &str, page_host: &str) {
        if !tab_id.is_empty() {
            let mut map = self.tab_stats.lock().unwrap_or_else(|e| e.into_inner());
            let entry = map
                .entry(tab_id.to_string())
                .or_insert_with(|| AdblockTabStats {
                    tab_id: tab_id.to_string(),
                    host: page_host.to_string(),
                    blocked_count: 0,
                    whitelisted: false,
                });
            entry.blocked_count = entry.blocked_count.saturating_add(1);
            if entry.host.is_empty() && !page_host.is_empty() {
                entry.host = page_host.to_string();
            }
        }
        self.session_blocked.fetch_add(1, Ordering::Relaxed);
    }

    pub fn tab_stats(
        &self,
        tab_id: &str,
        active_url: &str,
        prefs: &AdblockPreferences,
    ) -> AdblockTabStats {
        let host = extract_http_host(active_url).unwrap_or_default();
        let whitelisted = !host.is_empty()
            && (is_local_bypass_host(&host) || is_whitelisted(&host, &prefs.whitelist));
        let count = self
            .tab_stats
            .lock()
            .unwrap()
            .get(tab_id)
            .map(|s| s.blocked_count)
            .unwrap_or(0);
        AdblockTabStats {
            tab_id: tab_id.to_string(),
            host,
            blocked_count: count,
            whitelisted,
        }
    }

    pub fn session_blocked_total(&self) -> u64 {
        self.session_blocked.load(Ordering::Relaxed)
    }
}