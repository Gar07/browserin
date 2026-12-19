use super::*;
use std::net::TcpListener;
use super::reveal::build_windows_explorer_raw_arg;

    #[test]
    fn sanitizes_illegal_windows_folder_characters() {
        assert_eq!(sanitize_windows_folder_name("Admin: QA/Prod*"), "Admin_ QA_Prod_");
        assert_eq!(sanitize_windows_folder_name("   ...  "), "Default");
        assert_eq!(sanitize_windows_folder_name("Kasir 01"), "Kasir 01");
    }

    #[test]
    fn groups_downloads_under_browserin_profile_folder_when_enabled() {
        let base = PathBuf::from("C:/Users/qa/Downloads");
        assert_eq!(
            resolve_download_target_dir(&base, "Super:Admin", true),
            base.join("Browserin").join("Super_Admin")
        );
        assert_eq!(
            resolve_download_target_dir(&base, "Super:Admin", false),
            base
        );
    }

    #[test]
    fn resolves_unique_download_filenames_without_overwriting() {
        let base = std::env::temp_dir().join(format!("browserin_dl_{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&base).unwrap();

        let p0 = resolve_unique_download_path(&base, "laporan.pdf");
        assert_eq!(p0.file_name().unwrap(), "laporan.pdf");
        fs::write(&p0, b"first").unwrap();

        let p1 = resolve_unique_download_path(&base, "laporan.pdf");
        assert_eq!(p1.file_name().unwrap(), "laporan (1).pdf");
        fs::write(part_file_path(&p1), b"in-progress").unwrap();

        let p2 = resolve_unique_download_path(&base, "laporan.pdf");
        assert_eq!(p2.file_name().unwrap(), "laporan (2).pdf");

        let no_ext0 = resolve_unique_download_path(&base, "README");
        fs::write(&no_ext0, b"a").unwrap();
        let no_ext1 = resolve_unique_download_path(&base, "README");
        assert_eq!(no_ext1.file_name().unwrap(), "README (1)");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn plans_balanced_byte_segments_and_formats_telemetry() {
        let segs = plan_segments(1000, 4, 100);
        assert_eq!(segs.len(), 4);
        assert_eq!(segs[0], ByteSegment { index: 0, start: 0, end: 249 });
        assert_eq!(segs[3], ByteSegment { index: 3, start: 750, end: 999 });
        assert_eq!(segs.iter().map(|s| s.len()).sum::<u64>(), 1000);

        // Respects minimum chunk floor so small files stay single-stream
        let small = plan_segments(300 * 1024, 8, MIN_SEGMENT_CHUNK_BYTES);
        assert_eq!(small.len(), 1);
        assert_eq!(small[0].len(), 300 * 1024);

        assert_eq!(format_bytes_human(512), "512 B");
        assert_eq!(format_bytes_human(2048), "2 KB");
        assert_eq!(format_bytes_human(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_eta_human(45), "45 dtk");
        assert_eq!(format_eta_human(125), "2m 5d");
        assert_eq!(compute_eta_secs(500, Some(1500), 250), Some(4));
        assert_eq!(parse_content_range_total("bytes 0-99/10240"), Some(10240));
        assert_eq!(parse_content_range("bytes 0-99/10240"), Some((0, 99, Some(10240))));
        assert_eq!(parse_content_range("bytes 10240-20479/*"), Some((10240, 20479, None)));
        assert_eq!(parse_content_range("bytes */10240"), Some((u64::MAX, 0, Some(10240))));
        assert_eq!(parse_content_range("items 0-99/10240"), None);
        assert_eq!(parse_content_range("bytes 99-0/10240"), None);
        assert_eq!(parse_content_range("garbage"), None);
        // Audit item 11 guard predicates.
        assert!(same_origin_str("https://example.com/a", "https://example.com/b"));
        assert!(!same_origin_str("https://example.com/a", "https://cdn.example/a"));
        assert!(!same_origin_str("https://example.com:8443/a", "https://example.com/a"));
        assert!(!same_origin_str("https://example.com/a", "http://example.com/a"));
        assert!(is_https_downgrade("https://example.com/a", "http://example.com/a"));
        assert!(!is_https_downgrade("http://example.com/a", "https://example.com/a"));
        assert!(!is_https_downgrade("https://example.com/a", "https://cdn.example/a"));
        assert_eq!(
            parse_content_disposition_filename("attachment; filename=\"installer-v1.zip\""),
            Some("installer-v1.zip".into())
        );
    }

    #[test]
    fn cancel_keeps_history_and_part_for_resume_while_remove_deletes() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;
        use std::sync::atomic::AtomicBool;

        let payload_len = 800_000_usize;
        let payload: Vec<u8> = (0..payload_len).map(|i| ((i * 7) % 251) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_srv = stop.clone();
        let payload_srv = payload.clone();
        let _ = listener.set_nonblocking(true);

        let srv_thread = std::thread::spawn(move || {
            while !stop_srv.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let d = payload_srv.clone();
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
                                let hdr = format!(
                                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {s}-{e}/{}\r\nContent-Length: {}\r\n\r\n",
                                    d.len(),
                                    slice.len()
                                );
                                let _ = stream.write_all(hdr.as_bytes());
                                for chunk in slice.chunks(32 * 1024) {
                                    if stream.write_all(chunk).is_err() {
                                        return;
                                    }
                                    std::thread::sleep(Duration::from_millis(8));
                                }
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

        let root = std::env::temp_dir().join(format!("browserin_cancel_{}", Uuid::new_v4().simple()));
        let store_path = root.join("downloads.json");
        let mgr = DownloadManager::new(store_path.clone());
        let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});

        let dl_id = mgr.start_segmented_download(
            SegmentedDownloadRequest {
                dl_id: None,
                tab_id: "tab-1".into(),
                profile_id: "p1".into(),
                profile_name: "Admin".into(),
                profile_color: "#2563eb".into(),
                is_ephemeral: false,
                url: format!("http://{addr}/cancelable.bin"),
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
        mgr.cancel_segmented(&dl_id);
        let dl = Instant::now() + Duration::from_secs(4);
        while mgr.list()[0].status == DownloadStatus::InProgress && Instant::now() < dl {
            std::thread::sleep(Duration::from_millis(20));
        }

        let after_cancel = mgr.list();
        assert_eq!(after_cancel.len(), 1);
        assert_eq!(after_cancel[0].status, DownloadStatus::Cancelled);

        // Resume from cancelled state completes cleanly
        mgr.resume_segmented(&dl_id, 4, None, None, None, notify).unwrap();
        let dl2 = Instant::now() + Duration::from_secs(6);
        while mgr.active_count() > 0 && Instant::now() < dl2 {
            std::thread::sleep(Duration::from_millis(25));
        }
        let done = mgr.list();
        assert_eq!(done[0].status, DownloadStatus::Completed);
        assert_eq!(fs::read(&done[0].path).unwrap(), payload);

        // Explicit remove_entry removes from history & disk store
        mgr.remove_entry(&dl_id);
        assert!(mgr.list().is_empty());
        assert!(DownloadManager::new(store_path).list().is_empty());

        stop.store(true, Ordering::Relaxed);
        let _ = srv_thread.join();
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn windows_explorer_reveal_quotes_only_path_not_select_flag() {
        let root = std::env::temp_dir().join(format!("browserin exp {}", Uuid::new_v4().simple()));
        let sub = root.join("Sub Folder");
        fs::create_dir_all(&sub).unwrap();
        let file = sub.join("report (1).zip");
        fs::write(&file, b"ok").unwrap();

        let slash_path = PathBuf::from(file.to_string_lossy().replace('\\', "/"));
        let arg = build_windows_explorer_raw_arg(&slash_path).unwrap();
        let path_part = arg
            .strip_prefix("/select,\"")
            .and_then(|s| s.strip_suffix('"'))
            .expect("arg must wrap only path in quotes");
        assert!(!path_part.contains('/'), "explorer path must use backslashes: {arg}");
        assert!(path_part.ends_with("Sub Folder\\report (1).zip"));

        fs::remove_file(&file).unwrap();
        let parent_arg = build_windows_explorer_raw_arg(&file).unwrap();
        assert!(parent_arg.starts_with('"') && parent_arg.ends_with("Sub Folder\""));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn saves_completed_torrent_bytes_to_unique_download_path_and_history() {
        let root = std::env::temp_dir().join(format!("browserin_save_tor_{}", Uuid::new_v4().simple()));
        let store_path = root.join("downloads.json");
        let target_dir = root.join("Downloads");

        assert_eq!(
            infer_torrent_save_filename("https://example.org/files/Ubuntu%2024.torrent", "Ignored"),
            "Ubuntu 24.torrent"
        );
        assert_eq!(
            infer_torrent_save_filename("https://example.org/dl.php?id=99", "Arch:Linux/ISO"),
            "Arch_Linux_ISO.torrent"
        );

        let mgr = DownloadManager::new(store_path.clone());
        let first = mgr
            .save_completed_bytes_file(
                b"d4:infod4:name4:testee",
                "sample.torrent",
                "https://example.org/sample.torrent",
                "prof-1",
                "Admin",
                "#2563EB",
                false,
                &target_dir,
            )
            .unwrap();
        let second = mgr
            .save_completed_bytes_file(
                b"d4:infod4:name5:test2ee",
                "sample.torrent",
                "https://example.org/sample.torrent",
                "prof-e",
                "Ephemeral",
                "#0EA5E9",
                true,
                &target_dir,
            )
            .unwrap();

        assert_eq!(first.file_name, "sample.torrent");
        assert_eq!(second.file_name, "sample (1).torrent");
        assert_eq!(first.status, DownloadStatus::Completed);
        assert_eq!(fs::read(&first.path).unwrap(), b"d4:infod4:name4:testee");
        assert_eq!(mgr.list().len(), 2);

        let reloaded = DownloadManager::new(store_path);
        assert_eq!(reloaded.list().len(), 1);
        assert_eq!(reloaded.list()[0].file_name, "sample.torrent");

        // Keep file on disk when delete_from_disk == false, remove when true
        let keep_entry = reloaded.list()[0].clone();
        assert!(Path::new(&keep_entry.path).is_file());
        reloaded.remove_entry_with_disk(&keep_entry.id, false);
        assert!(Path::new(&keep_entry.path).is_file());

        let del_entry = reloaded
            .save_completed_bytes_file(
                b"delete-me",
                "remove_disk.bin",
                "https://example.org/remove_disk.bin",
                "prof-1",
                "Admin",
                "#2563EB",
                false,
                &target_dir,
            )
            .unwrap();
        assert!(Path::new(&del_entry.path).is_file());
        reloaded.remove_entry_with_disk(&del_entry.id, true);
        assert!(!Path::new(&del_entry.path).is_file());
        assert!(reloaded.list().is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn recycle_bin_path_builder_strips_unc_and_rejects_empty_or_root_paths() {
        assert!(build_recycle_bin_double_null_path(Path::new("")).is_err());
        #[cfg(windows)]
        {
            assert!(build_recycle_bin_double_null_path(Path::new(r"C:\")).is_err());
            assert!(build_recycle_bin_double_null_path(Path::new(r"\\?\D:\")).is_err());
            let encoded = build_recycle_bin_double_null_path(Path::new(r"\\?\D:\Downloads\My File.pdf\"))
                .expect("valid file path must encode");
            assert!(encoded.ends_with(&[0, 0]));
            let decoded = String::from_utf16(&encoded[..encoded.len() - 2]).unwrap();
            assert_eq!(decoded, r"D:\Downloads\My File.pdf");
        }
    }