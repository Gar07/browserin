use super::*;

    use uuid::Uuid;

    fn test_context() -> (PathBuf, CoreContext) {
        let base = std::env::temp_dir().join(format!("roletab_ffi_{}", Uuid::new_v4().simple()));
        let ctx = CoreContext::new(
            base.join("profiles"),
            base.join("ephemeral"),
            base.join("downloads"),
            base.join("preferences.json"),
            base.join("profiles.json"),
            base.join("profile_names.json"),
        );
        (base, ctx)
    }

    #[test]
    fn dispatches_profile_history_omnibox_and_cleanup_cleanly() {
        let (base, ctx) = test_context();

        let p1 = dispatch_on_context(&ctx, "profile_create", json!({ "name": "Admin" })).unwrap();
        let pid1 = p1["id"].as_str().unwrap().to_string();
        let p2 = dispatch_on_context(&ctx, "profile_create", json!({ "name": "User" })).unwrap();
        let pid2 = p2["id"].as_str().unwrap().to_string();

        dispatch_on_context(
            &ctx,
            "history_record_visit",
            json!({ "profileId": pid1, "isEphemeral": false, "url": "https://admin.internal/panel", "title": "Admin Panel" }),
        )
        .unwrap();
        dispatch_on_context(
            &ctx,
            "history_record_visit",
            json!({ "profileId": "eph", "isEphemeral": true, "url": "https://secret.test/", "title": "Secret" }),
        )
        .unwrap();

        let sug1 = dispatch_on_context(
            &ctx,
            "omnibox_suggest",
            json!({ "profileId": pid1, "isEphemeral": false, "query": "admin", "limit": 7 }),
        )
        .unwrap();
        assert_eq!(sug1["items"].as_array().unwrap().len(), 2);

        let sug2 = dispatch_on_context(
            &ctx,
            "omnibox_suggest",
            json!({ "profileId": pid2, "isEphemeral": false, "query": "admin", "limit": 7 }),
        )
        .unwrap();
        // User profile only sees search row ("admin"), never Admin's history
        assert_eq!(sug2["items"].as_array().unwrap().len(), 1);
        assert_eq!(sug2["items"][0]["kind"], "search");

        let kw = dispatch_on_context(
            &ctx,
            "normalize_address",
            json!({ "raw": "harga laptop" }),
        )
        .unwrap();
        assert_eq!(kw["url"], "https://www.google.com/search?q=harga+laptop");

        dispatch_on_context(&ctx, "profile_delete_disk", json!({ "profileId": pid1 })).unwrap();
        assert!(dispatch_on_context(
            &ctx,
            "history_list",
            json!({ "profileId": pid1, "query": "", "offset": 0, "limit": 20 }),
        )
        .unwrap()["entries"]
            .as_array()
            .unwrap()
            .is_empty());

        assert!(dispatch_json(r#"{"op":"validate_webview2","payload":{"version":"131.0.2903.0"}}"#).is_ok());

        // Verify per-profile DNS & Password Vault FFI roundtrip + delete cleanup
        let dns = dispatch_on_context(
            &ctx,
            "profile_set_dns",
            json!({ "profileId": pid2, "dnsMode": "cloudflare" }),
        )
        .unwrap();
        assert_eq!(dns["resolvedTemplate"], "https://cloudflare-dns.com/dns-query");

        let prompt_before = dispatch_on_context(
            &ctx,
            "password_should_prompt",
            json!({ "profileId": pid2, "isEphemeral": false, "origin": "https://portal.test/login", "username": "qa", "password": "secret" }),
        )
        .unwrap();
        assert_eq!(prompt_before["shouldPrompt"], true);

        let saved = dispatch_on_context(
            &ctx,
            "password_upsert",
            json!({ "profileId": pid2, "origin": "https://portal.test/login", "username": "qa", "password": "secret" }),
        )
        .unwrap();
        let entry_id = saved["id"].as_str().unwrap().to_string();
        let list = dispatch_on_context(
            &ctx,
            "password_list",
            json!({ "profileId": pid2 }),
        )
        .unwrap();
        assert_eq!(list["entries"].as_array().unwrap().len(), 1);
        assert_eq!(list["entries"][0]["id"], entry_id);

        dispatch_on_context(&ctx, "profile_delete_disk", json!({ "profileId": pid2 })).unwrap();
        let list_after_del = dispatch_on_context(
            &ctx,
            "password_list",
            json!({ "profileId": pid2 }),
        )
        .unwrap();
        assert!(list_after_del["entries"].as_array().unwrap().is_empty());

        let cap = dispatch_json(r#"{"op":"password_capture_script","payload":{"postMessageJs":"fn"}}"#).unwrap();
        assert!(cap["script"].as_str().unwrap().contains("roletab_login_capture"));

        let ddir = dispatch_on_context(
            &ctx,
            "downloads_target_dir",
            json!({ "profileName": "QA:Adm" }),
        )
        .unwrap();
        assert!(!ddir["dir"].as_str().unwrap().is_empty());
        assert!(dispatch_on_context(&ctx, "downloads_list", json!({})).is_ok());

        let t_list = dispatch_on_context(&ctx, "torrent_list", json!({})).unwrap();
        assert!(t_list["torrents"].as_array().unwrap().is_empty());
        assert!(dispatch_on_context(
            &ctx,
            "torrent_add_magnet",
            json!({ "uri": "https://not-a-magnet.test/file.iso" })
        )
        .is_err());

        // Universal sound volume & mute persistence
        let snd = dispatch_on_context(
            &ctx,
            "sound_set_volume",
            json!({ "volume": 35, "muted": true }),
        )
        .unwrap();
        assert_eq!(snd["volume"], 35);
        assert_eq!(snd["muted"], true);
        assert_eq!(snd["effectiveMuted"], true);

        // Default vault encryption works before browser lock is enabled, and lock gates vault access
        let p3 = dispatch_on_context(&ctx, "profile_create", json!({ "name": "Ops" })).unwrap();
        let pid3 = p3["id"].as_str().unwrap().to_string();
        dispatch_on_context(
            &ctx,
            "password_upsert",
            json!({ "profileId": pid3, "origin": "https://ops.test", "username": "op", "password": "secret-ops" }),
        )
        .unwrap();
        dispatch_on_context(
            &ctx,
            "lock_setup",
            json!({ "password": "MasterLock123!", "confirmPassword": "MasterLock123!" }),
        )
        .unwrap();
        dispatch_on_context(&ctx, "lock_now", json!({})).unwrap();
        assert!(dispatch_on_context(&ctx, "password_list", json!({ "profileId": pid3 })).is_err());
        assert_eq!(
            dispatch_on_context(&ctx, "password_should_prompt", json!({ "profileId": pid3, "isEphemeral": false, "origin": "https://x.test", "username": "u", "password": "p" }))
                .unwrap()["shouldPrompt"],
            false
        );
        dispatch_on_context(&ctx, "lock_unlock", json!({ "password": "MasterLock123!" })).unwrap();
        let ops_pw = dispatch_on_context(&ctx, "password_list", json!({ "profileId": pid3 })).unwrap();
        assert_eq!(ops_pw["entries"].as_array().unwrap().len(), 1);
        dispatch_on_context(&ctx, "lock_disable", json!({ "oldPassword": "MasterLock123!" })).unwrap();
        // Disabling browser lock never deletes default-encrypted saved passwords
        let ops_after = dispatch_on_context(&ctx, "password_list", json!({ "profileId": pid3 })).unwrap();
        assert_eq!(ops_after["entries"].as_array().unwrap().len(), 1);

        // AppMode gating + Developer Toolbox catalog via FFI
        let m0 = dispatch_on_context(&ctx, "app_get_mode", json!({})).unwrap();
        assert_eq!(m0["mode"], "casual");
        let list_cas = dispatch_on_context(&ctx, "dev_tools_list", json!({})).unwrap();
        assert_eq!(list_cas["allowed"], false);
        let m1 = dispatch_on_context(&ctx, "app_set_mode", json!({ "mode": "developer" })).unwrap();
        assert_eq!(m1["mode"], "developer");
        let list_dev = dispatch_on_context(&ctx, "dev_tools_list", json!({ "query": "dual" })).unwrap();
        assert_eq!(list_dev["allowed"], true);
        assert_eq!(list_dev["tools"].as_array().unwrap().len(), 1);
        assert!(dispatch_on_context(&ctx, "app_set_mode", json!({ "mode": "invalid" })).is_err());
        let m2 = dispatch_on_context(&ctx, "app_set_mode", json!({ "mode": "casual" })).unwrap();
        assert_eq!(m2["mode"], "casual");

        // Ad Blocker FFI checks, whitelist toggle, and stats
        let ab_chk = dispatch_on_context(
            &ctx,
            "adblock_check_url",
            json!({
                "tabId": "t_ab",
                "requestUrl": "https://doubleclick.net/ads.js",
                "sourceUrl": "https://news.example.com/",
                "resourceType": "script"
            }),
        )
        .unwrap();
        assert_eq!(ab_chk["blocked"], true);
        let ab_st = dispatch_on_context(
            &ctx,
            "adblock_get_tab_stats",
            json!({ "tabId": "t_ab", "url": "https://news.example.com/" }),
        )
        .unwrap();
        assert_eq!(ab_st["blockedCount"], 1);
        let wl = dispatch_on_context(
            &ctx,
            "adblock_toggle_whitelist",
            json!({ "url": "https://news.example.com/article" }),
        )
        .unwrap();
        assert_eq!(wl["whitelisted"], true);
        let ab_after_wl = dispatch_on_context(
            &ctx,
            "adblock_check_url",
            json!({
                "tabId": "t_ab",
                "requestUrl": "https://doubleclick.net/ads.js",
                "sourceUrl": "https://news.example.com/",
                "resourceType": "script"
            }),
        )
        .unwrap();
        assert_eq!(ab_after_wl["blocked"], false);
        dispatch_on_context(&ctx, "adblock_set_enabled", json!({ "enabled": false, "cosmeticEnabled": false })).unwrap();
        let ab_list = dispatch_on_context(&ctx, "adblock_list_whitelist", json!({})).unwrap();
        assert_eq!(ab_list["enabled"], false);
        assert_eq!(ab_list["cosmeticEnabled"], false);

        let _ = std::fs::remove_dir_all(base);
    }