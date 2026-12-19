use super::*;

    #[test]
    fn bundled_filter_snapshot_hash_matches_pinned_sha256() {
        let info = bundled_filter_info();
        assert!(info.hash_matches, "actual={} expected={}", info.actual_sha256, info.expected_sha256);
        assert_eq!(info.rule_count, bundled_filter_rule_count());
        assert!(info.rule_count >= 200, "snapshot shrank unexpectedly: {}", info.rule_count);
        assert!(!info.source.is_empty());
    }

    #[test]
    fn parses_bundled_filters_blocks_ads_and_respects_exceptions() {
        let mgr = AdblockManager::new(None);
        let prefs = AdblockPreferences::default();

        // Standard ad/tracker requests blocked
        let r1 = mgr.should_block_request(
            &prefs,
            "t1",
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://news.example.com/article",
            "script",
        );
        assert!(r1.blocked);

        let r2 = mgr.should_block_request(
            &prefs,
            "t1",
            "https://doubleclick.net/pixel.gif",
            "https://news.example.com/article",
            "image",
        );
        assert!(r2.blocked);

        // Normal application scripts allowed
        let ok = mgr.should_block_request(
            &prefs,
            "t1",
            "https://cdn.example.com/app.bundle.js",
            "https://news.example.com/article",
            "script",
        );
        assert!(!ok.blocked);

        // Exception rules (@@||accounts.google.com^) and top-level document never blocked
        let exc = mgr.should_block_request(
            &prefs,
            "t1",
            "https://accounts.google.com/gsi/client",
            "https://app.example.com/",
            "script",
        );
        assert!(!exc.blocked);

        let top_doc = mgr.should_block_request(
            &prefs,
            "t1",
            "https://doubleclick.net/",
            "https://doubleclick.net/",
            "document",
        );
        assert!(!top_doc.blocked);

        let stats = mgr.tab_stats("t1", "https://news.example.com/article", &prefs);
        assert_eq!(stats.blocked_count, 2);
        assert_eq!(mgr.session_blocked_total(), 2);

        // Reset on top-level navigation
        mgr.set_tab_context("t1", "https://docs.example.org/", &prefs);
        let after_nav = mgr.tab_stats("t1", "https://docs.example.org/", &prefs);
        assert_eq!(after_nav.blocked_count, 0);
        assert_eq!(after_nav.host, "docs.example.org");
    }

    #[test]
    fn bypasses_localhost_whitelist_and_disabled_state() {
        let mgr = AdblockManager::new(None);
        let mut prefs = AdblockPreferences::default();

        // Local dev hosts bypass even for ad domains
        for local_src in [
            "http://localhost:3000/",
            "http://127.0.0.1:8080/dashboard",
            "http://[::1]:5173/",
        ] {
            let res = mgr.should_block_request(
                &prefs,
                "t_local",
                "https://www.google-analytics.com/analytics.js",
                local_src,
                "script",
            );
            assert!(!res.blocked, "expected bypass for {local_src}");
        }

        // Domain & subdomain whitelist bypass
        assert_eq!(add_whitelist(&mut prefs.whitelist, "HTTPS://Staging.Company.COM:8443/login").unwrap(), "staging.company.com");
        assert!(is_whitelisted("api.staging.company.com", &prefs.whitelist));
        assert!(!is_whitelisted("othercompany.com", &prefs.whitelist));

        let wl_res = mgr.should_block_request(
            &prefs,
            "t_wl",
            "https://doubleclick.net/ad.js",
            "https://api.staging.company.com/page",
            "script",
        );
        assert!(!wl_res.blocked);
        assert!(mgr.cosmetic_css_for_url(&prefs, "https://api.staging.company.com/page").is_none());

        // Non-whitelisted site receives cosmetic CSS
        let css = mgr.cosmetic_css_for_url(&prefs, "https://news.example.com/").unwrap();
        assert!(css.contains(".adsbygoogle"));
        assert!(css.contains("display: none !important"));
        let script = AdblockManager::build_cosmetic_inject_script(&css);
        assert!(script.contains("data-browserin-adblock"));

        // Toggling cosmetic_enabled=false disables cosmetic CSS
        prefs.cosmetic_enabled = false;
        assert!(mgr.cosmetic_css_for_url(&prefs, "https://news.example.com/").is_none());

        // Global disabled bypasses network blocking too
        prefs.enabled = false;
        let off_res = mgr.should_block_request(
            &prefs,
            "t_off",
            "https://doubleclick.net/ad.js",
            "https://news.example.com/",
            "script",
        );
        assert!(!off_res.blocked);
    }

    #[test]
    fn saves_and_reloads_serialized_engine_cache() {
        let dir = std::env::temp_dir().join(format!("browserin_adblock_{}", uuid::Uuid::new_v4().simple()));
        let cache = dir.join("adblock.dat");
        {
            let m1 = AdblockManager::new(Some(cache.clone()));
            let prefs = AdblockPreferences::default();
            assert!(
                m1.should_block_request(
                    &prefs,
                    "t1",
                    "https://doubleclick.net/ad.js",
                    "https://example.com/",
                    "script"
                )
                .blocked
            );
        }
        assert!(cache.exists());
        let m2 = AdblockManager::new(Some(cache));
        let prefs = AdblockPreferences::default();
        assert!(
            m2.should_block_request(
                &prefs,
                "t2",
                "https://doubleclick.net/ad.js",
                "https://example.com/",
                "script"
            )
            .blocked
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn blocks_ad_popups_bursts_and_non_auth_mini_windows_while_allowing_auth_and_links() {
        let mgr = AdblockManager::new(None);
        let prefs = AdblockPreferences::default();

        // 1. Non-user-initiated script popup blocked
        assert!(
            mgr.should_block_popup(
                &prefs,
                "t1",
                "https://docs.example.com/guide",
                "https://blog.example.com/",
                false,
                false,
                10_000,
            )
            .blocked
        );

        // 2. Known popunder / ad network popup blocked even if user clicked
        assert!(
            mgr.should_block_popup(
                &prefs,
                "t1",
                "https://popads.net/pop?zone=1",
                "https://movie.example.com/",
                true,
                true,
                11_000,
            )
            .blocked
        );

        // 3. Cross-origin sized mini-window for non-auth ad site blocked
        assert!(
            mgr.should_block_popup(
                &prefs,
                "t1",
                "https://random-ad-site.xyz/landing",
                "https://movie.example.com/",
                true,
                true,
                12_000,
            )
            .blocked
        );

        // 4. OAuth mini-window popup allowed cleanly
        assert!(
            !mgr.should_block_popup(
                &prefs,
                "t1",
                "https://accounts.google.com/o/oauth2/v2/auth?client_id=123",
                "https://app.example.com/",
                true,
                true,
                15_000,
            )
            .blocked
        );

        // 5. Cross-origin tab handling by AdblockLevel:
        //    - Aggressive (default): block cross-origin non-auth new tabs unless user clicked a real <a> link.
        let std_prefs = AdblockPreferences {
            level: AdblockLevel::Standard,
            ..prefs.clone()
        };
        assert!(
            !mgr.should_block_popup(
                &std_prefs,
                "t1",
                "https://docs.external-site.org/rust",
                "https://blog.example.com/",
                true,
                false,
                20_000,
            )
            .blocked
        );

        // Aggressive blocks unsolicited cross-origin popup (and keeps it in recent_blocked_popups)
        assert!(
            mgr.should_block_popup(
                &prefs,
                "t1",
                "https://random-rotator-ads.xyz/offer",
                "https://blog.example.com/",
                true,
                false,
                25_000,
            )
            .blocked
        );
        assert!(mgr
            .recent_blocked_popups("t1")
            .iter()
            .any(|u| u == "https://random-rotator-ads.xyz/offer"));

        // Aggressive allows cross-origin tab when preceded by an authentic visible <a href> click intent
        mgr.record_link_intent("t1", "https://docs.external-site.org/rust", 30_000);
        assert!(
            !mgr.should_block_popup(
                &prefs,
                "t1",
                "https://docs.external-site.org/rust",
                "https://blog.example.com/",
                true,
                false,
                30_100,
            )
            .blocked
        );

        // 6. Burst popup within < 1500ms of previous allowed popup blocked
        assert!(
            mgr.should_block_popup(
                &prefs,
                "t1",
                "https://another-site.org/",
                "https://blog.example.com/",
                true,
                false,
                30_400,
            )
            .blocked
        );

        // 7. Early shield script contains window.open & HTMLAnchorElement guards
        let shield = AdblockManager::build_popup_shield_script(&prefs);
        assert!(shield.contains("roletab_adblock_popup_blocked"));
        assert!(shield.contains("HTMLAnchorElement.prototype.click"));
    }