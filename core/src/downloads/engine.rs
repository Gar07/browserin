use super::workers::run_segmented_workers;
use super::*;

impl DownloadManager {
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
}