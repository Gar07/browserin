use super::*;

    const NOW: u64 = 1_800_000_000_000;

    fn temp_dir() -> PathBuf {
        std::env::temp_dir().join(format!("roletab-history-{}", uuid::Uuid::new_v4().simple()))
    }

    #[test]
    fn record_visit_dedups_ignores_fragment_and_counts() {
        let mut s = HistoryStore::default();
        s.record_visit("https://example.com/a#x", "A", NOW);
        s.record_visit("https://example.com/a#y", "A2", NOW + 1);
        assert_eq!(s.len(), 1);
        let e = &s.search("", 5, NOW + 2)[0];
        assert_eq!(e.visit_count, 2);
        assert_eq!(e.title, "A2");
        assert_eq!(e.url, "https://example.com/a");
    }

    #[test]
    fn ignores_non_web_urls() {
        let mut s = HistoryStore::default();
        for u in ["about:blank", "data:text/html,hi", "blob:https://x/1", "file:///c:/a.txt", "garbage"] {
            s.record_visit(u, "t", NOW);
        }
        assert_eq!(s.len(), 0);
    }

    #[test]
    fn search_ranks_host_prefix_and_frequency() {
        let mut s = HistoryStore::default();
        s.record_visit("https://blog.example.org/github-tips", "Tips about GitHub", NOW);
        s.record_visit("https://github.com/", "GitHub", NOW);
        let r = s.search("git", 5, NOW);
        assert_eq!(r[0].url, "https://github.com/");
        assert_eq!(r.len(), 2);

        let mut f = HistoryStore::default();
        f.record_visit("https://a.test/one", "same", NOW);
        f.record_visit("https://a.test/two", "same", NOW);
        for _ in 0..5 {
            f.record_visit("https://a.test/two", "same", NOW);
        }
        assert_eq!(f.search("a.test", 5, NOW)[0].url, "https://a.test/two");
        assert!(f.search("zzz", 5, NOW).is_empty());
    }

    #[test]
    fn delete_clear_and_prune_work() {
        let mut s = HistoryStore::default();
        s.record_visit("https://old.test/", "old", NOW - 100 * DAY_MS);
        s.record_visit("https://hour.test/", "h", NOW - 1_000);
        s.record_visit("https://day.test/", "d", NOW - 2 * 3_600_000);
        assert!(s.delete("https://old.test/"));
        assert!(!s.delete("https://old.test/"));
        s.clear(ClearRange::Hour, NOW);
        assert_eq!(s.len(), 1);
        s.clear(ClearRange::Day, NOW);
        assert_eq!(s.len(), 0);
        s.record_visit("https://old.test/", "old", NOW - 100 * DAY_MS);
        s.prune_older_than_days(RETENTION_DAYS, NOW);
        assert_eq!(s.len(), 0);
    }

    #[test]
    fn caps_entries_per_profile() {
        let mut s = HistoryStore::default();
        for i in 0..(MAX_ENTRIES_PER_PROFILE + 25) {
            s.record_visit(&format!("https://h.test/{i}"), "t", NOW + i as u64);
        }
        assert_eq!(s.len(), MAX_ENTRIES_PER_PROFILE);
        assert!(s.search("h.test/0", 5, NOW).iter().all(|e| e.url != "https://h.test/0"));
    }

    #[test]
    fn manager_isolates_profiles_persists_and_removes() {
        let dir = temp_dir();
        let m = HistoryManager::new(dir.clone());
        m.record_visit("admin", "https://admin.test/", "Admin", NOW);
        m.record_visit("user", "https://user.test/", "User", NOW);
        assert_eq!(m.search("admin", "", 10, NOW).len(), 1);
        assert!(m.search("admin", "user.test", 10, NOW).is_empty());
        m.flush_dirty();

        let reloaded = HistoryManager::new(dir.clone());
        let r = reloaded.search("admin", "", 10, NOW);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].url, "https://admin.test/");

        reloaded.remove_profile("admin");
        assert!(!dir.join("admin.json").exists());
        assert!(HistoryManager::new(dir.clone()).search("admin", "", 10, NOW).is_empty());
        assert_eq!(HistoryManager::new(dir.clone()).search("user", "", 10, NOW).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_file_falls_back_to_empty() {
        let dir = temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("p.json"), "{not json").unwrap();
        let m = HistoryManager::new(dir.clone());
        assert!(m.search("p", "", 10, NOW).is_empty());
        m.record_visit("p", "https://ok.test/", "ok", NOW);
        assert_eq!(m.search("p", "", 10, NOW).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn groups_history_entries_by_local_day_and_formats_metadata() {
        let offset = 7 * 3600; // WIB (+07:00)
        // Base time: 2026-12-07 09:00:00Z = 16:00:00 WIB
        let now_ms = 1_796_634_000_000_u64;
        let entries = vec![
            HistoryEntry {
                url: "https://www.youtube.com/watch?v=123".into(),
                title: "Rust Tutorial".into(),
                favicon_url: None,
                visit_count: 3,
                last_visit_ms: now_ms - 30 * 60_000,
            },
            HistoryEntry {
                url: "https://docs.rs/".into(),
                title: "Docs.rs".into(),
                favicon_url: None,
                visit_count: 1,
                last_visit_ms: now_ms - DAY_MS,
            },
            HistoryEntry {
                url: "https://github.com/insansimple".into(),
                title: "GitHub".into(),
                favicon_url: None,
                visit_count: 2,
                last_visit_ms: now_ms - 4 * DAY_MS,
            },
            HistoryEntry {
                url: "https://old.example.com/".into(),
                title: "Old Page".into(),
                favicon_url: None,
                visit_count: 1,
                last_visit_ms: now_ms - 20 * DAY_MS,
            },
        ];

        let groups = group_history_entries(&entries, now_ms, offset);
        assert_eq!(groups.len(), 4);
        assert_eq!(groups[0].0, HistoryDayGroup::Today);
        assert!(groups[0].1[0].1.starts_with("youtube.com | "));
        assert!(groups[0].1[0].1.ends_with(" | 3x"));
        assert_eq!(groups[1].0, HistoryDayGroup::Yesterday);
        assert!(groups[1].1[0].1.starts_with("docs.rs | "));
        assert_eq!(groups[2].0, HistoryDayGroup::Last7Days);
        assert_eq!(groups[3].0, HistoryDayGroup::Older);
    }
}