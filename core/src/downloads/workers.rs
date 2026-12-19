use super::http::rename_with_retry;
use super::workers_monitor::monitor_segment_progress;
use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn run_segmented_workers(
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

    monitor_segment_progress(&handles, &controls, &dl_id, &ctrl, &counters, &entries, &on_update, &initial_dones);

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