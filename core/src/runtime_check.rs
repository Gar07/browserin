/// Minimum supported Edge WebView2 major version.
pub const MIN_WEBVIEW2_MAJOR: u32 = 109;

/// Parses the major version number from a WebView2 version string (e.g., `"131.0.2903.112"`).
pub fn parse_webview2_major(version: &str) -> Option<u32> {
    version.trim().split('.').next()?.parse::<u32>().ok()
}

/// Validates that an installed WebView2 version string satisfies `min_major`.
pub fn validate_webview2_version(version: &str, min_major: u32) -> Result<u32, String> {
    let major = parse_webview2_major(version)
        .ok_or_else(|| format!("Versi WebView2 Runtime tidak terbaca: '{version}'"))?;
    if major < min_major {
        return Err(format!(
            "Versi WebView2 Runtime ({version}) terlalu lama. Minimal versi {min_major}.x."
        ));
    }
    Ok(major)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_validates_webview2_versions() {
        assert_eq!(parse_webview2_major("131.0.2903.112"), Some(131));
        assert_eq!(parse_webview2_major(" 109.0.1518.78 "), Some(109));
        assert_eq!(parse_webview2_major(""), None);
        assert_eq!(parse_webview2_major("abc.1.2"), None);

        assert_eq!(validate_webview2_version("131.0.2903.112", MIN_WEBVIEW2_MAJOR), Ok(131));
        assert!(validate_webview2_version("95.0.1020.44", MIN_WEBVIEW2_MAJOR).is_err());
        assert!(validate_webview2_version("invalid", MIN_WEBVIEW2_MAJOR).is_err());
    }
}
