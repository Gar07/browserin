//! Platform-neutral GitHub Release / updater manifest evaluation and progress helpers.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub available: bool,
    pub latest_version: Option<String>,
    pub release_notes: Option<String>,
    pub pub_date: Option<String>,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub error: Option<String>,
}

/// Computes bounded integer download percentage (`0..=100`) when total byte length is known.
pub fn compute_download_percent(downloaded_bytes: u64, total_bytes: Option<u64>) -> Option<u8> {
    let total = total_bytes?;
    if total == 0 {
        return None;
    }
    let pct = ((downloaded_bytes.saturating_mul(100)) / total).min(100);
    Some(pct as u8)
}

/// Returns true when `candidate` is strictly newer than `current` using semantic major.minor.patch.
pub fn is_newer_semver(current: &str, candidate: &str) -> bool {
    let parse_triple = |raw: &str| -> Option<(u64, u64, u64)> {
        let clean = raw.trim().trim_start_matches(['v', 'V']);
        let mut parts = clean.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next().unwrap_or("0").parse().ok()?;
        let patch_str = parts.next().unwrap_or("0").split('-').next().unwrap_or("0");
        let patch = patch_str.parse().ok()?;
        Some((major, minor, patch))
    };

    match (parse_triple(current), parse_triple(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    Windows,
    MacOs,
    Linux,
}

pub fn current_target_os() -> TargetOs {
    #[cfg(target_os = "macos")]
    {
        TargetOs::MacOs
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        TargetOs::Linux
    }
    #[cfg(windows)]
    {
        TargetOs::Windows
    }
}

/// Evaluates a GitHub `/releases/latest` JSON payload for the active platform.
pub fn evaluate_github_release(current_version: &str, release_json: &str) -> UpdateCheckResult {
    evaluate_github_release_for_os(current_version, release_json, current_target_os())
}

fn asset_priority_for_os(name: &str, target_os: TargetOs) -> u8 {
    let n = name.to_ascii_lowercase();
    match target_os {
        TargetOs::Windows => {
            if n.ends_with("-setup.exe") || n.ends_with("_setup.exe") {
                3
            } else if n.ends_with(".exe") {
                2
            } else if n.ends_with("-win-x64.zip") || n.ends_with(".zip") {
                1
            } else {
                0
            }
        }
        TargetOs::MacOs => {
            if n.ends_with(".dmg") {
                2
            } else if n.contains("macos") || n.contains("darwin") {
                1
            } else {
                0
            }
        }
        TargetOs::Linux => {
            if n.ends_with(".appimage") {
                3
            } else if n.ends_with(".deb") {
                2
            } else if n.contains("linux") {
                1
            } else {
                0
            }
        }
    }
}

/// Evaluates a GitHub `/releases/latest` JSON payload selecting the matching installer/archive for `target_os`.
pub fn evaluate_github_release_for_os(
    current_version: &str,
    release_json: &str,
    target_os: TargetOs,
) -> UpdateCheckResult {
    let rel: GitHubRelease = match serde_json::from_str(release_json) {
        Ok(r) => r,
        Err(err) => {
            return UpdateCheckResult {
                current_version: current_version.to_string(),
                available: false,
                latest_version: None,
                release_notes: None,
                pub_date: None,
                download_url: None,
                asset_name: None,
                error: Some(err.to_string()),
            };
        }
    };

    let latest_version = rel.tag_name.trim_start_matches(['v', 'V']).to_string();
    let available = is_newer_semver(current_version, &latest_version);

    let preferred = rel
        .assets
        .iter()
        .filter(|a| asset_priority_for_os(&a.name, target_os) > 0)
        .max_by_key(|a| asset_priority_for_os(&a.name, target_os))
        .or_else(|| rel.assets.first());

    UpdateCheckResult {
        current_version: current_version.to_string(),
        available,
        latest_version: Some(latest_version),
        release_notes: rel.body,
        pub_date: rel.published_at,
        download_url: preferred.map(|a| a.browser_download_url.clone()),
        asset_name: preferred.map(|a| a.name.clone()),
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_github_release_and_rejects_downgrades() {
        let json = r#"{
            "tag_name": "v2.2.0",
            "body": "Native Windows release",
            "published_at": "2026-12-06T00:00:00Z",
            "assets": [
                { "name": "Browserin-2.2.0-win-x64-setup.exe", "browser_download_url": "https://example.test/setup.exe" }
            ]
        }"#;
        let up = evaluate_github_release("2.1.0", json);
        assert!(up.available);
        assert_eq!(up.latest_version.as_deref(), Some("2.2.0"));
        assert_eq!(up.asset_name.as_deref(), Some("Browserin-2.2.0-win-x64-setup.exe"));

        assert!(!evaluate_github_release("2.2.0", json).available);
        assert!(!evaluate_github_release("2.3.0", json).available);

        let multi = r#"{
            "tag_name": "v2.3.0",
            "assets": [
                { "name": "Browserin-2.3.0-setup.exe", "browser_download_url": "https://example.test/win.exe" },
                { "name": "Browserin-2.3.0-universal.dmg", "browser_download_url": "https://example.test/mac.dmg" },
                { "name": "Browserin-2.3.0-x86_64.AppImage", "browser_download_url": "https://example.test/linux.AppImage" }
            ]
        }"#;
        assert_eq!(
            evaluate_github_release_for_os("2.1.0", multi, TargetOs::MacOs).asset_name.as_deref(),
            Some("Browserin-2.3.0-universal.dmg")
        );
        assert_eq!(
            evaluate_github_release_for_os("2.1.0", multi, TargetOs::Linux).asset_name.as_deref(),
            Some("Browserin-2.3.0-x86_64.AppImage")
        );

        let dual_win = r#"{
            "tag_name": "v1.1.0",
            "assets": [
                { "name": "Browserin-win-x64.exe", "browser_download_url": "https://example.test/portable.exe" },
                { "name": "Browserin-win-x64.zip", "browser_download_url": "https://example.test/portable.zip" },
                { "name": "Browserin-win-x64-setup.exe", "browser_download_url": "https://example.test/setup.exe" }
            ]
        }"#;
        assert_eq!(
            evaluate_github_release_for_os("1.0.0", dual_win, TargetOs::Windows).asset_name.as_deref(),
            Some("Browserin-win-x64-setup.exe")
        );
    }

    #[test]
    fn computes_download_percent_cleanly() {
        assert_eq!(compute_download_percent(0, None), None);
        assert_eq!(compute_download_percent(1024, Some(0)), None);
        assert_eq!(compute_download_percent(500, Some(1000)), Some(50));
        assert_eq!(compute_download_percent(1500, Some(1000)), Some(100));
    }
}
