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

const SHA256_INITIAL_STATE: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
    0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256_compress(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut w = [0u32; 64];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([
            block[4 * i],
            block[4 * i + 1],
            block[4 * i + 2],
            block[4 * i + 3],
        ]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let mut a = state[0];
    let mut b = state[1];
    let mut c = state[2];
    let mut d = state[3];
    let mut e = state[4];
    let mut f = state[5];
    let mut g = state[6];
    let mut h = state[7];
    for i in 0..64 {
        let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = h
            .wrapping_add(sum1)
            .wrapping_add(ch)
            .wrapping_add(SHA256_K[i])
            .wrapping_add(w[i]);
        let sum0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = sum0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }
    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

/// SHA-256 streaming kecil tanpa dependensi tambahan, untuk memverifikasi
/// file pembaruan yang diunduh sebelum file tersebut dijalankan.
#[derive(Debug, Clone)]
pub struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffer_len: usize,
    total_len: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: SHA256_INITIAL_STATE,
            buffer: [0u8; 64],
            buffer_len: 0,
            total_len: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        while !data.is_empty() {
            let take = (64 - self.buffer_len).min(data.len());
            self.buffer[self.buffer_len..self.buffer_len + take]
                .copy_from_slice(&data[..take]);
            self.buffer_len += take;
            data = &data[take..];
            if self.buffer_len == 64 {
                let block = self.buffer;
                sha256_compress(&mut self.state, &block);
                self.buffer_len = 0;
            }
        }
    }

    fn push_padding_byte(&mut self, byte: u8) {
        self.buffer[self.buffer_len] = byte;
        self.buffer_len += 1;
        if self.buffer_len == 64 {
            let block = self.buffer;
            sha256_compress(&mut self.state, &block);
            self.buffer_len = 0;
        }
    }

    pub fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.push_padding_byte(0x80);
        while self.buffer_len != 56 {
            self.push_padding_byte(0);
        }
        for byte in bit_len.to_be_bytes() {
            self.push_padding_byte(byte);
        }
        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    pub fn finalize_hex(self) -> String {
        let digest = self.finalize();
        let mut hex = String::with_capacity(64);
        for byte in digest {
            hex.push_str(&format!("{byte:02x}"));
        }
        hex
    }
}

/// SHA-256 satu kali jalan untuk data kecil (dipakai test dan pemeriksaan cepat).
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize_hex()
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
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let msg = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(
            sha256_hex(msg),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // Streaming dengan potongan ganjil harus sama dengan satu kali jalan.
        let mut hasher = Sha256::new();
        for chunk in msg.chunks(7) {
            hasher.update(chunk);
        }
        assert_eq!(
            hasher.finalize_hex(),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // 1.000.000 byte 'a' dalam potongan 8192 byte.
        let mut big = Sha256::new();
        let block = [b'a'; 8192];
        for _ in 0..122 {
            big.update(&block);
        }
        big.update(&block[..576]);
        assert_eq!(
            big.finalize_hex(),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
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
