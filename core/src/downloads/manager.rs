use super::*;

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

    pub(super) fn persist_entries(&self) -> Result<(), String> {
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
}