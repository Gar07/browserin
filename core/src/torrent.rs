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
    DhtSessionConfig, Magnet, ManagedTorrent, Session, SessionOptions, TorrentStatsState,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::downloads::{apply_common_headers, build_http_agent};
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
    let req = apply_common_headers(agent.get(url_str), cookie_header, user_agent);
    let resp = req
        .call()
        .map_err(|e| format!("Gagal mengunduh metadata .torrent: {e}"))?;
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

fn same_torrent_routing(left: &TorrentPreferences, right: &TorrentPreferences) -> bool {
    left.socks5_proxy == right.socks5_proxy && left.enable_dht == right.enable_dht
}

enum WorkerCmd {
    StartMagnet {
        task_id: String,
        uri: String,
        save_dir: PathBuf,
    },
    StartBytes {
        task_id: String,
        bytes: Vec<u8>,
        save_dir: PathBuf,
    },
    Pause {
        task_id: String,
    },
    Resume {
        task_id: String,
        source_uri: String,
        bytes: Option<Vec<u8>>,
        save_dir: PathBuf,
    },
    Remove {
        task_id: String,
        delete_files: bool,
        fallback_entry: Box<TorrentTaskEntry>,
        fallback_meta_bytes: Option<Vec<u8>>,
    },
    UpdatePrefs {
        prefs: TorrentPreferences,
    },
    AddFinished {
        task_id: String,
        generation: u64,
        result: Result<Arc<ManagedTorrent>, String>,
    },
    Shutdown(Sender<()>),
}

struct WorkerHandle {
    tx: Sender<WorkerCmd>,
    join: Option<JoinHandle<()>>,
}

/// Lazy-initialized BitTorrent task manager keeping startup memory and thread count at zero until used.
pub struct TorrentManager {
    store_path: PathBuf,
    meta_dir: PathBuf,
    dht_path: PathBuf,
    entries: Arc<Mutex<Vec<TorrentTaskEntry>>>,
    prefs: Arc<Mutex<TorrentPreferences>>,
    worker: Mutex<Option<WorkerHandle>>,
    notify: Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>,
}

impl TorrentManager {
    pub fn new(store_path: PathBuf) -> Self {
        let meta_dir = store_path.with_file_name("torrents_meta");
        let dht_path = store_path.with_file_name("torrent_dht.json");
        let loaded = Self::load_persisted_entries(&store_path);
        Self {
            store_path,
            meta_dir,
            dht_path,
            entries: Arc::new(Mutex::new(loaded)),
            prefs: Arc::new(Mutex::new(TorrentPreferences::default())),
            worker: Mutex::new(None),
            notify: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_notify(&self, cb: Arc<dyn Fn() + Send + Sync>) {
        *self.notify.lock().unwrap() = Some(cb);
    }

    pub fn is_runtime_started(&self) -> bool {
        self.worker.lock().unwrap().as_ref().is_some_and(|worker| {
            worker.join.as_ref().is_some_and(|join| !join.is_finished())
        })
    }

    pub fn apply_preferences(&self, prefs: TorrentPreferences) {
        *self.prefs.lock().unwrap() = prefs.clone();
        if let Some(w) = self.worker.lock().unwrap().as_ref() {
            let _ = w.tx.send(WorkerCmd::UpdatePrefs { prefs });
        }
    }

    pub fn snapshot_tasks(&self) -> Vec<TorrentTaskEntry> {
        self.entries.lock().unwrap().clone()
    }

    pub fn has_active_tasks(&self) -> bool {
        self.entries.lock().unwrap().iter().any(|t| {
            matches!(
                t.state,
                TorrentState::Initializing | TorrentState::Downloading | TorrentState::Seeding
            )
        })
    }

    fn emit_notify(&self) {
        Self::emit_notify_arc(&self.notify);
    }

    fn emit_notify_arc(notify: &Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>) {
        if let Some(cb) = notify.lock().unwrap().as_ref().cloned() {
            cb();
        }
    }

    fn load_persisted_entries(path: &Path) -> Vec<TorrentTaskEntry> {
        let Ok(raw) = fs::read_to_string(path) else {
            return Vec::new();
        };
        let mut parsed: Vec<TorrentTaskEntry> = serde_json::from_str(&raw).unwrap_or_default();
        parsed.retain(|t| !t.is_ephemeral);
        for item in &mut parsed {
            if matches!(
                item.state,
                TorrentState::Initializing | TorrentState::Downloading | TorrentState::Seeding
            ) {
                item.state = TorrentState::Paused;
                item.download_bps = 0;
                item.upload_bps = 0;
                item.peers = 0;
                item.seeds = 0;
            }
        }
        parsed
    }

    fn persist_snapshot(store_path: &Path, entries: &Arc<Mutex<Vec<TorrentTaskEntry>>>) {
        let snapshot: Vec<TorrentTaskEntry> = entries
            .lock()
            .unwrap()
            .iter()
            .filter(|t| !t.is_ephemeral)
            .cloned()
            .collect();
        if let Some(parent) = store_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&snapshot) {
            let _ = fs::write(store_path, json);
        }
    }

    fn save_meta_bytes(&self, task_id: &str, bytes: &[u8]) -> Option<String> {
        let _ = fs::create_dir_all(&self.meta_dir);
        let file_name = format!("{task_id}.torrent");
        let path = self.meta_dir.join(&file_name);
        fs::write(&path, bytes).ok()?;
        Some(file_name)
    }

    fn remove_meta_file(meta_dir: &Path, meta_file_name: Option<&str>) {
        if let Some(name) = meta_file_name {
            let _ = fs::remove_file(meta_dir.join(name));
        }
    }

    fn ensure_worker_tx(&self) -> Result<Sender<WorkerCmd>, String> {
        let mut guard = self.worker.lock().unwrap();
        if let Some(w) = guard.as_ref().filter(|w| w.join.as_ref().is_some_and(|join| !join.is_finished())) {
            return Ok(w.tx.clone());
        }
        let (tx, rx) = mpsc::channel();
        let worker_tx = tx.clone();
        let store_path = self.store_path.clone();
        let dht_path = self.dht_path.clone();
        let entries = self.entries.clone();
        let prefs = self.prefs.clone();
        let notify = self.notify.clone();
        let default_dir = std::env::temp_dir().join("browserin_torrents_default");
        let join = std::thread::Builder::new()
            .name("browserin-torrent-rt".into())
            .spawn(move || {
                run_worker_thread(
                    worker_tx,
                    rx,
                    store_path,
                    dht_path,
                    default_dir,
                    entries,
                    prefs,
                    notify,
                );
            })
            .map_err(|e| format!("Gagal memulai worker torrent: {e}"))?;
        *guard = Some(WorkerHandle {
            tx: tx.clone(),
            join: Some(join),
        });
        Ok(tx)
    }

    fn check_enabled(&self) -> Result<(), String> {
        if !self.prefs.lock().unwrap().enabled {
            return Err("Engine torrent sedang dinonaktifkan di Pengaturan".to_string());
        }
        Ok(())
    }

    fn find_duplicate_by_hash(
        &self,
        info_hash: &str,
        profile_id: &str,
    ) -> Option<TorrentTaskEntry> {
        self.entries
            .lock()
            .unwrap()
            .iter()
            .find(|t| {
                t.profile_id == profile_id
                    && !info_hash.is_empty()
                    && t.info_hash.eq_ignore_ascii_case(info_hash)
            })
            .cloned()
    }

    /// Starts or deduplicates a magnet download on the lazy background worker.
    pub fn add_magnet(
        &self,
        raw_uri: &str,
        profile_id: &str,
        profile_name: &str,
        profile_color: &str,
        is_ephemeral: bool,
        save_dir: &Path,
    ) -> Result<TorrentTaskEntry, String> {
        self.check_enabled()?;
        let parsed = parse_magnet_info(raw_uri)?;
        if let Some(existing) = self.find_duplicate_by_hash(&parsed.info_hash, profile_id) {
            if matches!(existing.state, TorrentState::Paused | TorrentState::Error) {
                let _ = self.resume_task(&existing.id);
            }
            return Ok(existing);
        }

        let _ = fs::create_dir_all(save_dir);
        let id = format!("tor-{}", Uuid::new_v4().simple());
        let short_hash = &parsed.info_hash[..parsed.info_hash.len().min(8)];
        let name = parsed
            .display_name
            .unwrap_or_else(|| format!("magnet-{short_hash}"));
        let entry = TorrentTaskEntry {
            id: id.clone(),
            info_hash: parsed.info_hash,
            name,
            profile_id: profile_id.to_string(),
            profile_name: profile_name.to_string(),
            profile_color: profile_color.to_string(),
            is_ephemeral,
            source_uri: raw_uri.trim().to_string(),
            save_dir: save_dir.display().to_string(),
            total_bytes: 0,
            downloaded_bytes: 0,
            uploaded_bytes: 0,
            download_bps: 0,
            upload_bps: 0,
            peers: 0,
            seeds: 0,
            state: TorrentState::Initializing,
            error: None,
            added_at_secs: unix_now_secs(),
            meta_file_name: None,
        };
        {
            let mut guard = self.entries.lock().unwrap();
            guard.insert(0, entry.clone());
        }
        Self::persist_snapshot(&self.store_path, &self.entries);
        let tx = self.ensure_worker_tx()?;
        let _ = tx.send(WorkerCmd::StartMagnet {
            task_id: id,
            uri: entry.source_uri.clone(),
            save_dir: save_dir.to_path_buf(),
        });
        self.emit_notify();
        Ok(entry)
    }

    /// Starts or deduplicates a `.torrent` download from raw bencoded bytes.
    pub fn add_torrent_bytes(
        &self,
        bytes: Vec<u8>,
        source_uri: &str,
        profile_id: &str,
        profile_name: &str,
        profile_color: &str,
        is_ephemeral: bool,
        save_dir: &Path,
    ) -> Result<TorrentTaskEntry, String> {
        self.check_enabled()?;
        let meta = parse_torrent_file_info(&bytes)?;
        if let Some(existing) = self.find_duplicate_by_hash(&meta.info_hash, profile_id) {
            if matches!(existing.state, TorrentState::Paused | TorrentState::Error) {
                let _ = self.resume_task(&existing.id);
            }
            return Ok(existing);
        }

        let _ = fs::create_dir_all(save_dir);
        let id = format!("tor-{}", Uuid::new_v4().simple());
        let meta_file_name = if is_ephemeral {
            None
        } else {
            self.save_meta_bytes(&id, &bytes)
        };
        let entry = TorrentTaskEntry {
            id: id.clone(),
            info_hash: meta.info_hash,
            name: meta.name,
            profile_id: profile_id.to_string(),
            profile_name: profile_name.to_string(),
            profile_color: profile_color.to_string(),
            is_ephemeral,
            source_uri: source_uri.trim().to_string(),
            save_dir: save_dir.display().to_string(),
            total_bytes: meta.total_bytes,
            downloaded_bytes: 0,
            uploaded_bytes: 0,
            download_bps: 0,
            upload_bps: 0,
            peers: 0,
            seeds: 0,
            state: TorrentState::Initializing,
            error: None,
            added_at_secs: unix_now_secs(),
            meta_file_name,
        };
        {
            let mut guard = self.entries.lock().unwrap();
            guard.insert(0, entry.clone());
        }
        Self::persist_snapshot(&self.store_path, &self.entries);
        let tx = self.ensure_worker_tx()?;
        let _ = tx.send(WorkerCmd::StartBytes {
            task_id: id,
            bytes,
            save_dir: save_dir.to_path_buf(),
        });
        self.emit_notify();
        Ok(entry)
    }

    pub fn pause_task(&self, id: &str) -> bool {
        let updated = {
            let mut guard = self.entries.lock().unwrap();
            let Some(item) = guard.iter_mut().find(|d| d.id == id) else {
                return false;
            };
            if !matches!(
                item.state,
                TorrentState::Initializing | TorrentState::Downloading | TorrentState::Seeding
            ) {
                return false;
            }
            item.state = TorrentState::Paused;
            item.download_bps = 0;
            item.upload_bps = 0;
            item.peers = 0;
            item.seeds = 0;
            true
        };
        if updated {
            if let Some(w) = self.worker.lock().unwrap().as_ref() {
                let _ = w.tx.send(WorkerCmd::Pause {
                    task_id: id.to_string(),
                });
            }
            Self::persist_snapshot(&self.store_path, &self.entries);
            self.emit_notify();
        }
        updated
    }

    pub fn resume_task(&self, id: &str) -> Result<(), String> {
        self.check_enabled()?;
        let (source_uri, meta_file, save_dir) = {
            let mut guard = self.entries.lock().unwrap();
            let Some(item) = guard.iter_mut().find(|d| d.id == id) else {
                return Err("Torrent tidak ditemukan".to_string());
            };
            item.state = TorrentState::Initializing;
            item.error = None;
            (
                item.source_uri.clone(),
                item.meta_file_name.clone(),
                PathBuf::from(&item.save_dir),
            )
        };
        let bytes = meta_file.and_then(|f| fs::read(self.meta_dir.join(f)).ok());
        Self::persist_snapshot(&self.store_path, &self.entries);
        let tx = self.ensure_worker_tx()?;
        let _ = tx.send(WorkerCmd::Resume {
            task_id: id.to_string(),
            source_uri,
            bytes,
            save_dir,
        });
        self.emit_notify();
        Ok(())
    }

    pub fn remove_task(&self, id: &str, delete_files: bool) -> bool {
        let removed = {
            let mut guard = self.entries.lock().unwrap();
            let Some(pos) = guard.iter().position(|d| d.id == id) else {
                return false;
            };
            guard.remove(pos)
        };
        let meta_bytes = if delete_files {
            removed
                .meta_file_name
                .as_deref()
                .and_then(|f| fs::read(self.meta_dir.join(f)).ok())
        } else {
            None
        };
        Self::remove_meta_file(&self.meta_dir, removed.meta_file_name.as_deref());
        let shared_by_other = !removed.info_hash.is_empty()
            && self
                .entries
                .lock()
                .unwrap()
                .iter()
                .any(|t| t.info_hash.eq_ignore_ascii_case(&removed.info_hash));
        let sent_to_worker = if let Some(w) = self.worker.lock().unwrap().as_ref() {
            w.tx.send(WorkerCmd::Remove {
                task_id: id.to_string(),
                delete_files: delete_files && !shared_by_other,
                fallback_entry: Box::new(removed.clone()),
                fallback_meta_bytes: meta_bytes.clone(),
            })
            .is_ok()
        } else {
            false
        };
        if !sent_to_worker && delete_files && !shared_by_other {
            delete_torrent_payload_from_disk(&removed, meta_bytes.as_deref(), None, None, &[]);
        }
        Self::persist_snapshot(&self.store_path, &self.entries);
        self.emit_notify();
        true
    }

    pub fn remove_profile_tasks(&self, profile_id: &str) -> usize {
        let ids: Vec<String> = self
            .entries
            .lock()
            .unwrap()
            .iter()
            .filter(|t| t.profile_id == profile_id)
            .map(|t| t.id.clone())
            .collect();
        let count = ids.len();
        for id in ids {
            self.remove_task(&id, false);
        }
        count
    }

    pub fn clear_finished(&self) -> usize {
        let removed_ids: Vec<String> = self
            .entries
            .lock()
            .unwrap()
            .iter()
            .filter(|t| matches!(t.state, TorrentState::Completed | TorrentState::Error))
            .map(|t| t.id.clone())
            .collect();
        let count = removed_ids.len();
        for id in removed_ids {
            self.remove_task(&id, false);
        }
        count
    }

    /// Gracefully pauses and persists tasks up to `timeout` if the lazy runtime was started.
    pub fn shutdown_graceful(&self, timeout: Duration) {
        let worker_opt = self.worker.lock().unwrap().take();
        if let Some(mut worker) = worker_opt {
            let (done_tx, done_rx) = mpsc::channel();
            let _ = worker.tx.send(WorkerCmd::Shutdown(done_tx));
            let _ = done_rx.recv_timeout(timeout);
            if let Some(join) = worker.join.take() {
                drop(join);
            }
        }
        {
            let mut guard = self.entries.lock().unwrap();
            for item in guard.iter_mut() {
                if matches!(
                    item.state,
                    TorrentState::Initializing | TorrentState::Downloading | TorrentState::Seeding
                ) {
                    item.state = TorrentState::Paused;
                    item.download_bps = 0;
                    item.upload_bps = 0;
                    item.peers = 0;
                    item.seeds = 0;
                }
            }
        }
        Self::persist_snapshot(&self.store_path, &self.entries);
    }
}

#[allow(clippy::too_many_arguments)]
fn run_worker_thread(
    worker_tx: Sender<WorkerCmd>,
    rx: Receiver<WorkerCmd>,
    store_path: PathBuf,
    dht_path: PathBuf,
    default_dir: PathBuf,
    entries: Arc<Mutex<Vec<TorrentTaskEntry>>>,
    prefs: Arc<Mutex<TorrentPreferences>>,
    notify: Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>,
) {
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            let mut guard = entries.lock().unwrap();
            for item in guard.iter_mut() {
                if item.state == TorrentState::Initializing {
                    item.state = TorrentState::Error;
                    item.error = Some(format!("Runtime async gagal: {e}"));
                }
            }
            TorrentManager::emit_notify_arc(&notify);
            return;
        }
    };

    let init_prefs = prefs.lock().unwrap().clone();
    let _ = fs::create_dir_all(&default_dir);
    let mut session = match rt.block_on(create_librqbit_session(
        &default_dir,
        &dht_path,
        &init_prefs,
    )) {
        Ok(s) => s,
        Err(e) => {
            let mut guard = entries.lock().unwrap();
            for item in guard.iter_mut() {
                if item.state == TorrentState::Initializing {
                    item.state = TorrentState::Error;
                    item.error = Some(e.clone());
                }
            }
            TorrentManager::emit_notify_arc(&notify);
            return;
        }
    };

    let meta_dir = store_path.with_file_name("torrents_meta");
    let mut handles: HashMap<String, Arc<ManagedTorrent>> = HashMap::new();
    let mut in_flight_adds: HashMap<String, tokio::task::AbortHandle> = HashMap::new();
    let mut session_policy = Some(init_prefs);
    let mut session_gen: u64 = 1;
    let mut last_persist = std::time::Instant::now();

    loop {
        let timeout = if handles.is_empty() && in_flight_adds.is_empty() {
            Duration::from_secs(2)
        } else {
            Duration::from_millis(500)
        };
        match rx.recv_timeout(timeout) {
            Ok(cmd) => {
                if handle_worker_cmd(
                    cmd,
                    &worker_tx,
                    &rt,
                    &mut session,
                    &mut session_policy,
                    &mut session_gen,
                    &mut handles,
                    &mut in_flight_adds,
                    &entries,
                    &prefs,
                    &store_path,
                    &meta_dir,
                    &dht_path,
                    &default_dir,
                    &notify,
                ) {
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        while let Ok(cmd) = rx.try_recv() {
            if handle_worker_cmd(
                cmd,
                &worker_tx,
                &rt,
                &mut session,
                &mut session_policy,
                &mut session_gen,
                &mut handles,
                &mut in_flight_adds,
                &entries,
                &prefs,
                &store_path,
                &meta_dir,
                &dht_path,
                &default_dir,
                &notify,
            ) {
                return;
            }
        }

        let changed = poll_handles(
            &rt,
            &session,
            &mut handles,
            &entries,
            &prefs,
            &store_path,
            &mut last_persist,
        );
        if changed {
            TorrentManager::emit_notify_arc(&notify);
        }
    }
}

async fn create_librqbit_session(
    default_dir: &Path,
    dht_path: &Path,
    prefs: &TorrentPreferences,
) -> Result<Arc<Session>, String> {
    let mut opts = SessionOptions::default();
    let socks_url = normalize_torrent_socks5_proxy(prefs.socks5_proxy.as_deref())?;
    if let Some(proxy_url) = socks_url {
        opts.connect = Some(ConnectionOptions {
            proxy_url: Some(proxy_url.replacen("socks5://", "socks5h://", 1)),
            enable_tcp: true,
            peer_opts: None,
        });
        opts.dht = None;
        opts.listen = None;
        opts.disable_local_service_discovery = true;
    } else {
        opts.dht = prefs.enable_dht.then(|| DhtSessionConfig {
            persistence: Some(DhtPersistenceConfig {
                config_filename: Some(dht_path.to_path_buf()),
                ..Default::default()
            }),
            ..Default::default()
        });
    }
    opts.persistence = None;
    opts.fastresume = true;
    opts.concurrent_init_limit = Some(MAX_ACTIVE_CONCURRENT_INITS);
    opts.ratelimits = rate_limits_from_prefs(prefs);
    opts.client_name_and_version = Some(format!("Browserin {}", env!("CARGO_PKG_VERSION")));
    Session::new_with_opts(default_dir.to_path_buf(), opts)
        .await
        .map_err(|e| {
            if prefs.socks5_proxy.as_deref().is_some_and(|p| !p.trim().is_empty()) {
                "Gagal inisialisasi sesi torrent dengan proxy SOCKS5.".into()
            } else {
                format!("Gagal inisialisasi session torrent: {e}")
            }
        })
}

fn validate_torrent_proxy_routes(add: &AddTorrent<'_>, prefs: &TorrentPreferences) -> Result<(), String> {
    if normalize_torrent_socks5_proxy(prefs.socks5_proxy.as_deref())?.is_none() {
        return Ok(());
    }
    // librqbit's UDP tracker client has no proxy support. Validate the same tracker sources it uses.
    let is_web_tracker = |tracker: &str| {
        url::Url::parse(tracker).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
    };
    let supported = match add {
        AddTorrent::Url(uri) if is_magnet_uri(uri) => {
            let parsed = parse_magnet_info(uri)?;
            !parsed.trackers.is_empty() && parsed.trackers.iter().all(|tracker| is_web_tracker(tracker))
        }
        AddTorrent::TorrentFileBytes(bytes) => {
            let meta = librqbit_core::torrent_metainfo::torrent_from_bytes(bytes)
                .map_err(|_| "Metadata .torrent tidak valid.".to_string())?;
            let mut trackers = meta.iter_announce().peekable();
            trackers.peek().is_some() && trackers.all(|tracker| {
                std::str::from_utf8(tracker.as_ref()).is_ok_and(is_web_tracker)
            })
        }
        AddTorrent::Url(_) => false,
    };
    if supported {
        Ok(())
    } else {
        Err("Dengan proxy SOCKS5, gunakan magnet atau file .torrent lokal dengan tracker HTTP(S) saja.".into())
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_worker_cmd(
    cmd: WorkerCmd,
    worker_tx: &Sender<WorkerCmd>,
    rt: &tokio::runtime::Runtime,
    session: &mut Arc<Session>,
    session_policy: &mut Option<TorrentPreferences>,
    session_gen: &mut u64,
    handles: &mut HashMap<String, Arc<ManagedTorrent>>,
    in_flight_adds: &mut HashMap<String, tokio::task::AbortHandle>,
    entries: &Arc<Mutex<Vec<TorrentTaskEntry>>>,
    prefs: &Arc<Mutex<TorrentPreferences>>,
    store_path: &Path,
    meta_dir: &Path,
    dht_path: &Path,
    default_dir: &Path,
    notify: &Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>,
) -> bool {
    let task_starting = match &cmd {
        WorkerCmd::StartMagnet { task_id, .. }
        | WorkerCmd::StartBytes { task_id, .. }
        | WorkerCmd::Resume { task_id, .. } => Some(task_id),
        _ => None,
    };
    let requested = prefs.lock().unwrap().clone();
    if let Some(task_id) = task_starting {
        if !session_policy.as_ref().is_some_and(|active| same_torrent_routing(active, &requested)) {
            mark_task_error(entries, store_path, task_id, "Pengaturan jaringan torrent belum aktif. Periksa proxy dan coba lanjutkan kembali.".into());
            TorrentManager::emit_notify_arc(notify);
            return false;
        }
    }
    match cmd {
        WorkerCmd::StartMagnet {
            task_id,
            uri,
            save_dir,
        } => {
            spawn_add_to_session(
                worker_tx,
                rt,
                session,
                *session_gen,
                in_flight_adds,
                &task_id,
                AddTorrent::from_url(uri),
                save_dir,
                &requested,
            );
            TorrentManager::emit_notify_arc(notify);
        }
        WorkerCmd::StartBytes {
            task_id,
            bytes,
            save_dir,
        } => {
            spawn_add_to_session(
                worker_tx,
                rt,
                session,
                *session_gen,
                in_flight_adds,
                &task_id,
                AddTorrent::from_bytes(bytes),
                save_dir,
                &requested,
            );
            TorrentManager::emit_notify_arc(notify);
        }
        WorkerCmd::Pause { task_id } => {
            if let Some(abort) = in_flight_adds.remove(&task_id) {
                abort.abort();
            }
            if let Some(h) = handles.get(&task_id) {
                let _ = rt.block_on(session.pause(h));
            }
        }
        WorkerCmd::Resume {
            task_id,
            source_uri,
            bytes,
            save_dir,
        } => {
            if let Some(h) = handles.get(&task_id) {
                if let Err(e) = rt.block_on(session.unpause(h)) {
                    mark_task_error(entries, store_path, &task_id, format!("Gagal resume: {e}"));
                }
            } else {
                let add = if let Some(b) = bytes {
                    AddTorrent::from_bytes(b)
                } else {
                    AddTorrent::from_url(source_uri)
                };
                spawn_add_to_session(
                    worker_tx,
                    rt,
                    session,
                    *session_gen,
                    in_flight_adds,
                    &task_id,
                    add,
                    save_dir,
                    &requested,
                );
            }
            TorrentManager::emit_notify_arc(notify);
        }
        WorkerCmd::Remove {
            task_id,
            delete_files,
            fallback_entry,
            fallback_meta_bytes,
        } => {
            if let Some(abort) = in_flight_adds.remove(&task_id) {
                abort.abort();
            }
            if let Some(h) = handles.remove(&task_id) {
                let hash_hex = h.info_hash().as_string();
                let shared_by_other = entries
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|t| !hash_hex.is_empty() && t.info_hash.eq_ignore_ascii_case(&hash_hex));
                if !shared_by_other {
                    let resolved_dir = h.output_folder().to_path_buf();
                    let resolved_name = h.name();
                    let extra_rel_paths: Vec<PathBuf> = h
                        .with_metadata(|m| {
                            m.file_infos
                                .iter()
                                .map(|fi| fi.relative_filename.clone())
                                .collect()
                        })
                        .unwrap_or_default();
                    // Guard against librqbit `Session::delete` panic when metadata is not yet resolved,
                    // and always pass `delete_files = false` so payload deletion goes through Recycle Bin.
                    if h.with_metadata(|_| ()).is_ok() {
                        let _ = rt.block_on(session.delete(TorrentIdOrHash::Id(h.id()), false));
                    } else {
                        let _ = rt.block_on(session.pause(&h));
                    }
                    if delete_files {
                        delete_torrent_payload_from_disk(
                            &fallback_entry,
                            fallback_meta_bytes.as_deref(),
                            Some(resolved_dir.as_path()),
                            resolved_name.as_deref(),
                            &extra_rel_paths,
                        );
                    }
                }
            } else if delete_files {
                delete_torrent_payload_from_disk(
                    &fallback_entry,
                    fallback_meta_bytes.as_deref(),
                    None,
                    None,
                    &[],
                );
            }
        }
        WorkerCmd::AddFinished {
            task_id,
            generation,
            result,
        } => {
            if generation != *session_gen {
                return false;
            }
            in_flight_adds.remove(&task_id);
            let entry_state = entries
                .lock()
                .unwrap()
                .iter()
                .find(|t| t.id == task_id)
                .map(|t| t.state);
            match entry_state {
                None => {
                    if let Ok(h) = result {
                        let hash_hex = h.info_hash().as_string();
                        let shared_by_other = entries.lock().unwrap().iter().any(|t| {
                            !hash_hex.is_empty() && t.info_hash.eq_ignore_ascii_case(&hash_hex)
                        });
                        if !shared_by_other && h.with_metadata(|_| ()).is_ok() {
                            let _ = rt.block_on(session.delete(TorrentIdOrHash::Id(h.id()), false));
                        }
                    }
                }
                Some(TorrentState::Paused) => {
                    if let Ok(h) = result {
                        let _ = rt.block_on(session.pause(&h));
                        handles.insert(task_id, h);
                    }
                }
                Some(_) => match result {
                    Ok(h) => {
                        handles.insert(task_id, h);
                    }
                    Err(err) => {
                        mark_task_error(entries, store_path, &task_id, err);
                    }
                },
            }
            TorrentManager::emit_notify_arc(notify);
        }
        WorkerCmd::UpdatePrefs { prefs: new_prefs } => {
            if !same_torrent_routing(&new_prefs, &requested) {
                return false;
            }
            if !session_policy.as_ref().is_some_and(|active| same_torrent_routing(active, &new_prefs)) {
                *session_gen += 1;
                for (_, abort) in in_flight_adds.drain() {
                    abort.abort();
                }
                for h in handles.values() {
                    let _ = rt.block_on(session.pause(h));
                }
                handles.clear();
                rt.block_on(session.stop());
                let new_session = rt.block_on(create_librqbit_session(
                    default_dir,
                    dht_path,
                    &new_prefs,
                ));
                if let Ok(new_sess) = new_session {
                    *session = new_sess;
                    *session_policy = Some(new_prefs.clone());
                    let active_tasks: Vec<(String, String, Option<String>, PathBuf)> = entries
                        .lock()
                        .unwrap()
                        .iter()
                        .filter(|t| {
                            matches!(
                                t.state,
                                TorrentState::Initializing
                                    | TorrentState::Downloading
                                    | TorrentState::Seeding
                            )
                        })
                        .map(|t| {
                            (
                                t.id.clone(),
                                t.source_uri.clone(),
                                t.meta_file_name.clone(),
                                PathBuf::from(&t.save_dir),
                            )
                        })
                        .collect();
                    for (tid, uri, meta_f, dir) in active_tasks {
                        let bytes = meta_f.and_then(|f| fs::read(meta_dir.join(f)).ok());
                        let add = if let Some(b) = bytes {
                            AddTorrent::from_bytes(b)
                        } else {
                            AddTorrent::from_url(uri)
                        };
                        spawn_add_to_session(
                            worker_tx,
                            rt,
                            session,
                            *session_gen,
                            in_flight_adds,
                            &tid,
                            add,
                            dir,
                            &new_prefs,
                        );
                    }
                } else if let Err(error) = new_session {
                    *session_policy = None;
                    let mut tasks = entries.lock().unwrap();
                    for task in tasks.iter_mut().filter(|task| matches!(
                        task.state, TorrentState::Initializing | TorrentState::Downloading | TorrentState::Seeding
                    )) {
                        task.state = TorrentState::Error;
                        task.error = Some(error.clone());
                        task.download_bps = 0;
                        task.upload_bps = 0;
                        task.peers = 0;
                        task.seeds = 0;
                    }
                    drop(tasks);
                    TorrentManager::persist_snapshot(store_path, entries);
                    TorrentManager::emit_notify_arc(notify);
                }
            } else {
                let limits = rate_limits_from_prefs(&new_prefs);
                session.ratelimits.set_download_bps(limits.download_bps);
                session.ratelimits.set_upload_bps(limits.upload_bps);
            }
        }
        WorkerCmd::Shutdown(ack) => {
            for (_, abort) in in_flight_adds.drain() {
                abort.abort();
            }
            for h in handles.values() {
                let _ = rt.block_on(session.pause(h));
            }
            TorrentManager::persist_snapshot(store_path, entries);
            rt.block_on(session.stop());
            let _ = ack.send(());
            return true;
        }
    }
    false
}

fn delete_torrent_payload_from_disk(
    entry: &TorrentTaskEntry,
    meta_bytes: Option<&[u8]>,
    resolved_dir: Option<&Path>,
    resolved_name: Option<&str>,
    extra_rel_paths: &[PathBuf],
) {
    let base = resolved_dir
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from(&entry.save_dir));
    if !base.exists() {
        return;
    }

    // Move top-level single-file or multi-file torrent directory to Recycle Bin first as one item.
    for raw_name in resolved_name.into_iter().chain(std::iter::once(entry.name.as_str())) {
        let trimmed = raw_name.trim();
        if !trimmed.is_empty() {
            let safe_single = Path::new(trimmed)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)));
            if safe_single {
                let candidate = base.join(trimmed);
                if candidate != base && candidate.exists() {
                    let _ = crate::downloads::move_path_to_recycle_bin(&candidate);
                }
            }
        }
    }

    for rel in extra_rel_paths {
        if rel.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
            let full = base.join(rel);
            if full.exists() {
                let _ = crate::downloads::move_path_to_recycle_bin(&full);
            }
        }
    }

    if let Some(bytes) = meta_bytes {
        if let Ok(parsed) = torrent_from_bytes(bytes) {
            if let Ok(validated) = parsed.info.data.validate() {
                for item in validated.iter_file_details() {
                    let rel = item.filename.to_pathbuf();
                    if rel.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
                        let full = base.join(&rel);
                        if full.exists() {
                            let _ = crate::downloads::move_path_to_recycle_bin(&full);
                        }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_add_to_session(
    worker_tx: &Sender<WorkerCmd>,
    rt: &tokio::runtime::Runtime,
    session: &Arc<Session>,
    session_gen: u64,
    in_flight_adds: &mut HashMap<String, tokio::task::AbortHandle>,
    task_id: &str,
    add: AddTorrent<'static>,
    save_dir: PathBuf,
    prefs: &TorrentPreferences,
) {
    if let Some(prev) = in_flight_adds.remove(task_id) {
        prev.abort();
    }
    let mut opts = AddTorrentOptions::default();
    opts.overwrite = true;
    opts.output_folder = Some(save_dir.display().to_string());
    opts.ratelimits = rate_limits_from_prefs(prefs);
    let session_c = Arc::clone(session);
    let tx_c = worker_tx.clone();
    let tid_c = task_id.to_string();
    let routing = validate_torrent_proxy_routes(&add, prefs);
    let join = rt.spawn(async move {
        let result = match routing {
            Err(reason) => Err(reason),
            Ok(()) => match session_c.add_torrent(add, Some(opts)).await {
                Ok(AddTorrentResponse::Added(_, handle))
                | Ok(AddTorrentResponse::AlreadyManaged(_, handle)) => Ok(handle),
                Ok(AddTorrentResponse::ListOnly(_)) => {
                    Err("Mode list-only tidak didukung saat unduh".to_string())
                }
                Err(e) => Err(format!("Gagal memulai torrent: {e}")),
            },
        };
        let _ = tx_c.send(WorkerCmd::AddFinished {
            task_id: tid_c,
            generation: session_gen,
            result,
        });
    });
    in_flight_adds.insert(task_id.to_string(), join.abort_handle());
}

fn mark_task_error(
    entries: &Arc<Mutex<Vec<TorrentTaskEntry>>>,
    store_path: &Path,
    task_id: &str,
    err: String,
) {
    {
        let mut guard = entries.lock().unwrap();
        if let Some(item) = guard.iter_mut().find(|t| t.id == task_id) {
            item.state = TorrentState::Error;
            item.download_bps = 0;
            item.upload_bps = 0;
            item.peers = 0;
            item.seeds = 0;
            item.error = Some(err);
        }
    }
    TorrentManager::persist_snapshot(store_path, entries);
}

fn poll_handles(
    rt: &tokio::runtime::Runtime,
    session: &Arc<Session>,
    handles: &mut HashMap<String, Arc<ManagedTorrent>>,
    entries: &Arc<Mutex<Vec<TorrentTaskEntry>>>,
    prefs: &Arc<Mutex<TorrentPreferences>>,
    store_path: &Path,
    last_persist: &mut std::time::Instant,
) -> bool {
    let auto_stop_seed = prefs.lock().unwrap().auto_stop_seed;
    let mut changed = false;
    let mut to_pause = Vec::new();
    let mut dirty_persist = false;

    {
        let mut guard = entries.lock().unwrap();
        for item in guard.iter_mut() {
            let Some(h) = handles.get(&item.id) else {
                continue;
            };
            let stats = h.stats();
            if let Some(real_name) = h.name() {
                if !real_name.trim().is_empty() && item.name != real_name {
                    item.name = real_name;
                    changed = true;
                }
            }
            let hash_hex = h.info_hash().as_string();
            if !hash_hex.is_empty() && item.info_hash != hash_hex {
                item.info_hash = hash_hex;
                changed = true;
            }
            if stats.total_bytes > 0 && item.total_bytes != stats.total_bytes {
                item.total_bytes = stats.total_bytes;
                changed = true;
            }
            if item.downloaded_bytes != stats.progress_bytes {
                item.downloaded_bytes = stats.progress_bytes;
                changed = true;
            }
            if item.uploaded_bytes != stats.uploaded_bytes {
                item.uploaded_bytes = stats.uploaded_bytes;
                changed = true;
            }

            let next_state = match stats.state {
                TorrentStatsState::Initializing { paused } => {
                    if paused {
                        TorrentState::Paused
                    } else {
                        TorrentState::Initializing
                    }
                }
                TorrentStatsState::Live => {
                    if stats.finished {
                        if auto_stop_seed {
                            to_pause.push(item.id.clone());
                            TorrentState::Completed
                        } else {
                            TorrentState::Seeding
                        }
                    } else {
                        TorrentState::Downloading
                    }
                }
                TorrentStatsState::Paused => {
                    if stats.finished && stats.total_bytes > 0 {
                        TorrentState::Completed
                    } else {
                        TorrentState::Paused
                    }
                }
                TorrentStatsState::Error => TorrentState::Error,
            };

            if next_state != item.state {
                item.state = next_state;
                changed = true;
                dirty_persist = true;
            }
            if item.error != stats.error {
                item.error = stats.error;
                changed = true;
            }

            let (dl_bps, ul_bps, peers, seeds) = if let Some(live) = stats.live.as_ref() {
                (
                    live.download_speed.as_bytes(),
                    live.upload_speed.as_bytes(),
                    live.snapshot.peer_stats.live,
                    live.snapshot.peer_stats.live_seeders,
                )
            } else {
                (0, 0, 0, 0)
            };
            if item.download_bps != dl_bps
                || item.upload_bps != ul_bps
                || item.peers != peers
                || item.seeds != seeds
            {
                item.download_bps = dl_bps;
                item.upload_bps = ul_bps;
                item.peers = peers;
                item.seeds = seeds;
                changed = true;
            }
        }
    }

    for id in to_pause {
        if let Some(h) = handles.get(&id) {
            let _ = rt.block_on(session.pause(h));
        }
    }

    if dirty_persist || last_persist.elapsed() >= Duration::from_secs(3) {
        TorrentManager::persist_snapshot(store_path, entries);
        *last_persist = std::time::Instant::now();
    }
    changed
}

/// Evaluates finished state transition under `auto_stop_seed` policy.
pub fn next_state_when_finished(auto_stop_seed: bool) -> TorrentState {
    if auto_stop_seed {
        TorrentState::Completed
    } else {
        TorrentState::Seeding
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_minimal_torrent_bytes(name: &str, length: u64) -> Vec<u8> {
        sample_torrent_with_tracker(name, length, "http://tracker.local/ann")
    }

    fn sample_torrent_with_tracker(name: &str, length: u64, ann: &str) -> Vec<u8> {
        let piece_len = 16384_u64;
        let num_pieces = ((length.max(1) + piece_len - 1) / piece_len) as usize;
        let pieces = vec![0xAA_u8; num_pieces * 20];
        let mut out = Vec::new();
        out.extend_from_slice(format!("d8:announce{}:{ann}4:infod", ann.len()).as_bytes());
        out.extend_from_slice(format!("6:lengthi{length}e").as_bytes());
        out.extend_from_slice(format!("4:name{}:{name}", name.len()).as_bytes());
        out.extend_from_slice(format!("12:piece lengthi{piece_len}e").as_bytes());
        out.extend_from_slice(format!("6:pieces{}:", pieces.len()).as_bytes());
        out.extend_from_slice(&pieces);
        out.extend_from_slice(b"ee");
        out
    }

    #[test]
    fn proxy_requires_http_trackers_and_fails_closed_for_invalid_saved_proxy() {
        let mut prefs = TorrentPreferences {
            socks5_proxy: Some("127.0.0.1:1080".into()),
            ..Default::default()
        };
        let base = "magnet:?xt=urn:btih:cab507494d02ebb1178b38f2e9d7be299c86b862";
        let http = AddTorrent::from_url(format!("{base}&tr=https%3A%2F%2Ftracker.invalid%2Fann"));
        let mixed = AddTorrent::from_url(format!("{base}&tr=https%3A%2F%2Ftracker.invalid%2Fann&tr=udp%3A%2F%2Ftracker.invalid%3A90"));
        let udp = AddTorrent::from_bytes(sample_torrent_with_tracker("qa", 1024, "udp://tracker.invalid:90"));
        let bytes = AddTorrent::from_bytes(sample_minimal_torrent_bytes("qa", 1024));
        assert!(validate_torrent_proxy_routes(&http, &prefs).is_ok());
        assert!(validate_torrent_proxy_routes(&bytes, &prefs).is_ok());
        assert!(validate_torrent_proxy_routes(&mixed, &prefs).is_err());
        assert!(validate_torrent_proxy_routes(&udp, &prefs).is_err());
        assert!(validate_torrent_proxy_routes(&AddTorrent::from_url(base), &prefs).is_err());
        assert!(validate_torrent_proxy_routes(&AddTorrent::from_url("https://tracker.invalid/qa.torrent"), &prefs).is_err());
        prefs.socks5_proxy = Some("malformed-proxy".into());
        assert!(validate_torrent_proxy_routes(&http, &prefs).is_err());
        prefs.socks5_proxy = None;
        assert!(validate_torrent_proxy_routes(&udp, &prefs).is_ok());
        assert!(validate_torrent_proxy_routes(&mixed, &prefs).is_ok());
    }

    #[test]
    fn parses_and_validates_magnet_uris_and_torrent_metadata() {
        assert!(is_magnet_uri("magnet:?xt=urn:btih:cab507494d02ebb1178b38f2e9d7be299c86b862"));
        assert!(!is_magnet_uri("https://example.com/file.torrent"));

        let ok = parse_magnet_info(
            "magnet:?xt=urn:btih:cab507494d02ebb1178b38f2e9d7be299c86b862&dn=Ubuntu%20ISO&tr=udp://t.example:80",
        )
        .unwrap();
        assert_eq!(ok.info_hash, "cab507494d02ebb1178b38f2e9d7be299c86b862");
        assert_eq!(ok.display_name.as_deref(), Some("Ubuntu ISO"));
        assert_eq!(ok.trackers.len(), 1);

        assert!(parse_magnet_info("cab507494d02ebb1178b38f2e9d7be299c86b862").is_err());
        assert!(parse_magnet_info("https://example.com/test.iso").is_err());
        assert!(parse_magnet_info("magnet:?dn=NoHash").is_err());

        assert!(is_torrent_mime_or_path("https://example.com/dl/app.torrent?dl=1", None));
        assert!(is_torrent_mime_or_path(
            "https://example.com/download",
            Some("application/x-bittorrent; charset=utf-8")
        ));
        assert!(!is_torrent_mime_or_path("https://example.com/app.dmg", Some("application/octet-stream")));

        let bytes = sample_minimal_torrent_bytes("linux-image.iso", 65536);
        let parsed = parse_torrent_file_info(&bytes).unwrap();
        assert_eq!(parsed.name, "linux-image.iso");
        assert_eq!(parsed.total_bytes, 65536);
        assert_eq!(parsed.info_hash.len(), 40);
        assert!(parse_torrent_file_info(b"not-bencode").is_err());
    }

    #[test]
    fn lazy_init_stays_idle_at_startup_deduplicates_hashes_and_isolates_ephemeral() {
        let base = std::env::temp_dir().join(format!("browserin_tor_{}", Uuid::new_v4().simple()));
        let store = base.join("torrents.json");
        let mgr = TorrentManager::new(store.clone());

        // Lazy-init guarantee: worker thread must NOT exist on startup
        assert!(!mgr.is_runtime_started());
        assert!(mgr.snapshot_tasks().is_empty());

        let save_p1 = base.join("dl_p1");
        let bytes = sample_minimal_torrent_bytes("qa-fixture.bin", 16384);
        let t1 = mgr
            .add_torrent_bytes(
                bytes.clone(),
                "https://qa.local/qa-fixture.torrent",
                "p1",
                "Admin",
                "#b91c1c",
                false,
                &save_p1,
            )
            .unwrap();
        assert!(mgr.is_runtime_started());
        assert_eq!(mgr.snapshot_tasks().len(), 1);

        // Duplicate info-hash on same profile returns existing task instead of duplicating
        let t1_dup = mgr
            .add_torrent_bytes(
                bytes,
                "https://qa.local/qa-fixture.torrent",
                "p1",
                "Admin",
                "#b91c1c",
                false,
                &save_p1,
            )
            .unwrap();
        assert_eq!(t1_dup.id, t1.id);
        assert_eq!(mgr.snapshot_tasks().len(), 1);

        // Ephemeral entry stays out of persistent JSON
        let _eph = mgr
            .add_magnet(
                "magnet:?xt=urn:btih:cab507494d02ebb1178b38f2e9d7be299c86b862&dn=Secret",
                "ephemeral-t9",
                "Ephemeral",
                "#475569",
                true,
                &base.join("dl_eph"),
            )
            .unwrap();
        assert_eq!(mgr.snapshot_tasks().len(), 2);

        mgr.shutdown_graceful(Duration::from_millis(450));
        let reloaded = TorrentManager::new(store);
        assert!(!reloaded.is_runtime_started());
        let saved = reloaded.snapshot_tasks();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].profile_id, "p1");
        assert_eq!(saved[0].state, TorrentState::Paused);

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn evaluates_auto_stop_seed_and_profile_cleanup() {
        assert_eq!(next_state_when_finished(true), TorrentState::Completed);
        assert_eq!(next_state_when_finished(false), TorrentState::Seeding);
        assert_eq!(normalize_torrent_socks5_proxy(None).unwrap(), None);
        assert_eq!(normalize_torrent_socks5_proxy(Some("   ")).unwrap(), None);
        assert_eq!(
            normalize_torrent_socks5_proxy(Some("127.0.0.1:1080")).unwrap().as_deref(),
            Some("socks5://127.0.0.1:1080")
        );
        assert!(normalize_torrent_socks5_proxy(Some("bad-no-port")).is_err());

        let base = std::env::temp_dir().join(format!("browserin_tor_rm_{}", Uuid::new_v4().simple()));
        let store = base.join("torrents.json");
        let existing = vec![
            TorrentTaskEntry {
                id: "tor-1".into(),
                info_hash: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                name: "a.bin".into(),
                profile_id: "p1".into(),
                profile_name: "Admin".into(),
                profile_color: "#b91c1c".into(),
                is_ephemeral: false,
                source_uri: "magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                save_dir: base.display().to_string(),
                total_bytes: 100,
                downloaded_bytes: 100,
                uploaded_bytes: 0,
                download_bps: 0,
                upload_bps: 0,
                peers: 0,
                seeds: 0,
                state: TorrentState::Downloading,
                error: None,
                added_at_secs: 10,
                meta_file_name: None,
            },
            TorrentTaskEntry {
                id: "tor-2".into(),
                info_hash: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
                name: "b.bin".into(),
                profile_id: "p2".into(),
                profile_name: "User".into(),
                profile_color: "#2563eb".into(),
                is_ephemeral: false,
                source_uri: "magnet:?xt=urn:btih:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
                save_dir: base.display().to_string(),
                total_bytes: 100,
                downloaded_bytes: 100,
                uploaded_bytes: 0,
                download_bps: 0,
                upload_bps: 0,
                peers: 0,
                seeds: 0,
                state: TorrentState::Completed,
                error: None,
                added_at_secs: 20,
                meta_file_name: None,
            },
        ];
        let _ = fs::create_dir_all(&base);
        fs::write(&store, serde_json::to_string_pretty(&existing).unwrap()).unwrap();

        let mgr = TorrentManager::new(store);
        assert_eq!(mgr.snapshot_tasks()[0].state, TorrentState::Paused);
        assert_eq!(mgr.remove_profile_tasks("p1"), 1);
        assert_eq!(mgr.snapshot_tasks().len(), 1);
        assert_eq!(mgr.clear_finished(), 1);
        assert!(mgr.snapshot_tasks().is_empty());

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn slow_magnet_does_not_block_second_concurrent_torrent_or_controls() {
        let base = std::env::temp_dir().join(format!("browserin_tor_conc_{}", Uuid::new_v4().simple()));
        let store = base.join("torrents.json");
        let mgr = TorrentManager::new(store);

        // Bind a closed/non-HTTP port so tracker lookup stalls without resolving metadata immediately.
        let magnet_task = mgr
            .add_magnet(
                "magnet:?xt=urn:btih:cccccccccccccccccccccccccccccccccccccccc&dn=SlowMagnet&tr=http://127.0.0.1:9/ann",
                "p1",
                "Admin",
                "#b91c1c",
                false,
                &base.join("dl_a"),
            )
            .unwrap();

        let bytes_b = sample_minimal_torrent_bytes("SecondFast.bin", 16384);
        let fast_task = mgr
            .add_torrent_bytes(
                bytes_b,
                "https://example.org/second.torrent",
                "p2",
                "User",
                "#2563eb",
                false,
                &base.join("dl_b"),
            )
            .unwrap();

        // Wait up to 3s for SecondFast.bin to leave Initializing even while SlowMagnet is still resolving.
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut second_progressed = false;
        while std::time::Instant::now() < deadline {
            if let Some(t) = mgr.snapshot_tasks().into_iter().find(|t| t.id == fast_task.id) {
                if t.state != TorrentState::Initializing {
                    second_progressed = true;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(
            second_progressed,
            "second torrent should transition out of Initializing concurrently without waiting for slow magnet"
        );

        assert!(mgr.pause_task(&magnet_task.id));
        assert!(mgr.remove_task(&magnet_task.id, false));
        mgr.shutdown_graceful(Duration::from_millis(800));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn remove_task_with_delete_files_deletes_reloaded_torrent_payload_only_when_requested() {
        let base = std::env::temp_dir().join(format!("browserin_tor_del_{}", Uuid::new_v4().simple()));
        let store = base.join("torrents.json");
        let dl_dir = base.join("Downloads");
        fs::create_dir_all(&dl_dir).unwrap();
        let file_a = dl_dir.join("KeepMe.iso");
        let file_b = dl_dir.join("DeleteMe.iso");
        fs::write(&file_a, b"keep").unwrap();
        fs::write(&file_b, b"delete").unwrap();

        let existing = vec![
            TorrentTaskEntry {
                id: "tor-keep".into(),
                info_hash: "1111111111111111111111111111111111111111".into(),
                name: "KeepMe.iso".into(),
                profile_id: "p1".into(),
                profile_name: "Admin".into(),
                profile_color: "#2563eb".into(),
                is_ephemeral: false,
                source_uri: "magnet:?xt=urn:btih:1111111111111111111111111111111111111111".into(),
                save_dir: dl_dir.display().to_string(),
                total_bytes: 4,
                downloaded_bytes: 4,
                uploaded_bytes: 0,
                download_bps: 0,
                upload_bps: 0,
                peers: 0,
                seeds: 0,
                state: TorrentState::Completed,
                error: None,
                added_at_secs: 10,
                meta_file_name: None,
            },
            TorrentTaskEntry {
                id: "tor-del".into(),
                info_hash: "2222222222222222222222222222222222222222".into(),
                name: "DeleteMe.iso".into(),
                profile_id: "p1".into(),
                profile_name: "Admin".into(),
                profile_color: "#2563eb".into(),
                is_ephemeral: false,
                source_uri: "magnet:?xt=urn:btih:2222222222222222222222222222222222222222".into(),
                save_dir: dl_dir.display().to_string(),
                total_bytes: 6,
                downloaded_bytes: 6,
                uploaded_bytes: 0,
                download_bps: 0,
                upload_bps: 0,
                peers: 0,
                seeds: 0,
                state: TorrentState::Completed,
                error: None,
                added_at_secs: 20,
                meta_file_name: None,
            },
        ];
        fs::write(&store, serde_json::to_string_pretty(&existing).unwrap()).unwrap();

        let mgr = TorrentManager::new(store);
        assert!(mgr.remove_task("tor-keep", false));
        assert!(file_a.is_file(), "history-only removal must preserve disk file");

        assert!(mgr.remove_task("tor-del", true));
        assert!(!file_b.exists(), "delete_files=true must remove payload on disk");
        assert!(dl_dir.is_dir(), "parent Downloads folder must stay intact");

        // Multi-file torrent directory removal should delete only that folder and keep siblings intact.
        let mf_dir = dl_dir.join("MultiFolder");
        fs::create_dir_all(&mf_dir).unwrap();
        fs::write(mf_dir.join("part1.bin"), b"one").unwrap();
        fs::write(mf_dir.join("part2.bin"), b"two").unwrap();
        let mf_entry = TorrentTaskEntry {
            id: "tor-multi".into(),
            info_hash: "3333333333333333333333333333333333333333".into(),
            name: "MultiFolder".into(),
            profile_id: "p1".into(),
            profile_name: "Admin".into(),
            profile_color: "#2563eb".into(),
            is_ephemeral: false,
            source_uri: "magnet:?xt=urn:btih:3333333333333333333333333333333333333333".into(),
            save_dir: dl_dir.display().to_string(),
            total_bytes: 6,
            downloaded_bytes: 6,
            uploaded_bytes: 0,
            download_bps: 0,
            upload_bps: 0,
            peers: 0,
            seeds: 0,
            state: TorrentState::Completed,
            error: None,
            added_at_secs: 30,
            meta_file_name: None,
        };
        delete_torrent_payload_from_disk(&mf_entry, None, None, None, &[]);
        assert!(!mf_dir.exists(), "multi-file torrent folder must be removed cleanly");
        assert!(file_a.is_file(), "unrelated sibling file must remain intact");

        let _ = fs::remove_dir_all(base);
    }
}
