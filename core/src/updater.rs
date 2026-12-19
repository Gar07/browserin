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
    pub checksums_url: Option<String>,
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
                checksums_url: None,
                error: Some(err.to_string()),
            };
        }
    };

    let latest_version = rel.tag_name.trim_start_matches(['v', 'V']).to_string();
    let available = is_newer_semver(current_version, &latest_version);

    // Fail closed: bila tidak ada aset untuk platform ini, jangan pernah
    // jatuh ke aset pertama (berisiko installer platform lain / file asing).
    let preferred = rel
        .assets
        .iter()
        .filter(|a| asset_priority_for_os(&a.name, target_os) > 0)
        .max_by_key(|a| asset_priority_for_os(&a.name, target_os));

    let checksums_url = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
        .map(|a| a.browser_download_url.clone());

    let error = if available && preferred.is_none() {
        let platform = match target_os {
            TargetOs::Windows => "Windows",
            TargetOs::MacOs => "macOS",
            TargetOs::Linux => "Linux",
        };
        Some(format!(
            "Tidak ada aset rilis untuk {platform} pada v{latest_version}"
        ))
    } else {
        None
    };

    UpdateCheckResult {
        current_version: current_version.to_string(),
        available,
        latest_version: Some(latest_version),
        release_notes: rel.body,
        pub_date: rel.published_at,
        download_url: preferred.map(|a| a.browser_download_url.clone()),
        asset_name: preferred.map(|a| a.name.clone()),
        checksums_url,
        error,
    }
}


/// Nama file aman yang hanya mengambil komponen nama file terakhir dari
/// nama aset, sehingga traversal path (../ atau backslash) tidak pernah lolos.
pub fn sanitize_asset_file_name(asset_name: &str) -> String {
    let base = asset_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim();
    if base.is_empty() || base == "." || base == ".." {
        return "browserin-update.exe".to_string();
    }
    base.to_string()
}

/// Cari hash SHA-256 (hex huruf kecil) untuk asset_name di dalam teks
/// SHA256SUMS.txt format sha256sum (hash lalu nama file per baris).
/// Mengembalikan None bila entri tidak ada atau hash tidak valid.
pub fn expected_sha256_for_asset(sums_text: &str, asset_name: &str) -> Option<String> {
    let target = sanitize_asset_file_name(asset_name);
    for line in sums_text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some(idx) = line.find(|c: char| c.is_whitespace()) else {
            continue;
        };
        let hash = &line[..idx];
        let listed = line[idx..].trim().trim_start_matches('*').trim();
        if sanitize_asset_file_name(listed) != target {
            continue;
        }
        if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

mod sha256;
pub use sha256::{sha256_hex, Sha256};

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
        let up = evaluate_github_release_for_os("2.1.0", json, TargetOs::Windows);
        assert!(up.available);
        assert_eq!(up.latest_version.as_deref(), Some("2.2.0"));
        assert_eq!(up.asset_name.as_deref(), Some("Browserin-2.2.0-win-x64-setup.exe"));

        assert!(!evaluate_github_release_for_os("2.2.0", json, TargetOs::Windows).available);
        assert!(!evaluate_github_release_for_os("2.3.0", json, TargetOs::Windows).available);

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


    #[test]
    fn parses_expected_sha256_from_sums_text() {
        let sums = "\
BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD  Browserin-1.0.10-win-x64-setup.exe
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 *Browserin-1.0.10-win-x64.zip
";
        assert_eq!(
            expected_sha256_for_asset(sums, "Browserin-1.0.10-win-x64-setup.exe").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(
            expected_sha256_for_asset(sums, "Browserin-1.0.10-win-x64.zip").as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
        assert_eq!(
            expected_sha256_for_asset(sums, "Browserin-1.0.10-win-x64.exe"),
            None
        );
        // Nama dengan jalur asing tetap dicocokkan hanya pada nama filenya.
        assert_eq!(
            expected_sha256_for_asset(sums, "../evil/Browserin-1.0.10-win-x64.zip").as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
    }

    #[test]
    fn sanitizes_asset_file_names() {
        assert_eq!(sanitize_asset_file_name("a/b/c-setup.exe"), "c-setup.exe");
        assert_eq!(sanitize_asset_file_name("a\\b\\c-setup.exe"), "c-setup.exe");
        assert_eq!(sanitize_asset_file_name(".."), "browserin-update.exe");
        assert_eq!(sanitize_asset_file_name(""), "browserin-update.exe");
        assert_eq!(
            sanitize_asset_file_name("SHA256SUMS.txt"),
            "SHA256SUMS.txt"
        );
    }

    #[test]
    fn never_falls_back_to_other_platform_asset() {
        let json = r#"{
            "tag_name": "v3.0.0",
            "assets": [
                { "name": "Browserin-3.0.0-universal.dmg", "browser_download_url": "https://example.test/mac.dmg" },
                { "name": "SHA256SUMS.txt", "browser_download_url": "https://example.test/SHA256SUMS.txt" }
            ]
        }"#;
        let up = evaluate_github_release_for_os("2.0.0", json, TargetOs::Windows);
        assert!(up.available);
        assert_eq!(up.download_url, None);
        assert_eq!(up.asset_name, None);
        assert!(up.error.is_some());
        assert_eq!(
            up.checksums_url.as_deref(),
            Some("https://example.test/SHA256SUMS.txt")
        );
    }
}