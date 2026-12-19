use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

use crate::state::TabEntry;

/// High-contrast preset palette for profile role badges (WCAG legible with white text).
pub const PROFILE_COLOR_PRESETS: &[&str] = &[
    "#b91c1c", // Crimson
    "#1d4ed8", // Royal Blue
    "#0f766e", // Teal
    "#6d28d9", // Violet
    "#b45309", // Amber Brown
    "#047857", // Emerald
    "#be185d", // Rose
    "#334155", // Slate
];

pub const EPHEMERAL_BADGE_COLOR: &str = "#4b5563";

/// Per-profile network proxy protocol (`direct` leaves OS/default network direct).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProxyMode {
    #[default]
    Direct,
    Http,
    Socks5,
}

/// Validates and converts `(ProxyMode, raw_addr)` into an explicit proxy `url::Url` for WebView2.
pub fn build_profile_proxy_url(
    mode: &ProxyMode,
    raw_addr: Option<&str>,
) -> Result<Option<url::Url>, String> {
    if *mode == ProxyMode::Direct {
        return Ok(None);
    }
    let trimmed = raw_addr.unwrap_or("").trim();
    if trimmed.is_empty() {
        return Err("Alamat proxy wajib diisi (contoh: 127.0.0.1:8080)".to_string());
    }
    let without_scheme = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .or_else(|| trimmed.strip_prefix("socks5://"))
        .or_else(|| trimmed.strip_prefix("socks5h://"))
        .unwrap_or(trimmed);

    let scheme = match mode {
        ProxyMode::Direct => return Ok(None),
        ProxyMode::Http => "http",
        ProxyMode::Socks5 => "socks5",
    };
    let candidate = format!("{scheme}://{without_scheme}");
    let parsed = url::Url::parse(&candidate)
        .map_err(|_| "Format alamat proxy tidak valid (gunakan host:port)".to_string())?;
    if parsed.host_str().is_none() || parsed.port().is_none() {
        return Err("Alamat proxy harus menyertakan host dan port (contoh: 127.0.0.1:8080)".to_string());
    }
    Ok(Some(parsed))
}

/// Per-profile DNS resolver mode (Chromium/WebView2 DoH or OS system default).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DnsMode {
    #[default]
    System,
    Cloudflare,
    Google,
    Quad9,
    AdGuard,
    Custom,
}

impl DnsMode {
    pub fn label(&self) -> &'static str {
        match self {
            DnsMode::System => "Sistem",
            DnsMode::Cloudflare => "Cloudflare",
            DnsMode::Google => "Google",
            DnsMode::Quad9 => "Quad9",
            DnsMode::AdGuard => "AdGuard",
            DnsMode::Custom => "Custom",
        }
    }

    pub fn preset_template(&self) -> Option<&'static str> {
        match self {
            DnsMode::System | DnsMode::Custom => None,
            DnsMode::Cloudflare => Some("https://cloudflare-dns.com/dns-query"),
            DnsMode::Google => Some("https://dns.google/dns-query{?dns}"),
            DnsMode::Quad9 => Some("https://dns.quad9.net/dns-query"),
            DnsMode::AdGuard => Some("https://dns.adguard-dns.com/dns-query"),
        }
    }
}

/// Validates and resolves `(DnsMode, custom_template)` into a DoH URI template (`None` = OS DNS).
pub fn resolve_profile_dns_template(
    mode: &DnsMode,
    custom_template: Option<&str>,
) -> Result<Option<String>, String> {
    if let Some(preset) = mode.preset_template() {
        return Ok(Some(preset.to_string()));
    }
    if *mode == DnsMode::System {
        return Ok(None);
    }

    let trimmed = custom_template.unwrap_or("").trim();
    if trimmed.is_empty() {
        return Err("URL DoH custom wajib diisi (contoh: https://dns.nextdns.io/...)".to_string());
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err("URL DoH tidak boleh mengandung spasi".to_string());
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let check_target = with_scheme.replace("{?dns}", "");
    let parsed = url::Url::parse(&check_target)
        .map_err(|_| "Format URL DoH tidak valid (gunakan https://...)".to_string())?;
    if parsed.scheme() != "https" {
        return Err("Server DoH wajib menggunakan protokol https://".to_string());
    }
    if parsed.host_str().is_none() {
        return Err("Host URL DoH tidak valid".to_string());
    }
    Ok(Some(with_scheme))
}

/// Merges `dns_over_https` into an existing WebView2 `Local State` JSON string without
/// dropping unrelated browser state keys (`None` sets explicit `"off"` to restore OS DNS).
pub fn apply_doh_to_local_state_json(
    existing_json: Option<&str>,
    template: Option<&str>,
) -> Result<String, String> {
    let mut root: serde_json::Value = existing_json
        .filter(|raw| !raw.trim().is_empty())
        .and_then(|raw| serde_json::from_str(raw).ok())
        .filter(|v: &serde_json::Value| v.is_object())
        .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new()));

    let map = root
        .as_object_mut()
        .ok_or_else(|| "Root Local State harus berupa objek JSON".to_string())?;

    let doh_value = match template {
        Some(tpl) => serde_json::json!({
            "mode": "secure",
            "templates": tpl,
        }),
        None => serde_json::json!({
            "mode": "off",
            "templates": "",
        }),
    };
    map.insert("dns_over_https".to_string(), doh_value);
    serde_json::to_string(&root).map_err(|e| e.to_string())
}

/// Resolves the Chromium/WebView2 `Local State` path per OS (`EBWebView/Local State` on Windows,
/// `<profile_dir>/Local State` for CEF/Chromium on Unix).
pub fn webview_local_state_path(profile_dir: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        profile_dir.join("EBWebView").join("Local State")
    }
    #[cfg(not(windows))]
    {
        profile_dir.join("Local State")
    }
}

/// Writes per-profile DoH configuration into the engine's `Local State` JSON file
/// before initialization or after its browser process has exited.
pub fn write_profile_local_state_dns(
    profile_dir: &Path,
    template: Option<&str>,
) -> Result<(), String> {
    let local_state_path = webview_local_state_path(profile_dir);
    let parent = local_state_path
        .parent()
        .ok_or_else(|| "Path Local State tidak memiliki direktori induk".to_string())?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let existing = std::fs::read_to_string(&local_state_path).ok();
    let updated = apply_doh_to_local_state_json(existing.as_deref(), template)?;
    crate::persist::write_atomic(&local_state_path, updated.as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(())
}

mod store;
mod cache;
#[cfg(test)]
mod tests;
pub use store::{ProfileRecord, ProfileSummary, normalize_profile_default_url, sanitize_profile_key, default_color_for_name, normalize_profile_color, profile_data_dir, load_profile_names, load_profiles_store, load_profiles_store_result, save_profiles_store, sync_profiles_store, validate_profile_name, create_profile_record, update_profile_record, update_profile_dns_record, set_default_profile_record, touch_profile_last_used, remove_profile_record, find_profile_record, dir_size_bytes};
pub use cache::{CACHE_ONLY_SUBDIRS, CacheClearStats, profile_cache_size_bytes, clear_profile_cache_dirs, should_auto_clear_profile_cache, clear_closed_profile_disk_data, build_profile_summaries, delete_dir_with_retry};