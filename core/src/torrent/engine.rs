use super::worker::WorkerCmd;
use super::poll::delete_torrent_payload_from_disk;
use super::poll::spawn_add_to_session;
use super::poll::mark_task_error;
use super::poll::poll_handles;
use super::*;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn run_worker_thread(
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
            let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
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

    let init_prefs = prefs.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let _ = fs::create_dir_all(&default_dir);
    let mut session = match rt.block_on(create_librqbit_session(
        &default_dir,
        &dht_path,
        &init_prefs,
    )) {
        Ok(s) => s,
        Err(e) => {
            let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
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
    let socks_url = normalize_torrent_socks5_proxy(prefs.socks5_proxy.as_deref())
        .ok()
        .flatten();
    if let Some(proxy_url) = socks_url {
        opts.connect = Some(ConnectionOptions {
            proxy_url: Some(proxy_url),
            enable_tcp: true,
            peer_opts: None,
        });
        // Disable UDP DHT when routing peer traffic via SOCKS5 to prevent UDP IP leaks.
        opts.dht = None;
        // Audit item 11: also explicitly disable uTP (listener TcpOnly and
        // no uTP socket options) while SOCKS5 is active, so no UDP peer
        // traffic can bypass the proxy. (Verified at configuration level;
        // no packet capture is performed in CI.)
        opts.listen = Some(ListenerOptions {
            mode: ListenerMode::TcpOnly,
            utp_opts: None,
            ..Default::default()
        });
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
    // Audit item 11: do not broadcast the exact app version to peers.
    opts.client_name_and_version = Some("Browserin".to_string());
    Session::new_with_opts(default_dir.to_path_buf(), opts)
        .await
        .map_err(|e| format!("Gagal inisialisasi session torrent: {e}"))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn handle_worker_cmd(
    cmd: WorkerCmd,
    worker_tx: &Sender<WorkerCmd>,
    rt: &tokio::runtime::Runtime,
    session: &mut Arc<Session>,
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
    match cmd {
        WorkerCmd::StartMagnet {
            task_id,
            uri,
            save_dir,
        } => {
            let cur_prefs = prefs.lock().unwrap_or_else(|e| e.into_inner()).clone();
            spawn_add_to_session(
                worker_tx,
                rt,
                session,
                *session_gen,
                in_flight_adds,
                &task_id,
                AddTorrent::from_url(uri),
                save_dir,
                &cur_prefs,
            );
            TorrentManager::emit_notify_arc(notify);
        }
        WorkerCmd::StartBytes {
            task_id,
            bytes,
            save_dir,
        } => {
            let cur_prefs = prefs.lock().unwrap_or_else(|e| e.into_inner()).clone();
            spawn_add_to_session(
                worker_tx,
                rt,
                session,
                *session_gen,
                in_flight_adds,
                &task_id,
                AddTorrent::from_bytes(bytes),
                save_dir,
                &cur_prefs,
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
                let cur_prefs = prefs.lock().unwrap_or_else(|e| e.into_inner()).clone();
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
                    &cur_prefs,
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
                        let shared_by_other = entries.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|t| {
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
        WorkerCmd::UpdatePrefs {
            prefs: new_prefs,
            restart_session,
        } => {
            if restart_session {
                *session_gen += 1;
                for (_, abort) in in_flight_adds.drain() {
                    abort.abort();
                }
                for h in handles.values() {
                    let _ = rt.block_on(session.pause(h));
                }
                handles.clear();
                rt.block_on(session.stop());
                if let Ok(new_sess) = rt.block_on(create_librqbit_session(
                    default_dir,
                    dht_path,
                    &new_prefs,
                )) {
                    *session = new_sess;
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
            if let Err(e) = TorrentManager::persist_snapshot(store_path, entries) { eprintln!("ERROR menyimpan daftar torrent: {e}"); }
            rt.block_on(session.stop());
            let _ = ack.send(());
            return true;
        }
    }
    false
}