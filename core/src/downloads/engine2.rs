use super::*;

impl DownloadManager {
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

    pub(super) fn persist_snapshot(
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

    pub(super) fn finish_entry_completed(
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

    pub(super) fn finish_entry_cancelled(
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

    pub(super) fn finish_entry_error(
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