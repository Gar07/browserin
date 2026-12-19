use super::*;

    use uuid::Uuid;

    #[test]
    fn saves_and_loads_preferences_cleanly() {
        let path = std::env::temp_dir()
            .join(format!("roletab_prefs_{}", Uuid::new_v4().simple()))
            .join("prefs.json");
        assert_eq!(load_preferences(&path), AppPreferences::default());

        let updated = AppPreferences {
            theme: ThemeMode::Light,
            language: Language::En,
            default_profile: Some("admin".to_string()),
            group_downloads_by_profile: false,
            downloads_dir: Some("D:\\Downloads".to_string()),
            sleep_idle_minutes: 30,
            ui_density: UiDensity::Compact,
            accent_color: Some("#6d28d9".to_string()),
            save_history: false,
            history_retention_days: 30,
            save_passwords: false,
            segmented_downloads_enabled: true,
            download_threads: 8,
            open_downloaded_media_in_tab: false,
            torrent: TorrentPreferences::default(),
            sound_volume: 65,
            sound_muted: true,
            auto_lock_minutes: 15,
            app_mode: AppMode::Developer,
            external_link_target: ExternalLinkTarget::Ephemeral,
            cache_limit_mb: 128,
            adblock: crate::adblock::AdblockPreferences {
                enabled: false,
                cosmetic_enabled: false,
                level: crate::adblock::AdblockLevel::Standard,
                whitelist: vec!["example.com".to_string()],
            },
            search_engine: crate::omnibox::SearchEngine::DuckDuckGo,
            session_restore_enabled: true,
        };
        save_preferences(&path, &updated).unwrap();
        assert_eq!(load_preferences(&path), updated);
        assert!(AppPreferences::default().adblock.enabled);
        assert!(AppPreferences::default().adblock.cosmetic_enabled);
        assert!(!AppPreferences::default().group_downloads_by_profile);
        assert_eq!(AppPreferences::default().downloads_dir, None);
        assert_eq!(AppPreferences::default().sound_volume, 100);
        assert!(!AppPreferences::default().sound_muted);
        assert_eq!(AppPreferences::default().auto_lock_minutes, 0);
        assert_eq!(AppPreferences::default().app_mode, AppMode::Casual);
        assert_eq!(AppPreferences::default().cache_limit_mb, 0);
        assert_eq!(
            AppPreferences::default().search_engine,
            crate::omnibox::SearchEngine::Google
        );
        assert!(!AppPreferences::default().session_restore_enabled);

        // Backward-compatibility: legacy preferences.json without appMode defaults to Casual
        std::fs::write(&path, r#"{"theme":"dark","language":"id"}"#).unwrap();
        let legacy = load_preferences(&path);
        assert_eq!(legacy.theme, ThemeMode::Dark);
        assert_eq!(legacy.app_mode, AppMode::Casual);
        assert_eq!(legacy.cache_limit_mb, 0);

        assert_eq!(format_cache_limit_label(0), "Nonaktif");
        assert_eq!(format_cache_limit_label(64), "64 MB");
        assert_eq!(format_cache_limit_label(128), "128 MB");
        assert_eq!(format_cache_limit_label(256), "256 MB");
        assert_eq!(format_cache_limit_label(512), "512 MB");
        assert_eq!(normalize_cache_limit_mb(999), 0);

        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn preferences_cycles_follow_consistent_multi_os_rules() {
        let mut p = AppPreferences::default();
        assert_eq!(p.cycle_theme(), ThemeMode::Dark);
        assert_eq!(p.cycle_theme(), ThemeMode::Light);
        assert_eq!(p.cycle_theme(), ThemeMode::HighContrast);
        assert_eq!(p.cycle_theme(), ThemeMode::System);

        assert_eq!(p.cycle_density(), UiDensity::Compact);
        assert_eq!(p.cycle_density(), UiDensity::Comfortable);

        assert_eq!(p.sleep_idle_minutes, 15);
        assert_eq!(p.cycle_sleep_idle_minutes(), 30);
        assert_eq!(p.cycle_sleep_idle_minutes(), 60);
        assert_eq!(p.cycle_sleep_idle_minutes(), 0);
        assert_eq!(p.cycle_sleep_idle_minutes(), 5);
        assert_eq!(p.download_threads, 4);
        assert_eq!(p.cycle_download_threads(), 8);
        assert_eq!(p.cycle_download_threads(), 1);
        assert_eq!(p.cycle_download_threads(), 4);

        assert_eq!(p.history_retention_days, 90);
        assert_eq!(p.cycle_history_retention_days(), 0);
        assert_eq!(p.cycle_history_retention_days(), 7);
        assert_eq!(p.cycle_history_retention_days(), 30);

        assert_eq!(p.set_sound_volume(150), 100);
        assert_eq!(p.set_sound_volume(0), 0);
        assert_eq!(p.effective_audio_state(), (0, true));
        p.set_sound_volume(40);
        assert_eq!(p.effective_audio_state(), (40, false));
        p.sound_muted = true;
        assert_eq!(p.effective_audio_state(), (40, true));

        assert_eq!(p.auto_lock_minutes, 0);
        assert_eq!(p.cycle_auto_lock_minutes(), 5);
        assert_eq!(p.cycle_auto_lock_minutes(), 15);
        assert_eq!(p.cycle_auto_lock_minutes(), 30);
        assert_eq!(p.cycle_auto_lock_minutes(), 60);
        assert_eq!(p.cycle_auto_lock_minutes(), 0);
    }

    #[test]
    fn parses_custom_sound_volume_input_with_bounds() {
        assert_eq!(parse_sound_volume_input("0"), Ok(0));
        assert_eq!(parse_sound_volume_input(" 42% "), Ok(42));
        assert_eq!(parse_sound_volume_input("100"), Ok(100));
        assert!(parse_sound_volume_input("").is_err());
        assert!(parse_sound_volume_input("-5").is_err());
        assert!(parse_sound_volume_input("101").is_err());
        assert!(parse_sound_volume_input("abc").is_err());
    }

    #[test]
    fn compute_dedup_memory_mb_avoids_double_counting_shared_browser_pids() {
        let mk = |id: &str, pid: Option<u32>, mb: Option<u64>| TabEntry {
            id: id.into(),
            window_label: "main".into(),
            profile_id: "p1".into(),
            profile_key: "Admin".into(),
            profile_color: "#b91c1c".into(),
            is_ephemeral: false,
            is_sleeping: false,
            is_pinned: false,
            is_playing_audio: false,
            browser_pid: pid,
            memory_mb: mb,
            zoom_factor: 1.0,
            crash_kind: None,
            last_active_at: 0,
            can_go_back: false,
            can_go_forward: false,
            is_loading: false,
            has_cert_warning: false,
            favicon_url: None,
            title: id.into(),
            url: "https://example.com".into(),
        };
        let tabs = vec![
            mk("t1", Some(100), Some(150)),
            mk("t2", Some(100), Some(150)),
            mk("t3", Some(200), Some(90)),
        ];
        assert_eq!(compute_dedup_memory_mb(&tabs), 240);
    }

    #[test]
    fn extracts_valid_cli_url_and_ignores_exe_path_or_flags() {
        let argv = vec![
            "C:\\RoleTab\\roletab.exe".to_string(),
            "--flag".to_string(),
            "https://app.example.com/login?role=admin".to_string(),
        ];
        assert_eq!(
            extract_cli_url(&argv),
            Some("https://app.example.com/login?role=admin".to_string())
        );

        let no_url = vec!["C:\\RoleTab\\roletab.exe".to_string(), "not-a-url".to_string()];
        assert_eq!(extract_cli_url(&no_url), None);

        let html_args = vec![
            "C:\\Program Files\\Browserin\\browserin.exe".to_string(),
            "--flag".to_string(),
            "C:\\Users\\QA\\Documents\\report test.html".to_string(),
        ];
        assert_eq!(
            extract_cli_launch_target(&html_args),
            Some("file:///C:/Users/QA/Documents/report%20test.html".to_string())
        );

        let blocked_args = vec![
            "browserin.exe".to_string(),
            "javascript:alert(1)".to_string(),
            "C:\\Users\\QA\\script.exe".to_string(),
            "C:\\Users\\QA\\run.ps1".to_string(),
        ];
        assert_eq!(extract_cli_launch_target(&blocked_args), None);

        let pdf_args = vec![
            "browserin.exe".to_string(),
            "C:\\Users\\QA\\Documents\\Dokumen Uji.pdf".to_string(),
        ];
        assert_eq!(
            extract_cli_launch_target(&pdf_args),
            Some("file:///C:/Users/QA/Documents/Dokumen%20Uji.pdf".to_string())
        );

        let vid_args = vec![
            "browserin.exe".to_string(),
            "C:\\Videos\\clip.mp4".to_string(),
        ];
        assert_eq!(
            extract_cli_launch_target(&vid_args),
            Some("file:///C:/Videos/clip.mp4".to_string())
        );

        // Backward compatibility for legacy preferences JSON without openDownloadedMediaInTab
        let legacy: AppPreferences = serde_json::from_str(
            r#"{"theme":"dark","language":"id"}"#,
        )
        .unwrap();
        assert!(legacy.open_downloaded_media_in_tab);
    }

    #[test]
    fn resolves_external_link_profile_across_targets() {
        let def = ("prof-default".to_string(), false);
        let active = ("prof-admin".to_string(), false);
        assert_eq!(
            resolve_external_link_profile(ExternalLinkTarget::DefaultProfile, def.clone(), Some(active.clone())),
            def
        );
        assert_eq!(
            resolve_external_link_profile(ExternalLinkTarget::ActiveProfile, def.clone(), Some(active.clone())),
            active
        );
        assert_eq!(
            resolve_external_link_profile(ExternalLinkTarget::ActiveProfile, def.clone(), None),
            def
        );
        assert_eq!(
            resolve_external_link_profile(ExternalLinkTarget::Ephemeral, def, Some(active)),
            ("ephemeral".to_string(), true)
        );
    }

    #[test]
    fn filters_dev_tools_and_gates_features_by_app_mode() {
        assert!(!feature_allowed_in_mode(AppMode::Casual, DevFeature::DeveloperToolbox));
        assert!(!feature_allowed_in_mode(AppMode::Casual, DevFeature::DualView));
        assert!(!feature_allowed_in_mode(AppMode::Casual, DevFeature::MobileSimulator));
        assert!(!feature_allowed_in_mode(AppMode::Casual, DevFeature::DevTools));
        assert!(feature_allowed_in_mode(AppMode::Developer, DevFeature::DeveloperToolbox));
        assert!(feature_allowed_in_mode(AppMode::Developer, DevFeature::DualView));
        assert!(feature_allowed_in_mode(AppMode::Developer, DevFeature::MobileSimulator));
        assert!(feature_allowed_in_mode(AppMode::Developer, DevFeature::DevTools));

        assert_eq!(filter_dev_tools("").len(), DEV_TOOL_CATALOG.len());
        let dv = filter_dev_tools("dual");
        assert_eq!(dv.len(), 1);
        assert_eq!(dv[0].id, DevToolId::DualView);
        let ms = filter_dev_tools("gps");
        assert_eq!(ms.len(), 1);
        assert_eq!(ms[0].id, DevToolId::MobileSimulator);
        let dt = filter_dev_tools("INSPEKTOR");
        assert_eq!(dt.len(), 1);
        assert_eq!(dt[0].id, DevToolId::DevTools);
        assert!(filter_dev_tools("tidak-ada-tool-ini").is_empty());
    }