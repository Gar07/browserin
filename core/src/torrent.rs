//! Platform-neutral BitTorrent engine for Browserin (lazy-init `librqbit` session over `tokio`).

use std::collections::HashMap;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use librqbit::api::TorrentIdOrHash;
use librqbit::dht::DhtPersistenceConfig;
use librqbit::limits::LimitsConfig;
use librqbit::{
    torrent_from_bytes, AddTorrent, AddTorrentOptions, AddTorrentResponse, ConnectionOptions,
    DhtSessionConfig, ListenerMode, ListenerOptions, Magnet, ManagedTorrent, Session,
    SessionOptions, TorrentStatsState,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::downloads::{apply_common_headers, build_http_agent, call_following_redirects, RedirectGuardError};
use crate::profile::{build_profile_proxy_url, ProxyMode};
use crate::state::TorrentPreferences;

const MAX_TORRENT_FILE_BYTES: usize = 16 * 1024 * 1024;
const MAX_ACTIVE_CONCURRENT_INITS: usize = 4;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TorrentState {
    Initializing,
    Downloading,
    Seeding,
    Paused,
    Completed,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TorrentTaskEntry {
    pub id: String,
    pub info_hash: String,
    pub name: String,
    #[serde(default)]
    pub profile_id: String,
    pub profile_name: String,
    #[serde(default)]
    pub profile_color: String,
    #[serde(default)]
    pub is_ephemeral: bool,
    pub source_uri: String,
    pub save_dir: String,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub downloaded_bytes: u64,
    #[serde(default)]
    pub uploaded_bytes: u64,
    #[serde(default)]
    pub download_bps: u64,
    #[serde(default)]
    pub upload_bps: u64,
    #[serde(default)]
    pub peers: u32,
    #[serde(default)]
    pub seeds: u32,
    pub state: TorrentState,
    #[serde(default)]
    pub error: Option<String>,
    pub added_at_secs: u64,
    #[serde(default)]
    pub meta_file_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedMagnetInfo {
    pub info_hash: String,
    pub display_name: Option<String>,
    pub trackers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTorrentMetaInfo {
    pub info_hash: String,
    pub name: String,
    pub total_bytes: u64,
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Returns true when `raw` uses the `magnet:` URI scheme.
pub fn is_magnet_uri(raw: &str) -> bool {
    raw.trim_start()
        .to_ascii_lowercase()
        .starts_with("magnet:")
}

/// Validates a `magnet:?` URI and extracts its info-hash, optional display name (`dn=`), and trackers.
pub fn parse_magnet_info(raw: &str) -> Result<ParsedMagnetInfo, String> {
    let trimmed = raw.trim();
    if !is_magnet_uri(trimmed) {
        return Err("Tautan harus menggunakan skema magnet:".to_string());
    }
    let parsed = Magnet::parse(trimmed).map_err(|e| format!("Magnet link tidak valid: {e}"))?;
    let info_hash = if let Some(id20) = parsed.as_id20() {
        id20.as_string()
    } else if let Some(id32) = parsed.as_id32() {
        use std::fmt::Write;
        let mut out = String::with_capacity(64);
        for b in id32.0 {
            let _ = write!(&mut out, "{b:02x}");
        }
        out
    } else {
        return Err("Magnet link tidak memiliki info-hash".to_string());
    };
    let display_name = parsed
        .name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    Ok(ParsedMagnetInfo {
        info_hash,
        display_name,
        trackers: parsed.trackers,
    })
}

/// Parses raw `.torrent` bencoded metadata and extracts its info-hash, name, and total size.
pub fn parse_torrent_file_info(bytes: &[u8]) -> Result<ParsedTorrentMetaInfo, String> {
    if bytes.is_empty() {
        return Err("File .torrent kosong".to_string());
    }
    let meta = torrent_from_bytes(bytes)
        .map_err(|e| format!("Metadata .torrent tidak valid: {e}"))?;
    let info_hash = meta.info_hash.as_string();
    let validated = meta
        .info
        .data
        .validate()
        .map_err(|e| format!("Metadata .torrent tidak valid: {e}"))?;
    let name = validated
        .name()
        .map(|n| n.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("torrent-{}.data", &info_hash[..info_hash.len().min(8)]));
    let total_bytes = validated.lengths().total_length();
    Ok(ParsedTorrentMetaInfo {
        info_hash,
        name,
        total_bytes,
    })
}

/// Returns true if a URL path or response MIME type identifies a `.torrent` metadata file.
pub fn is_torrent_mime_or_path(raw_url: &str, mime: Option<&str>) -> bool {
    if let Some(m) = mime {
        let lower = m.to_ascii_lowercase();
        if lower.contains("application/x-bittorrent") || lower.contains("application/bittorrent") {
            return true;
        }
    }
    if let Ok(parsed) = url::Url::parse(raw_url.trim()) {
        if parsed.path().to_ascii_lowercase().ends_with(".torrent") {
            return true;
        }
        for (_, v) in parsed.query_pairs() {
            if v.to_ascii_lowercase().ends_with(".torrent") {
                return true;
            }
        }
        return false;
    }
    raw_url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .ends_with(".torrent")
}

/// Downloads `.torrent` metadata bytes (capped at 16 MiB) using OS native TLS and optional profile proxy.
pub fn fetch_torrent_url_bytes(
    url_str: &str,
    cookie_header: Option<&str>,
    user_agent: Option<&str>,
    proxy_url: Option<&str>,
) -> Result<Vec<u8>, String> {
    let agent = build_http_agent(proxy_url, Some(25))?;
    let resp = match call_following_redirects(url_str, cookie_header, |u, ck| {
        apply_common_headers(agent.get(u), ck, user_agent)
    }) {
        Ok(r) => r,
        Err(RedirectGuardError::Ureq(e)) => {
            return Err(format!("Gagal mengunduh metadata .torrent: {e}"))
        }
        Err(RedirectGuardError::Message(m)) => return Err(m),
    };
    if resp.status() >= 400 {
        return Err(format!("Server mengembalikan HTTP {}", resp.status()));
    }
    if let Some(cl) = resp
        .header("Content-Length")
        .and_then(|s| s.trim().parse::<usize>().ok())
    {
        if cl > MAX_TORRENT_FILE_BYTES {
            return Err("Berkas melebihi batas ukuran metadata .torrent (16 MB)".to_string());
        }
    }
    use std::io::Read;
    let mut buf = Vec::new();
    let mut reader = resp.into_reader().take((MAX_TORRENT_FILE_BYTES + 1) as u64);
    reader
        .read_to_end(&mut buf)
        .map_err(|e| format!("Gagal membaca data .torrent: {e}"))?;
    if buf.len() > MAX_TORRENT_FILE_BYTES {
        return Err("Berkas melebihi batas ukuran metadata .torrent (16 MB)".to_string());
    }
    let _ = parse_torrent_file_info(&buf)?;
    Ok(buf)
}

/// Resolves the most useful path on disk to reveal or open for a completed torrent task.
pub fn resolve_torrent_open_path(entry: &TorrentTaskEntry) -> PathBuf {
    let base = PathBuf::from(&entry.save_dir);
    let trimmed = entry.name.trim();
    if !trimmed.is_empty() {
        let candidate = base.join(trimmed);
        if candidate.exists() {
            return candidate;
        }
    }
    base
}

/// Validates and normalizes an optional SOCKS5 proxy (`host:port` or `socks5://user:pass@host:port`) for `librqbit`.
pub fn normalize_torrent_socks5_proxy(raw: Option<&str>) -> Result<Option<String>, String> {
    let trimmed = raw.unwrap_or("").trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    build_profile_proxy_url(&ProxyMode::Socks5, Some(trimmed)).map(|u| u.map(|x| x.to_string()))
}

fn rate_limits_from_prefs(prefs: &TorrentPreferences) -> LimitsConfig {
    let dl = prefs
        .max_download_kbps
        .checked_mul(1024)
        .and_then(NonZeroU32::new);
    let ul = prefs
        .max_upload_kbps
        .checked_mul(1024)
        .and_then(NonZeroU32::new);
    LimitsConfig {
        download_bps: dl,
        upload_bps: ul,
    }
}

mod worker;
mod manager;
mod session;
mod engine;
mod poll;
#[cfg(test)]
mod tests;
pub use manager::TorrentManager;
pub use poll::next_state_when_finished;