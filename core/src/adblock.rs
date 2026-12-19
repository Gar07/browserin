//! Cross-OS built-in Ad Blocker & Cosmetic Filter engine (`adblock-rust`).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::Engine;
use serde::{Deserialize, Serialize};
use url::Url;

pub const BUNDLED_FILTER_LIST: &str = include_str!("../assets/adblock_filters.txt");

/// Provenance of the bundled snapshot (audit item 17, strategy (b): manual
/// updates from a trusted source with a pinned, displayed hash). This is a
/// small curated local list maintained in this repo — NOT a full
/// EasyList/EasyPrivacy snapshot — and UI copy must say so honestly.
pub const BUNDLED_FILTER_SOURCE: &str =
    "Snapshot lokal repo (core/assets/adblock_filters.txt), kurasi maintainer Browserin";
/// Date the pinned hash below was verified against this exact file.
pub const BUNDLED_FILTER_VERIFIED_DATE: &str = "2026-12-19";
/// Expected SHA-256 (lowercase hex) of `BUNDLED_FILTER_LIST` bytes after
/// CRLF→LF normalization (Windows checkouts may rewrite line endings, which
/// must not change the verified identity of the snapshot).
/// Update procedure: replace the asset from a trusted source, recompute
/// over LF-normalized text, and update this constant + the date above in
/// the same commit.
pub const BUNDLED_FILTER_SHA256: &str =
    "3818c312b83d1f78d879aa76abd4dbc3c2cf8e540101b5f2ededdd871e1b26bb";

/// Integrity/coverage facts about the bundled filter snapshot, for display
/// in the Settings UI (audit item 17 labeling).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundledFilterInfo {
    pub source: &'static str,
    pub verified_date: &'static str,
    pub expected_sha256: &'static str,
    pub actual_sha256: String,
    pub hash_matches: bool,
    pub rule_count: usize,
}

pub fn bundled_filter_rule_count() -> usize {
    BUNDLED_FILTER_LIST
        .lines()
        .filter(|l| {
            let t = l.trim();
            !t.is_empty() && !t.starts_with('!')
        })
        .count()
}

pub fn bundled_filter_info() -> BundledFilterInfo {
    let normalized = BUNDLED_FILTER_LIST.replace("\r\n", "\n");
    let actual = crate::updater::sha256_hex(normalized.as_bytes());
    BundledFilterInfo {
        source: BUNDLED_FILTER_SOURCE,
        verified_date: BUNDLED_FILTER_VERIFIED_DATE,
        expected_sha256: BUNDLED_FILTER_SHA256,
        hash_matches: actual == BUNDLED_FILTER_SHA256,
        actual_sha256: actual,
        rule_count: bundled_filter_rule_count(),
    }
}
const CACHE_MAGIC: &[u8; 8] = b"BRADB001";

const COMMON_AD_CLASSES: [&str; 12] = [
    "adsbygoogle",
    "ad-banner",
    "ad-container",
    "ad-wrapper",
    "ad-slot",
    "ad-unit",
    "ad-box",
    "sponsored-content",
    "taboola-widget",
    "outbrain-widget",
    "trc_rbox_container",
    "OUTBRAIN",
];

const COMMON_AD_IDS: [&str; 2] = [
    "google_ads_iframe_container",
    "taboola-below-article-thumbnails",
];

fn default_true() -> bool {
    true
}

/// Protection aggressiveness for popup / cross-origin new-tab interception.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AdblockLevel {
    Standard,
    #[default]
    Aggressive,
}

/// Persistent preferences for the built-in Ad Blocker engine.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdblockPreferences {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub cosmetic_enabled: bool,
    #[serde(default)]
    pub level: AdblockLevel,
    #[serde(default)]
    pub whitelist: Vec<String>,
}

impl Default for AdblockPreferences {
    fn default() -> Self {
        Self {
            enabled: true,
            cosmetic_enabled: true,
            level: AdblockLevel::Aggressive,
            whitelist: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdblockCheckResult {
    pub blocked: bool,
    pub matched_filter: Option<String>,
    pub exception: Option<String>,
}

impl AdblockCheckResult {
    pub fn allowed() -> Self {
        Self {
            blocked: false,
            matched_filter: None,
            exception: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdblockTabStats {
    pub tab_id: String,
    pub host: String,
    pub blocked_count: u64,
    pub whitelisted: bool,
}

fn bundled_filter_fingerprint() -> u64 {
    // Stable FNV-1a 64-bit hash to invalidate stale `.dat` cache if bundled rules change.
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in BUNDLED_FILTER_LIST.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn build_engine_from_bundled(cache_path: Option<&PathBuf>) -> Engine {
    // Audit item 17: the embedded snapshot is self-checked against its
    // pinned SHA-256 on every engine build; a mismatch (tampered asset or
    // stale constant after a manual update) is loud, never silent.
    let info = bundled_filter_info();
    if !info.hash_matches {
        eprintln!(
            "ERROR integritas daftar filter bawaan: SHA-256 aktual {} != terpin {} (snapshot {})",
            info.actual_sha256, info.expected_sha256, info.verified_date
        );
    }
    let fp = bundled_filter_fingerprint().to_le_bytes();
    if let Some(cp) = cache_path {
        if let Ok(bytes) = std::fs::read(cp) {
            if bytes.len() > 16 && bytes[..8] == *CACHE_MAGIC && bytes[8..16] == fp {
                let mut eng = Engine::default();
                if eng.deserialize(&bytes[16..]).is_ok() {
                    return eng;
                }
            }
        }
    }

    let mut set = FilterSet::new(false);
    set.add_filter_list(BUNDLED_FILTER_LIST.to_string(), ParseOptions::default());
    let engine = Engine::new_with_filter_set(set);

    if let Some(cp) = cache_path {
        if let Some(parent) = cp.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let serialized = engine.serialize();
        let mut blob = Vec::with_capacity(16 + serialized.len());
        blob.extend_from_slice(CACHE_MAGIC);
        blob.extend_from_slice(&fp);
        blob.extend_from_slice(&serialized);
        let _ = crate::persist::write_atomic(cp, &blob);
    }
    engine
}

/// Extracts normalized lowercase host from an `http://` or `https://` URL.
pub fn extract_http_host(raw_url: &str) -> Option<String> {
    let trimmed = raw_url.trim();
    let parsed = Url::parse(trimmed).ok()?;
    match parsed.scheme() {
        "http" | "https" => parsed.host_str().map(|h| {
            h.trim_matches(['[', ']'])
                .trim_end_matches('.')
                .to_ascii_lowercase()
        }),
        _ => None,
    }
}

/// Returns `true` for local development hosts so QA/Dev servers are never blocked.
pub fn is_local_bypass_host(host: &str) -> bool {
    let h = host
        .trim()
        .trim_matches(['[', ']'])
        .trim_end_matches('.')
        .to_ascii_lowercase();
    h.is_empty()
        || h == "localhost"
        || h.ends_with(".localhost")
        || h == "127.0.0.1"
        || h == "::1"
        || h == "0.0.0.0"
}

/// Normalizes a domain or URL input for the Ad Blocker whitelist.
pub fn normalize_adblock_domain(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Domain whitelist tidak boleh kosong.".to_string());
    }
    let host = if trimmed.contains("://") {
        extract_http_host(trimmed).ok_or_else(|| "Gunakan URL HTTP/HTTPS atau nama domain valid.".to_string())?
    } else {
        let with_scheme = format!("https://{trimmed}");
        extract_http_host(&with_scheme)
            .ok_or_else(|| "Format domain tidak valid (contoh: example.com).".to_string())?
    };
    if is_local_bypass_host(&host) {
        return Err("Host lokal seperti localhost otomatis dikecualikan.".to_string());
    }
    if host.contains(char::is_whitespace) || !host.contains('.') {
        return Err("Masukkan domain valid (contoh: example.com).".to_string());
    }
    Ok(host)
}

/// Returns `true` if `host` matches or is a subdomain of any domain in `whitelist`.
pub fn is_whitelisted(host: &str, whitelist: &[String]) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if h.is_empty() {
        return false;
    }
    whitelist.iter().any(|entry| {
        let e = entry.trim().trim_end_matches('.').to_ascii_lowercase();
        !e.is_empty() && (h == e || h.ends_with(&format!(".{e}")))
    })
}

pub fn add_whitelist(whitelist: &mut Vec<String>, domain: &str) -> Result<String, String> {
    let norm = normalize_adblock_domain(domain)?;
    if !whitelist.iter().any(|d| d == &norm) {
        whitelist.push(norm.clone());
        whitelist.sort();
    }
    Ok(norm)
}

pub fn remove_whitelist(whitelist: &mut Vec<String>, domain: &str) -> bool {
    let target = domain.trim().to_ascii_lowercase();
    let before = whitelist.len();
    whitelist.retain(|d| d.to_ascii_lowercase() != target);
    whitelist.len() != before
}

pub fn toggle_site_whitelist(
    whitelist: &mut Vec<String>,
    raw_url: &str,
) -> Result<(String, bool), String> {
    let norm = normalize_adblock_domain(raw_url)?;
    if is_whitelisted(&norm, whitelist) {
        let norm_sub = format!(".{norm}");
        whitelist.retain(|d| {
            let dl = d.to_ascii_lowercase();
            dl != norm && !norm.ends_with(&format!(".{dl}")) && !dl.ends_with(&norm_sub)
        });
        Ok((norm, false))
    } else {
        whitelist.push(norm.clone());
        whitelist.sort();
        Ok((norm, true))
    }
}

const AUTH_PAYMENT_POPUP_HOSTS: [&str; 17] = [
    "accounts.google.com",
    "login.microsoftonline.com",
    "login.live.com",
    "github.com",
    "appleid.apple.com",
    "facebook.com",
    "m.facebook.com",
    "discord.com",
    "twitter.com",
    "x.com",
    "api.twitter.com",
    "linkedin.com",
    "auth0.com",
    "okta.com",
    "paypal.com",
    "stripe.com",
    "midtrans.com",
];

fn hosts_share_registrable_site(a: &str, b: &str) -> bool {
    let ha = a.trim().trim_end_matches('.').to_ascii_lowercase();
    let hb = b.trim().trim_end_matches('.').to_ascii_lowercase();
    if ha.is_empty() || hb.is_empty() {
        return false;
    }
    if ha == hb {
        return true;
    }
    let pa: Vec<&str> = ha.split('.').collect();
    let pb: Vec<&str> = hb.split('.').collect();
    if pa.len() >= 2 && pb.len() >= 2 {
        return pa[pa.len() - 2..] == pb[pb.len() - 2..];
    }
    false
}

fn is_likely_auth_or_payment_popup(target_host: &str, target_url: &str) -> bool {
    if AUTH_PAYMENT_POPUP_HOSTS
        .iter()
        .any(|h| target_host == *h || target_host.ends_with(&format!(".{h}")))
    {
        return true;
    }
    let low = target_url.to_ascii_lowercase();
    [
        "/oauth",
        "oauth2",
        "authorize",
        "/signin",
        "/login",
        "/sso",
        "/saml",
        "checkout",
        "/pay",
        "payment",
        "xendit.co",
    ]
    .iter()
    .any(|tok| low.contains(tok))
}

fn has_ad_redirect_signature(url: &str) -> bool {
    let low = url.to_ascii_lowercase();
    [
        "/afu.php",
        "popunder",
        "pop_ad",
        "zoneid=",
        "zone_id=",
        "clickid=",
        "click_id=",
        "adurl=",
        "/adserve",
        "/adclick",
        "/go.php",
        "/out.php",
        "/redirect.php",
        "subid=",
        "offer_id=",
        "banner_id=",
    ]
    .iter()
    .any(|tok| low.contains(tok))
}

/// Thread-safe, lazy-initialized Ad Blocker manager shared by `CoreContext` and WebView hosts.
pub struct AdblockManager {
    cache_path: Option<PathBuf>,
    engine: Arc<OnceLock<Engine>>,
    tab_stats: Mutex<HashMap<String, AdblockTabStats>>,
    last_popup_ms: Mutex<HashMap<String, u64>>,
    link_intents: Mutex<HashMap<String, Vec<(String, u64)>>>,
    blocked_popups: Mutex<HashMap<String, Vec<String>>>,
    session_blocked: AtomicU64,
}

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

    fn engine(&self) -> &Engine {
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

    fn consume_or_match_link_intent(&self, tab_id: &str, target_url: &str, now_ms: u64) -> bool {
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

    fn record_block_hit(&self, tab_id: &str, page_host: &str) {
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

    pub fn cosmetic_css_for_url(&self, prefs: &AdblockPreferences, url: &str) -> Option<String> {
        if !prefs.enabled || !prefs.cosmetic_enabled {
            return None;
        }
        let host = extract_http_host(url)?;
        if is_local_bypass_host(&host) || is_whitelisted(&host, &prefs.whitelist) {
            return None;
        }

        let eng = self.engine();
        let res = eng.url_cosmetic_resources(url);
        let mut selectors: Vec<String> = res.hide_selectors.into_iter().collect();
        if !res.generichide {
            let class_slice: Vec<String> = COMMON_AD_CLASSES.iter().map(|s| (*s).to_string()).collect();
            let id_slice: Vec<String> = COMMON_AD_IDS.iter().map(|s| (*s).to_string()).collect();
            let generic = eng.hidden_class_id_selectors(&class_slice, &id_slice, &res.exceptions);
            for sel in generic {
                if !selectors.contains(&sel) {
                    selectors.push(sel);
                }
            }
        }
        selectors.retain(|s| !s.trim().is_empty());
        if selectors.is_empty() {
            return None;
        }
        selectors.sort();
        Some(format!("{} {{ display: none !important; }}", selectors.join(", ")))
    }

    pub fn build_cosmetic_inject_script(css: &str) -> String {
        let css_js = serde_json::to_string(css).unwrap_or_else(|_| "\"\"".into());
        format!(
            r#"(function(){{
var css = {css_js};
if (css) {{
  var id = 'browserin-adblock-style';
  var el = document.getElementById(id);
  if (!el) {{
    el = document.createElement('style');
    el.id = id;
    el.setAttribute('data-browserin-adblock', '1');
    (document.head || document.documentElement).appendChild(el);
  }}
  if (el.textContent !== css) el.textContent = css;
}}
if (typeof window.__brAbScanOverlays === 'function') window.__brAbScanOverlays();
}})();"#
        )
    }

    /// Generates an idempotent early DOM shield script (`AddScriptToExecuteOnDocumentCreated`)
    /// that intercepts `window.open`, synthetic `<a target="_blank">.click()`, and invisible overlays
    /// before page ad scripts run, returning a harmless dummy `Window` stub so pop-unders stall cleanly.
    pub fn build_popup_shield_script(prefs: &AdblockPreferences) -> String {
        let cfg_json = serde_json::json!({
            "enabled": prefs.enabled,
            "aggressive": prefs.level == AdblockLevel::Aggressive,
            "whitelist": prefs.whitelist,
        })
        .to_string();
        format!(
            r#"(function(){{
var cfg = {cfg_json};
window.__brAbCfg = cfg;
window.__brAbUpdate = function(nextCfg) {{ window.__brAbCfg = nextCfg; cfg = nextCfg; if (typeof window.__brAbScanOverlays === 'function') window.__brAbScanOverlays(); }};
if (window.__brAbInstalled) {{ return; }}
window.__brAbInstalled = true;

function post(m) {{
  try {{ if (window.chrome && window.chrome.webview) window.chrome.webview.postMessage(m); }} catch(_) {{}}
}}
function normHost(h) {{ return String(h || '').trim().replace(/\.$/, '').toLowerCase(); }}
function isLocal(h) {{ return !h || h === 'localhost' || h.endsWith('.localhost') || h === '127.0.0.1' || h === '::1' || h === '0.0.0.0'; }}
function isActive() {{
  var c = window.__brAbCfg || cfg;
  if (!c || !c.enabled) return false;
  var h = normHost(location.hostname);
  if (isLocal(h)) return false;
  var wl = c.whitelist || [];
  for (var i = 0; i < wl.length; i++) {{
    var w = normHost(wl[i]);
    if (w && (h === w || h.endsWith('.' + w))) return false;
  }}
  return true;
}}
function regSite(h) {{
  var p = normHost(h).split('.');
  return p.length >= 2 ? p.slice(-2).join('.') : normHost(h);
}}
function resolveUrl(raw) {{
  var s = String(raw || '').trim();
  if (!s || s === 'about:blank') return 'about:blank';
  try {{ return new URL(s, location.href).href; }} catch(_) {{ return s; }}
}}
function isAuthOrPay(u) {{
  var l = String(u || '').toLowerCase();
  if (/accounts\.google\.com|login\.microsoftonline\.com|login\.live\.com|auth0\.com|okta\.com|stripe\.com|paypal\.com|midtrans\.com|xendit\.co/.test(l)) return true;
  return /(\/oauth|oauth2|authorize|\/signin|\/login|\/sso|\/saml|checkout|\/pay|payment)/.test(l);
}}
function hasAdSig(u) {{
  return /(\/afu\.php|popunder|pop_ad|zoneid=|zone_id=|clickid=|click_id=|adurl=|\/adserve|\/adclick|\/go\.php|\/out\.php|\/redirect\.php|subid=|offer_id=)/i.test(String(u || ''));
}}
function isCrossOrigin(u) {{
  try {{
    var parsed = new URL(u, location.href);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return true;
    var th = normHost(parsed.hostname);
    var sh = normHost(location.hostname);
    if (!sh) return false;
    return regSite(th) !== regSite(sh);
  }} catch(_) {{ return true; }}
}}
function makeDummyWin(u) {{
  var noop = function(){{}};
  var doc = {{ open: noop, write: noop, writeln: noop, close: noop, body: {{}}, head: {{}} }};
  return {{
    closed: false, opener: window, location: {{ href: String(u || 'about:blank'), assign: noop, replace: noop }},
    document: doc, focus: noop, blur: noop, close: function(){{ this.closed = true; }}, moveTo: noop, resizeTo: noop, postMessage: noop
  }};
}}

var dynMap = new WeakMap();
var lastRealLink = {{ href: '', ts: 0 }};

function isOverlayEl(el) {{
  try {{
    var vw = window.innerWidth || 0, vh = window.innerHeight || 0;
    if (vw <= 0 || vh <= 0) return false;
    var cur = el;
    for (var depth = 0; cur && cur.nodeType === 1 && depth < 4; depth++, cur = cur.parentElement) {{
      if (cur === document.body || cur === document.documentElement) break;
      var cs = window.getComputedStyle(cur);
      if (cs.position !== 'fixed' && cs.position !== 'absolute') continue;
      var r = cur.getBoundingClientRect();
      if (r.width >= vw * 0.45 && r.height >= vh * 0.45) {{
        var op = parseFloat(cs.opacity || '1');
        var txt = (cur.textContent || '').trim();
        var hasVis = !!cur.querySelector('img,video,canvas,svg,button,input');
        if (op <= 0.1 || cs.visibility === 'hidden' || (!txt && !hasVis) || cur.tagName === 'A') return true;
      }}
    }}
  }} catch(_) {{}}
  return false;
}}

window.__brAbScanOverlays = function() {{
  if (!isActive()) return;
  try {{
    var vw = window.innerWidth || 0, vh = window.innerHeight || 0;
    if (vw <= 0 || vh <= 0) return;
    var links = document.querySelectorAll('a[target="_blank"], div[onclick], span[onclick]');
    for (var i = 0; i < links.length; i++) {{
      var el = links[i];
      if (isOverlayEl(el)) el.style.setProperty('pointer-events', 'none', 'important');
    }}
  }} catch(_) {{}}
}};

function inspectClickEvent(ev, isPrimaryDown) {{
  if (!isActive()) return;
  try {{
    var t = ev.target && ev.target.closest ? ev.target.closest('a[href]') : null;
    if (!t) return;
    var href = resolveUrl(t.getAttribute('href') || t.href || '');
    if (href === 'about:blank' || !/^https?:/i.test(href)) return;
    var addedAt = dynMap.get(t) || 0;
    var recentlyInjected = addedAt > 0 && (Date.now() - addedAt) < 700;
    if (recentlyInjected || isOverlayEl(t) || hasAdSig(href)) {{
      ev.preventDefault();
      ev.stopPropagation();
      if (ev.stopImmediatePropagation) ev.stopImmediatePropagation();
      t.style.setProperty('pointer-events', 'none', 'important');
      if (isPrimaryDown) post({{ kind: 'roletab_adblock_popup_blocked', url: href }});
      return;
    }}
    lastRealLink = {{ href: href, ts: Date.now() }};
    if (isPrimaryDown) post({{ kind: 'roletab_adblock_link_intent', href: href }});
  }} catch(_) {{}}
}}

window.addEventListener('pointerdown', function(ev) {{
  if (ev.button === 0) inspectClickEvent(ev, true);
}}, true);
window.addEventListener('click', function(ev) {{
  inspectClickEvent(ev, false);
}}, true);

var origOpen = window.open;
window.open = function(url, target, features) {{
  if (!isActive()) return origOpen.apply(this, arguments);
  var c = window.__brAbCfg || cfg;
  var resolved = resolveUrl(url);
  var authPay = isAuthOrPay(resolved);
  var cross = resolved === 'about:blank' || isCrossOrigin(resolved);
  var hasFeat = !!(features && String(features).trim().length > 0);
  var realMatch = lastRealLink.href && (Date.now() - lastRealLink.ts) < 1500 && lastRealLink.href === resolved;
  if (!authPay && (resolved === 'about:blank' || hasAdSig(resolved) || hasFeat || (c.aggressive && cross && !realMatch))) {{
    post({{ kind: 'roletab_adblock_popup_blocked', url: resolved }});
    return makeDummyWin(resolved);
  }}
  return origOpen.apply(this, arguments);
}};

var origAnchorClick = HTMLAnchorElement.prototype.click;
HTMLAnchorElement.prototype.click = function() {{
  if (isActive()) {{
    var c = window.__brAbCfg || cfg;
    var href = resolveUrl(this.getAttribute('href') || this.href || '');
    var isBlank = (this.target || '').toLowerCase() === '_blank' || !this.isConnected;
    if (isBlank && c.aggressive && !isAuthOrPay(href) && (isCrossOrigin(href) || hasAdSig(href))) {{
      post({{ kind: 'roletab_adblock_popup_blocked', url: href }});
      return;
    }}
  }}
  return origAnchorClick.apply(this, arguments);
}};

try {{
  var scanTimer = 0;
  var mo = new MutationObserver(function(muts) {{
    var now = Date.now();
    for (var i = 0; i < muts.length; i++) {{
      var m = muts[i];
      if (m.type === 'childList') {{
        for (var j = 0; j < m.addedNodes.length; j++) {{
          var n = m.addedNodes[j];
          if (n && n.nodeType === 1) {{
            if (n.tagName === 'A') dynMap.set(n, now);
            if (n.querySelectorAll) {{
              var nested = n.querySelectorAll('a[href]');
              for (var k = 0; k < nested.length; k++) dynMap.set(nested[k], now);
            }}
          }}
        }}
      }} else if (m.type === 'attributes' && m.target && m.target.tagName === 'A') {{
        dynMap.set(m.target, now);
      }}
    }}
    if (!scanTimer) {{
      scanTimer = setTimeout(function() {{ scanTimer = 0; window.__brAbScanOverlays(); }}, 180);
    }}
  }});
  var root = document.documentElement || document;
  mo.observe(root, {{ childList: true, subtree: true, attributes: true, attributeFilter: ['href', 'target', 'style', 'class'] }});
}} catch(_) {{}}
}})();"#
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_filter_snapshot_hash_matches_pinned_sha256() {
        let info = bundled_filter_info();
        assert!(info.hash_matches, "actual={} expected={}", info.actual_sha256, info.expected_sha256);
        assert_eq!(info.rule_count, bundled_filter_rule_count());
        assert!(info.rule_count >= 200, "snapshot shrank unexpectedly: {}", info.rule_count);
        assert!(!info.source.is_empty());
    }

    #[test]
    fn parses_bundled_filters_blocks_ads_and_respects_exceptions() {
        let mgr = AdblockManager::new(None);
        let prefs = AdblockPreferences::default();

        // Standard ad/tracker requests blocked
        let r1 = mgr.should_block_request(
            &prefs,
            "t1",
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://news.example.com/article",
            "script",
        );
        assert!(r1.blocked);

        let r2 = mgr.should_block_request(
            &prefs,
            "t1",
            "https://doubleclick.net/pixel.gif",
            "https://news.example.com/article",
            "image",
        );
        assert!(r2.blocked);

        // Normal application scripts allowed
        let ok = mgr.should_block_request(
            &prefs,
            "t1",
            "https://cdn.example.com/app.bundle.js",
            "https://news.example.com/article",
            "script",
        );
        assert!(!ok.blocked);

        // Exception rules (@@||accounts.google.com^) and top-level document never blocked
        let exc = mgr.should_block_request(
            &prefs,
            "t1",
            "https://accounts.google.com/gsi/client",
            "https://app.example.com/",
            "script",
        );
        assert!(!exc.blocked);

        let top_doc = mgr.should_block_request(
            &prefs,
            "t1",
            "https://doubleclick.net/",
            "https://doubleclick.net/",
            "document",
        );
        assert!(!top_doc.blocked);

        let stats = mgr.tab_stats("t1", "https://news.example.com/article", &prefs);
        assert_eq!(stats.blocked_count, 2);
        assert_eq!(mgr.session_blocked_total(), 2);

        // Reset on top-level navigation
        mgr.set_tab_context("t1", "https://docs.example.org/", &prefs);
        let after_nav = mgr.tab_stats("t1", "https://docs.example.org/", &prefs);
        assert_eq!(after_nav.blocked_count, 0);
        assert_eq!(after_nav.host, "docs.example.org");
    }

    #[test]
    fn bypasses_localhost_whitelist_and_disabled_state() {
        let mgr = AdblockManager::new(None);
        let mut prefs = AdblockPreferences::default();

        // Local dev hosts bypass even for ad domains
        for local_src in [
            "http://localhost:3000/",
            "http://127.0.0.1:8080/dashboard",
            "http://[::1]:5173/",
        ] {
            let res = mgr.should_block_request(
                &prefs,
                "t_local",
                "https://www.google-analytics.com/analytics.js",
                local_src,
                "script",
            );
            assert!(!res.blocked, "expected bypass for {local_src}");
        }

        // Domain & subdomain whitelist bypass
        assert_eq!(add_whitelist(&mut prefs.whitelist, "HTTPS://Staging.Company.COM:8443/login").unwrap(), "staging.company.com");
        assert!(is_whitelisted("api.staging.company.com", &prefs.whitelist));
        assert!(!is_whitelisted("othercompany.com", &prefs.whitelist));

        let wl_res = mgr.should_block_request(
            &prefs,
            "t_wl",
            "https://doubleclick.net/ad.js",
            "https://api.staging.company.com/page",
            "script",
        );
        assert!(!wl_res.blocked);
        assert!(mgr.cosmetic_css_for_url(&prefs, "https://api.staging.company.com/page").is_none());

        // Non-whitelisted site receives cosmetic CSS
        let css = mgr.cosmetic_css_for_url(&prefs, "https://news.example.com/").unwrap();
        assert!(css.contains(".adsbygoogle"));
        assert!(css.contains("display: none !important"));
        let script = AdblockManager::build_cosmetic_inject_script(&css);
        assert!(script.contains("data-browserin-adblock"));

        // Toggling cosmetic_enabled=false disables cosmetic CSS
        prefs.cosmetic_enabled = false;
        assert!(mgr.cosmetic_css_for_url(&prefs, "https://news.example.com/").is_none());

        // Global disabled bypasses network blocking too
        prefs.enabled = false;
        let off_res = mgr.should_block_request(
            &prefs,
            "t_off",
            "https://doubleclick.net/ad.js",
            "https://news.example.com/",
            "script",
        );
        assert!(!off_res.blocked);
    }

    #[test]
    fn saves_and_reloads_serialized_engine_cache() {
        let dir = std::env::temp_dir().join(format!("browserin_adblock_{}", uuid::Uuid::new_v4().simple()));
        let cache = dir.join("adblock.dat");
        {
            let m1 = AdblockManager::new(Some(cache.clone()));
            let prefs = AdblockPreferences::default();
            assert!(
                m1.should_block_request(
                    &prefs,
                    "t1",
                    "https://doubleclick.net/ad.js",
                    "https://example.com/",
                    "script"
                )
                .blocked
            );
        }
        assert!(cache.exists());
        let m2 = AdblockManager::new(Some(cache));
        let prefs = AdblockPreferences::default();
        assert!(
            m2.should_block_request(
                &prefs,
                "t2",
                "https://doubleclick.net/ad.js",
                "https://example.com/",
                "script"
            )
            .blocked
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn blocks_ad_popups_bursts_and_non_auth_mini_windows_while_allowing_auth_and_links() {
        let mgr = AdblockManager::new(None);
        let prefs = AdblockPreferences::default();

        // 1. Non-user-initiated script popup blocked
        assert!(
            mgr.should_block_popup(
                &prefs,
                "t1",
                "https://docs.example.com/guide",
                "https://blog.example.com/",
                false,
                false,
                10_000,
            )
            .blocked
        );

        // 2. Known popunder / ad network popup blocked even if user clicked
        assert!(
            mgr.should_block_popup(
                &prefs,
                "t1",
                "https://popads.net/pop?zone=1",
                "https://movie.example.com/",
                true,
                true,
                11_000,
            )
            .blocked
        );

        // 3. Cross-origin sized mini-window for non-auth ad site blocked
        assert!(
            mgr.should_block_popup(
                &prefs,
                "t1",
                "https://random-ad-site.xyz/landing",
                "https://movie.example.com/",
                true,
                true,
                12_000,
            )
            .blocked
        );

        // 4. OAuth mini-window popup allowed cleanly
        assert!(
            !mgr.should_block_popup(
                &prefs,
                "t1",
                "https://accounts.google.com/o/oauth2/v2/auth?client_id=123",
                "https://app.example.com/",
                true,
                true,
                15_000,
            )
            .blocked
        );

        // 5. Cross-origin tab handling by AdblockLevel:
        //    - Aggressive (default): block cross-origin non-auth new tabs unless user clicked a real <a> link.
        let std_prefs = AdblockPreferences {
            level: AdblockLevel::Standard,
            ..prefs.clone()
        };
        assert!(
            !mgr.should_block_popup(
                &std_prefs,
                "t1",
                "https://docs.external-site.org/rust",
                "https://blog.example.com/",
                true,
                false,
                20_000,
            )
            .blocked
        );

        // Aggressive blocks unsolicited cross-origin popup (and keeps it in recent_blocked_popups)
        assert!(
            mgr.should_block_popup(
                &prefs,
                "t1",
                "https://random-rotator-ads.xyz/offer",
                "https://blog.example.com/",
                true,
                false,
                25_000,
            )
            .blocked
        );
        assert!(mgr
            .recent_blocked_popups("t1")
            .iter()
            .any(|u| u == "https://random-rotator-ads.xyz/offer"));

        // Aggressive allows cross-origin tab when preceded by an authentic visible <a href> click intent
        mgr.record_link_intent("t1", "https://docs.external-site.org/rust", 30_000);
        assert!(
            !mgr.should_block_popup(
                &prefs,
                "t1",
                "https://docs.external-site.org/rust",
                "https://blog.example.com/",
                true,
                false,
                30_100,
            )
            .blocked
        );

        // 6. Burst popup within < 1500ms of previous allowed popup blocked
        assert!(
            mgr.should_block_popup(
                &prefs,
                "t1",
                "https://another-site.org/",
                "https://blog.example.com/",
                true,
                false,
                30_400,
            )
            .blocked
        );

        // 7. Early shield script contains window.open & HTMLAnchorElement guards
        let shield = AdblockManager::build_popup_shield_script(&prefs);
        assert!(shield.contains("roletab_adblock_popup_blocked"));
        assert!(shield.contains("HTMLAnchorElement.prototype.click"));
    }
}
