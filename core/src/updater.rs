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
    pub release_url: Option<String>,
    pub asset_sha256: Option<String>,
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
    digest: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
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
                release_url: None,
                asset_sha256: None,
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
        release_url: None,
        asset_sha256: None,
        error: None,
    }
}

pub fn evaluate_trusted_windows_release(
    current_version: &str,
    release_json: &str,
    repository: &str,
) -> Result<UpdateCheckResult, String> {
    evaluate_stable_release(current_version, release_json, repository, TargetOs::Windows)
}

fn evaluate_stable_release(
    current_version: &str,
    release_json: &str,
    repository: &str,
    os: TargetOs,
) -> Result<UpdateCheckResult, String> {
    let release: GitHubRelease = serde_json::from_str(release_json).map_err(|e| e.to_string())?;
    let current = semver::Version::parse(current_version).map_err(|e| e.to_string())?;
    let latest = published_version(&release)
        .filter(|version| version.pre.is_empty())
        .ok_or("Expected a published stable release")?;
    update_from_release(current, Some((release, latest)), repository, os)
}

fn published_version(release: &GitHubRelease) -> Option<semver::Version> {
    let version = semver::Version::parse(release.tag_name.strip_prefix('v')?).ok()?;
    let is_prerelease = !version.pre.is_empty();
    (!release.draft && version.build.is_empty() && release.prerelease == is_prerelease)
        .then_some(version)
}

fn evaluate_preview_release(
    current_version: &str,
    release_json: &str,
    repository: &str,
    os: TargetOs,
) -> Result<UpdateCheckResult, String> {
    let current = semver::Version::parse(current_version).map_err(|e| e.to_string())?;
    let releases: Vec<GitHubRelease> =
        serde_json::from_str(release_json).map_err(|e| e.to_string())?;
    let latest = releases
        .into_iter()
        .filter_map(|release| published_version(&release).map(|version| (release, version)))
        .max_by(|left, right| left.1.cmp(&right.1));
    update_from_release(current, latest, repository, os)
}

fn update_from_release(
    current: semver::Version,
    selected: Option<(GitHubRelease, semver::Version)>,
    repository: &str,
    os: TargetOs,
) -> Result<UpdateCheckResult, String> {
    let mut result = UpdateCheckResult {
        current_version: current.to_string(),
        available: false,
        latest_version: None,
        release_notes: None,
        pub_date: None,
        download_url: None,
        asset_name: None,
        release_url: None,
        asset_sha256: None,
        error: None,
    };
    let Some((release, latest)) = selected else {
        return Ok(result);
    };
    result.latest_version = Some(latest.to_string());
    result.release_notes = release.body;
    result.pub_date = release.published_at;
    if latest <= current {
        return Ok(result);
    }

    let names: &[&str] = match os {
        TargetOs::Windows => &[
            "Browserin-win-x64-setup.exe",
            "Browserin-win-x64.exe",
            "Browserin-win-x64.zip",
        ],
        TargetOs::MacOs => &["Browserin-macos-arm64.dmg"],
        TargetOs::Linux => &["Browserin-linux-x64.deb"],
    };
    let asset = names
        .iter()
        .find_map(|name| release.assets.iter().find(|asset| asset.name == *name))
        .ok_or("The release has no matching desktop package")?;
    let expected_url = format!(
        "https://github.com/{repository}/releases/download/{}/{}",
        release.tag_name, asset.name
    );
    if asset.browser_download_url != expected_url {
        return Err("The release asset belongs to a different repository or version".into());
    }
    let digest = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .filter(|digest| digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("The release asset is missing a valid SHA-256 checksum")?;
    result.release_url = Some(format!(
        "https://github.com/{repository}/releases/tag/{}",
        release.tag_name
    ));
    result.download_url = Some(expected_url);
    result.asset_name = Some(asset.name.clone());
    result.asset_sha256 = Some(digest.to_ascii_lowercase());
    result.available = true;
    Ok(result)
}

pub fn check_latest_windows_release(
    current_version: &str,
    repository: &str,
) -> Result<UpdateCheckResult, String> {
    check_latest_release(current_version, repository, TargetOs::Windows)
}

pub fn check_latest_release(
    current_version: &str,
    repository: &str,
    os: TargetOs,
) -> Result<UpdateCheckResult, String> {
    use std::io::Read;
    use std::sync::Arc;
    use std::time::Duration;

    let current = semver::Version::parse(current_version).map_err(|e| e.to_string())?;
    let preview = !current.pre.is_empty();
    let path = if preview {
        "releases?per_page=10"
    } else {
        "releases/latest"
    };
    let endpoint = format!("https://api.github.com/repos/{repository}/{path}");
    let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
    let response = ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .redirects(0)
        .timeout(Duration::from_secs(10))
        .build()
        .get(&endpoint)
        .set("Accept", "application/vnd.github+json")
        .set("User-Agent", &format!("Browserin/{current_version}"))
        .call()
        .map_err(|e| e.to_string())?;
    if response.status() != 200 {
        return Err(format!(
            "Unexpected release service response ({})",
            response.status()
        ));
    }
    const MAX_METADATA: usize = 1024 * 1024;
    let mut json = String::new();
    response
        .into_reader()
        .take((MAX_METADATA + 1) as u64)
        .read_to_string(&mut json)
        .map_err(|e| e.to_string())?;
    if json.len() > MAX_METADATA {
        return Err("Release metadata exceeds the size limit".into());
    }
    if preview {
        evaluate_preview_release(current_version, &json, repository, os)
    } else {
        evaluate_stable_release(current_version, &json, repository, os)
    }
}

#[cfg(windows)]
pub fn verify_file_sha256(path: &std::path::Path, expected_hex: &str) -> Result<(), String> {
    use std::fs::File;
    use std::io::Read;
    use windows::Win32::Security::Cryptography::{
        BCryptCloseAlgorithmProvider, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash,
        BCryptHashData, BCryptOpenAlgorithmProvider, BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE,
        BCRYPT_SHA256_ALGORITHM,
    };

    let expected = expected_hex.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Format checksum pembaruan tidak valid.".into());
    }

    let mut file = File::open(path).map_err(|e| format!("Gagal membuka paket pembaruan: {e}"))?;
    unsafe {
        let mut alg = BCRYPT_ALG_HANDLE::default();
        BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_SHA256_ALGORITHM, None, Default::default())
            .ok()
            .map_err(|e| format!("Gagal menyiapkan verifikasi paket: {e}"))?;

        let mut hash = BCRYPT_HASH_HANDLE::default();
        let res = (|| -> Result<[u8; 32], String> {
            BCryptCreateHash(alg, &mut hash, None, None, 0)
                .ok()
                .map_err(|e| format!("Gagal memulai verifikasi paket: {e}"))?;

            let mut buf = [0_u8; 32 * 1024];
            loop {
                let n = file
                    .read(&mut buf)
                    .map_err(|e| format!("Gagal membaca paket pembaruan: {e}"))?;
                if n == 0 {
                    break;
                }
                BCryptHashData(hash, &buf[..n], 0)
                    .ok()
                    .map_err(|e| format!("Gagal memverifikasi paket pembaruan: {e}"))?;
            }

            let mut digest = [0_u8; 32];
            BCryptFinishHash(hash, &mut digest, 0)
                .ok()
                .map_err(|e| format!("Gagal menyelesaikan verifikasi paket: {e}"))?;
            Ok(digest)
        })();

        if !hash.is_invalid() {
            let _ = BCryptDestroyHash(hash);
        }
        let _ = BCryptCloseAlgorithmProvider(alg, 0);

        let digest = res?;
        let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        if actual != expected {
            return Err("Verifikasi integritas paket pembaruan gagal.".into());
        }
    }
    Ok(())
}

#[cfg(windows)]
pub fn download_windows_update(
    url: &str,
    dest: &std::path::Path,
    expected_sha256: Option<&str>,
    current_version: &str,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<(), String> {
    use std::fs::{self, File};
    use std::io::{Read, Write};
    use std::sync::Arc;
    use std::time::Duration;

    if !url.starts_with("https://") {
        return Err("URL pembaruan harus memakai HTTPS.".into());
    }
    let expected = expected_sha256
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("Checksum SHA-256 pembaruan tidak tersedia atau tidak valid.")?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
    let response = ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .redirects(5)
        .timeout(Duration::from_secs(60))
        .build()
        .get(url)
        .set("User-Agent", &format!("Browserin/{current_version}"))
        .call()
        .map_err(|e| e.to_string())?;
    if response.status() != 200 || !response.get_url().starts_with("https://") {
        return Err(format!(
            "Gagal mengunduh pembaruan (status {}).",
            response.status()
        ));
    }

    let total = response
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&n| n > 0);
    let part = dest.with_extension(format!("{}.part", uuid::Uuid::new_v4()));
    let mut file = File::create_new(&part).map_err(|e| e.to_string())?;

    let write_res = (|| -> Result<(), String> {
        let mut reader = response.into_reader();
        let mut buf = [0_u8; 32 * 1024];
        let mut written = 0_u64;
        let mut last_report = 0_u64;
        loop {
            let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            written = written.saturating_add(n as u64);
            if written - last_report >= 65_536 || total == Some(written) {
                last_report = written;
                on_progress(written, total);
            }
        }
        file.sync_all().map_err(|e| e.to_string())?;
        Ok(())
    })();

    drop(file);
    if let Err(err) = write_res.and_then(|_| verify_file_sha256(&part, expected)) {
        let _ = fs::remove_file(&part);
        return Err(err);
    }
    if let Err(err) = fs::rename(&part, dest) {
        let _ = fs::remove_file(&part);
        return Err(err.to_string());
    }
    on_progress(
        fs::metadata(dest).map(|m| m.len()).unwrap_or(total.unwrap_or(0)),
        total,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_repository_version_and_digest_before_offering_windows_update() {
        let repo = "insansimple/browserin";
        let digest = "ab".repeat(32);
        let json = serde_json::json!({
            "tag_name": "v1.1.0",
            "assets": [{
                "name": "Browserin-win-x64-setup.exe",
                "browser_download_url": "https://github.com/insansimple/browserin/releases/download/v1.1.0/Browserin-win-x64-setup.exe",
                "digest": format!("sha256:{digest}"),
            }],
        }).to_string();
        let release = evaluate_trusted_windows_release("1.1.0-rc.1", &json, repo).unwrap();
        assert!(release.available);
        assert_eq!(release.asset_sha256.as_deref(), Some(digest.as_str()));
        assert_eq!(
            release.release_url.as_deref(),
            Some("https://github.com/insansimple/browserin/releases/tag/v1.1.0")
        );
        assert!(
            !evaluate_trusted_windows_release("1.2.0", &json, repo)
                .unwrap()
                .available
        );
        assert!(evaluate_trusted_windows_release("1.0.9", &json, "other/browserin").is_err());
        assert!(evaluate_trusted_windows_release(
            "1.0.9",
            &json.replace(&digest, "unverified"),
            repo
        )
        .is_err());
    }

    #[test]
    fn native_updates_require_the_target_package_and_its_own_digest() {
        let repo = "insansimple/browserin";
        for (os, name) in [
            (TargetOs::Linux, "Browserin-linux-x64.deb"),
            (TargetOs::MacOs, "Browserin-macos-arm64.dmg"),
        ] {
            let json = serde_json::json!({
                "tag_name": "v2.0.1",
                "assets": [{
                    "name": name,
                    "browser_download_url": format!("https://github.com/{repo}/releases/download/v2.0.1/{name}"),
                    "digest": format!("sha256:{}", "cd".repeat(32)),
                }]
            }).to_string();
            let update = evaluate_stable_release("2.0.0", &json, repo, os).unwrap();
            assert_eq!(update.asset_name.as_deref(), Some(name));
            assert!(evaluate_trusted_windows_release("2.0.0", &json, repo).is_err());
            let invalid = json.replace("sha256:", "sha1:");
            assert!(evaluate_stable_release("2.0.0", &invalid, repo, os).is_err());
        }
    }

    #[test]
    fn preview_selects_the_latest_published_candidate() {
        let published = serde_json::json!({
            "tag_name": "v1.1.0-rc.2",
            "prerelease": true,
            "assets": [{
                "name": "Browserin-win-x64.zip",
                "browser_download_url": "https://github.com/insansimple/browserin/releases/download/v1.1.0-rc.2/Browserin-win-x64.zip",
                "digest": format!("sha256:{}", "ab".repeat(32)),
            }]
        });
        let releases = serde_json::json!([
            { "tag_name": "v1.1.0-rc.3", "prerelease": true, "draft": true },
            published,
            { "tag_name": "v1.0.9" }
        ]);
        let update = evaluate_preview_release(
            "1.1.0-rc.1",
            &releases.to_string(),
            "insansimple/browserin",
            TargetOs::Windows,
        )
        .unwrap();
        assert!(update.available);
        assert_eq!(update.latest_version.as_deref(), Some("1.1.0-rc.2"));
        assert!(
            !evaluate_preview_release("1.1.0-rc.1", "[]", "insansimple/browserin", TargetOs::Windows)
                .unwrap()
                .available
        );
    }

    #[cfg(windows)]
    #[test]
    fn verifies_file_sha256_and_rejects_non_https_downloads() {
        let dir = std::env::temp_dir().join(format!("browserin-sha-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sample.bin");
        std::fs::write(&file, b"abc").unwrap();
        let expected_abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verify_file_sha256(&file, expected_abc).is_ok());
        assert!(verify_file_sha256(&file, &"00".repeat(32)).is_err());
        for digest in [None, Some("broken")] {
            let err = download_windows_update(
                "https://example.invalid/update.exe", &file, digest, "1.1.0", |_, _| {},
            ).unwrap_err();
            assert!(err.contains("SHA-256"));
            assert_eq!(std::fs::read(&file).unwrap(), b"abc");
        }
        assert!(download_windows_update(
            "http://example.test/update.exe",
            &dir.join("out.exe"),
            Some(expected_abc),
            "1.1.0",
            |_, _| {}
        )
        .is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "requires HTTPS access to the public GitHub Releases API"]
    fn checks_live_windows_release_over_native_tls() {
        let update = check_latest_windows_release("0.0.0", "insansimple/browserin").unwrap();
        assert!(update.available);
        assert!(update.asset_sha256.is_some());
    }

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
        assert_eq!(
            up.asset_name.as_deref(),
            Some("Browserin-2.2.0-win-x64-setup.exe")
        );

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
            evaluate_github_release_for_os("2.1.0", multi, TargetOs::MacOs)
                .asset_name
                .as_deref(),
            Some("Browserin-2.3.0-universal.dmg")
        );
        assert_eq!(
            evaluate_github_release_for_os("2.1.0", multi, TargetOs::Linux)
                .asset_name
                .as_deref(),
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
            evaluate_github_release_for_os("1.0.0", dual_win, TargetOs::Windows)
                .asset_name
                .as_deref(),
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
