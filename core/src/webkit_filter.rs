//! Network rules shared by the WebKitGTK and WKWebView adapters.

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::adblock::{normalize_adblock_domain, AdblockPreferences, BUNDLED_FILTER_LIST};

fn domain_pattern(domain: &str) -> Option<String> {
    if domain.is_empty()
        || !domain
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'))
    {
        return None;
    }
    Some(format!(
        r"^https?://([^/:@]+\.)?{}\.?[:/]",
        domain.replace('.', r"\.")
    ))
}

/// A site exception acts on the top-level host and all its subdomains.
pub fn exception_domain(url: &str) -> Option<String> {
    let domain = normalize_adblock_domain(url).ok()?;
    domain_pattern(&domain)?;
    Some(domain)
}

/// Use the domain rules from the bundled list. Path, cosmetic, and popup
/// rules have different semantics in WebKit and stay in the full blocker.
pub fn rules(prefs: &AdblockPreferences) -> Value {
    let mut blocked = BTreeSet::new();
    let mut allowed = BTreeSet::new();
    for line in BUNDLED_FILTER_LIST.lines() {
        if let Some(pattern) = line
            .strip_prefix("@@||")
            .and_then(|host| host.strip_suffix('^'))
            .and_then(domain_pattern)
        {
            allowed.insert(pattern);
        } else if let Some(pattern) = line
            .strip_prefix("||")
            .and_then(|host| {
                host.strip_suffix('^')
                    .or_else(|| host.strip_suffix("^$third-party"))
            })
            .and_then(domain_pattern)
        {
            blocked.insert(pattern);
        }
    }

    let mut rules = Vec::new();
    rules.extend(blocked.into_iter().map(|pattern| {
        json!({
            "trigger": { "url-filter": pattern, "load-type": ["third-party"] },
            "action": { "type": "block" }
        })
    }));
    rules.extend(allowed.into_iter().map(|pattern| {
        json!({
            "trigger": { "url-filter": pattern },
            "action": { "type": "ignore-previous-rules" }
        })
    }));
    let top_urls = ["localhost", "127.0.0.1", "0.0.0.0"]
        .into_iter()
        .filter_map(domain_pattern)
        .chain(std::iter::once(r"^https?://\[::1\][:/]".to_owned()))
        .chain(
            prefs
                .whitelist
                .iter()
                .filter_map(|host| domain_pattern(host)),
        )
        .collect::<Vec<_>>();
    rules.push(json!({
        "trigger": { "url-filter": ".*", "if-top-url": top_urls },
        "action": { "type": "ignore-previous-rules" }
    }));
    Value::Array(rules)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_bundled_third_party_rules_and_appends_site_exceptions() {
        let prefs = AdblockPreferences {
            whitelist: vec!["example.test".into(), "invalid[rule".into()],
            ..Default::default()
        };
        let rules = rules(&prefs);
        let rules = rules.as_array().unwrap();
        let doubleclick = domain_pattern("doubleclick.net").unwrap();
        assert!(rules
            .iter()
            .any(|rule| rule["trigger"]["url-filter"] == doubleclick
                && rule["trigger"]["load-type"] == json!(["third-party"])
                && rule["action"]["type"] == "block"));
        let auth = domain_pattern("accounts.google.com").unwrap();
        assert!(rules
            .iter()
            .any(|rule| rule["trigger"]["url-filter"] == auth
                && rule["action"]["type"] == "ignore-previous-rules"));
        let exception = &rules.last().unwrap()["trigger"]["if-top-url"];
        assert!(exception
            .as_array()
            .unwrap()
            .contains(&json!(r"^https?://([^/:@]+\.)?example\.test\.?[:/]")));
        assert!(!exception.to_string().contains("invalid"));
        assert_eq!(
            exception_domain("https://EXAMPLE.TEST:8000/path").as_deref(),
            Some("example.test")
        );
        assert_eq!(exception_domain("http://app.localhost:8000"), None);
    }
}
