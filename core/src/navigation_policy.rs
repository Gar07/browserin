//! Top-frame navigation scheme policy (audit item 8).
//!
//! Web pages must not be able to navigate the top frame (or open a new
//! window) to arbitrary schemes. The allowlist for direct navigation is
//! `http`, `https`, `about`, and `blob`. `file:` is only allowed when the
//! navigation was initiated by the user through Browserin's own UI
//! (omnibox, Open File menu, local media) — never from page content.
//! Other external schemes (`mailto:`, `tel:`, custom handlers, ...) are
//! never opened directly; the desktop shell asks the user first and only
//! then hands the URL to the operating system. Known-dangerous or
//! non-navigable schemes (`data:`, `javascript:`, ...) are cancelled
//! silently.

/// Classification of a URL scheme for top-frame navigation decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopFrameScheme {
    /// `http`, `https`, `about`, `blob` — may navigate directly.
    Web,
    /// `file:` — only allowed for user-initiated navigations.
    File,
    /// `mailto:`, `tel:`, `magnet:`, custom application schemes, ... —
    /// requires an explicit user confirmation before hand-off to the OS.
    External,
    /// `data:`, `javascript:`, `vbscript:`, browser-internal or malformed
    /// schemes — always cancelled.
    Blocked,
}

/// What the desktop shell should do with a top-frame navigation (or a
/// new-window request) to `url`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopFrameDecision {
    Allow,
    Cancel,
    /// Cancel the in-browser navigation and ask the user whether to hand
    /// the URL to the operating-system handler instead.
    ExternalPrompt,
}

/// Extracts and lower-cases the scheme of `url`, validating that it is a
/// syntactically plausible URI scheme. Returns `None` for relative or
/// malformed references.
pub fn scheme_of(url: &str) -> Option<String> {
    let (scheme, _) = url.trim().split_once(':')?;
    let mut chars = scheme.chars();
    let first = chars.next()?;
    if !first.is_ascii_alphabetic()
        || !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    Some(scheme.to_ascii_lowercase())
}

/// Classifies the scheme of `url` for top-frame navigation policy.
pub fn classify_top_frame_scheme(url: &str) -> TopFrameScheme {
    match scheme_of(url).as_deref() {
        Some("http" | "https" | "about" | "blob") => TopFrameScheme::Web,
        Some("file") => TopFrameScheme::File,
        Some(
            "data" | "javascript" | "vbscript" | "chrome" | "chrome-extension" | "devtools"
            | "view-source",
        ) => TopFrameScheme::Blocked,
        Some(_) => TopFrameScheme::External,
        None => TopFrameScheme::Blocked,
    }
}

/// Decides a top-frame navigation.
///
/// - `is_user_initiated`: the platform reports the navigation was started
///   by a user gesture inside the page (link click / form submit).
/// - `is_expected_user_navigation`: Browserin's own UI asked to load this
///   exact URL (omnibox submit, Open File menu, local media tab). The
///   desktop shell records these ahead of time in
///   `TabWebView::navigate`; this is the signal that makes `file:` legal.
pub fn decide_top_frame_navigation(
    url: &str,
    is_user_initiated: bool,
    is_expected_user_navigation: bool,
) -> TopFrameDecision {
    match classify_top_frame_scheme(url) {
        TopFrameScheme::Web => TopFrameDecision::Allow,
        TopFrameScheme::File => {
            if is_user_initiated || is_expected_user_navigation {
                TopFrameDecision::Allow
            } else {
                TopFrameDecision::Cancel
            }
        }
        TopFrameScheme::External => TopFrameDecision::ExternalPrompt,
        TopFrameScheme::Blocked => TopFrameDecision::Cancel,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_schemes_are_allowed() {
        for url in [
            "https://example.com/path?q=1",
            "http://localhost:8080/",
            "about:blank",
            "about:srcdoc",
            "blob:https://example.com/550e8400-e29b-41d4-a716-446655440000",
            "HTTPS://EXAMPLE.COM/UPPER",
        ] {
            assert_eq!(
                decide_top_frame_navigation(url, false, false),
                TopFrameDecision::Allow,
                "{url}"
            );
        }
    }

    #[test]
    fn file_scheme_requires_user_initiation() {
        // Page-initiated navigation to a local file: cancelled.
        assert_eq!(
            decide_top_frame_navigation("file:///C:/Windows/win.ini", false, false),
            TopFrameDecision::Cancel
        );
        // Browserin UI asked for this exact URL (omnibox / Open File): allowed.
        assert_eq!(
            decide_top_frame_navigation("file:///C:/Docs/report.pdf", false, true),
            TopFrameDecision::Allow
        );
        // Platform-reported user gesture: allowed.
        assert_eq!(
            decide_top_frame_navigation("file:///C:/Docs/report.pdf", true, false),
            TopFrameDecision::Allow
        );
    }

    #[test]
    fn external_schemes_require_confirmation() {
        for url in [
            "mailto:someone@example.com",
            "tel:+1234567890",
            "magnet:?xt=urn:btih:0123456789abcdef",
            "myapp-handler://open?id=1",
            "sms:+1234567890?&body=hi",
        ] {
            assert_eq!(
                decide_top_frame_navigation(url, true, false),
                TopFrameDecision::ExternalPrompt,
                "{url}"
            );
        }
    }

    #[test]
    fn dangerous_schemes_are_cancelled_even_when_user_initiated() {
        for url in [
            "data:text/html,<script>alert(1)</script>",
            "javascript:alert(1)",
            "vbscript:msgbox(1)",
            "chrome://settings",
            "devtools://devtools/bundled/inspector.html",
            "view-source:https://example.com/",
        ] {
            assert_eq!(
                decide_top_frame_navigation(url, true, true),
                TopFrameDecision::Cancel,
                "{url}"
            );
        }
    }

    #[test]
    fn malformed_urls_are_blocked() {
        for url in ["", "   ", "no-scheme-path", "/relative/path", "://missing-scheme"] {
            assert_eq!(
                decide_top_frame_navigation(url, false, true),
                TopFrameDecision::Cancel,
                "{url:?}"
            );
        }
    }

    #[test]
    fn scheme_extraction_validates_syntax() {
        assert_eq!(
            scheme_of("HTTPS://example.com").as_deref(),
            Some("https")
        );
        assert_eq!(scheme_of("custom+v1.2-scheme://x").as_deref(), Some("custom+v1.2-scheme"));
        assert_eq!(scheme_of("1http://example.com"), None);
        assert_eq!(scheme_of("ht tp://example.com"), None);
        assert_eq!(scheme_of("https//example.com"), None);
    }
}
