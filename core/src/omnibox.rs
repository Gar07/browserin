//! Address bar normalization (with Google search fallback) and suggestion builder.

use crate::history::HistoryEntry;
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    /// `search` (typed query/URL) or `history`.
    pub kind: String,
    pub url: String,
    pub title: String,
    pub favicon_url: Option<String>,
}

/// Checks if an address host (without scheme) targets `localhost` or a local/private IPv4 address.
pub fn is_local_or_private_host(raw: &str) -> bool {
    let host_port = raw.split('/').next().unwrap_or(raw);
    let host = host_port
        .strip_prefix('[')
        .and_then(|s| s.split(']').next())
        .unwrap_or_else(|| host_port.split(':').next().unwrap_or(host_port));

    if host.eq_ignore_ascii_case("localhost") || host == "::1" || host.ends_with(".local") {
        return true;
    }

    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return ip.is_loopback() || ip.is_private() || ip.is_link_local();
    }

    false
}

/// True when `input` (no scheme) is a single token shaped like `host.tld[:port][/path]`.
pub fn looks_like_domain(input: &str) -> bool {
    if input.chars().any(char::is_whitespace) {
        return false;
    }
    let authority = input.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit('@').next().unwrap_or("");
    let host = authority.split(':').next().unwrap_or("");
    if host.is_empty() || !host.contains('.') {
        return false;
    }
    if !host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
    {
        return false;
    }
    if host.parse::<Ipv4Addr>().is_ok() {
        return true;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.iter().any(|l| l.is_empty()) {
        return false;
    }
    let tld = labels.last().copied().unwrap_or("");
    tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())
}

/// Normalizes user-typed address bar input into a navigable `url::Url`,
/// routing non-URL search keywords directly to Google Search.
pub fn normalize_address_input(raw: &str) -> Result<url::Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL kosong".to_string());
    }
    if trimmed == "about:blank"
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("file:///")
    {
        return trimmed
            .parse::<url::Url>()
            .map_err(|e| format!("URL tidak valid: {e}"));
    }
    if is_local_or_private_host(trimmed) {
        return format!("http://{trimmed}")
            .parse::<url::Url>()
            .map_err(|e| format!("URL tidak valid: {e}"));
    }
    if looks_like_domain(trimmed) {
        if let Ok(u) = format!("https://{trimmed}").parse::<url::Url>() {
            return Ok(u);
        }
    }
    url::Url::parse_with_params("https://www.google.com/search", &[("q", trimmed)])
        .map_err(|e| format!("URL tidak valid: {e}"))
}

/// Builds suggestion rows: typed query first (when non-empty), then ranked per-profile history.
pub fn build_suggestions(query: &str, history: Vec<HistoryEntry>) -> Vec<Suggestion> {
    let q = query.trim();
    let mut items = Vec::with_capacity(history.len() + 1);
    if !q.is_empty() {
        items.push(Suggestion {
            kind: "search".into(),
            url: q.to_string(),
            title: q.to_string(),
            favicon_url: None,
        });
    }
    for e in history {
        items.push(Suggestion {
            kind: "history".into(),
            url: e.url,
            title: e.title,
            favicon_url: e.favicon_url,
        });
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_local_and_private_hosts_accurately() {
        assert!(is_local_or_private_host("localhost:3000/dashboard"));
        assert!(is_local_or_private_host("127.0.0.1:8080"));
        assert!(is_local_or_private_host("192.168.1.15/admin"));
        assert!(is_local_or_private_host("10.0.0.5:5173"));
        assert!(is_local_or_private_host("staging.local"));
        assert!(!is_local_or_private_host("example.com"));
        assert!(!is_local_or_private_host("8.8.8.8"));
    }

    #[test]
    fn normalize_address_input_handles_urls_and_keywords() {
        assert_eq!(
            normalize_address_input("about:blank").unwrap().as_str(),
            "about:blank"
        );
        assert_eq!(
            normalize_address_input("localhost:3000/login").unwrap().as_str(),
            "http://localhost:3000/login"
        );
        assert_eq!(
            normalize_address_input("192.168.10.25:8000").unwrap().as_str(),
            "http://192.168.10.25:8000/"
        );
        assert_eq!(
            normalize_address_input("example.com").unwrap().as_str(),
            "https://example.com/"
        );
        assert_eq!(
            normalize_address_input("github.com/rust-lang/rust").unwrap().as_str(),
            "https://github.com/rust-lang/rust"
        );
        assert_eq!(
            normalize_address_input("8.8.8.8").unwrap().as_str(),
            "https://8.8.8.8/"
        );
        assert_eq!(
            normalize_address_input("harga laptop murah").unwrap().as_str(),
            "https://www.google.com/search?q=harga+laptop+murah"
        );
        assert_eq!(
            normalize_address_input("rust").unwrap().as_str(),
            "https://www.google.com/search?q=rust"
        );
        assert!(normalize_address_input("   ").is_err());
    }

    #[test]
    fn builds_search_row_first_then_history() {
        let h = HistoryEntry {
            url: "https://github.com/".into(),
            title: "GitHub".into(),
            favicon_url: None,
            visit_count: 3,
            last_visit_ms: 100,
        };
        let items = build_suggestions("  git ", vec![h]);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].kind, "search");
        assert_eq!(items[1].kind, "history");
    }
}
