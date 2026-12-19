use super::poll::delete_torrent_payload_from_disk;
use super::poll::next_state_when_finished;
use super::*;


    fn sample_minimal_torrent_bytes(name: &str, length: u64) -> Vec<u8> {
        let piece_len = 16384_u64;
        let num_pieces = length.max(1).div_ceil(piece_len) as usize;
        let pieces = vec![0xAA_u8; num_pieces * 20];
        let ann = "http://tracker.local/ann";
        let mut out = Vec::new();
        out.extend_from_slice(format!("d8:announce{}:{ann}4:infod", ann.len()).as_bytes());
        out.extend_from_slice(format!("6:lengthi{length}e").as_bytes());
        out.extend_from_slice(format!("4:name{}:{name}", name.len()).as_bytes());
        out.extend_from_slice(format!("12:piece lengthi{piece_len}e").as_bytes());
        out.extend_from_slice(format!("6:pieces{}:", pieces.len()).as_bytes());
        out.extend_from_slice(&pieces);
        out.extend_from_slice(b"ee");
        out
    }

    #[test]
    fn parses_and_validates_magnet_uris_and_torrent_metadata() {
        assert!(is_magnet_uri("magnet:?xt=urn:btih:cab507494d02ebb1178b38f2e9d7be299c86b862"));
        assert!(!is_magnet_uri("https://example.com/file.torrent"));

        let ok = parse_magnet_info(
            "magnet:?xt=urn:btih:cab507494d02ebb1178b38f2e9d7be299c86b862&dn=Ubuntu%20ISO&tr=udp://t.example:80",
        )
        .unwrap();
        assert_eq!(ok.info_hash, "cab507494d02ebb1178b38f2e9d7be299c86b862");
        assert_eq!(ok.display_name.as_deref(), Some("Ubuntu ISO"));
        assert_eq!(ok.trackers.len(), 1);

        assert!(parse_magnet_info("cab507494d02ebb1178b38f2e9d7be299c86b862").is_err());
        assert!(parse_magnet_info("https://example.com/test.iso").is_err());
        assert!(parse_magnet_info("magnet:?dn=NoHash").is_err());

        assert!(is_torrent_mime_or_path("https://example.com/dl/app.torrent?dl=1", None));
        assert!(is_torrent_mime_or_path(
            "https://example.com/download",
            Some("application/x-bittorrent; charset=utf-8")
        ));
        assert!(!is_torrent_mime_or_path("https://example.com/app.dmg", Some("application/octet-stream")));

        let bytes = sample_minimal_torrent_bytes("linux-image.iso", 65536);
        let parsed = parse_torrent_file_info(&bytes).unwrap();
        assert_eq!(parsed.name, "linux-image.iso");
        assert_eq!(parsed.total_bytes, 65536);
        assert_eq!(parsed.info_hash.len(), 40);
        assert!(parse_torrent_file_info(b"not-bencode").is_err());
    }

    #[test]
    fn lazy_init_stays_idle_at_startup_deduplicates_hashes_and_isolates_ephemeral() {
        let base = std::env::temp_dir().join(format!("browserin_tor_{}", Uuid::new_v4().simple()));
        let store = base.join("torrents.json");
        let mgr = TorrentManager::new(store.clone());

        // Lazy-init guarantee: worker thread must NOT exist on startup
        assert!(!mgr.is_runtime_started());
        assert!(mgr.snapshot_tasks().is_empty());

        let save_p1 = base.join("dl_p1");
        let bytes = sample_minimal_torrent_bytes("qa-fixture.bin", 16384);
        let t1 = mgr
            .add_torrent_bytes(
                bytes.clone(),
                "https://qa.local/qa-fixture.torrent",
                "p1",
                "Admin",
                "#b91c1c",
                false,
                &save_p1,
            )
            .unwrap();
        assert!(mgr.is_runtime_started());
        assert_eq!(mgr.snapshot_tasks().len(), 1);

        // Duplicate info-hash on same profile returns existing task instead of duplicating
        let t1_dup = mgr
            .add_torrent_bytes(
                bytes,
                "https://qa.local/qa-fixture.torrent",
                "p1",
                "Admin",
                "#b91c1c",
                false,
                &save_p1,
            )
            .unwrap();
        assert_eq!(t1_dup.id, t1.id);
        assert_eq!(mgr.snapshot_tasks().len(), 1);

        // Ephemeral entry stays out of persistent JSON
        let _eph = mgr
            .add_magnet(
                "magnet:?xt=urn:btih:cab507494d02ebb1178b38f2e9d7be299c86b862&dn=Secret",
                "ephemeral-t9",
                "Ephemeral",
                "#475569",
                true,
                &base.join("dl_eph"),
            )
            .unwrap();
        assert_eq!(mgr.snapshot_tasks().len(), 2);

        mgr.shutdown_graceful(Duration::from_millis(450));
        let reloaded = TorrentManager::new(store);
        assert!(!reloaded.is_runtime_started());
        let saved = reloaded.snapshot_tasks();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].profile_id, "p1");
        assert_eq!(saved[0].state, TorrentState::Paused);

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn evaluates_auto_stop_seed_and_profile_cleanup() {
        assert_eq!(next_state_when_finished(true), TorrentState::Completed);
        assert_eq!(next_state_when_finished(false), TorrentState::Seeding);
        assert_eq!(normalize_torrent_socks5_proxy(None).unwrap(), None);
        assert_eq!(normalize_torrent_socks5_proxy(Some("   ")).unwrap(), None);
        assert_eq!(
            normalize_torrent_socks5_proxy(Some("127.0.0.1:1080")).unwrap().as_deref(),
            Some("socks5://127.0.0.1:1080")
        );
        assert!(normalize_torrent_socks5_proxy(Some("bad-no-port")).is_err());

        let base = std::env::temp_dir().join(format!("browserin_tor_rm_{}", Uuid::new_v4().simple()));
        let store = base.join("torrents.json");
        let existing = vec![
            TorrentTaskEntry {
                id: "tor-1".into(),
                info_hash: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                name: "a.bin".into(),
                profile_id: "p1".into(),
                profile_name: "Admin".into(),
                profile_color: "#b91c1c".into(),
                is_ephemeral: false,
                source_uri: "magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                save_dir: base.display().to_string(),
                total_bytes: 100,
                downloaded_bytes: 100,
                uploaded_bytes: 0,
                download_bps: 0,
                upload_bps: 0,
                peers: 0,
                seeds: 0,
                state: TorrentState::Downloading,
                error: None,
                added_at_secs: 10,
                meta_file_name: None,
            },
            TorrentTaskEntry {
                id: "tor-2".into(),
                info_hash: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
                name: "b.bin".into(),
                profile_id: "p2".into(),
                profile_name: "User".into(),
                profile_color: "#2563eb".into(),
                is_ephemeral: false,
                source_uri: "magnet:?xt=urn:btih:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
                save_dir: base.display().to_string(),
                total_bytes: 100,
                downloaded_bytes: 100,
                uploaded_bytes: 0,
                download_bps: 0,
                upload_bps: 0,
                peers: 0,
                seeds: 0,
                state: TorrentState::Completed,
                error: None,
                added_at_secs: 20,
                meta_file_name: None,
            },
        ];
        let _ = fs::create_dir_all(&base);
        fs::write(&store, serde_json::to_string_pretty(&existing).unwrap()).unwrap();

        let mgr = TorrentManager::new(store);
        assert_eq!(mgr.snapshot_tasks()[0].state, TorrentState::Paused);
        assert_eq!(mgr.remove_profile_tasks("p1"), 1);
        assert_eq!(mgr.snapshot_tasks().len(), 1);
        assert_eq!(mgr.clear_finished(), 1);
        assert!(mgr.snapshot_tasks().is_empty());

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn slow_magnet_does_not_block_second_concurrent_torrent_or_controls() {
        let base = std::env::temp_dir().join(format!("browserin_tor_conc_{}", Uuid::new_v4().simple()));
        let store = base.join("torrents.json");
        let mgr = TorrentManager::new(store);

        // Bind a closed/non-HTTP port so tracker lookup stalls without resolving metadata immediately.
        let magnet_task = mgr
            .add_magnet(
                "magnet:?xt=urn:btih:cccccccccccccccccccccccccccccccccccccccc&dn=SlowMagnet&tr=http://127.0.0.1:9/ann",
                "p1",
                "Admin",
                "#b91c1c",
                false,
                &base.join("dl_a"),
            )
            .unwrap();

        let bytes_b = sample_minimal_torrent_bytes("SecondFast.bin", 16384);
        let fast_task = mgr
            .add_torrent_bytes(
                bytes_b,
                "https://example.org/second.torrent",
                "p2",
                "User",
                "#2563eb",
                false,
                &base.join("dl_b"),
            )
            .unwrap();

        // Wait up to 3s for SecondFast.bin to leave Initializing even while SlowMagnet is still resolving.
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut second_progressed = false;
        while std::time::Instant::now() < deadline {
            if let Some(t) = mgr.snapshot_tasks().into_iter().find(|t| t.id == fast_task.id) {
                if t.state != TorrentState::Initializing {
                    second_progressed = true;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(
            second_progressed,
            "second torrent should transition out of Initializing concurrently without waiting for slow magnet"
        );

        assert!(mgr.pause_task(&magnet_task.id));
        assert!(mgr.remove_task(&magnet_task.id, false));
        mgr.shutdown_graceful(Duration::from_millis(800));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn remove_task_with_delete_files_deletes_reloaded_torrent_payload_only_when_requested() {
        let base = std::env::temp_dir().join(format!("browserin_tor_del_{}", Uuid::new_v4().simple()));
        let store = base.join("torrents.json");
        let dl_dir = base.join("Downloads");
        fs::create_dir_all(&dl_dir).unwrap();
        let file_a = dl_dir.join("KeepMe.iso");
        let file_b = dl_dir.join("DeleteMe.iso");
        fs::write(&file_a, b"keep").unwrap();
        fs::write(&file_b, b"delete").unwrap();

        let existing = vec![
            TorrentTaskEntry {
                id: "tor-keep".into(),
                info_hash: "1111111111111111111111111111111111111111".into(),
                name: "KeepMe.iso".into(),
                profile_id: "p1".into(),
                profile_name: "Admin".into(),
                profile_color: "#2563eb".into(),
                is_ephemeral: false,
                source_uri: "magnet:?xt=urn:btih:1111111111111111111111111111111111111111".into(),
                save_dir: dl_dir.display().to_string(),
                total_bytes: 4,
                downloaded_bytes: 4,
                uploaded_bytes: 0,
                download_bps: 0,
                upload_bps: 0,
                peers: 0,
                seeds: 0,
                state: TorrentState::Completed,
                error: None,
                added_at_secs: 10,
                meta_file_name: None,
            },
            TorrentTaskEntry {
                id: "tor-del".into(),
                info_hash: "2222222222222222222222222222222222222222".into(),
                name: "DeleteMe.iso".into(),
                profile_id: "p1".into(),
                profile_name: "Admin".into(),
                profile_color: "#2563eb".into(),
                is_ephemeral: false,
                source_uri: "magnet:?xt=urn:btih:2222222222222222222222222222222222222222".into(),
                save_dir: dl_dir.display().to_string(),
                total_bytes: 6,
                downloaded_bytes: 6,
                uploaded_bytes: 0,
                download_bps: 0,
                upload_bps: 0,
                peers: 0,
                seeds: 0,
                state: TorrentState::Completed,
                error: None,
                added_at_secs: 20,
                meta_file_name: None,
            },
        ];
        fs::write(&store, serde_json::to_string_pretty(&existing).unwrap()).unwrap();

        let mgr = TorrentManager::new(store);
        assert!(mgr.remove_task("tor-keep", false));
        assert!(file_a.is_file(), "history-only removal must preserve disk file");

        assert!(mgr.remove_task("tor-del", true));
        assert!(!file_b.exists(), "delete_files=true must remove payload on disk");
        assert!(dl_dir.is_dir(), "parent Downloads folder must stay intact");

        // Multi-file torrent directory removal should delete only that folder and keep siblings intact.
        let mf_dir = dl_dir.join("MultiFolder");
        fs::create_dir_all(&mf_dir).unwrap();
        fs::write(mf_dir.join("part1.bin"), b"one").unwrap();
        fs::write(mf_dir.join("part2.bin"), b"two").unwrap();
        let mf_entry = TorrentTaskEntry {
            id: "tor-multi".into(),
            info_hash: "3333333333333333333333333333333333333333".into(),
            name: "MultiFolder".into(),
            profile_id: "p1".into(),
            profile_name: "Admin".into(),
            profile_color: "#2563eb".into(),
            is_ephemeral: false,
            source_uri: "magnet:?xt=urn:btih:3333333333333333333333333333333333333333".into(),
            save_dir: dl_dir.display().to_string(),
            total_bytes: 6,
            downloaded_bytes: 6,
            uploaded_bytes: 0,
            download_bps: 0,
            upload_bps: 0,
            peers: 0,
            seeds: 0,
            state: TorrentState::Completed,
            error: None,
            added_at_secs: 30,
            meta_file_name: None,
        };
        delete_torrent_payload_from_disk(&mf_entry, None, None, None, &[]);
        assert!(!mf_dir.exists(), "multi-file torrent folder must be removed cleanly");
        assert!(file_a.is_file(), "unrelated sibling file must remain intact");

        let _ = fs::remove_dir_all(base);
    }