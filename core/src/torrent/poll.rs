use super::worker::WorkerCmd;
use super::*;

pub(super) fn delete_torrent_payload_from_disk(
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
pub(super) fn spawn_add_to_session(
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
    let opts = AddTorrentOptions {
        overwrite: true,
        output_folder: Some(save_dir.display().to_string()),
        ratelimits: rate_limits_from_prefs(prefs),
        ..Default::default()
    };
    let session_c = Arc::clone(session);
    let tx_c = worker_tx.clone();
    let tid_c = task_id.to_string();
    let join = rt.spawn(async move {
        let result = match session_c.add_torrent(add, Some(opts)).await {
            Ok(AddTorrentResponse::Added(_, handle))
            | Ok(AddTorrentResponse::AlreadyManaged(_, handle)) => Ok(handle),
            Ok(AddTorrentResponse::ListOnly(_)) => {
                Err("Mode list-only tidak didukung saat unduh".to_string())
            }
            Err(e) => Err(format!("Gagal memulai torrent: {e}")),
        };
        let _ = tx_c.send(WorkerCmd::AddFinished {
            task_id: tid_c,
            generation: session_gen,
            result,
        });
    });
    in_flight_adds.insert(task_id.to_string(), join.abort_handle());
}

pub(super) fn mark_task_error(
    entries: &Arc<Mutex<Vec<TorrentTaskEntry>>>,
    store_path: &Path,
    task_id: &str,
    err: String,
) {
    {
        let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(item) = guard.iter_mut().find(|t| t.id == task_id) {
            item.state = TorrentState::Error;
            item.download_bps = 0;
            item.upload_bps = 0;
            item.peers = 0;
            item.seeds = 0;
            item.error = Some(err);
        }
    }
    if let Err(e) = TorrentManager::persist_snapshot(store_path, entries) { eprintln!("ERROR menyimpan daftar torrent: {e}"); }
}

pub(super) fn poll_handles(
    rt: &tokio::runtime::Runtime,
    session: &Arc<Session>,
    handles: &mut HashMap<String, Arc<ManagedTorrent>>,
    entries: &Arc<Mutex<Vec<TorrentTaskEntry>>>,
    prefs: &Arc<Mutex<TorrentPreferences>>,
    store_path: &Path,
    last_persist: &mut std::time::Instant,
) -> bool {
    let auto_stop_seed = prefs.lock().unwrap_or_else(|e| e.into_inner()).auto_stop_seed;
    let mut changed = false;
    let mut to_pause = Vec::new();
    let mut dirty_persist = false;

    {
        let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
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
        if let Err(e) = TorrentManager::persist_snapshot(store_path, entries) { eprintln!("ERROR menyimpan daftar torrent: {e}"); }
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