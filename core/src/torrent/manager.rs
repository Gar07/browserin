use super::worker::WorkerCmd;
use super::worker::WorkerHandle;
use super::engine::run_worker_thread;
use super::*;

/// Lazy-initialized BitTorrent task manager keeping startup memory and thread count at zero until used.
#[allow(clippy::type_complexity)]
pub struct TorrentManager {
    pub(super) store_path: PathBuf,
    pub(super) meta_dir: PathBuf,
    pub(super) dht_path: PathBuf,
    pub(super) entries: Arc<Mutex<Vec<TorrentTaskEntry>>>,
    pub(super) prefs: Arc<Mutex<TorrentPreferences>>,
    pub(super) worker: Mutex<Option<WorkerHandle>>,
    pub(super) notify: Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>,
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
        *self.notify.lock().unwrap_or_else(|e| e.into_inner()) = Some(cb);
    }

    pub fn is_runtime_started(&self) -> bool {
        self.worker.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    pub fn apply_preferences(&self, prefs: TorrentPreferences) {
        let restart_session = {
            let mut guard = self.prefs.lock().unwrap_or_else(|e| e.into_inner());
            let changed = guard.socks5_proxy != prefs.socks5_proxy
                || guard.enable_dht != prefs.enable_dht;
            *guard = prefs.clone();
            changed
        };
        if let Some(w) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = w.tx.send(WorkerCmd::UpdatePrefs {
                prefs,
                restart_session,
            });
        }
    }

    pub fn snapshot_tasks(&self) -> Vec<TorrentTaskEntry> {
        self.entries.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn has_active_tasks(&self) -> bool {
        self.entries.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|t| {
            matches!(
                t.state,
                TorrentState::Initializing | TorrentState::Downloading | TorrentState::Seeding
            )
        })
    }

    pub(super) fn emit_notify(&self) {
        Self::emit_notify_arc(&self.notify);
    }

    #[allow(clippy::type_complexity)]
    pub(super) fn emit_notify_arc(notify: &Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>) {
        if let Some(cb) = notify.lock().unwrap_or_else(|e| e.into_inner()).as_ref().cloned() {
            cb();
        }
    }

    pub(super) fn load_persisted_entries(path: &Path) -> Vec<TorrentTaskEntry> {
        let mut parsed: Vec<TorrentTaskEntry> =
            match crate::persist::load_json_with_recovery(path) {
                Ok(Some(entries)) => entries,
                Ok(None) => Vec::new(),
                Err(e) => {
                    eprintln!("ERROR memuat daftar torrent: {e}");
                    Vec::new()
                }
            };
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

    pub(super) fn persist_snapshot(
        store_path: &Path,
        entries: &Arc<Mutex<Vec<TorrentTaskEntry>>>,
    ) -> Result<(), String> {
        let snapshot: Vec<TorrentTaskEntry> = entries
            .lock()
            .unwrap()
            .iter()
            .filter(|t| !t.is_ephemeral)
            .cloned()
            .collect();
        let json = serde_json::to_string_pretty(&snapshot).map_err(|e| e.to_string())?;
        crate::persist::write_atomic_with_backup(store_path, json.as_bytes())
            .map_err(|e| format!("Gagal menyimpan daftar torrent: {e}"))
    }

    pub(super) fn save_meta_bytes(&self, task_id: &str, bytes: &[u8]) -> Option<String> {
        let _ = fs::create_dir_all(&self.meta_dir);
        let file_name = format!("{task_id}.torrent");
        let path = self.meta_dir.join(&file_name);
        crate::persist::write_atomic(&path, bytes).ok()?;
        Some(file_name)
    }

    pub(super) fn remove_meta_file(meta_dir: &Path, meta_file_name: Option<&str>) {
        if let Some(name) = meta_file_name {
            let _ = fs::remove_file(meta_dir.join(name));
        }
    }

    pub(super) fn ensure_worker_tx(&self) -> Result<Sender<WorkerCmd>, String> {
        let mut guard = self.worker.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(w) = guard.as_ref() {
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

    pub(super) fn check_enabled(&self) -> Result<(), String> {
        if !self.prefs.lock().unwrap_or_else(|e| e.into_inner()).enabled {
            return Err("Engine torrent sedang dinonaktifkan di Pengaturan".to_string());
        }
        Ok(())
    }

    pub(super) fn find_duplicate_by_hash(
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
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(0, entry.clone());
        }
        if let Err(e) = Self::persist_snapshot(&self.store_path, &self.entries) { eprintln!("ERROR menyimpan daftar torrent: {e}"); }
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
    #[allow(clippy::too_many_arguments)]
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
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(0, entry.clone());
        }
        if let Err(e) = Self::persist_snapshot(&self.store_path, &self.entries) { eprintln!("ERROR menyimpan daftar torrent: {e}"); }
        let tx = self.ensure_worker_tx()?;
        let _ = tx.send(WorkerCmd::StartBytes {
            task_id: id,
            bytes,
            save_dir: save_dir.to_path_buf(),
        });
        self.emit_notify();
        Ok(entry)
    }
}