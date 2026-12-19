use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::state::{DownloadEngineKind, DownloadEntry, DownloadStatus};

pub const MIN_SEGMENT_CHUNK_BYTES: u64 = 256 * 1024;

/// Serializes every `downloads.json` write (snapshot clone + atomic write).
/// Background worker threads and UI-thread manager calls persist from
/// different threads; without this a slower stale snapshot could finish
/// writing after a newer one and overwrite it.
static DOWNLOAD_PERSIST_LOCK: Mutex<()> = Mutex::new(());

fn lock_download_persist() -> std::sync::MutexGuard<'static, ()> {
    DOWNLOAD_PERSIST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Builds a Windows `SHFileOperationW` double-null-terminated UTF-16 path string,
/// stripping extended `\\?\` prefixes and rejecting empty or drive-root paths.
pub fn build_recycle_bin_double_null_path(path: &Path) -> Result<Vec<u16>, String> {
    if path.as_os_str().is_empty() {
        return Err("Path kosong tidak dapat dipindahkan ke Recycle Bin".to_string());
    }
    let abs = std::path::absolute(path)
        .map_err(|e| format!("Gagal memproses path berkas: {e}"))?;
    let raw = abs.to_string_lossy();
    let trimmed = raw
        .strip_prefix(r"\\?\")
        .unwrap_or(&raw)
        .trim_end_matches(['\\', '/']);
    let bytes = trimmed.as_bytes();
    let is_drive_root = bytes.len() == 2 && bytes[1] == b':';
    if trimmed.is_empty() || is_drive_root {
        return Err("Path root atau kosong tidak boleh dihapus".to_string());
    }
    let mut wide: Vec<u16> = trimmed.encode_utf16().collect();
    wide.push(0);
    wide.push(0);
    Ok(wide)
}

/// Moves a file or directory to the OS Recycle Bin / Trash instead of permanently deleting it.
pub fn move_path_to_recycle_bin(path: &Path) -> Result<(), String> {
    if path.as_os_str().is_empty() || !path.exists() {
        return Ok(());
    }
    let wide = build_recycle_bin_double_null_path(path)?;

    #[cfg(all(windows, not(test)))]
    {
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::{
            FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE,
            SHFILEOPSTRUCTW, SHFileOperationW,
        };

        let mut op = SHFILEOPSTRUCTW {
            wFunc: FO_DELETE,
            pFrom: PCWSTR::from_raw(wide.as_ptr()),
            fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
            ..Default::default()
        };
        let res = unsafe { SHFileOperationW(&mut op) };
        if res != 0 || op.fAnyOperationsAborted.as_bool() {
            return Err(format!("Gagal memindahkan ke Recycle Bin (kode {res})"));
        }
        Ok(())
    }

    #[cfg(test)]
    {
        let _ = wide;
        if path.is_dir() {
            fs::remove_dir_all(path)
                .map_err(|e| format!("Gagal membersihkan folder uji: {e}"))?;
        } else {
            fs::remove_file(path)
                .map_err(|e| format!("Gagal membersihkan berkas uji: {e}"))?;
        }
        Ok(())
    }

    #[cfg(all(not(windows), not(test)))]
    {
        let _ = wide;
        Err("Pemindahan ke Trash/Recycle Bin belum didukung di OS ini".to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByteSegment {
    pub index: u8,
    pub start: u64,
    pub end: u64,
}

impl ByteSegment {
    pub fn len(&self) -> u64 {
        self.end.saturating_sub(self.start).saturating_add(1)
    }

    pub fn is_empty(&self) -> bool {
        self.start > self.end
    }
}

#[derive(Debug, Clone)]
pub struct HttpProbeInfo {
    pub final_url: String,
    pub status: u16,
    pub total_bytes: Option<u64>,
    pub supports_range: bool,
    pub suggested_name: Option<String>,
    /// `ETag` validator observed during probing (audit item 11).
    pub etag: Option<String>,
    /// `Last-Modified` validator observed during probing (audit item 11).
    pub last_modified: Option<String>,
}

#[derive(Clone)]
pub struct SegmentedDownloadRequest {
    pub dl_id: Option<String>,
    pub tab_id: String,
    pub profile_id: String,
    pub profile_name: String,
    pub profile_color: String,
    pub is_ephemeral: bool,
    pub url: String,
    pub target_dir: PathBuf,
    pub file_name_override: Option<String>,
    pub total_bytes: Option<u64>,
    pub supports_range: bool,
    pub threads: u8,
    pub cookie_header: Option<String>,
    pub user_agent: Option<String>,
    pub proxy_url: Option<String>,
    pub probe_before_start: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SegmentProgressState {
    start: u64,
    end: u64,
    done: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SegmentedPartMeta {
    url: String,
    total_bytes: Option<u64>,
    supports_range: bool,
    segments: Vec<SegmentProgressState>,
    /// Validators captured at probe time; resumed segments must keep
    /// matching them or the download restarts single-stream (item 11).
    #[serde(default)]
    etag: Option<String>,
    #[serde(default)]
    last_modified: Option<String>,
}

struct DownloadControl {
    pause: AtomicBool,
    cancel: AtomicBool,
    purge: AtomicBool,
}

impl DownloadControl {
    fn new() -> Self {
        Self {
            pause: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            purge: AtomicBool::new(false),
        }
    }
}

#[derive(Default)]
struct SpeedTracker {
    samples: HashMap<String, (u64, u64, u64)>, // id -> (last_bytes, last_ms, smoothed_bps)
}

impl SpeedTracker {
    fn update(&mut self, id: &str, received: u64, now_ms: u64) -> u64 {
        let bps = match self.samples.get(id).copied() {
            Some((prev_b, prev_ms, prev_bps)) => {
                let dt_ms = now_ms.saturating_sub(prev_ms);
                if dt_ms >= 200 {
                    let delta = received.saturating_sub(prev_b);
                    let inst = delta.saturating_mul(1000) / dt_ms;
                    if prev_bps == 0 {
                        inst
                    } else {
                        (prev_bps * 3 + inst * 2) / 5
                    }
                } else {
                    return prev_bps;
                }
            }
            None => 0,
        };
        self.samples.insert(id.to_string(), (received, now_ms, bps));
        bps
    }

    fn remove(&mut self, id: &str) {
        self.samples.remove(id);
    }
}

/// Manages persistent download history, WebView telemetry, and multi-thread segmented HTTP downloads.
pub struct DownloadManager {
    store_path: PathBuf,
    entries: Arc<Mutex<Vec<DownloadEntry>>>,
    controls: Arc<Mutex<HashMap<String, Arc<DownloadControl>>>>,
    speed_tracker: Arc<Mutex<SpeedTracker>>,
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn unix_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn part_file_path(dest_path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.part", dest_path.display()))
}

pub fn part_meta_path(dest_path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.part.meta.json", dest_path.display()))
}

/// Sanitizes a profile name so it is valid as a single cross-platform folder segment.
pub fn sanitize_windows_folder_name(raw: &str) -> String {
    let replaced: String = raw
        .trim()
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            other => other,
        })
        .collect();
    let trimmed = replaced.trim_matches(|c| c == ' ' || c == '.');
    if trimmed.is_empty() {
        "Default".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Resolves the destination directory for a download, optionally grouped under `Browserin/<Profile>`.
pub fn resolve_download_target_dir(
    base_downloads_dir: &Path,
    profile_name: &str,
    group_by_profile: bool,
) -> PathBuf {
    if group_by_profile {
        base_downloads_dir
            .join("Browserin")
            .join(sanitize_windows_folder_name(profile_name))
    } else {
        base_downloads_dir.to_path_buf()
    }
}

/// Resolves a collision-free file path in `target_dir` checking both final and `.part` files.
pub fn resolve_unique_download_path(target_dir: &Path, raw_file_name: &str) -> PathBuf {
    let clean_name = sanitize_windows_folder_name(
        Path::new(raw_file_name)
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("download.bin"),
    );
    let safe_name = if clean_name == "Default" && raw_file_name.trim().is_empty() {
        "download.bin".to_string()
    } else {
        clean_name
    };

    let occupied = |p: &Path| p.exists() || part_file_path(p).exists();
    let candidate = target_dir.join(&safe_name);
    if !occupied(&candidate) {
        return candidate;
    }

    let path_obj = Path::new(&safe_name);
    let stem = path_obj
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("download");
    let ext = path_obj.extension().and_then(|s| s.to_str());

    for index in 1..=9999_u32 {
        let next_name = match ext {
            Some(e) if !e.is_empty() => format!("{stem} ({index}).{e}"),
            _ => format!("{stem} ({index})"),
        };
        let next_path = target_dir.join(next_name);
        if !occupied(&next_path) {
            return next_path;
        }
    }

    target_dir.join(format!("{stem}_{}", Uuid::new_v4().simple()))
}

/// Splits `total_bytes` into balanced inclusive `[start, end]` byte ranges bounded by `min_chunk_bytes`.
pub fn plan_segments(total_bytes: u64, thread_count: u8, min_chunk_bytes: u64) -> Vec<ByteSegment> {
    if total_bytes == 0 {
        return Vec::new();
    }
    let min_chunk = min_chunk_bytes.max(1);
    let max_by_size = (total_bytes / min_chunk).max(1);
    let n = u64::from(thread_count.clamp(1, 16)).min(max_by_size) as usize;
    if n <= 1 {
        return vec![ByteSegment {
            index: 0,
            start: 0,
            end: total_bytes - 1,
        }];
    }

    let base = total_bytes / n as u64;
    let rem = total_bytes % n as u64;
    let mut out = Vec::with_capacity(n);
    let mut cur = 0_u64;
    for i in 0..n {
        let len = base + if (i as u64) < rem { 1 } else { 0 };
        let end = cur + len - 1;
        out.push(ByteSegment {
            index: i as u8,
            start: cur,
            end,
        });
        cur = end + 1;
    }
    out
}

pub fn format_bytes_human(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_speed_human(bps: u64) -> String {
    format!("{}/s", format_bytes_human(bps))
}

pub fn compute_eta_secs(received: u64, total: Option<u64>, speed_bps: u64) -> Option<u64> {
    let tot = total?;
    if speed_bps == 0 || received >= tot {
        return None;
    }
    Some((tot - received) / speed_bps)
}

pub fn format_eta_human(secs: u64) -> String {
    if secs < 60 {
        format!("{secs} dtk")
    } else if secs < 3600 {
        format!("{}m {}d", secs / 60, secs % 60)
    } else {
        format!("{}j {}m", secs / 3600, (secs % 3600) / 60)
    }
}

pub fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let slash_pos = header_val.rfind('/')?;
    let total_str = header_val[slash_pos + 1..].trim();
    if total_str == "*" {
        return None;
    }
    total_str.parse::<u64>().ok()
}

/// Parses a `Content-Range: bytes <start>-<end>/<total>` header into
/// `(start, end, total)`; `total` is `None` for `*`. Also accepts the
/// unsatisfiable form `bytes */<total>`, reported as `(u64::MAX, 0, total)`.
pub fn parse_content_range(header_val: &str) -> Option<(u64, u64, Option<u64>)> {
    let rest = header_val.trim().strip_prefix("bytes")?.trim();
    let (range_part, total_part) = rest.split_once('/')?;
    let total = parse_content_range_total(header_val);
    if range_part.trim() == "*" {
        return Some((u64::MAX, 0, total));
    }
    let (start_s, end_s) = range_part.split_once('-')?;
    let start: u64 = start_s.trim().parse().ok()?;
    let end: u64 = end_s.trim().parse().ok()?;
    if end < start {
        return None;
    }
    let _ = total_part;
    Some((start, end, total))
}

/// True when both URLs parse and share scheme, host, and port (audit
/// item 11 cookie scoping: cookies only ever go to the download origin).
pub fn same_origin_str(a: &str, b: &str) -> bool {
    let (Ok(ua), Ok(ub)) = (url::Url::parse(a), url::Url::parse(b)) else {
        return false;
    };
    ua.scheme() == ub.scheme()
        && ua.host_str() == ub.host_str()
        && ua.port_or_known_default() == ub.port_or_known_default()
}

/// True when navigating from `from` to `to` downgrades HTTPS to HTTP.
pub fn is_https_downgrade(from: &str, to: &str) -> bool {
    let parse = |s: &str| url::Url::parse(s).ok().map(|u| u.scheme().to_string());
    matches!((parse(from), parse(to)), (Some(f), Some(t)) if f == "https" && t == "http")
}

fn resolve_redirect_url(current: &str, location: &str) -> Option<String> {
    url::Url::parse(current).ok()?.join(location).ok().map(|u| u.to_string())
}

fn is_redirect_status(code: u16) -> bool {
    matches!(code, 301 | 302 | 303 | 307 | 308)
}

/// Errors from [`call_following_redirects`]: transport-level failures map
/// back to the original `ureq::Error`; guard violations (HTTPS downgrade,
/// redirect loops, bad locations) are terminal messages.
#[derive(Debug)]
pub(crate) enum RedirectGuardError {
    Ureq(Box<ureq::Error>),
    Message(String),
}

/// Executes a request built by `make_request(url, scoped_cookie)`, manually
/// following up to 10 redirects (audit item 11): HTTPS→HTTP downgrades are
/// rejected, and the `Cookie` header is dropped as soon as a redirect
/// leaves the original download origin. The agent must be built with
/// redirects disabled ([`build_http_agent`] does this).
pub(crate) fn call_following_redirects<F>(
    start_url: &str,
    cookie_header: Option<&str>,
    mut make_request: F,
) -> Result<ureq::Response, RedirectGuardError>
where
    F: FnMut(&str, Option<&str>) -> ureq::Request,
{
    let mut current = start_url.to_string();
    let mut cookie = cookie_header.map(str::to_string);
    for hop in 0..=10_u32 {
        let resp_result = make_request(&current, cookie.as_deref()).call();
        let location = match &resp_result {
            Ok(resp) if is_redirect_status(resp.status()) => {
                resp.header("Location").map(str::to_string)
            }
            Err(ureq::Error::Status(code, resp)) if is_redirect_status(*code) => {
                resp.header("Location").map(str::to_string)
            }
            _ => None,
        };
        let Some(location) = location else {
            return resp_result.map_err(|e| RedirectGuardError::Ureq(Box::new(e)));
        };
        if hop == 10 {
            return Err(RedirectGuardError::Message(
                "Terlalu banyak redirect unduhan (maks. 10).".to_string(),
            ));
        }
        let Some(next) = resolve_redirect_url(&current, &location) else {
            return Err(RedirectGuardError::Message(format!(
                "Lokasi redirect tidak valid: {location}"
            )));
        };
        if is_https_downgrade(&current, &next) {
            return Err(RedirectGuardError::Message(
                "Redirect HTTPS ke HTTP ditolak demi keamanan unduhan.".to_string(),
            ));
        }
        if !same_origin_str(start_url, &next) {
            cookie = None;
        }
        current = next;
    }
    Err(RedirectGuardError::Message(
        "Terlalu banyak redirect unduhan (maks. 10).".to_string(),
    ))
}

pub fn parse_content_disposition_filename(header_val: &str) -> Option<String> {
    for part in header_val.split(';') {
        let p = part.trim();
        if let Some(rest) = p.strip_prefix("filename*=").or_else(|| p.strip_prefix("FILENAME*=")) {
            let v = rest.trim().trim_matches('"');
            let decoded = v.split("''").nth(1).unwrap_or(v);
            let clean = percent_decode_utf8(decoded);
            let fname = clean.trim();
            if !fname.is_empty() {
                return Some(sanitize_windows_folder_name(fname));
            }
        }
    }
    for part in header_val.split(';') {
        let p = part.trim();
        if let Some(rest) = p.strip_prefix("filename=").or_else(|| p.strip_prefix("FILENAME=")) {
            let fname = rest.trim().trim_matches('"');
            if !fname.is_empty() {
                return Some(sanitize_windows_folder_name(fname));
            }
        }
    }
    None
}

pub(crate) fn percent_decode_utf8(raw: &str) -> String {
    let mut bytes = Vec::with_capacity(raw.len());
    let src = raw.as_bytes();
    let mut i = 0;
    while i < src.len() {
        if src[i] == b'%' && i + 2 < src.len() {
            if let Ok(hex) = std::str::from_utf8(&src[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    bytes.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        bytes.push(src[i]);
        i += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn infer_filename_from_url(url_str: &str) -> String {
    if let Ok(u) = url::Url::parse(url_str) {
        if let Some(last) = u.path_segments().and_then(|mut s| s.rfind(|seg| !seg.trim().is_empty())) {
            let decoded = percent_decode_utf8(last);
            let clean = sanitize_windows_folder_name(&decoded);
            if !clean.is_empty() && clean != "Default" {
                return clean;
            }
        }
    }
    "download.bin".to_string()
}

/// Resolves a `.torrent` file name from `url_str`, falling back to `torrent_name` when the URL lacks `.torrent`.
pub fn infer_torrent_save_filename(url_str: &str, torrent_name: &str) -> String {
    let from_url = infer_filename_from_url(url_str);
    if from_url.to_ascii_lowercase().ends_with(".torrent") {
        return from_url;
    }
    let clean_base = if torrent_name.trim().is_empty() {
        "unduhan".to_string()
    } else {
        sanitize_windows_folder_name(torrent_name)
    };
    if clean_base.to_ascii_lowercase().ends_with(".torrent") {
        clean_base
    } else {
        format!("{clean_base}.torrent")
    }
}

const DEFAULT_BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

pub(crate) fn build_http_agent(proxy_url: Option<&str>, overall_timeout_secs: Option<u64>) -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new()
        .map_err(|e| format!("Gagal inisialisasi TLS: {e}"))?;
    let mut builder = ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(20))
        .timeout_write(Duration::from_secs(20))
        // Redirects are followed manually (see `call_following_redirects`)
        // so cookie scoping + HTTPS-downgrade rejection apply per hop.
        .redirects(0);
    if let Some(secs) = overall_timeout_secs {
        builder = builder.timeout(Duration::from_secs(secs));
    }
    if let Some(px) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        let proxy = ureq::Proxy::new(px).map_err(|e| format!("Proxy tidak valid: {e}"))?;
        builder = builder.proxy(proxy);
    }
    Ok(builder.build())
}

fn rename_with_retry(src: &Path, dest: &Path, attempts: u32, delay: Duration) -> std::io::Result<()> {
    let mut last_err = None;
    for i in 0..attempts {
        match fs::rename(src, dest) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if i + 1 < attempts {
                    std::thread::sleep(delay);
                }
            }
        }
    }
    Err(last_err.unwrap_or_else(|| std::io::Error::other("rename gagal")))
}

pub(crate) fn apply_common_headers(
    mut req: ureq::Request,
    cookie_header: Option<&str>,
    user_agent: Option<&str>,
) -> ureq::Request {
    if let Some(ua) = user_agent.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.set("User-Agent", ua);
    } else {
        req = req.set("User-Agent", DEFAULT_BROWSER_UA);
    }
    if let Some(ck) = cookie_header.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.set("Cookie", ck);
    }
    req.set("Accept", "*/*").set("Accept-Encoding", "identity")
}

/// Probes an HTTP(S) URL for size, Range capability, and filename (`HEAD` -> `GET Range: 0-0` -> plain `GET`).
pub fn probe_http_download(
    url_str: &str,
    cookie_header: Option<&str>,
    user_agent: Option<&str>,
    proxy_url: Option<&str>,
) -> Result<HttpProbeInfo, String> {
    let agent = build_http_agent(proxy_url, Some(15))?;
    let head_res = match call_following_redirects(url_str, cookie_header, |u, ck| {
        apply_common_headers(agent.head(u), ck, user_agent)
    }) {
        Ok(r) => Ok(r),
        Err(RedirectGuardError::Ureq(e)) => Err(*e),
        Err(RedirectGuardError::Message(m)) => return Err(m),
    };

    let header_opt = |resp: &ureq::Response, name: &str| {
        resp.header(name)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let (status, final_url, content_len, accept_ranges, content_disp, etag_head, lm_head) =
        match head_res {
            Ok(resp) => (
                resp.status(),
                resp.get_url().to_string(),
                resp.header("Content-Length")
                    .and_then(|s| s.trim().parse::<u64>().ok())
                    .filter(|&v| v > 0),
                resp.header("Accept-Ranges")
                    .is_some_and(|v| v.to_ascii_lowercase().contains("bytes")),
                resp.header("Content-Disposition")
                    .and_then(parse_content_disposition_filename),
                header_opt(&resp, "ETag"),
                header_opt(&resp, "Last-Modified"),
            ),
            Err(ureq::Error::Status(code, resp))
                if matches!(code, 400 | 403 | 404 | 405 | 406 | 501) =>
            {
                (
                    code,
                    resp.get_url().to_string(),
                    None,
                    false,
                    resp.header("Content-Disposition")
                        .and_then(parse_content_disposition_filename),
                    header_opt(&resp, "ETag"),
                    header_opt(&resp, "Last-Modified"),
                )
            }
            Err(ureq::Error::Status(code, _)) => {
                return Err(format!("HTTP {code}"));
            }
            Err(e) => return Err(format!("Gagal probe: {e}")),
        };

    let head_ok = (status < 400).then(|| HttpProbeInfo {
        final_url: final_url.clone(),
        status,
        total_bytes: content_len,
        supports_range: accept_ranges,
        suggested_name: content_disp.clone(),
        etag: etag_head.clone(),
        last_modified: lm_head.clone(),
    });

    // Step 2: GET Range: bytes=0-0 verifies genuine 206 Range support & size even when HEAD omits/fakes it
    let range_res = match call_following_redirects(url_str, cookie_header, |u, ck| {
        apply_common_headers(agent.get(u).set("Range", "bytes=0-0"), ck, user_agent)
    }) {
        Ok(r) => Ok(r),
        Err(RedirectGuardError::Ureq(e)) => Err(*e),
        Err(RedirectGuardError::Message(m)) => {
            if let Some(info) = head_ok {
                return Ok(info);
            }
            return Err(m);
        }
    };
    match range_res {
        Ok(resp) => {
            let st = resp.status();
            let f_url = resp.get_url().to_string();
            let cr_total = resp
                .header("Content-Range")
                .and_then(parse_content_range_total)
                .filter(|&v| v > 0);
            let cl = resp
                .header("Content-Length")
                .and_then(|s| s.trim().parse::<u64>().ok())
                .filter(|&v| v > 0);
            let disp = resp
                .header("Content-Disposition")
                .and_then(parse_content_disposition_filename)
                .or(content_disp);
            let supports_range = st == 206
                || (st < 400
                    && resp
                        .header("Accept-Ranges")
                        .is_some_and(|v| v.to_ascii_lowercase().contains("bytes"))
                    && accept_ranges);
            let total = if st == 206 {
                cr_total.or(content_len)
            } else {
                cl.or(cr_total).or(content_len)
            };
            return Ok(HttpProbeInfo {
                final_url: f_url,
                status: st,
                total_bytes: total,
                supports_range,
                suggested_name: disp,
                etag: header_opt(&resp, "ETag").or_else(|| etag_head.clone()),
                last_modified: header_opt(&resp, "Last-Modified")
                    .or_else(|| lm_head.clone()),
            });
        }
        Err(ureq::Error::Status(400 | 403 | 404 | 405 | 406 | 416 | 501, _)) =>
        {
            if let Some(info) = head_ok {
                return Ok(info);
            }
        }
        Err(ureq::Error::Status(code, _)) => {
            if let Some(info) = head_ok {
                return Ok(info);
            }
            return Err(format!("HTTP {code}"));
        }
        Err(e) => {
            if let Some(info) = head_ok {
                return Ok(info);
            }
            return Err(format!("Gagal probe: {e}"));
        }
    }

    // Step 3: Plain GET (no Range) for servers that reject both HEAD and Range: bytes=0-0
    let plain_res = match call_following_redirects(url_str, cookie_header, |u, ck| {
        apply_common_headers(agent.get(u), ck, user_agent)
    }) {
        Ok(r) => Ok(r),
        Err(RedirectGuardError::Ureq(e)) => Err(*e),
        Err(RedirectGuardError::Message(m)) => return Err(m),
    };
    match plain_res {
        Ok(resp) => {
            let st = resp.status();
            let f_url = resp.get_url().to_string();
            let cl = resp
                .header("Content-Length")
                .and_then(|s| s.trim().parse::<u64>().ok())
                .filter(|&v| v > 0);
            let disp = resp
                .header("Content-Disposition")
                .and_then(parse_content_disposition_filename)
                .or(content_disp);
            Ok(HttpProbeInfo {
                final_url: f_url,
                status: st,
                total_bytes: cl,
                supports_range: false,
                suggested_name: disp,
                etag: header_opt(&resp, "ETag").or_else(|| etag_head.clone()),
                last_modified: header_opt(&resp, "Last-Modified")
                    .or_else(|| lm_head.clone()),
            })
        }
        Err(ureq::Error::Status(code, _)) => Err(format!("HTTP {code}")),
        Err(e) => Err(format!("Gagal probe: {e}")),
    }
}

impl DownloadManager {
    pub fn new(store_path: PathBuf) -> Self {
        let mut loaded = Self::load_from_disk(&store_path);
        for item in &mut loaded {
            item.active_threads = 0;
            if item.status == DownloadStatus::InProgress {
                let p = Path::new(&item.path);
                if item.engine == DownloadEngineKind::Segmented && part_file_path(p).exists() && part_meta_path(p).exists() {
                    item.status = DownloadStatus::Paused;
                    item.speed_bps = 0;
                } else {
                    item.status = DownloadStatus::Failed;
                    item.speed_bps = 0;
                    item.error = Some("Terhenti saat browser ditutup".to_string());
                }
            } else {
                item.speed_bps = 0;
            }
        }
        Self {
            store_path,
            entries: Arc::new(Mutex::new(loaded)),
            controls: Arc::new(Mutex::new(HashMap::new())),
            speed_tracker: Arc::new(Mutex::new(SpeedTracker::default())),
        }
    }

    fn load_from_disk(path: &Path) -> Vec<DownloadEntry> {
        match crate::persist::load_json_with_recovery(path) {
            Ok(Some(entries)) => entries,
            Ok(None) => Vec::new(),
            Err(e) => {
                eprintln!("ERROR memuat riwayat unduhan: {e}");
                Vec::new()
            }
        }
    }

    fn persist_entries(&self) -> Result<(), String> {
        let _persist_guard = lock_download_persist();
        let list: Vec<DownloadEntry> = {
            let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .iter()
                .filter(|d| !d.is_ephemeral)
                .take(200)
                .cloned()
                .collect()
        };
        let json = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
        crate::persist::write_atomic_with_backup(&self.store_path, json.as_bytes())
            .map_err(|e| format!("Gagal menyimpan riwayat unduhan: {e}"))
    }

    pub fn list(&self) -> Vec<DownloadEntry> {
        self.entries.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn active_count(&self) -> usize {
        self.entries
            .lock()
            .unwrap()
            .iter()
            .filter(|d| d.status == DownloadStatus::InProgress)
            .count()
    }

    pub fn register_webview_download(&self, mut entry: DownloadEntry) {
        entry.engine = DownloadEngineKind::WebView;
        entry.segments = 1;
        entry.active_threads = if entry.status == DownloadStatus::InProgress { 1 } else { 0 };
        self.entries.lock().unwrap_or_else(|e| e.into_inner()).insert(0, entry);
        if let Err(e) = self.persist_entries() { eprintln!("ERROR menyimpan riwayat unduhan: {e}"); }
    }

    pub fn update_webview_progress(&self, dl_id: &str, received: u64, total: Option<u64>) {
        let bps = self
            .speed_tracker
            .lock()
            .unwrap()
            .update(dl_id, received, unix_now_ms());
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(item) = guard.iter_mut().find(|d| d.id == dl_id) {
            item.received_bytes = received;
            if total.is_some() {
                item.total_bytes = total;
            }
            if item.status == DownloadStatus::InProgress {
                item.speed_bps = bps;
            }
        }
    }

    pub fn mark_webview_status(&self, dl_id: &str, status: DownloadStatus, error: Option<String>) {
        if status != DownloadStatus::InProgress {
            self.speed_tracker.lock().unwrap_or_else(|e| e.into_inner()).remove(dl_id);
        }
        {
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(item) = guard.iter_mut().find(|d| d.id == dl_id) {
                item.status = status.clone();
                item.speed_bps = 0;
                item.active_threads = if status == DownloadStatus::InProgress { 1 } else { 0 };
                item.error = error;
                if status == DownloadStatus::Completed {
                    let disk_size = fs::metadata(&item.path)
                        .map(|m| m.len())
                        .ok()
                        .filter(|&v| v > 0);
                    let resolved_total = item
                        .total_bytes
                        .filter(|&v| v > 0)
                        .or_else(|| (item.received_bytes > 0).then_some(item.received_bytes))
                        .or(disk_size);
                    if let Some(t) = resolved_total {
                        item.total_bytes = Some(t);
                        item.received_bytes = item.received_bytes.max(t);
                    }
                    item.finished_at = Some(unix_now_secs());
                } else if status == DownloadStatus::Failed {
                    item.finished_at = Some(unix_now_secs());
                }
            }
        }
        if let Err(e) = self.persist_entries() { eprintln!("ERROR menyimpan riwayat unduhan: {e}"); }
    }

    /// Writes already-fetched bytes directly to `target_dir` and records a completed download entry.
    #[allow(clippy::too_many_arguments)]
    pub fn save_completed_bytes_file(
        &self,
        bytes: &[u8],
        raw_file_name: &str,
        url: &str,
        profile_id: &str,
        profile_name: &str,
        profile_color: &str,
        is_ephemeral: bool,
        target_dir: &Path,
    ) -> Result<DownloadEntry, String> {
        fs::create_dir_all(target_dir).map_err(|e| format!("Gagal membuat folder unduhan: {e}"))?;
        let dest = resolve_unique_download_path(target_dir, raw_file_name);
        fs::write(&dest, bytes).map_err(|e| format!("Gagal menyimpan berkas: {e}"))?;
        let file_name = dest
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unduhan.torrent")
            .to_string();
        let now = unix_now_secs();
        let len = bytes.len() as u64;
        let entry = DownloadEntry {
            id: format!("dl-{}", Uuid::new_v4().simple()),
            tab_id: String::new(),
            profile_id: profile_id.to_string(),
            profile_name: profile_name.to_string(),
            profile_color: profile_color.to_string(),
            is_ephemeral,
            url: url.to_string(),
            file_name,
            path: dest.display().to_string(),
            status: DownloadStatus::Completed,
            received_bytes: len,
            total_bytes: Some(len),
            speed_bps: 0,
            segments: 1,
            active_threads: 0,
            engine: DownloadEngineKind::WebView,
            supports_range: false,
            error: None,
            started_at: now,
            finished_at: Some(now),
        };
        self.entries.lock().unwrap_or_else(|e| e.into_inner()).insert(0, entry.clone());
        if let Err(e) = self.persist_entries() { eprintln!("ERROR menyimpan riwayat unduhan: {e}"); }
        Ok(entry)
    }

    /// Starts a new multi-thread HTTP segmented download (auto-probing if `req.probe_before_start` is true).
    pub fn start_segmented_download(
        &self,
        req: SegmentedDownloadRequest,
        on_update: Arc<dyn Fn() + Send + Sync>,
    ) -> String {
        let dl_id = req
            .dl_id
            .clone()
            .unwrap_or_else(|| format!("dl-{}", Uuid::new_v4().simple()));
        let _ = fs::create_dir_all(&req.target_dir);
        let init_name = req
            .file_name_override
            .as_deref()
            .map(sanitize_windows_folder_name)
            .filter(|s| !s.is_empty() && s != "Default")
            .unwrap_or_else(|| infer_filename_from_url(&req.url));
        let dest = resolve_unique_download_path(&req.target_dir, &init_name);
        let file_name = dest
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("download.bin")
            .to_string();

        let entry = DownloadEntry {
            id: dl_id.clone(),
            tab_id: req.tab_id.clone(),
            profile_id: req.profile_id.clone(),
            profile_name: req.profile_name.clone(),
            profile_color: req.profile_color.clone(),
            is_ephemeral: req.is_ephemeral,
            url: req.url.clone(),
            file_name,
            path: dest.display().to_string(),
            status: DownloadStatus::InProgress,
            received_bytes: 0,
            total_bytes: req.total_bytes,
            speed_bps: 0,
            segments: req.threads.clamp(1, 8),
            active_threads: 0,
            engine: DownloadEngineKind::Segmented,
            supports_range: req.supports_range,
            error: None,
            started_at: unix_now_secs(),
            finished_at: None,
        };

        {
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            guard.retain(|d| d.id != dl_id);
            guard.insert(0, entry);
        }
        if let Err(e) = self.persist_entries() { eprintln!("ERROR menyimpan riwayat unduhan: {e}"); }
        on_update();

        let ctrl = Arc::new(DownloadControl::new());
        self.controls.lock().unwrap_or_else(|e| e.into_inner()).insert(dl_id.clone(), ctrl.clone());

        let entries = self.entries.clone();
        let controls = self.controls.clone();
        let store_path = self.store_path.clone();
        let dl_id_bg = dl_id.clone();

        std::thread::spawn(move || {
            let mut effective_url = req.url.clone();
            let mut total_bytes = req.total_bytes;
            let mut supports_range = req.supports_range;
            let mut final_dest = dest;
            let mut expected_etag: Option<String> = None;
            let mut expected_last_modified: Option<String> = None;

            if req.probe_before_start {
                match probe_http_download(
                    &req.url,
                    req.cookie_header.as_deref(),
                    req.user_agent.as_deref(),
                    req.proxy_url.as_deref(),
                ) {
                    Ok(info) => {
                        effective_url = info.final_url;
                        total_bytes = info.total_bytes;
                        supports_range = info.supports_range;
                        expected_etag = info.etag.clone();
                        expected_last_modified = info.last_modified.clone();
                        if req.file_name_override.is_none() {
                            if let Some(suggested) = info.suggested_name {
                                final_dest = resolve_unique_download_path(&req.target_dir, &suggested);
                            }
                        }
                    }
                    Err(err) => {
                        controls.lock().unwrap_or_else(|e| e.into_inner()).remove(&dl_id_bg);
                        if !ctrl.purge.load(Ordering::Relaxed) {
                            if ctrl.cancel.load(Ordering::Relaxed) {
                                Self::finish_entry_cancelled(&entries, &store_path, &dl_id_bg);
                            } else {
                                Self::finish_entry_error(&entries, &store_path, &dl_id_bg, err);
                            }
                            on_update();
                        }
                        return;
                    }
                }
            }

            if ctrl.purge.load(Ordering::Relaxed) {
                controls.lock().unwrap_or_else(|e| e.into_inner()).remove(&dl_id_bg);
                return;
            }
            if ctrl.cancel.load(Ordering::Relaxed) {
                controls.lock().unwrap_or_else(|e| e.into_inner()).remove(&dl_id_bg);
                Self::finish_entry_cancelled(&entries, &store_path, &dl_id_bg);
                on_update();
                return;
            }
            if ctrl.pause.load(Ordering::Relaxed) {
                controls.lock().unwrap_or_else(|e| e.into_inner()).remove(&dl_id_bg);
                {
                    let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(item) = guard.iter_mut().find(|d| d.id == dl_id_bg) {
                        item.status = DownloadStatus::Paused;
                        item.speed_bps = 0;
                        item.active_threads = 0;
                    }
                }
                if let Err(e) = Self::persist_snapshot(&store_path, &entries) { eprintln!("ERROR menyimpan riwayat unduhan: {e}"); }
                on_update();
                return;
            }

            let threads = if supports_range {
                req.threads.clamp(1, 8)
            } else {
                1
            };
            let segments_plan = match total_bytes {
                Some(tot) if supports_range => plan_segments(tot, threads, MIN_SEGMENT_CHUNK_BYTES),
                Some(tot) if tot > 0 => vec![ByteSegment {
                    index: 0,
                    start: 0,
                    end: tot - 1,
                }],
                Some(_) => {
                    // Empty 0-byte download completes immediately
                    let _ = File::create(&final_dest);
                    Self::finish_entry_completed(&entries, &store_path, &dl_id_bg, &final_dest, 0);
                    on_update();
                    return;
                }
                None => Vec::new(),
            };
            let seg_states: Vec<SegmentProgressState> = segments_plan
                .iter()
                .map(|s| SegmentProgressState {
                    start: s.start,
                    end: s.end,
                    done: 0,
                })
                .collect();
            let actual_seg_count = seg_states.len().clamp(1, 255) as u8;

            {
                let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(item) = guard.iter_mut().find(|d| d.id == dl_id_bg) {
                    item.url = effective_url.clone();
                    item.total_bytes = total_bytes;
                    item.supports_range = supports_range;
                    item.segments = actual_seg_count;
                    item.path = final_dest.display().to_string();
                    item.file_name = final_dest
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("download.bin")
                        .to_string();
                }
            }
            if let Err(e) = Self::persist_snapshot(&store_path, &entries) { eprintln!("ERROR menyimpan riwayat unduhan: {e}"); }
            on_update();

            run_segmented_workers(
                dl_id_bg,
                effective_url,
                final_dest,
                total_bytes,
                supports_range,
                seg_states,
                req.cookie_header,
                req.user_agent,
                req.proxy_url,
                store_path,
                entries,
                controls,
                ctrl,
                on_update,
                expected_etag,
                expected_last_modified,
                true,
            );
        });

        dl_id
    }

    pub fn pause_segmented(&self, dl_id: &str) -> bool {
        if let Some(ctrl) = self.controls.lock().unwrap_or_else(|e| e.into_inner()).get(dl_id).cloned() {
            ctrl.pause.store(true, Ordering::SeqCst);
            return true;
        }
        false
    }

    pub fn resume_segmented(
        &self,
        dl_id: &str,
        threads: u8,
        cookie_header: Option<String>,
        user_agent: Option<String>,
        proxy_url: Option<String>,
        on_update: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<(), String> {
        let entry = {
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            let Some(item) = guard.iter_mut().find(|d| d.id == dl_id) else {
                return Err("Unduhan tidak ditemukan".into());
            };
            if item.status == DownloadStatus::InProgress {
                return Ok(());
            }
            if item.engine != DownloadEngineKind::Segmented {
                return Err("Unduhan ini dikelola WebView".into());
            }
            item.status = DownloadStatus::InProgress;
            item.error = None;
            item.speed_bps = 0;
            item.clone()
        };
        if let Err(e) = self.persist_entries() { eprintln!("ERROR menyimpan riwayat unduhan: {e}"); }
        on_update();

        let dest = PathBuf::from(&entry.path);
        let meta_p = part_meta_path(&dest);
        let part_p = part_file_path(&dest);
        let meta = if part_p.exists() && meta_p.exists() {
            fs::read_to_string(&meta_p)
                .ok()
                .and_then(|raw| serde_json::from_str::<SegmentedPartMeta>(&raw).ok())
        } else {
            None
        };

        let ctrl = Arc::new(DownloadControl::new());
        self.controls.lock().unwrap_or_else(|e| e.into_inner()).insert(dl_id.to_string(), ctrl.clone());

        let entries = self.entries.clone();
        let controls = self.controls.clone();
        let store_path = self.store_path.clone();
        let id_bg = dl_id.to_string();

        std::thread::spawn(move || {
            let (url, total_bytes, supports_range, seg_states, expected_etag, expected_last_modified) = if let Some(m) = meta.filter(|m| m.supports_range && !m.segments.is_empty()) {
                let etag_v = m.etag.clone();
                let lm_v = m.last_modified.clone();
                (m.url, m.total_bytes, m.supports_range, m.segments, etag_v, lm_v)
            } else {
                let Ok(info) = probe_http_download(
                    &entry.url,
                    cookie_header.as_deref(),
                    user_agent.as_deref(),
                    proxy_url.as_deref(),
                ) else {
                    controls.lock().unwrap_or_else(|e| e.into_inner()).remove(&id_bg);
                    if !ctrl.purge.load(Ordering::Relaxed) {
                        if ctrl.cancel.load(Ordering::Relaxed) {
                            Self::finish_entry_cancelled(&entries, &store_path, &id_bg);
                        } else {
                            Self::finish_entry_error(&entries, &store_path, &id_bg, "Gagal menyambung ulang server".into());
                        }
                        on_update();
                    }
                    return;
                };
                let t_count = if info.supports_range { threads.clamp(1, 8) } else { 1 };
                let plan = match info.total_bytes {
                    Some(tot) if info.supports_range => plan_segments(tot, t_count, MIN_SEGMENT_CHUNK_BYTES),
                    Some(tot) if tot > 0 => vec![ByteSegment { index: 0, start: 0, end: tot - 1 }],
                    _ => Vec::new(),
                };
                let segs: Vec<SegmentProgressState> = plan
                    .into_iter()
                    .map(|s| SegmentProgressState { start: s.start, end: s.end, done: 0 })
                    .collect();
                let seg_cnt = segs.len().clamp(1, 255) as u8;
                {
                    let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(item) = guard.iter_mut().find(|d| d.id == id_bg) {
                        item.url = info.final_url.clone();
                        item.total_bytes = info.total_bytes;
                        item.supports_range = info.supports_range;
                        item.segments = seg_cnt;
                    }
                }
                if let Err(e) = Self::persist_snapshot(&store_path, &entries) { eprintln!("ERROR menyimpan riwayat unduhan: {e}"); }
                on_update();
                let etag_v = info.etag.clone();
                let lm_v = info.last_modified.clone();
                (info.final_url, info.total_bytes, info.supports_range, segs, etag_v, lm_v)
            };

            if ctrl.purge.load(Ordering::Relaxed) {
                controls.lock().unwrap_or_else(|e| e.into_inner()).remove(&id_bg);
                return;
            }
            if ctrl.cancel.load(Ordering::Relaxed) {
                controls.lock().unwrap_or_else(|e| e.into_inner()).remove(&id_bg);
                Self::finish_entry_cancelled(&entries, &store_path, &id_bg);
                on_update();
                return;
            }

            run_segmented_workers(
                id_bg,
                url,
                dest,
                total_bytes,
                supports_range,
                seg_states,
                cookie_header,
                user_agent,
                proxy_url,
                store_path,
                entries,
                controls,
                ctrl,
                on_update,
                expected_etag,
                expected_last_modified,
                true,
            );
        });

        Ok(())
    }

    pub fn cancel_segmented(&self, dl_id: &str) -> bool {
        if let Some(ctrl) = self.controls.lock().unwrap_or_else(|e| e.into_inner()).get(dl_id).cloned() {
            ctrl.cancel.store(true, Ordering::SeqCst);
            return true;
        }
        Self::finish_entry_cancelled(&self.entries, &self.store_path, dl_id);
        self.speed_tracker.lock().unwrap_or_else(|e| e.into_inner()).remove(dl_id);
        false
    }

    pub fn remove_entry(&self, dl_id: &str) {
        self.remove_entry_with_disk(dl_id, false);
    }

    /// Removes a download entry from history, optionally moving the completed file on disk to Recycle Bin.
    pub fn remove_entry_with_disk(&self, dl_id: &str, delete_from_disk: bool) {
        let _ = self.try_remove_entry_with_disk(dl_id, delete_from_disk);
    }

    /// Removes a download entry from history, moving any disk file to the Recycle Bin when
    /// `delete_from_disk` is true and returning an error if recycling fails.
    pub fn try_remove_entry_with_disk(
        &self,
        dl_id: &str,
        delete_from_disk: bool,
    ) -> Result<(), String> {
        if let Some(ctrl) = self.controls.lock().unwrap_or_else(|e| e.into_inner()).get(dl_id).cloned() {
            ctrl.purge.store(true, Ordering::SeqCst);
            ctrl.cancel.store(true, Ordering::SeqCst);
        }
        let path_opt = {
            let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            guard.iter().find(|d| d.id == dl_id).map(|d| d.path.clone())
        };
        if let Some(p_str) = path_opt {
            let p = Path::new(&p_str);
            let _ = fs::remove_file(part_file_path(p));
            let _ = fs::remove_file(part_meta_path(p));
            if delete_from_disk && p.exists() {
                move_path_to_recycle_bin(p)?;
            }
        }
        {
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(pos) = guard.iter().position(|d| d.id == dl_id) {
                guard.remove(pos);
            }
        }
        self.speed_tracker.lock().unwrap_or_else(|e| e.into_inner()).remove(dl_id);
        if let Err(e) = self.persist_entries() { eprintln!("ERROR menyimpan riwayat unduhan: {e}"); }
        Ok(())
    }

    pub fn clear_finished(&self) {
        let removed_paths: Vec<String> = {
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            let mut paths = Vec::new();
            guard.retain(|d| {
                let keep = d.status == DownloadStatus::InProgress || d.status == DownloadStatus::Paused;
                if !keep && d.status != DownloadStatus::Completed {
                    paths.push(d.path.clone());
                }
                keep
            });
            paths
        };
        for p_str in removed_paths {
            let p = Path::new(&p_str);
            let _ = fs::remove_file(part_file_path(p));
            let _ = fs::remove_file(part_meta_path(p));
        }
        if let Err(e) = self.persist_entries() { eprintln!("ERROR menyimpan riwayat unduhan: {e}"); }
    }

    fn persist_snapshot(
        store_path: &Path,
        entries: &Arc<Mutex<Vec<DownloadEntry>>>,
    ) -> Result<(), String> {
        let _persist_guard = lock_download_persist();
        let list: Vec<DownloadEntry> = {
            let guard = entries.lock().unwrap_or_else(|e| e.into_inner());
            guard.iter().filter(|d| !d.is_ephemeral).take(200).cloned().collect()
        };
        let json = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
        crate::persist::write_atomic_with_backup(store_path, json.as_bytes())
            .map_err(|e| format!("Gagal menyimpan riwayat unduhan: {e}"))
    }

    fn finish_entry_completed(
        entries: &Arc<Mutex<Vec<DownloadEntry>>>,
        store_path: &Path,
        dl_id: &str,
        final_dest: &Path,
        total_written: u64,
    ) {
        {
            let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(item) = guard.iter_mut().find(|d| d.id == dl_id) {
                item.status = DownloadStatus::Completed;
                item.received_bytes = total_written;
                item.total_bytes = Some(total_written);
                item.speed_bps = 0;
                item.active_threads = 0;
                item.error = None;
                item.path = final_dest.display().to_string();
                item.file_name = final_dest
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("download.bin")
                    .to_string();
                item.finished_at = Some(unix_now_secs());
            }
        }
        if let Err(e) = Self::persist_snapshot(store_path, entries) { eprintln!("ERROR menyimpan riwayat unduhan: {e}"); }
    }

    fn finish_entry_cancelled(
        entries: &Arc<Mutex<Vec<DownloadEntry>>>,
        store_path: &Path,
        dl_id: &str,
    ) {
        {
            let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(item) = guard.iter_mut().find(|d| d.id == dl_id) {
                item.status = DownloadStatus::Cancelled;
                item.speed_bps = 0;
                item.active_threads = 0;
                item.error = None;
                item.finished_at = Some(unix_now_secs());
            }
        }
        if let Err(e) = Self::persist_snapshot(store_path, entries) { eprintln!("ERROR menyimpan riwayat unduhan: {e}"); }
    }

    fn finish_entry_error(
        entries: &Arc<Mutex<Vec<DownloadEntry>>>,
        store_path: &Path,
        dl_id: &str,
        err: String,
    ) {
        {
            let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(item) = guard.iter_mut().find(|d| d.id == dl_id) {
                item.status = DownloadStatus::Failed;
                item.speed_bps = 0;
                item.active_threads = 0;
                item.error = Some(err);
                item.finished_at = Some(unix_now_secs());
            }
        }
        if let Err(e) = Self::persist_snapshot(store_path, entries) { eprintln!("ERROR menyimpan riwayat unduhan: {e}"); }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_segmented_workers(
    dl_id: String,
    url: String,
    dest: PathBuf,
    total_bytes: Option<u64>,
    supports_range: bool,
    seg_states: Vec<SegmentProgressState>,
    cookie_header: Option<String>,
    user_agent: Option<String>,
    proxy_url: Option<String>,
    store_path: PathBuf,
    entries: Arc<Mutex<Vec<DownloadEntry>>>,
    controls: Arc<Mutex<HashMap<String, Arc<DownloadControl>>>>,
    ctrl: Arc<DownloadControl>,
    on_update: Arc<dyn Fn() + Send + Sync>,
    expected_etag: Option<String>,
    expected_last_modified: Option<String>,
    allow_integrity_fallback: bool,
) {
    let part_p = part_file_path(&dest);
    let meta_p = part_meta_path(&dest);
    controls.lock().unwrap_or_else(|e| e.into_inner()).insert(dl_id.clone(), ctrl.clone());

    let file_res = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&part_p);
    let file = match file_res {
        Ok(f) => {
            if let Some(tot) = total_bytes {
                let _ = f.set_len(tot);
            }
            Arc::new(Mutex::new(f))
        }
        Err(e) => {
            controls.lock().unwrap_or_else(|e| e.into_inner()).remove(&dl_id);
            DownloadManager::finish_entry_error(&entries, &store_path, &dl_id, format!("Gagal membuat file: {e}"));
            on_update();
            return;
        }
    };

    let ranged_mode = supports_range && !seg_states.is_empty();
    let active_states = if ranged_mode {
        seg_states
    } else {
        vec![SegmentProgressState {
            start: 0,
            end: total_bytes.map(|t| t.saturating_sub(1)).unwrap_or(u64::MAX),
            done: 0,
        }]
    };

    let counters: Vec<Arc<AtomicU64>> = active_states
        .iter()
        .map(|s| Arc::new(AtomicU64::new(s.done)))
        .collect();
    let seg_ranges: Vec<(u64, u64)> = active_states.iter().map(|s| (s.start, s.end)).collect();

    let write_meta = |done_vals: &[u64]| {
        if !ranged_mode {
            return;
        }
        let segs: Vec<SegmentProgressState> = seg_ranges
            .iter()
            .zip(done_vals.iter())
            .map(|(&(start, end), &done)| SegmentProgressState { start, end, done })
            .collect();
        let meta = SegmentedPartMeta {
            url: url.clone(),
            total_bytes,
            supports_range,
            segments: segs,
            etag: expected_etag.clone(),
            last_modified: expected_last_modified.clone(),
        };
        if let Ok(raw) = serde_json::to_string(&meta) {
            if let Err(e) = crate::persist::write_atomic(&meta_p, raw.as_bytes()) {
                eprintln!("ERROR menyimpan metadata segmen unduhan: {e}");
            }
        }
    };
    let initial_dones: Vec<u64> = counters.iter().map(|c| c.load(Ordering::Relaxed)).collect();
    write_meta(&initial_dones);

    let err_slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let abort_flag = Arc::new(AtomicBool::new(false));
    let mut handles = Vec::new();
    const MAX_SEGMENT_RETRIES: u8 = 5;

    for (idx, &(start, end)) in seg_ranges.iter().enumerate() {
        let already = counters[idx].load(Ordering::Relaxed);
        let seg_len = if end == u64::MAX {
            u64::MAX
        } else {
            end.saturating_sub(start).saturating_add(1)
        };
        if ranged_mode && already >= seg_len {
            continue;
        }

        let u_c = url.clone();
        let ck_c = cookie_header.clone();
        let ua_c = user_agent.clone();
        let px_c = proxy_url.clone();
        let file_c = file.clone();
        let cnt_c = counters[idx].clone();
        let ctrl_c = ctrl.clone();
        let err_c = err_slot.clone();
        let abort_c = abort_flag.clone();
        let entries_hdr = entries.clone();
        let dl_id_hdr = dl_id.clone();
        let notify_hdr = on_update.clone();
        let expected_etag_seg = expected_etag.clone();
        let expected_lm_seg = expected_last_modified.clone();

        handles.push(std::thread::spawn(move || {
            let mut attempt = 0_u8;
            let mut known_total = total_bytes;
            loop {
                if ctrl_c.pause.load(Ordering::Relaxed)
                    || ctrl_c.cancel.load(Ordering::Relaxed)
                    || abort_c.load(Ordering::Relaxed)
                {
                    return;
                }
                let agent = match build_http_agent(px_c.as_deref(), None) {
                    Ok(a) => a,
                    Err(e) => {
                        *err_c.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
                        abort_c.store(true, Ordering::Relaxed);
                        return;
                    }
                };
                let cur_offset = start + cnt_c.load(Ordering::Relaxed);
                if ranged_mode && cur_offset > end {
                    return;
                }
                let resp_result = call_following_redirects(&u_c, ck_c.as_deref(), |u, ck| {
                    let mut r = apply_common_headers(
                        agent.get(u),
                        ck,
                        ua_c.as_deref(),
                    );
                    if ranged_mode {
                        r = r.set("Range", &format!("bytes={cur_offset}-{end}"));
                    }
                    r
                });
                let resp_result = match resp_result {
                    Ok(r) => Ok(r),
                    Err(RedirectGuardError::Ureq(e)) => Err(*e),
                    Err(RedirectGuardError::Message(m)) => {
                        *err_c.lock().unwrap_or_else(|e| e.into_inner()) = Some(m);
                        abort_c.store(true, Ordering::Relaxed);
                        return;
                    }
                };

                match resp_result {
                    Ok(resp) => {
                        let status = resp.status();
                        if ranged_mode && status != 206 {
                            *err_c.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("Server mengabaikan Range (HTTP {status})"));
                            abort_c.store(true, Ordering::Relaxed);
                            return;
                        }
                        if ranged_mode {
                            // Audit item 11: the segment must be exactly the
                            // byte range requested, from the same resource
                            // version the probe/promotion observed.
                            let cr_ok = match resp
                                .header("Content-Range")
                                .and_then(parse_content_range)
                            {
                                Some((cs, ce, ct)) => {
                                    cs == cur_offset
                                        && ce == end
                                        && match (ct, known_total) {
                                            (Some(t), Some(k)) => t == k,
                                            _ => true,
                                        }
                                }
                                None => false,
                            };
                            let etag_ok = match &expected_etag_seg {
                                None => true,
                                Some(exp) => resp
                                    .header("ETag")
                                    .is_some_and(|got| got.trim() == exp.trim()),
                            };
                            let lm_ok = match &expected_lm_seg {
                                None => true,
                                Some(exp) => resp
                                    .header("Last-Modified")
                                    .is_some_and(|got| got.trim() == exp.trim()),
                            };
                            if !cr_ok || !etag_ok || !lm_ok {
                                *err_c.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!(
                                    "INTEGRITY: respons segmen tidak cocok (Content-Range={:?}, ETag={:?}, Last-Modified={:?})",
                                    resp.header("Content-Range"),
                                    resp.header("ETag"),
                                    resp.header("Last-Modified"),
                                ));
                                abort_c.store(true, Ordering::Relaxed);
                                return;
                            }
                        }
                        if known_total.is_none() && !ranged_mode {
                            let cl = resp
                                .header("Content-Length")
                                .and_then(|s| s.trim().parse::<u64>().ok())
                                .filter(|&v| v > 0)
                                .or_else(|| {
                                    resp.header("Content-Range")
                                        .and_then(parse_content_range_total)
                                        .filter(|&v| v > 0)
                                });
                            if let Some(tot) = cl {
                                known_total = Some(tot);
                                {
                                    let mut guard = entries_hdr.lock().unwrap_or_else(|e| e.into_inner());
                                    if let Some(item) = guard.iter_mut().find(|d| d.id == dl_id_hdr) {
                                        if item.total_bytes.is_none() {
                                            item.total_bytes = Some(tot);
                                        }
                                    }
                                }
                                notify_hdr();
                            }
                        }
                        let mut reader = resp.into_reader();
                        let mut buf = vec![0_u8; 32 * 1024];
                        let mut pos = cur_offset;
                        loop {
                            if ctrl_c.pause.load(Ordering::Relaxed)
                                || ctrl_c.cancel.load(Ordering::Relaxed)
                                || abort_c.load(Ordering::Relaxed)
                            {
                                return;
                            }
                            match reader.read(&mut buf) {
                                Ok(0) => {
                                    if ranged_mode && pos <= end {
                                        if attempt < MAX_SEGMENT_RETRIES {
                                            attempt += 1;
                                            std::thread::sleep(Duration::from_millis(250 * u64::from(attempt)));
                                            break;
                                        }
                                        *err_c.lock().unwrap_or_else(|e| e.into_inner()) = Some("Koneksi ditutup sebelum segmen selesai".into());
                                        abort_c.store(true, Ordering::Relaxed);
                                    }
                                    return;
                                }
                                Ok(n) => {
                                    let max_take = if ranged_mode {
                                        let remaining = end.saturating_sub(pos).saturating_add(1) as usize;
                                        n.min(remaining)
                                    } else {
                                        n
                                    };
                                    if max_take > 0 {
                                        let mut guard = file_c.lock().unwrap_or_else(|e| e.into_inner());
                                        if let Err(e) = guard.seek(SeekFrom::Start(pos)).and_then(|_| guard.write_all(&buf[..max_take])) {
                                            *err_c.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("Gagal menulis disk: {e}"));
                                            abort_c.store(true, Ordering::Relaxed);
                                            return;
                                        }
                                        drop(guard);
                                        pos += max_take as u64;
                                        cnt_c.fetch_add(max_take as u64, Ordering::Relaxed);
                                        attempt = 0;
                                    }
                                    if ranged_mode && pos > end {
                                        return;
                                    }
                                    if !ranged_mode {
                                        if let Some(tot) = known_total.filter(|&v| v > 0) {
                                            if pos >= tot {
                                                return;
                                            }
                                        }
                                    }
                                }
                                Err(e) => {
                                    let can_retry = ranged_mode || cnt_c.load(Ordering::Relaxed) == 0;
                                    if attempt < MAX_SEGMENT_RETRIES && can_retry {
                                        attempt += 1;
                                        std::thread::sleep(Duration::from_millis(250 * u64::from(attempt)));
                                        break;
                                    }
                                    *err_c.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("Putus koneksi: {e}"));
                                    abort_c.store(true, Ordering::Relaxed);
                                    return;
                                }
                            }
                        }
                    }
                    Err(ureq::Error::Status(code, _)) => {
                        *err_c.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("HTTP {code}"));
                        abort_c.store(true, Ordering::Relaxed);
                        return;
                    }
                    Err(e) => {
                        let can_retry = ranged_mode || cnt_c.load(Ordering::Relaxed) == 0;
                        if attempt < MAX_SEGMENT_RETRIES && can_retry {
                            attempt += 1;
                            std::thread::sleep(Duration::from_millis(250 * u64::from(attempt)));
                            continue;
                        }
                        *err_c.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("Kesalahan jaringan: {e}"));
                        abort_c.store(true, Ordering::Relaxed);
                        return;
                    }
                }
            }
        }));
    }

    // Telemetry loop while worker threads run
    let init_threads = handles.len().min(255) as u8;
    {
        let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(item) = guard.iter_mut().find(|d| d.id == dl_id) {
            item.active_threads = init_threads;
        }
    }
    on_update();

    let mut last_bytes = initial_dones.iter().sum::<u64>();
    let mut last_tick = Instant::now();
    let mut smoothed_bps = 0_u64;
    while handles.iter().any(|h| !h.is_finished()) {
        std::thread::sleep(Duration::from_millis(250));
        if !controls
            .lock()
            .unwrap()
            .get(&dl_id)
            .is_some_and(|c| Arc::ptr_eq(c, &ctrl))
        {
            break;
        }
        let live_threads = handles.iter().filter(|h| !h.is_finished()).count().min(255) as u8;
        let total_done: u64 = counters.iter().map(|c| c.load(Ordering::Relaxed)).sum();
        let elapsed_ms = last_tick.elapsed().as_millis() as u64;
        if elapsed_ms >= 200 {
            let delta = total_done.saturating_sub(last_bytes);
            let inst = delta.saturating_mul(1000) / elapsed_ms.max(1);
            smoothed_bps = if smoothed_bps == 0 {
                inst
            } else {
                (smoothed_bps * 3 + inst * 2) / 5
            };
            last_bytes = total_done;
            last_tick = Instant::now();
        }
        {
            let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(item) = guard.iter_mut().find(|d| d.id == dl_id) {
                item.received_bytes = total_done;
                item.speed_bps = smoothed_bps;
                item.active_threads = live_threads;
            }
        }
        on_update();
    }

    for h in handles {
        let _ = h.join();
    }

    let is_current = {
        let mut cmap = controls.lock().unwrap_or_else(|e| e.into_inner());
        let matches = cmap.get(&dl_id).is_some_and(|c| Arc::ptr_eq(c, &ctrl));
        if matches {
            cmap.remove(&dl_id);
        }
        matches
    };
    if let Ok(mut f_guard) = file.lock() {
        let _ = f_guard.flush();
    }
    drop(file);

    if !is_current {
        return;
    }

    let final_dones: Vec<u64> = counters.iter().map(|c| c.load(Ordering::Relaxed)).collect();
    let total_done: u64 = final_dones.iter().sum();

    if ctrl.purge.load(Ordering::Relaxed) {
        let _ = fs::remove_file(&part_p);
        let _ = fs::remove_file(&meta_p);
        on_update();
        return;
    }

    if ctrl.cancel.load(Ordering::Relaxed) {
        write_meta(&final_dones);
        {
            let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(item) = guard.iter_mut().find(|d| d.id == dl_id) {
                item.received_bytes = total_done;
            }
        }
        DownloadManager::finish_entry_cancelled(&entries, &store_path, &dl_id);
        on_update();
        return;
    }

    if ctrl.pause.load(Ordering::Relaxed) {
        write_meta(&final_dones);
        {
            let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(item) = guard.iter_mut().find(|d| d.id == dl_id) {
                item.status = DownloadStatus::Paused;
                item.received_bytes = total_done;
                item.speed_bps = 0;
                item.active_threads = 0;
            }
        }
        if let Err(e) = DownloadManager::persist_snapshot(&store_path, &entries) { eprintln!("ERROR menyimpan riwayat unduhan: {e}"); }
        on_update();
        return;
    }

    if let Some(err) = err_slot.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        if allow_integrity_fallback
            && ranged_mode
            && err.starts_with("INTEGRITY:")
            && !ctrl.pause.load(Ordering::Relaxed)
            && !ctrl.cancel.load(Ordering::Relaxed)
        {
            // Audit item 11: content changed (or lied) mid-download.
            // Discard the partial segments and restart the whole download
            // as a single sequential stream instead of splicing ranges
            // from different resource versions together.
            eprintln!(
                "Integritas segmen unduhan gagal ({err}); memulai ulang single-stream"
            );
            let _ = OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(&part_p);
            let _ = fs::remove_file(&meta_p);
            {
                let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(item) = guard.iter_mut().find(|d| d.id == dl_id) {
                    item.segments = 1;
                    item.supports_range = false;
                    item.received_bytes = 0;
                }
            }
            on_update();
            run_segmented_workers(
                dl_id,
                url,
                dest,
                total_bytes,
                false,
                vec![SegmentProgressState {
                    start: 0,
                    end: u64::MAX,
                    done: 0,
                }],
                cookie_header,
                user_agent,
                proxy_url,
                store_path,
                entries,
                controls,
                ctrl,
                on_update,
                None,
                None,
                false,
            );
            return;
        }
        write_meta(&final_dones);
        {
            let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(item) = guard.iter_mut().find(|d| d.id == dl_id) {
                item.received_bytes = total_done;
            }
        }
        DownloadManager::finish_entry_error(&entries, &store_path, &dl_id, err);
        on_update();
        return;
    }

    // Completed cleanly: atomically move `<path>.part` -> final destination & clean sidecar meta
    let _ = fs::remove_file(&meta_p);
    let actual_dest = if dest.exists() {
        let parent = dest.parent().unwrap_or_else(|| Path::new("."));
        let name = dest.file_name().and_then(|s| s.to_str()).unwrap_or("download.bin");
        resolve_unique_download_path(parent, name)
    } else {
        dest
    };
    if let Err(e) = rename_with_retry(&part_p, &actual_dest, 15, Duration::from_millis(120)) {
        DownloadManager::finish_entry_error(&entries, &store_path, &dl_id, format!("Gagal menyimpan hasil: {e}"));
    } else {
        DownloadManager::finish_entry_completed(&entries, &store_path, &dl_id, &actual_dest, total_done);
    }
    on_update();
}

#[cfg(windows)]
fn normalize_windows_explorer_path(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('/', "\\");
    raw.strip_prefix("\\\\?\\").unwrap_or(&raw).replace('"', "")
}

#[cfg(windows)]
fn build_windows_explorer_raw_arg(path: &Path) -> Result<String, String> {
    if path.exists() {
        let clean = normalize_windows_explorer_path(path);
        return Ok(format!("/select,\"{clean}\""));
    }
    if let Some(parent) = path.parent() {
        if parent.exists() {
            let clean = normalize_windows_explorer_path(parent);
            return Ok(format!("\"{clean}\""));
        }
    }
    Err("File unduhan tidak ditemukan di disk".to_string())
}

/// Reveals a downloaded file in the native OS file manager (`explorer /select,"<path>"` on Windows).
#[cfg(windows)]
pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let raw = build_windows_explorer_raw_arg(path)?;
    std::process::Command::new("explorer.exe")
        .raw_arg(&raw)
        .spawn()
        .map_err(|e| format!("Gagal membuka Explorer: {e}"))?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    if path.exists() {
        std::process::Command::new("open")
            .args(["-R", &path.to_string_lossy()])
            .spawn()
            .map_err(|e| format!("Gagal membuka Finder: {e}"))?;
        return Ok(());
    }
    if let Some(parent) = path.parent().filter(|p| p.exists()) {
        std::process::Command::new("open")
            .arg(parent)
            .spawn()
            .map_err(|e| format!("Gagal membuka folder: {e}"))?;
        return Ok(());
    }
    Err("File unduhan tidak ditemukan di disk".to_string())
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    let target = if path.is_dir() {
        path
    } else if let Some(parent) = path.parent().filter(|p| p.exists()) {
        parent
    } else {
        return Err("File unduhan tidak ditemukan di disk".to_string());
    };
    std::process::Command::new("xdg-open")
        .arg(target)
        .spawn()
        .map_err(|e| format!("Gagal membuka file manager: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::Condvar;

    #[test]
    fn sanitizes_illegal_windows_folder_characters() {
        assert_eq!(sanitize_windows_folder_name("Admin: QA/Prod*"), "Admin_ QA_Prod_");
        assert_eq!(sanitize_windows_folder_name("   ...  "), "Default");
        assert_eq!(sanitize_windows_folder_name("Kasir 01"), "Kasir 01");
    }

    #[test]
    fn groups_downloads_under_browserin_profile_folder_when_enabled() {
        let base = PathBuf::from("C:/Users/qa/Downloads");
        assert_eq!(
            resolve_download_target_dir(&base, "Super:Admin", true),
            base.join("Browserin").join("Super_Admin")
        );
        assert_eq!(
            resolve_download_target_dir(&base, "Super:Admin", false),
            base
        );
    }

    #[test]
    fn resolves_unique_download_filenames_without_overwriting() {
        let base = std::env::temp_dir().join(format!("browserin_dl_{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&base).unwrap();

        let p0 = resolve_unique_download_path(&base, "laporan.pdf");
        assert_eq!(p0.file_name().unwrap(), "laporan.pdf");
        fs::write(&p0, b"first").unwrap();

        let p1 = resolve_unique_download_path(&base, "laporan.pdf");
        assert_eq!(p1.file_name().unwrap(), "laporan (1).pdf");
        fs::write(part_file_path(&p1), b"in-progress").unwrap();

        let p2 = resolve_unique_download_path(&base, "laporan.pdf");
        assert_eq!(p2.file_name().unwrap(), "laporan (2).pdf");

        let no_ext0 = resolve_unique_download_path(&base, "README");
        fs::write(&no_ext0, b"a").unwrap();
        let no_ext1 = resolve_unique_download_path(&base, "README");
        assert_eq!(no_ext1.file_name().unwrap(), "README (1)");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn plans_balanced_byte_segments_and_formats_telemetry() {
        let segs = plan_segments(1000, 4, 100);
        assert_eq!(segs.len(), 4);
        assert_eq!(segs[0], ByteSegment { index: 0, start: 0, end: 249 });
        assert_eq!(segs[3], ByteSegment { index: 3, start: 750, end: 999 });
        assert_eq!(segs.iter().map(|s| s.len()).sum::<u64>(), 1000);

        // Respects minimum chunk floor so small files stay single-stream
        let small = plan_segments(300 * 1024, 8, MIN_SEGMENT_CHUNK_BYTES);
        assert_eq!(small.len(), 1);
        assert_eq!(small[0].len(), 300 * 1024);

        assert_eq!(format_bytes_human(512), "512 B");
        assert_eq!(format_bytes_human(2048), "2 KB");
        assert_eq!(format_bytes_human(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_eta_human(45), "45 dtk");
        assert_eq!(format_eta_human(125), "2m 5d");
        assert_eq!(compute_eta_secs(500, Some(1500), 250), Some(4));
        assert_eq!(parse_content_range_total("bytes 0-99/10240"), Some(10240));
        assert_eq!(parse_content_range("bytes 0-99/10240"), Some((0, 99, Some(10240))));
        assert_eq!(parse_content_range("bytes 10240-20479/*"), Some((10240, 20479, None)));
        assert_eq!(parse_content_range("bytes */10240"), Some((u64::MAX, 0, Some(10240))));
        assert_eq!(parse_content_range("items 0-99/10240"), None);
        assert_eq!(parse_content_range("bytes 99-0/10240"), None);
        assert_eq!(parse_content_range("garbage"), None);
        // Audit item 11 guard predicates.
        assert!(same_origin_str("https://example.com/a", "https://example.com/b"));
        assert!(!same_origin_str("https://example.com/a", "https://cdn.example/a"));
        assert!(!same_origin_str("https://example.com:8443/a", "https://example.com/a"));
        assert!(!same_origin_str("https://example.com/a", "http://example.com/a"));
        assert!(is_https_downgrade("https://example.com/a", "http://example.com/a"));
        assert!(!is_https_downgrade("http://example.com/a", "https://example.com/a"));
        assert!(!is_https_downgrade("https://example.com/a", "https://cdn.example/a"));
        assert_eq!(
            parse_content_disposition_filename("attachment; filename=\"installer-v1.zip\""),
            Some("installer-v1.zip".into())
        );
    }

    #[test]
    fn segmented_integrity_failure_restarts_single_stream() {
        // Audit item 11: the resource's ETag changes between probe and the
        // segment request (content swapped mid-download). Segmented mode
        // must refuse to splice, discard partials, and restart as one
        // sequential stream that delivers the (new) full payload intact.
        let payload: Vec<u8> = (0..(700 * 1024)).map(|i| ((i * 17 + 3) % 251) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop_srv = Arc::new(AtomicBool::new(false));
        let stop_c = stop_srv.clone();
        let data_c = Arc::new(payload.clone());
        let srv_thread = std::thread::spawn(move || {
            let _ = listener.set_nonblocking(true);
            while !stop_c.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let d = data_c.clone();
                        std::thread::spawn(move || {
                            let mut reader = BufReader::new(stream.try_clone().unwrap());
                            let mut req_line = String::new();
                            if reader.read_line(&mut req_line).is_err() {
                                return;
                            }
                            let is_head = req_line.starts_with("HEAD ");
                            let mut range_hdr: Option<String> = None;
                            loop {
                                let mut line = String::new();
                                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                                    break;
                                }
                                if let Some(val) =
                                    line.to_ascii_lowercase().strip_prefix("range:")
                                {
                                    range_hdr = Some(val.trim().to_string());
                                }
                            }
                            if is_head {
                                let hdr = format!(
                                    "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nETag: \"v1\"\r\nContent-Length: {}\r\n\r\n",
                                    d.len()
                                );
                                let _ = stream.write_all(hdr.as_bytes());
                                return;
                            }
                            if let Some(r) = range_hdr
                                .and_then(|s| s.strip_prefix("bytes=").map(str::to_string))
                            {
                                let mut parts = r.split('-');
                                let st: usize =
                                    parts.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                                let en: usize = parts
                                    .next()
                                    .and_then(|x| x.parse().ok())
                                    .unwrap_or(d.len() - 1)
                                    .min(d.len() - 1);
                                let slice = &d[st..=en];
                                // Probe (bytes=0-0) sees ETag v1; real segment
                                // requests see a changed resource (v2).
                                let etag = if st == 0 && en == 0 { "\"v1\"" } else { "\"v2\"" };
                                let hdr = format!(
                                    "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nETag: {etag}\r\nContent-Range: bytes {st}-{en}/{}\r\nContent-Length: {}\r\n\r\n",
                                    d.len(),
                                    slice.len()
                                );
                                let _ = stream.write_all(hdr.as_bytes());
                                let _ = stream.write_all(slice);
                                return;
                            }
                            let hdr = format!(
                                "HTTP/1.1 200 OK\r\nETag: \"v2\"\r\nContent-Length: {}\r\n\r\n",
                                d.len()
                            );
                            let _ = stream.write_all(hdr.as_bytes());
                            let _ = stream.write_all(&d);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let root = std::env::temp_dir().join(format!(
            "browserin_integrity_{}",
            Uuid::new_v4().simple()
        ));
        let mgr = DownloadManager::new(root.join("downloads.json"));
        let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        let _dl_id = mgr.start_segmented_download(
            SegmentedDownloadRequest {
                dl_id: None,
                tab_id: "tab-1".into(),
                profile_id: "prof-1".into(),
                profile_name: "Admin".into(),
                profile_color: "#2563eb".into(),
                is_ephemeral: false,
                url: format!("http://{addr}/bundle.bin"),
                target_dir: root.clone(),
                file_name_override: None,
                total_bytes: None,
                supports_range: false,
                threads: 4,
                cookie_header: None,
                user_agent: None,
                proxy_url: None,
                probe_before_start: true,
            },
            notify,
        );
        let deadline = Instant::now() + Duration::from_secs(15);
        while mgr.list()[0].status == DownloadStatus::InProgress && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(25));
        }
        let entries = mgr.list();
        assert_eq!(entries[0].status, DownloadStatus::Completed, "{entries:?}");
        assert_eq!(entries[0].segments, 1, "integrity fallback must run single-stream");
        assert_eq!(fs::read(&entries[0].path).unwrap(), payload);

        stop_srv.store(true, Ordering::Relaxed);
        let _ = srv_thread.join();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn segmented_engine_downloads_multi_thread_and_supports_pause_resume_and_fallback() {
        // 1. Start deterministic local HTTP/1.1 Range-capable server
        let payload: Vec<u8> = (0..(1536 * 1024)).map(|i| ((i * 31 + 7) % 251) as u8).collect();
        let payload_len = payload.len();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop_srv = Arc::new(AtomicBool::new(false));
        let srv_payload = Arc::new(payload.clone());

        let stop_c = stop_srv.clone();
        let data_c = srv_payload.clone();
        let srv_thread = std::thread::spawn(move || {
            let _ = listener.set_nonblocking(true);
            while !stop_c.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let d = data_c.clone();
                        std::thread::spawn(move || {
                            let mut reader = BufReader::new(stream.try_clone().unwrap());
                            let mut req_line = String::new();
                            if reader.read_line(&mut req_line).is_err() {
                                return;
                            }
                            let is_head = req_line.starts_with("HEAD ");
                            let is_fallback = req_line.contains("/single");
                            let mut range_hdr: Option<String> = None;
                            loop {
                                let mut line = String::new();
                                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                                    break;
                                }
                                let lower = line.to_ascii_lowercase();
                                if let Some(val) = lower.strip_prefix("range:") {
                                    range_hdr = Some(val.trim().to_string());
                                }
                            }

                            if is_head {
                                let hdr = if is_fallback {
                                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", d.len())
                                } else {
                                    format!("HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename=\"bundle.bin\"\r\n\r\n", d.len())
                                };
                                let _ = stream.write_all(hdr.as_bytes());
                                return;
                            }

                            if !is_fallback {
                                if let Some(r) = range_hdr.and_then(|s| s.strip_prefix("bytes=").map(str::to_string)) {
                                    let mut parts = r.split('-');
                                    let st = parts.next().and_then(|x| x.parse::<usize>().ok()).unwrap_or(0);
                                    let en = parts.next().and_then(|x| x.parse::<usize>().ok()).unwrap_or(d.len() - 1).min(d.len() - 1);
                                    let slice = &d[st..=en];
                                    let hdr = format!(
                                        "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {st}-{en}/{}\r\nContent-Length: {}\r\n\r\n",
                                        d.len(),
                                        slice.len()
                                    );
                                    let _ = stream.write_all(hdr.as_bytes());
                                    // Stream with tiny delay on large chunks so pause test can catch it mid-flight
                                    for chunk in slice.chunks(64 * 1024) {
                                        if stream.write_all(chunk).is_err() {
                                            return;
                                        }
                                        std::thread::sleep(Duration::from_millis(8));
                                    }
                                    return;
                                }
                            }

                            let hdr = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", d.len());
                            let _ = stream.write_all(hdr.as_bytes());
                            let _ = stream.write_all(&d);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let root = std::env::temp_dir().join(format!("browserin_seg_{}", Uuid::new_v4().simple()));
        let store_path = root.join("downloads.json");
        let mgr = DownloadManager::new(store_path.clone());
        let sig = Arc::new((Mutex::new(0_usize), Condvar::new()));
        let sig_c = sig.clone();
        let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let (m, cv) = &*sig_c;
            *m.lock().unwrap_or_else(|e| e.into_inner()) += 1;
            cv.notify_all();
        });

        // A. Multi-thread download with pause + resume
        let dl_id = mgr.start_segmented_download(
            SegmentedDownloadRequest {
                dl_id: None,
                tab_id: "tab-1".into(),
                profile_id: "prof-adm".into(),
                profile_name: "Admin".into(),
                profile_color: "#2563eb".into(),
                is_ephemeral: false,
                url: format!("http://{addr}/bundle.bin"),
                target_dir: root.clone(),
                file_name_override: None,
                total_bytes: None,
                supports_range: false,
                threads: 4,
                cookie_header: None,
                user_agent: None,
                proxy_url: None,
                probe_before_start: true,
            },
            notify.clone(),
        );

        std::thread::sleep(Duration::from_millis(70));
        let paused = mgr.pause_segmented(&dl_id);
        assert!(paused || mgr.list()[0].status == DownloadStatus::Completed);

        let deadline = Instant::now() + Duration::from_secs(5);
        while mgr.list()[0].status == DownloadStatus::InProgress && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(25));
        }

        if mgr.list()[0].status == DownloadStatus::Paused {
            mgr.resume_segmented(&dl_id, 4, None, None, None, notify.clone()).unwrap();
        }
        let deadline2 = Instant::now() + Duration::from_secs(8);
        while mgr.list()[0].status == DownloadStatus::InProgress && Instant::now() < deadline2 {
            std::thread::sleep(Duration::from_millis(25));
        }

        let entries = mgr.list();
        assert_eq!(entries[0].status, DownloadStatus::Completed);
        assert_eq!(entries[0].file_name, "bundle.bin");
        assert_eq!(entries[0].received_bytes, payload_len as u64);
        assert_eq!(fs::read(&entries[0].path).unwrap(), payload);

        // Persisted to downloads.json. The worker marks the entry Completed
        // in memory just before its final persist flush runs, so poll the
        // on-disk state briefly instead of racing that flush.
        let persist_deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let reloaded = DownloadManager::new(store_path.clone());
            if matches!(
                reloaded.list().first().map(|e| &e.status),
                Some(DownloadStatus::Completed)
            ) {
                assert_eq!(reloaded.list().len(), 1);
                break;
            }
            assert!(
                Instant::now() < persist_deadline,
                "status terpersist tidak pernah Completed"
            );
            std::thread::sleep(Duration::from_millis(25));
        }

        // B. Single-stream fallback + Ephemeral isolation (not persisted)
        let _dl_eph = mgr.start_segmented_download(
            SegmentedDownloadRequest {
                dl_id: None,
                tab_id: "tab-eph".into(),
                profile_id: "eph".into(),
                profile_name: "Ephemeral".into(),
                profile_color: "#6b7280".into(),
                is_ephemeral: true,
                url: format!("http://{addr}/single"),
                target_dir: root.clone(),
                file_name_override: Some("single.bin".into()),
                total_bytes: None,
                supports_range: false,
                threads: 4,
                cookie_header: None,
                user_agent: None,
                proxy_url: None,
                probe_before_start: true,
            },
            notify,
        );
        let deadline3 = Instant::now() + Duration::from_secs(5);
        while mgr.active_count() > 0 && Instant::now() < deadline3 {
            std::thread::sleep(Duration::from_millis(25));
        }
        let list2 = mgr.list();
        assert_eq!(list2.len(), 2);
        assert_eq!(list2[0].status, DownloadStatus::Completed);
        assert_eq!(fs::read(&list2[0].path).unwrap(), payload);

        // Ephemeral item MUST NOT appear in reloaded downloads.json
        let reloaded2 = DownloadManager::new(store_path);
        assert_eq!(reloaded2.list().len(), 1);

        stop_srv.store(true, Ordering::Relaxed);
        let _ = srv_thread.join();
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn probe_recovers_size_when_head_forbidden_and_webview_completion_reads_disk_size() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv_thread = std::thread::spawn(move || {
            for _ in 0..2 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0_u8; 2048];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    if req.starts_with("HEAD ") {
                        let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
                    } else if req.to_ascii_lowercase().contains("range: bytes=0-0") {
                        let _ = stream.write_all(
                            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-0/2097152\r\nContent-Length: 1\r\nContent-Disposition: attachment; filename=\"installer.exe\"\r\n\r\na",
                        );
                    }
                }
            }
        });

        let info = probe_http_download(&format!("http://{addr}/signed.bin"), None, None, None).unwrap();
        assert_eq!(info.total_bytes, Some(2_097_152));
        assert!(info.supports_range);
        assert_eq!(info.suggested_name.as_deref(), Some("installer.exe"));
        let _ = srv_thread.join();

        let root = std::env::temp_dir().join(format!("browserin_sz_{}", Uuid::new_v4().simple()));
        let _ = fs::create_dir_all(&root);
        let bin_path = root.join("sample.bin");
        fs::write(&bin_path, vec![7_u8; 4096]).unwrap();

        let mgr = DownloadManager::new(root.join("downloads.json"));
        mgr.register_webview_download(DownloadEntry {
            id: "wv-1".into(),
            tab_id: "tab-1".into(),
            profile_id: "p1".into(),
            profile_name: "Admin".into(),
            profile_color: "#2563eb".into(),
            is_ephemeral: false,
            url: "https://example.com/sample.bin".into(),
            file_name: "sample.bin".into(),
            path: bin_path.display().to_string(),
            status: DownloadStatus::InProgress,
            received_bytes: 0,
            total_bytes: None,
            speed_bps: 0,
            segments: 1,
            active_threads: 1,
            engine: DownloadEngineKind::WebView,
            supports_range: false,
            error: None,
            started_at: 1,
            finished_at: None,
        });
        mgr.mark_webview_status("wv-1", DownloadStatus::Completed, None);
        let list = mgr.list();
        assert_eq!(list[0].total_bytes, Some(4096));
        assert_eq!(list[0].received_bytes, 4096);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn segmented_worker_recovers_from_premature_eof_near_end() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;
        use std::sync::atomic::AtomicBool;

        let payload_len = 700_000_usize;
        let payload: Vec<u8> = (0..payload_len).map(|i| (i % 241) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_srv = stop.clone();
        let payload_srv = payload.clone();
        let first_cut_done = Arc::new(AtomicBool::new(false));
        let _ = listener.set_nonblocking(true);

        let srv_thread = std::thread::spawn(move || {
            while !stop_srv.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let d = payload_srv.clone();
                        let cut_flag = first_cut_done.clone();
                        std::thread::spawn(move || {
                            let mut buf = [0_u8; 4096];
                            let n = stream.read(&mut buf).unwrap_or(0);
                            let req = String::from_utf8_lossy(&buf[..n]);
                            if req.starts_with("HEAD ") {
                                let hdr = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n\r\n",
                                    d.len()
                                );
                                let _ = stream.write_all(hdr.as_bytes());
                                return;
                            }
                            if let Some(range_line) = req.lines().find(|l| l.to_ascii_lowercase().starts_with("range:")) {
                                let spec = range_line.split(':').nth(1).unwrap_or("").trim().trim_start_matches("bytes=");
                                let mut parts = spec.split('-');
                                let s = parts.next().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                                let e = parts.next().and_then(|v| v.parse::<usize>().ok()).unwrap_or(d.len() - 1).min(d.len() - 1);
                                let slice = &d[s..=e];
                                // Intentionally truncate the very first tail-segment response cleanly to trigger premature EOF recovery
                                if !cut_flag.swap(true, Ordering::SeqCst) && slice.len() > 2048 {
                                    let trunc = slice.len() - 1024;
                                    let hdr = format!(
                                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {s}-{e}/{}\r\nContent-Length: {trunc}\r\n\r\n",
                                        d.len()
                                    );
                                    let _ = stream.write_all(hdr.as_bytes());
                                    let _ = stream.write_all(&slice[..trunc]);
                                    return;
                                }
                                let hdr = format!(
                                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {s}-{e}/{}\r\nContent-Length: {}\r\n\r\n",
                                    d.len(),
                                    slice.len()
                                );
                                let _ = stream.write_all(hdr.as_bytes());
                                let _ = stream.write_all(slice);
                            }
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let root = std::env::temp_dir().join(format!("browserin_eof_{}", Uuid::new_v4().simple()));
        let mgr = DownloadManager::new(root.join("downloads.json"));
        let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        mgr.start_segmented_download(
            SegmentedDownloadRequest {
                dl_id: None,
                tab_id: "tab-1".into(),
                profile_id: "p1".into(),
                profile_name: "Admin".into(),
                profile_color: "#2563eb".into(),
                is_ephemeral: false,
                url: format!("http://{addr}/trunc.bin"),
                target_dir: root.clone(),
                file_name_override: None,
                total_bytes: None,
                supports_range: false,
                threads: 2,
                cookie_header: None,
                user_agent: None,
                proxy_url: None,
                probe_before_start: true,
            },
            notify,
        );
        let deadline = Instant::now() + Duration::from_secs(6);
        while mgr.active_count() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(25));
        }
        let entries = mgr.list();
        assert_eq!(entries[0].status, DownloadStatus::Completed);
        assert_eq!(entries[0].received_bytes, payload_len as u64);
        assert_eq!(fs::read(&entries[0].path).unwrap(), payload);

        stop.store(true, Ordering::Relaxed);
        let _ = srv_thread.join();
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cancel_keeps_history_and_part_for_resume_while_remove_deletes() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;
        use std::sync::atomic::AtomicBool;

        let payload_len = 800_000_usize;
        let payload: Vec<u8> = (0..payload_len).map(|i| ((i * 7) % 251) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_srv = stop.clone();
        let payload_srv = payload.clone();
        let _ = listener.set_nonblocking(true);

        let srv_thread = std::thread::spawn(move || {
            while !stop_srv.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let d = payload_srv.clone();
                        std::thread::spawn(move || {
                            let mut buf = [0_u8; 4096];
                            let n = stream.read(&mut buf).unwrap_or(0);
                            let req = String::from_utf8_lossy(&buf[..n]);
                            if req.starts_with("HEAD ") {
                                let hdr = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n\r\n",
                                    d.len()
                                );
                                let _ = stream.write_all(hdr.as_bytes());
                                return;
                            }
                            if let Some(range_line) = req.lines().find(|l| l.to_ascii_lowercase().starts_with("range:")) {
                                let spec = range_line.split(':').nth(1).unwrap_or("").trim().trim_start_matches("bytes=");
                                let mut parts = spec.split('-');
                                let s = parts.next().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                                let e = parts.next().and_then(|v| v.parse::<usize>().ok()).unwrap_or(d.len() - 1).min(d.len() - 1);
                                let slice = &d[s..=e];
                                let hdr = format!(
                                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {s}-{e}/{}\r\nContent-Length: {}\r\n\r\n",
                                    d.len(),
                                    slice.len()
                                );
                                let _ = stream.write_all(hdr.as_bytes());
                                for chunk in slice.chunks(32 * 1024) {
                                    if stream.write_all(chunk).is_err() {
                                        return;
                                    }
                                    std::thread::sleep(Duration::from_millis(8));
                                }
                            }
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let root = std::env::temp_dir().join(format!("browserin_cancel_{}", Uuid::new_v4().simple()));
        let store_path = root.join("downloads.json");
        let mgr = DownloadManager::new(store_path.clone());
        let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});

        let dl_id = mgr.start_segmented_download(
            SegmentedDownloadRequest {
                dl_id: None,
                tab_id: "tab-1".into(),
                profile_id: "p1".into(),
                profile_name: "Admin".into(),
                profile_color: "#2563eb".into(),
                is_ephemeral: false,
                url: format!("http://{addr}/cancelable.bin"),
                target_dir: root.clone(),
                file_name_override: None,
                total_bytes: None,
                supports_range: false,
                threads: 4,
                cookie_header: None,
                user_agent: None,
                proxy_url: None,
                probe_before_start: true,
            },
            notify.clone(),
        );

        std::thread::sleep(Duration::from_millis(70));
        mgr.cancel_segmented(&dl_id);
        let dl = Instant::now() + Duration::from_secs(4);
        while mgr.list()[0].status == DownloadStatus::InProgress && Instant::now() < dl {
            std::thread::sleep(Duration::from_millis(20));
        }

        let after_cancel = mgr.list();
        assert_eq!(after_cancel.len(), 1);
        assert_eq!(after_cancel[0].status, DownloadStatus::Cancelled);

        // Resume from cancelled state completes cleanly
        mgr.resume_segmented(&dl_id, 4, None, None, None, notify).unwrap();
        let dl2 = Instant::now() + Duration::from_secs(6);
        while mgr.active_count() > 0 && Instant::now() < dl2 {
            std::thread::sleep(Duration::from_millis(25));
        }
        let done = mgr.list();
        assert_eq!(done[0].status, DownloadStatus::Completed);
        assert_eq!(fs::read(&done[0].path).unwrap(), payload);

        // Explicit remove_entry removes from history & disk store
        mgr.remove_entry(&dl_id);
        assert!(mgr.list().is_empty());
        assert!(DownloadManager::new(store_path).list().is_empty());

        stop.store(true, Ordering::Relaxed);
        let _ = srv_thread.join();
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn windows_explorer_reveal_quotes_only_path_not_select_flag() {
        let root = std::env::temp_dir().join(format!("browserin exp {}", Uuid::new_v4().simple()));
        let sub = root.join("Sub Folder");
        fs::create_dir_all(&sub).unwrap();
        let file = sub.join("report (1).zip");
        fs::write(&file, b"ok").unwrap();

        let slash_path = PathBuf::from(file.to_string_lossy().replace('\\', "/"));
        let arg = build_windows_explorer_raw_arg(&slash_path).unwrap();
        let path_part = arg
            .strip_prefix("/select,\"")
            .and_then(|s| s.strip_suffix('"'))
            .expect("arg must wrap only path in quotes");
        assert!(!path_part.contains('/'), "explorer path must use backslashes: {arg}");
        assert!(path_part.ends_with("Sub Folder\\report (1).zip"));

        fs::remove_file(&file).unwrap();
        let parent_arg = build_windows_explorer_raw_arg(&file).unwrap();
        assert!(parent_arg.starts_with('"') && parent_arg.ends_with("Sub Folder\""));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn probe_falls_back_to_plain_get_when_head_and_range_rejected() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv_thread = std::thread::spawn(move || {
            for _ in 0..3 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0_u8; 2048];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    if req.starts_with("HEAD ") {
                        let _ = stream.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n");
                    } else if req.to_ascii_lowercase().contains("range:") {
                        let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
                    } else {
                        let _ = stream.write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 8192\r\nContent-Disposition: attachment; filename=\"direct.zip\"\r\n\r\nhello",
                        );
                    }
                }
            }
        });

        let info = probe_http_download(&format!("http://{addr}/download.php?id=9"), None, None, None).unwrap();
        assert_eq!(info.status, 200);
        assert_eq!(info.total_bytes, Some(8192));
        assert!(!info.supports_range);
        assert_eq!(info.suggested_name.as_deref(), Some("direct.zip"));
        let _ = srv_thread.join();
    }

    #[test]
    fn saves_completed_torrent_bytes_to_unique_download_path_and_history() {
        let root = std::env::temp_dir().join(format!("browserin_save_tor_{}", Uuid::new_v4().simple()));
        let store_path = root.join("downloads.json");
        let target_dir = root.join("Downloads");

        assert_eq!(
            infer_torrent_save_filename("https://example.org/files/Ubuntu%2024.torrent", "Ignored"),
            "Ubuntu 24.torrent"
        );
        assert_eq!(
            infer_torrent_save_filename("https://example.org/dl.php?id=99", "Arch:Linux/ISO"),
            "Arch_Linux_ISO.torrent"
        );

        let mgr = DownloadManager::new(store_path.clone());
        let first = mgr
            .save_completed_bytes_file(
                b"d4:infod4:name4:testee",
                "sample.torrent",
                "https://example.org/sample.torrent",
                "prof-1",
                "Admin",
                "#2563EB",
                false,
                &target_dir,
            )
            .unwrap();
        let second = mgr
            .save_completed_bytes_file(
                b"d4:infod4:name5:test2ee",
                "sample.torrent",
                "https://example.org/sample.torrent",
                "prof-e",
                "Ephemeral",
                "#0EA5E9",
                true,
                &target_dir,
            )
            .unwrap();

        assert_eq!(first.file_name, "sample.torrent");
        assert_eq!(second.file_name, "sample (1).torrent");
        assert_eq!(first.status, DownloadStatus::Completed);
        assert_eq!(fs::read(&first.path).unwrap(), b"d4:infod4:name4:testee");
        assert_eq!(mgr.list().len(), 2);

        let reloaded = DownloadManager::new(store_path);
        assert_eq!(reloaded.list().len(), 1);
        assert_eq!(reloaded.list()[0].file_name, "sample.torrent");

        // Keep file on disk when delete_from_disk == false, remove when true
        let keep_entry = reloaded.list()[0].clone();
        assert!(Path::new(&keep_entry.path).is_file());
        reloaded.remove_entry_with_disk(&keep_entry.id, false);
        assert!(Path::new(&keep_entry.path).is_file());

        let del_entry = reloaded
            .save_completed_bytes_file(
                b"delete-me",
                "remove_disk.bin",
                "https://example.org/remove_disk.bin",
                "prof-1",
                "Admin",
                "#2563EB",
                false,
                &target_dir,
            )
            .unwrap();
        assert!(Path::new(&del_entry.path).is_file());
        reloaded.remove_entry_with_disk(&del_entry.id, true);
        assert!(!Path::new(&del_entry.path).is_file());
        assert!(reloaded.list().is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn recycle_bin_path_builder_strips_unc_and_rejects_empty_or_root_paths() {
        assert!(build_recycle_bin_double_null_path(Path::new("")).is_err());
        #[cfg(windows)]
        {
            assert!(build_recycle_bin_double_null_path(Path::new(r"C:\")).is_err());
            assert!(build_recycle_bin_double_null_path(Path::new(r"\\?\D:\")).is_err());
            let encoded = build_recycle_bin_double_null_path(Path::new(r"\\?\D:\Downloads\My File.pdf\"))
                .expect("valid file path must encode");
            assert!(encoded.ends_with(&[0, 0]));
            let decoded = String::from_utf16(&encoded[..encoded.len() - 2]).unwrap();
            assert_eq!(decoded, r"D:\Downloads\My File.pdf");
        }
    }
}
