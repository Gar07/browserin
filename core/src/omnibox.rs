//! Address bar normalization (with Google search fallback) and suggestion builder.

use crate::bookmarks::BookmarkEntry;
use crate::history::HistoryEntry;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::net::Ipv4Addr;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    /// `search` (typed query/URL), `bookmark`, or `history`.
    pub kind: String,
    pub url: String,
    pub title: String,
    pub favicon_url: Option<String>,
    #[serde(default)]
    pub target_profile_id: Option<String>,
}

/// Search engine used for omnibox queries that are not URLs (audit item 16).
/// `None` disables outbound search entirely: non-URL input is then an error
/// instead of being sent to a search provider.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SearchEngine {
    #[default]
    Google,
    Bing,
    DuckDuckGo,
    None,
}

impl SearchEngine {
    pub fn label(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::Bing => "Bing",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::None => "Tanpa Pencarian",
        }
    }

    /// Search URL for `query`, or `None` when search is disabled.
    pub fn search_url(self, query: &str) -> Option<String> {
        let base = match self {
            Self::Google => "https://www.google.com/search",
            Self::Bing => "https://www.bing.com/search",
            Self::DuckDuckGo => "https://duckduckgo.com/",
            Self::None => return None,
        };
        url::Url::parse_with_params(base, &[("q", query)])
            .ok()
            .map(|u| u.to_string())
    }

    pub fn all() -> [SearchEngine; 4] {
        [Self::Google, Self::Bing, Self::DuckDuckGo, Self::None]
    }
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

fn is_explicit_local_fs_path(s: &str) -> bool {
    let bytes = s.as_bytes();
    let has_win_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    has_win_drive || s.starts_with("\\\\") || s.starts_with('/')
}

/// Normalizes user-typed address bar input into a navigable `url::Url`,
/// routing non-URL search keywords to Google Search (legacy default; see
/// [`normalize_address_input_with_engine`]).
pub fn normalize_address_input(raw: &str) -> Result<url::Url, String> {
    normalize_address_input_with_engine(raw, SearchEngine::Google)
}

/// Like [`normalize_address_input`], but non-URL input goes to `engine`
/// (audit item 16). With [`SearchEngine::None`] non-URL input is rejected
/// instead of being sent anywhere.
pub fn normalize_address_input_with_engine(
    raw: &str,
    engine: SearchEngine,
) -> Result<url::Url, String> {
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
    let unquoted = trimmed.trim_matches('"');
    if is_explicit_local_fs_path(unquoted) {
        let p = std::path::Path::new(unquoted);
        if !crate::media_viewer::is_browser_viewable_file(p) {
            return Err("Tipe berkas lokal tidak didukung untuk dibuka di browser".to_string());
        }
        return url::Url::from_file_path(p)
            .map_err(|_| "Path berkas lokal tidak valid".to_string());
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
    let search = engine
        .search_url(trimmed)
        .ok_or_else(|| "Pencarian dinonaktifkan: ketik URL lengkap.".to_string())?;
    search
        .parse::<url::Url>()
        .map_err(|e| format!("URL tidak valid: {e}"))
}

/// Builds suggestion rows: typed query first (when non-empty), then bookmarks, then history.
pub fn build_suggestions_with_bookmarks(
    query: &str,
    bookmarks: Vec<BookmarkEntry>,
    history: Vec<HistoryEntry>,
) -> Vec<Suggestion> {
    let q = query.trim();
    let mut items = Vec::with_capacity(bookmarks.len() + history.len() + 1);
    if !q.is_empty() {
        items.push(Suggestion {
            kind: "search".into(),
            url: q.to_string(),
            title: q.to_string(),
            favicon_url: None,
            target_profile_id: None,
        });
    }
    let mut seen_urls = HashSet::new();
    for b in bookmarks {
        seen_urls.insert(b.url.clone());
        items.push(Suggestion {
            kind: "bookmark".into(),
            url: b.url,
            title: b.title,
            favicon_url: b.favicon_url,
            target_profile_id: b.target_profile_id,
        });
    }
    for e in history {
        if seen_urls.contains(&e.url) {
            continue;
        }
        items.push(Suggestion {
            kind: "history".into(),
            url: e.url,
            title: e.title,
            favicon_url: e.favicon_url,
            target_profile_id: None,
        });
    }
    items
}

/// Builds suggestion rows: typed query first (when non-empty), then ranked per-profile history.
pub fn build_suggestions(query: &str, history: Vec<HistoryEntry>) -> Vec<Suggestion> {
    build_suggestions_with_bookmarks(query, Vec::new(), history)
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
        assert_eq!(
            normalize_address_input(r#""C:\Users\QA\Documents\manual.pdf""#).unwrap().as_str(),
            "file:///C:/Users/QA/Documents/manual.pdf"
        );
        assert!(normalize_address_input(r"C:\Tools\setup.exe").is_err());
    }

    #[test]
    fn search_engine_selection_routes_queries_and_none_disables_search() {
        assert_eq!(
            normalize_address_input_with_engine("harga laptop", SearchEngine::Bing)
                .unwrap()
                .as_str(),
            "https://www.bing.com/search?q=harga+laptop"
        );
        assert_eq!(
            normalize_address_input_with_engine("harga laptop", SearchEngine::DuckDuckGo)
                .unwrap()
                .as_str(),
            "https://duckduckgo.com/?q=harga+laptop"
        );
        // Search disabled: plain queries are rejected, URLs still work.
        assert!(normalize_address_input_with_engine("harga laptop", SearchEngine::None).is_err());
        assert_eq!(
            normalize_address_input_with_engine("example.com", SearchEngine::None)
                .unwrap()
                .as_str(),
            "https://example.com/"
        );
        assert_eq!(SearchEngine::None.search_url("x"), None);
        assert_eq!(SearchEngine::default(), SearchEngine::Google);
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

        let b = BookmarkEntry {
            id: "b1".into(),
            title: "GitHub Staging".into(),
            url: "https://github.com/".into(),
            folder: "Umum".into(),
            target_profile_id: Some("p_admin".into()),
            profile_only: false,
            favicon_url: None,
            created_at: 1,
            updated_at: 1,
        };
        let h_dup = HistoryEntry {
            url: "https://github.com/".into(),
            title: "GitHub".into(),
            favicon_url: None,
            visit_count: 5,
            last_visit_ms: 200,
        };
        let h_other = HistoryEntry {
            url: "https://gitlab.com/".into(),
            title: "GitLab".into(),
            favicon_url: None,
            visit_count: 2,
            last_visit_ms: 150,
        };
        let mixed = build_suggestions_with_bookmarks("git", vec![b], vec![h_dup, h_other]);
        assert_eq!(mixed.len(), 3);
        assert_eq!(mixed[0].kind, "search");
        assert_eq!(mixed[1].kind, "bookmark");
        assert_eq!(mixed[1].target_profile_id.as_deref(), Some("p_admin"));
        assert_eq!(mixed[2].kind, "history");
        assert_eq!(mixed[2].url, "https://gitlab.com/");
    }
}
