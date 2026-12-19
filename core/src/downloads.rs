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

mod http;
mod manager;
mod engine;
mod engine2;
mod workers;
mod workers_monitor;
mod reveal;
#[cfg(test)]
mod tests_path;
#[cfg(test)]
mod tests_engine1;
#[cfg(test)]
mod tests_engine2;
pub use reveal::reveal_in_explorer;
pub use http::{infer_filename_from_url, infer_torrent_save_filename, is_https_downgrade, parse_content_disposition_filename, parse_content_range, parse_content_range_total, probe_http_download, same_origin_str};
pub(crate) use http::{apply_common_headers, build_http_agent, call_following_redirects, percent_decode_utf8, RedirectGuardError};