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

/// Persistent preferences for the built-in Ad Blocker engine.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdblockPreferences {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub cosmetic_enabled: bool,
    #[serde(default)]
    pub whitelist: Vec<String>,
}

impl Default for AdblockPreferences {
    fn default() -> Self {
        Self {
            enabled: true,
            cosmetic_enabled: true,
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
    let fp = bundled_filter_fingerprint().to_le_bytes();
    if let Some(cp) = cache_path {
        if let Ok(bytes) = std::fs::read(cp) {
            if bytes.len() > 16 && &bytes[..8] == CACHE_MAGIC && &bytes[8..16] == fp {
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
        let _ = std::fs::write(cp, blob);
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
        "adurl=",
        "/adserve",
        "/adclick",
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
        let mut map = self.tab_stats.lock().unwrap();
        map.insert(
            tab_id.to_string(),
            AdblockTabStats {
                tab_id: tab_id.to_string(),
                host,
                blocked_count: 0,
                whitelisted,
            },
        );
    }

    pub fn remove_tab_stats(&self, tab_id: &str) {
        self.tab_stats.lock().unwrap().remove(tab_id);
        self.last_popup_ms.lock().unwrap().remove(tab_id);
    }

    fn record_block_hit(&self, tab_id: &str, page_host: &str) {
        if !tab_id.is_empty() {
            let mut map = self.tab_stats.lock().unwrap();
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
            self.record_block_hit(tab_id, &page_host);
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
            let last = self.last_popup_ms.lock().unwrap().get(tab_id).copied();
            if last.is_some_and(|prev| now_ms.saturating_sub(prev) < 1500) {
                self.record_block_hit(tab_id, &page_host);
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
                        self.record_block_hit(tab_id, &page_host);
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

        // 4. Block third-party ad-tracker redirect URLs and non-auth cross-origin mini-windows.
        if (cross_origin && has_ad_redirect_signature(target_url))
            || (has_window_features && cross_origin && !auth_or_pay)
            || (target_url.trim().is_empty() || target_url.trim().eq_ignore_ascii_case("about:blank"))
                && !page_host.is_empty()
        {
            self.record_block_hit(tab_id, &page_host);
            return AdblockCheckResult {
                blocked: true,
                matched_filter: Some("popup:ad_window".into()),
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
try {{
  var vw = window.innerWidth || 0;
  var vh = window.innerHeight || 0;
  if (vw > 0 && vh > 0) {{
    var links = document.querySelectorAll('a[target="_blank"]');
    for (var i = 0; i < links.length; i++) {{
      var a = links[i];
      var cs = window.getComputedStyle(a);
      if (cs.position !== 'fixed' && cs.position !== 'absolute') continue;
      var r = a.getBoundingClientRect();
      if (r.width >= vw * 0.65 && r.height >= vh * 0.65) {{
        var txt = (a.textContent || '').trim();
        var op = parseFloat(cs.opacity || '1');
        if (op <= 0.05 || (txt.length === 0 && !a.querySelector('img,video,canvas,svg'))) {{
          a.style.setProperty('pointer-events', 'none', 'important');
        }}
      }}
    }}
  }}
}} catch (_) {{}}
}})();"#
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

        // 5. Normal user-clicked target="_blank" external link allowed (after burst cooldown)
        assert!(
            !mgr.should_block_popup(
                &prefs,
                "t1",
                "https://github.com/rust-lang/rust",
                "https://blog.example.com/",
                true,
                false,
                20_000,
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
                20_400,
            )
            .blocked
        );
    }
}
