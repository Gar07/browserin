use super::*;

    #[test]
    fn sanitize_profile_key_prevents_path_traversal() {
        assert_eq!(sanitize_profile_key("Admin Utama!"), "admin_utama");
        assert_eq!(sanitize_profile_key("../secret"), "secret");
        assert_eq!(sanitize_profile_key("   "), "default");
    }

    #[test]
    fn profile_data_dir_joins_sanitized_segment() {
        let base = PathBuf::from("C:/Users/qa/AppData/Local/RoleTab/profiles");
        assert_eq!(
            profile_data_dir(&base, "Super Admin"),
            base.join("super_admin")
        );
    }

    #[test]
    fn syncs_legacy_folders_into_uuid_store_and_preserves_display_names() {
        let base = std::env::temp_dir().join(format!("roletab_sync_{}", Uuid::new_v4().simple()));
        let profiles_dir = base.join("profiles");
        let store_path = base.join("profiles.json");
        let legacy_path = base.join("profile_names.json");
        std::fs::create_dir_all(profiles_dir.join("super_admin")).unwrap();
        std::fs::write(
            &legacy_path,
            serde_json::to_string(&HashMap::from([(
                "super_admin".to_string(),
                "Super Admin".to_string(),
            )]))
            .unwrap(),
        )
        .unwrap();

        let synced = sync_profiles_store(&profiles_dir, &store_path, &legacy_path, Some("super_admin"));
        assert_eq!(synced.len(), 1);
        assert_eq!(synced[0].id, "super_admin");
        assert_eq!(synced[0].name, "Super Admin");
        assert!(synced[0].is_default);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn creates_renames_and_recolors_profile_without_moving_folder() {
        let base = std::env::temp_dir().join(format!("roletab_crud_{}", Uuid::new_v4().simple()));
        let profiles_dir = base.join("profiles");
        let store_path = base.join("profiles.json");
        let legacy_path = base.join("profile_names.json");
        std::fs::create_dir_all(&profiles_dir).unwrap();

        let created = create_profile_record(
            &profiles_dir,
            &store_path,
            &legacy_path,
            "Kasir Pagi",
            Some("#0f766e"),
            Some("kasir.example.com"),
        )
        .unwrap();
        assert_eq!(created.name, "Kasir Pagi");
        assert_eq!(created.color, "#0f766e");
        assert_eq!(created.default_url.as_deref(), Some("https://kasir.example.com/"));
        assert!(profile_data_dir(&profiles_dir, &created.id).exists());

        // Duplicate name rejected
        assert!(create_profile_record(
            &profiles_dir,
            &store_path,
            &legacy_path,
            "kasir pagi",
            None,
            None,
        )
        .is_err());

        // Rename, recolor, update default_url & configure HTTP proxy keeping the exact same UUID folder path
        let updated = update_profile_record(
            &profiles_dir,
            &store_path,
            &legacy_path,
            &created.id,
            "Kasir Malam",
            Some("#6d28d9"),
            Some(Some("http://localhost:3000/pos")),
            Some(ProxyMode::Http),
            Some("127.0.0.1:8080".into()),
        )
        .unwrap();
        assert_eq!(updated.id, created.id);
        assert_eq!(updated.name, "Kasir Malam");
        assert_eq!(updated.color, "#6d28d9");
        assert_eq!(updated.default_url.as_deref(), Some("http://localhost:3000/pos"));
        assert_eq!(updated.proxy_mode, ProxyMode::Http);
        assert_eq!(updated.proxy_address.as_deref(), Some("127.0.0.1:8080"));
        assert!(build_profile_proxy_url(&ProxyMode::Http, Some("bad-no-port")).is_err());
        assert!(normalize_profile_default_url(Some("invalid url with space")).is_err());
        assert_eq!(normalize_profile_default_url(Some("   ")).unwrap(), None);
        assert!(profile_data_dir(&profiles_dir, &created.id).exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn validate_profile_name_rejects_empty_reserved_and_duplicates() {
        let existing = vec![
            ProfileRecord {
                id: "id1".into(),
                name: "Admin".into(),
                color: "#b91c1c".into(),
                is_default: false,
                last_used_at: 0,
                created_at: 0,
                proxy_mode: ProxyMode::Direct,
                proxy_address: None,
                default_url: None,
                dns_mode: DnsMode::System,
                dns_template: None,
            },
            ProfileRecord {
                id: "id2".into(),
                name: "Kasir".into(),
                color: "#0f766e".into(),
                is_default: false,
                last_used_at: 0,
                created_at: 0,
                proxy_mode: ProxyMode::Direct,
                proxy_address: None,
                default_url: None,
                dns_mode: DnsMode::System,
                dns_template: None,
            },
        ];
        assert!(validate_profile_name("   ", &existing, None).is_err());
        assert!(validate_profile_name("---", &existing, None).is_err());
        assert!(validate_profile_name("Ephemeral", &existing, None).is_err());
        assert!(validate_profile_name("admin", &existing, None).is_err());
        // Updating own record keeps current name valid, but rejects collision with another record
        assert_eq!(
            validate_profile_name("Admin", &existing, Some("id1")).unwrap(),
            "Admin"
        );
        assert!(validate_profile_name("kasir", &existing, Some("id1")).is_err());
    }

    #[test]
    fn dir_size_bytes_and_profile_summaries_report_real_values() {
        let base = std::env::temp_dir().join(format!("roletab_sum_{}", Uuid::new_v4().simple()));
        let profiles_dir = base.join("profiles");
        let store_path = base.join("profiles.json");
        let legacy_path = base.join("profile_names.json");
        std::fs::create_dir_all(&profiles_dir).unwrap();

        let rec =
            create_profile_record(&profiles_dir, &store_path, &legacy_path, "Admin", Some("#b91c1c"), None)
                .unwrap();
        set_default_profile_record(&profiles_dir, &store_path, &legacy_path, Some(&rec.id))
            .unwrap();

        let admin_dir = profile_data_dir(&profiles_dir, &rec.id);
        std::fs::create_dir_all(admin_dir.join("EBWebView/Default/Cache")).unwrap();
        std::fs::write(admin_dir.join("EBWebView/Default/Cookies"), vec![1_u8; 256]).unwrap();
        std::fs::write(
            admin_dir.join("EBWebView/Default/Cache/blob.bin"),
            vec![2_u8; 512],
        )
        .unwrap();

        let tabs = vec![TabEntry {
            id: "t1".into(),
            window_label: "main".into(),
            profile_id: rec.id.clone(),
            profile_key: "Admin".into(),
            profile_color: "#b91c1c".into(),
            is_ephemeral: false,
            is_sleeping: false,
            is_pinned: false,
            is_playing_audio: false,
            browser_pid: None,
            memory_mb: None,
            zoom_factor: 1.0,
            crash_kind: None,
            last_active_at: 0,
            can_go_back: false,
            can_go_forward: false,
            is_loading: false,
            has_cert_warning: false,
            favicon_url: None,
            title: "Dash".into(),
            url: "http://localhost".into(),
        }];

        let summaries =
            build_profile_summaries(&profiles_dir, &store_path, &legacy_path, &tabs, None);
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].name, "Admin");
        assert_eq!(summaries[0].size_bytes, 768);
        assert_eq!(summaries[0].open_tab_count, 1);
        assert!(summaries[0].is_default);

        clear_closed_profile_disk_data(&admin_dir).unwrap();
        assert_eq!(dir_size_bytes(&admin_dir), 0);

        remove_profile_record(&store_path, &rec.id).unwrap();
        assert!(load_profiles_store(&store_path).is_empty());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn delete_dir_with_retry_removes_existing_folder_and_ignores_missing() {
        let base = std::env::temp_dir().join(format!("roletab_prof_{}", Uuid::new_v4().simple()));
        std::fs::create_dir_all(base.join("nested")).unwrap();
        std::fs::write(base.join("nested/cookie.txt"), b"ok").unwrap();

        delete_dir_with_retry(&base, 3, Duration::from_millis(10)).unwrap();
        assert!(!base.exists());

        delete_dir_with_retry(&base, 2, Duration::from_millis(10)).unwrap();
    }

    #[test]
    fn resolve_profile_dns_template_handles_presets_and_custom_validation() {
        assert_eq!(
            resolve_profile_dns_template(&DnsMode::System, Some("ignored")).unwrap(),
            None
        );
        assert_eq!(
            resolve_profile_dns_template(&DnsMode::Cloudflare, None).unwrap().as_deref(),
            Some("https://cloudflare-dns.com/dns-query")
        );
        assert_eq!(
            resolve_profile_dns_template(&DnsMode::Google, None).unwrap().as_deref(),
            Some("https://dns.google/dns-query{?dns}")
        );
        assert_eq!(
            resolve_profile_dns_template(&DnsMode::Custom, Some("dns.nextdns.io/abc123{?dns}")).unwrap().as_deref(),
            Some("https://dns.nextdns.io/abc123{?dns}")
        );
        assert!(resolve_profile_dns_template(&DnsMode::Custom, Some("   ")).is_err());
        assert!(resolve_profile_dns_template(&DnsMode::Custom, Some("http://insecure.example/dns-query")).is_err());
        assert!(resolve_profile_dns_template(&DnsMode::Custom, Some("https://bad host/dns")).is_err());
    }

    #[test]
    fn write_profile_local_state_dns_preserves_existing_keys_and_updates_doh() {
        let base = std::env::temp_dir().join(format!("roletab_dns_{}", Uuid::new_v4().simple()));
        let eb_dir = base.join("EBWebView");
        std::fs::create_dir_all(&eb_dir).unwrap();
        let ls_path = eb_dir.join("Local State");
        std::fs::write(&ls_path, r#"{"network_time":{"abc":123}}"#).unwrap();

        write_profile_local_state_dns(&base, Some("https://cloudflare-dns.com/dns-query")).unwrap();
        let v1: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&ls_path).unwrap()).unwrap();
        assert_eq!(v1["network_time"]["abc"], 123);
        assert_eq!(v1["dns_over_https"]["mode"], "secure");
        assert_eq!(v1["dns_over_https"]["templates"], "https://cloudflare-dns.com/dns-query");

        write_profile_local_state_dns(&base, None).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&ls_path).unwrap()).unwrap();
        assert_eq!(v2["network_time"]["abc"], 123);
        assert_eq!(v2["dns_over_https"]["mode"], "off");
        assert_eq!(v2["dns_over_https"]["templates"], "");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn update_profile_dns_record_persists_mode_and_template() {
        let base = std::env::temp_dir().join(format!("roletab_dns_rec_{}", Uuid::new_v4().simple()));
        let profiles_dir = base.join("profiles");
        let store_path = base.join("profiles.json");
        let legacy_path = base.join("profile_names.json");
        std::fs::create_dir_all(&profiles_dir).unwrap();

        let rec = create_profile_record(&profiles_dir, &store_path, &legacy_path, "QA", None, None).unwrap();
        assert_eq!(rec.dns_mode, DnsMode::System);

        let updated = update_profile_dns_record(
            &profiles_dir,
            &store_path,
            &legacy_path,
            &rec.id,
            DnsMode::Custom,
            Some("https://dns.nextdns.io/a1b2c3"),
        )
        .unwrap();
        assert_eq!(updated.dns_mode, DnsMode::Custom);
        assert_eq!(updated.dns_template.as_deref(), Some("https://dns.nextdns.io/a1b2c3"));

        let reverted = update_profile_dns_record(
            &profiles_dir,
            &store_path,
            &legacy_path,
            &rec.id,
            DnsMode::Quad9,
            None,
        )
        .unwrap();
        assert_eq!(reverted.dns_mode, DnsMode::Quad9);
        assert_eq!(reverted.dns_template, None);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn clears_only_cache_code_cache_and_gpucache_preserving_cookies() {
        let base = std::env::temp_dir().join(format!("roletab_cache_only_{}", Uuid::new_v4().simple()));
        let eb_def = base.join("EBWebView").join("Default");
        std::fs::create_dir_all(eb_def.join("Cache").join("Cache_Data")).unwrap();
        std::fs::create_dir_all(eb_def.join("Code Cache").join("js")).unwrap();
        std::fs::create_dir_all(eb_def.join("GPUCache")).unwrap();
        std::fs::create_dir_all(eb_def.join("IndexedDB")).unwrap();
        std::fs::create_dir_all(eb_def.join("Local Storage")).unwrap();

        std::fs::write(eb_def.join("Cache").join("Cache_Data").join("data_0"), vec![7_u8; 4096]).unwrap();
        std::fs::write(eb_def.join("Code Cache").join("js").join("c.bin"), vec![9_u8; 2048]).unwrap();
        std::fs::write(eb_def.join("GPUCache").join("index"), vec![3_u8; 512]).unwrap();
        std::fs::write(eb_def.join("Cookies"), b"session_cookie=keep_me").unwrap();
        std::fs::write(eb_def.join("IndexedDB").join("db.bin"), b"idb_keep").unwrap();
        std::fs::write(eb_def.join("Local Storage").join("ls.ldb"), b"ls_keep").unwrap();

        assert_eq!(profile_cache_size_bytes(&base), 4096 + 2048 + 512);
        let stats = clear_profile_cache_dirs(&base);
        assert_eq!(stats.freed_bytes, 4096 + 2048 + 512);
        assert!(!stats.had_locked_files);
        assert_eq!(profile_cache_size_bytes(&base), 0);
        assert!(!eb_def.join("Cache").exists());
        assert!(!eb_def.join("Code Cache").exists());
        assert!(!eb_def.join("GPUCache").exists());

        // Cookies and site login state must stay intact
        assert_eq!(
            std::fs::read(eb_def.join("Cookies")).unwrap(),
            b"session_cookie=keep_me"
        );
        assert!(eb_def.join("IndexedDB").join("db.bin").exists());
        assert!(eb_def.join("Local Storage").join("ls.ldb").exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn evaluates_auto_cache_limit_cleanly() {
        let mb = 1024 * 1024_u64;
        assert!(!should_auto_clear_profile_cache(600 * mb, 200 * mb, 0));
        assert!(!should_auto_clear_profile_cache(128 * mb, 50 * mb, 128));
        assert!(should_auto_clear_profile_cache(129 * mb, 10 * mb, 128));
        assert!(!should_auto_clear_profile_cache(129 * mb, 0, 128));
    }