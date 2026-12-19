use super::*;
use std::net::TcpListener;

    #[test]
    fn segmented_worker_recovers_from_premature_eof_near_end() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;
        use std::sync::atomic::AtomicBool;

        let payload_len = 700_000_usize;
        let payload: Vec<u8> = (0..payload_len).map(|i| (i % 241) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_srv = stop.clone();
        let payload_srv = payload.clone();
        let first_cut_done = Arc::new(AtomicBool::new(false));
        let _ = listener.set_nonblocking(true);

        let srv_thread = std::thread::spawn(move || {
            while !stop_srv.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let d = payload_srv.clone();
                        let cut_flag = first_cut_done.clone();
                        std::thread::spawn(move || {
                            let mut buf = [0_u8; 4096];
                            let n = stream.read(&mut buf).unwrap_or(0);
                            let req = String::from_utf8_lossy(&buf[..n]);
                            if req.starts_with("HEAD ") {
                                let hdr = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n\r\n",
                                    d.len()
                                );
                                let _ = stream.write_all(hdr.as_bytes());
                                return;
                            }
                            if let Some(range_line) = req.lines().find(|l| l.to_ascii_lowercase().starts_with("range:")) {
                                let spec = range_line.split(':').nth(1).unwrap_or("").trim().trim_start_matches("bytes=");
                                let mut parts = spec.split('-');
                                let s = parts.next().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                                let e = parts.next().and_then(|v| v.parse::<usize>().ok()).unwrap_or(d.len() - 1).min(d.len() - 1);
                                let slice = &d[s..=e];
                                // Intentionally truncate the very first tail-segment response cleanly to trigger premature EOF recovery
                                if !cut_flag.swap(true, Ordering::SeqCst) && slice.len() > 2048 {
                                    let trunc = slice.len() - 1024;
                                    let hdr = format!(
                                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {s}-{e}/{}\r\nContent-Length: {trunc}\r\n\r\n",
                                        d.len()
                                    );
                                    let _ = stream.write_all(hdr.as_bytes());
                                    let _ = stream.write_all(&slice[..trunc]);
                                    return;
                                }
                                let hdr = format!(
                                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {s}-{e}/{}\r\nContent-Length: {}\r\n\r\n",
                                    d.len(),
                                    slice.len()
                                );
                                let _ = stream.write_all(hdr.as_bytes());
                                let _ = stream.write_all(slice);
                            }
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let root = std::env::temp_dir().join(format!("browserin_eof_{}", Uuid::new_v4().simple()));
        let mgr = DownloadManager::new(root.join("downloads.json"));
        let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        mgr.start_segmented_download(
            SegmentedDownloadRequest {
                dl_id: None,
                tab_id: "tab-1".into(),
                profile_id: "p1".into(),
                profile_name: "Admin".into(),
                profile_color: "#2563eb".into(),
                is_ephemeral: false,
                url: format!("http://{addr}/trunc.bin"),
                target_dir: root.clone(),
                file_name_override: None,
                total_bytes: None,
                supports_range: false,
                threads: 2,
                cookie_header: None,
                user_agent: None,
                proxy_url: None,
                probe_before_start: true,
            },
            notify,
        );
        let deadline = Instant::now() + Duration::from_secs(6);
        while mgr.active_count() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(25));
        }
        let entries = mgr.list();
        assert_eq!(entries[0].status, DownloadStatus::Completed);
        assert_eq!(entries[0].received_bytes, payload_len as u64);
        assert_eq!(fs::read(&entries[0].path).unwrap(), payload);

        stop.store(true, Ordering::Relaxed);
        let _ = srv_thread.join();
        let _ = fs::remove_dir_all(&root);
    }