use super::*;
use std::net::TcpListener;
use std::io::{BufRead, BufReader};
use std::sync::Condvar;

    #[test]
    fn segmented_integrity_failure_restarts_single_stream() {
        // Audit item 11: the resource's ETag changes between probe and the
        // segment request (content swapped mid-download). Segmented mode
        // must refuse to splice, discard partials, and restart as one
        // sequential stream that delivers the (new) full payload intact.
        let payload: Vec<u8> = (0..(700 * 1024)).map(|i| ((i * 17 + 3) % 251) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop_srv = Arc::new(AtomicBool::new(false));
        let stop_c = stop_srv.clone();
        let data_c = Arc::new(payload.clone());
        let srv_thread = std::thread::spawn(move || {
            let _ = listener.set_nonblocking(true);
            while !stop_c.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let d = data_c.clone();
                        std::thread::spawn(move || {
                            let mut reader = BufReader::new(stream.try_clone().unwrap());
                            let mut req_line = String::new();
                            if reader.read_line(&mut req_line).is_err() {
                                return;
                            }
                            let is_head = req_line.starts_with("HEAD ");
                            let mut range_hdr: Option<String> = None;
                            loop {
                                let mut line = String::new();
                                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                                    break;
                                }
                                if let Some(val) =
                                    line.to_ascii_lowercase().strip_prefix("range:")
                                {
                                    range_hdr = Some(val.trim().to_string());
                                }
                            }
                            if is_head {
                                let hdr = format!(
                                    "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nETag: \"v1\"\r\nContent-Length: {}\r\n\r\n",
                                    d.len()
                                );
                                let _ = stream.write_all(hdr.as_bytes());
                                return;
                            }
                            if let Some(r) = range_hdr
                                .and_then(|s| s.strip_prefix("bytes=").map(str::to_string))
                            {
                                let mut parts = r.split('-');
                                let st: usize =
                                    parts.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                                let en: usize = parts
                                    .next()
                                    .and_then(|x| x.parse().ok())
                                    .unwrap_or(d.len() - 1)
                                    .min(d.len() - 1);
                                let slice = &d[st..=en];
                                // Probe (bytes=0-0) sees ETag v1; real segment
                                // requests see a changed resource (v2).
                                let etag = if st == 0 && en == 0 { "\"v1\"" } else { "\"v2\"" };
                                let hdr = format!(
                                    "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nETag: {etag}\r\nContent-Range: bytes {st}-{en}/{}\r\nContent-Length: {}\r\n\r\n",
                                    d.len(),
                                    slice.len()
                                );
                                let _ = stream.write_all(hdr.as_bytes());
                                let _ = stream.write_all(slice);
                                return;
                            }
                            let hdr = format!(
                                "HTTP/1.1 200 OK\r\nETag: \"v2\"\r\nContent-Length: {}\r\n\r\n",
                                d.len()
                            );
                            let _ = stream.write_all(hdr.as_bytes());
                            let _ = stream.write_all(&d);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let root = std::env::temp_dir().join(format!(
            "browserin_integrity_{}",
            Uuid::new_v4().simple()
        ));
        let mgr = DownloadManager::new(root.join("downloads.json"));
        let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        let _dl_id = mgr.start_segmented_download(
            SegmentedDownloadRequest {
                dl_id: None,
                tab_id: "tab-1".into(),
                profile_id: "prof-1".into(),
                profile_name: "Admin".into(),
                profile_color: "#2563eb".into(),
                is_ephemeral: false,
                url: format!("http://{addr}/bundle.bin"),
                target_dir: root.clone(),
                file_name_override: None,
                total_bytes: None,
                supports_range: false,
                threads: 4,
                cookie_header: None,
                user_agent: None,
                proxy_url: None,
                probe_before_start: true,
            },
            notify,
        );
        let deadline = Instant::now() + Duration::from_secs(15);
        while mgr.list()[0].status == DownloadStatus::InProgress && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(25));
        }
        let entries = mgr.list();
        assert_eq!(entries[0].status, DownloadStatus::Completed, "{entries:?}");
        assert_eq!(entries[0].segments, 1, "integrity fallback must run single-stream");
        assert_eq!(fs::read(&entries[0].path).unwrap(), payload);

        stop_srv.store(true, Ordering::Relaxed);
        let _ = srv_thread.join();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn segmented_engine_downloads_multi_thread_and_supports_pause_resume_and_fallback() {
        // 1. Start deterministic local HTTP/1.1 Range-capable server
        let payload: Vec<u8> = (0..(1536 * 1024)).map(|i| ((i * 31 + 7) % 251) as u8).collect();
        let payload_len = payload.len();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop_srv = Arc::new(AtomicBool::new(false));
        let srv_payload = Arc::new(payload.clone());

        let stop_c = stop_srv.clone();
        let data_c = srv_payload.clone();
        let srv_thread = std::thread::spawn(move || {
            let _ = listener.set_nonblocking(true);
            while !stop_c.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let d = data_c.clone();
                        std::thread::spawn(move || {
                            let mut reader = BufReader::new(stream.try_clone().unwrap());
                            let mut req_line = String::new();
                            if reader.read_line(&mut req_line).is_err() {
                                return;
                            }
                            let is_head = req_line.starts_with("HEAD ");
                            let is_fallback = req_line.contains("/single");
                            let mut range_hdr: Option<String> = None;
                            loop {
                                let mut line = String::new();
                                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                                    break;
                                }
                                let lower = line.to_ascii_lowercase();
                                if let Some(val) = lower.strip_prefix("range:") {
                                    range_hdr = Some(val.trim().to_string());
                                }
                            }

                            if is_head {
                                let hdr = if is_fallback {
                                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", d.len())
                                } else {
                                    format!("HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename=\"bundle.bin\"\r\n\r\n", d.len())
                                };
                                let _ = stream.write_all(hdr.as_bytes());
                                return;
                            }

                            if !is_fallback {
                                if let Some(r) = range_hdr.and_then(|s| s.strip_prefix("bytes=").map(str::to_string)) {
                                    let mut parts = r.split('-');
                                    let st = parts.next().and_then(|x| x.parse::<usize>().ok()).unwrap_or(0);
                                    let en = parts.next().and_then(|x| x.parse::<usize>().ok()).unwrap_or(d.len() - 1).min(d.len() - 1);
                                    let slice = &d[st..=en];
                                    let hdr = format!(
                                        "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {st}-{en}/{}\r\nContent-Length: {}\r\n\r\n",
                                        d.len(),
                                        slice.len()
                                    );
                                    let _ = stream.write_all(hdr.as_bytes());
                                    // Stream with tiny delay on large chunks so pause test can catch it mid-flight
                                    for chunk in slice.chunks(64 * 1024) {
                                        if stream.write_all(chunk).is_err() {
                                            return;
                                        }
                                        std::thread::sleep(Duration::from_millis(8));
                                    }
                                    return;
                                }
                            }

                            let hdr = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", d.len());
                            let _ = stream.write_all(hdr.as_bytes());
                            let _ = stream.write_all(&d);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let root = std::env::temp_dir().join(format!("browserin_seg_{}", Uuid::new_v4().simple()));
        let store_path = root.join("downloads.json");
        let mgr = DownloadManager::new(store_path.clone());
        let sig = Arc::new((Mutex::new(0_usize), Condvar::new()));
        let sig_c = sig.clone();
        let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let (m, cv) = &*sig_c;
            *m.lock().unwrap_or_else(|e| e.into_inner()) += 1;
            cv.notify_all();
        });

        // A. Multi-thread download with pause + resume
        let dl_id = mgr.start_segmented_download(
            SegmentedDownloadRequest {
                dl_id: None,
                tab_id: "tab-1".into(),
                profile_id: "prof-adm".into(),
                profile_name: "Admin".into(),
                profile_color: "#2563eb".into(),
                is_ephemeral: false,
                url: format!("http://{addr}/bundle.bin"),
                target_dir: root.clone(),
                file_name_override: None,
                total_bytes: None,
                supports_range: false,
                threads: 4,
                cookie_header: None,
                user_agent: None,
                proxy_url: None,
                probe_before_start: true,
            },
            notify.clone(),
        );

        std::thread::sleep(Duration::from_millis(70));
        let paused = mgr.pause_segmented(&dl_id);
        assert!(paused || mgr.list()[0].status == DownloadStatus::Completed);

        let deadline = Instant::now() + Duration::from_secs(5);
        while mgr.list()[0].status == DownloadStatus::InProgress && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(25));
        }

        if mgr.list()[0].status == DownloadStatus::Paused {
            mgr.resume_segmented(&dl_id, 4, None, None, None, notify.clone()).unwrap();
        }
        let deadline2 = Instant::now() + Duration::from_secs(8);
        while mgr.list()[0].status == DownloadStatus::InProgress && Instant::now() < deadline2 {
            std::thread::sleep(Duration::from_millis(25));
        }

        let entries = mgr.list();
        assert_eq!(entries[0].status, DownloadStatus::Completed);
        assert_eq!(entries[0].file_name, "bundle.bin");
        assert_eq!(entries[0].received_bytes, payload_len as u64);
        assert_eq!(fs::read(&entries[0].path).unwrap(), payload);

        // Persisted to downloads.json. The worker marks the entry Completed
        // in memory just before its final persist flush runs, so poll the
        // on-disk state briefly instead of racing that flush.
        let persist_deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let reloaded = DownloadManager::new(store_path.clone());
            if matches!(
                reloaded.list().first().map(|e| &e.status),
                Some(DownloadStatus::Completed)
            ) {
                assert_eq!(reloaded.list().len(), 1);
                break;
            }
            assert!(
                Instant::now() < persist_deadline,
                "status terpersist tidak pernah Completed"
            );
            std::thread::sleep(Duration::from_millis(25));
        }

        // B. Single-stream fallback + Ephemeral isolation (not persisted)
        let _dl_eph = mgr.start_segmented_download(
            SegmentedDownloadRequest {
                dl_id: None,
                tab_id: "tab-eph".into(),
                profile_id: "eph".into(),
                profile_name: "Ephemeral".into(),
                profile_color: "#6b7280".into(),
                is_ephemeral: true,
                url: format!("http://{addr}/single"),
                target_dir: root.clone(),
                file_name_override: Some("single.bin".into()),
                total_bytes: None,
                supports_range: false,
                threads: 4,
                cookie_header: None,
                user_agent: None,
                proxy_url: None,
                probe_before_start: true,
            },
            notify,
        );
        let deadline3 = Instant::now() + Duration::from_secs(5);
        while mgr.active_count() > 0 && Instant::now() < deadline3 {
            std::thread::sleep(Duration::from_millis(25));
        }
        let list2 = mgr.list();
        assert_eq!(list2.len(), 2);
        assert_eq!(list2[0].status, DownloadStatus::Completed);
        assert_eq!(fs::read(&list2[0].path).unwrap(), payload);

        // Ephemeral item MUST NOT appear in reloaded downloads.json
        let reloaded2 = DownloadManager::new(store_path);
        assert_eq!(reloaded2.list().len(), 1);

        stop_srv.store(true, Ordering::Relaxed);
        let _ = srv_thread.join();
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn probe_recovers_size_when_head_forbidden_and_webview_completion_reads_disk_size() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv_thread = std::thread::spawn(move || {
            for _ in 0..2 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0_u8; 2048];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    if req.starts_with("HEAD ") {
                        let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
                    } else if req.to_ascii_lowercase().contains("range: bytes=0-0") {
                        let _ = stream.write_all(
                            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-0/2097152\r\nContent-Length: 1\r\nContent-Disposition: attachment; filename=\"installer.exe\"\r\n\r\na",
                        );
                    }
                }
            }
        });

        let info = probe_http_download(&format!("http://{addr}/signed.bin"), None, None, None).unwrap();
        assert_eq!(info.total_bytes, Some(2_097_152));
        assert!(info.supports_range);
        assert_eq!(info.suggested_name.as_deref(), Some("installer.exe"));
        let _ = srv_thread.join();

        let root = std::env::temp_dir().join(format!("browserin_sz_{}", Uuid::new_v4().simple()));
        let _ = fs::create_dir_all(&root);
        let bin_path = root.join("sample.bin");
        fs::write(&bin_path, vec![7_u8; 4096]).unwrap();

        let mgr = DownloadManager::new(root.join("downloads.json"));
        mgr.register_webview_download(DownloadEntry {
            id: "wv-1".into(),
            tab_id: "tab-1".into(),
            profile_id: "p1".into(),
            profile_name: "Admin".into(),
            profile_color: "#2563eb".into(),
            is_ephemeral: false,
            url: "https://example.com/sample.bin".into(),
            file_name: "sample.bin".into(),
            path: bin_path.display().to_string(),
            status: DownloadStatus::InProgress,
            received_bytes: 0,
            total_bytes: None,
            speed_bps: 0,
            segments: 1,
            active_threads: 1,
            engine: DownloadEngineKind::WebView,
            supports_range: false,
            error: None,
            started_at: 1,
            finished_at: None,
        });
        mgr.mark_webview_status("wv-1", DownloadStatus::Completed, None);
        let list = mgr.list();
        assert_eq!(list[0].total_bytes, Some(4096));
        assert_eq!(list[0].received_bytes, 4096);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn probe_falls_back_to_plain_get_when_head_and_range_rejected() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv_thread = std::thread::spawn(move || {
            for _ in 0..3 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0_u8; 2048];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    if req.starts_with("HEAD ") {
                        let _ = stream.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n");
                    } else if req.to_ascii_lowercase().contains("range:") {
                        let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
                    } else {
                        let _ = stream.write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 8192\r\nContent-Disposition: attachment; filename=\"direct.zip\"\r\n\r\nhello",
                        );
                    }
                }
            }
        });

        let info = probe_http_download(&format!("http://{addr}/download.php?id=9"), None, None, None).unwrap();
        assert_eq!(info.status, 200);
        assert_eq!(info.total_bytes, Some(8192));
        assert!(!info.supports_range);
        assert_eq!(info.suggested_name.as_deref(), Some("direct.zip"));
        let _ = srv_thread.join();
    }