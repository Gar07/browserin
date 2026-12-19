use super::worker::WorkerCmd;
use super::poll::delete_torrent_payload_from_disk;
use super::*;

impl TorrentManager {
    pub fn pause_task(&self, id: &str) -> bool {
        let updated = {
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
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
            if let Some(w) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                let _ = w.tx.send(WorkerCmd::Pause {
                    task_id: id.to_string(),
                });
            }
            if let Err(e) = Self::persist_snapshot(&self.store_path, &self.entries) { eprintln!("ERROR menyimpan daftar torrent: {e}"); }
            self.emit_notify();
        }
        updated
    }

    pub fn resume_task(&self, id: &str) -> Result<(), String> {
        self.check_enabled()?;
        let (source_uri, meta_file, save_dir) = {
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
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
        if let Err(e) = Self::persist_snapshot(&self.store_path, &self.entries) { eprintln!("ERROR menyimpan daftar torrent: {e}"); }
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
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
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
        let sent_to_worker = if let Some(w) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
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
        if let Err(e) = Self::persist_snapshot(&self.store_path, &self.entries) { eprintln!("ERROR menyimpan daftar torrent: {e}"); }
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
        let worker_opt = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(mut worker) = worker_opt {
            let (done_tx, done_rx) = mpsc::channel();
            let _ = worker.tx.send(WorkerCmd::Shutdown(done_tx));
            let _ = done_rx.recv_timeout(timeout);
            if let Some(join) = worker.join.take() {
                drop(join);
            }
        }
        {
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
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
        if let Err(e) = Self::persist_snapshot(&self.store_path, &self.entries) { eprintln!("ERROR menyimpan daftar torrent: {e}"); }
    }
}