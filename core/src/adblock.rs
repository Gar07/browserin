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

mod manager;
mod engine;
mod popup_guard;
mod cosmetic;
#[cfg(test)]
mod tests;