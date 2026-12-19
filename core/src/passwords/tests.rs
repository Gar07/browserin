use super::*;

    #[test]
    fn normalizes_origins_and_rejects_non_web_schemes() {
        assert_eq!(
            normalize_password_origin("https://App.Example.com:8443/login?next=/dash#top"),
            Some("https://app.example.com:8443".into())
        );
        assert_eq!(
            normalize_password_origin("https://example.com:443/auth"),
            Some("https://example.com".into())
        );
        assert_eq!(normalize_password_origin("about:blank"), None);
        assert_eq!(normalize_password_origin("file:///C:/test.html"), None);

        assert_eq!(
            normalize_manual_password_origin("localhost:3000/login").unwrap(),
            "http://localhost:3000"
        );
        assert_eq!(
            normalize_manual_password_origin("portal.test.local").unwrap(),
            "https://portal.test.local"
        );
        assert!(normalize_manual_password_origin("   ").is_err());
        assert!(normalize_manual_password_origin("bad host").is_err());
    }

    #[test]
    fn login_capture_origin_must_match_top_frame() {
        // Same origin, even with path/query and default port noise: match.
        assert!(login_capture_matches_top_frame(
            "https://example.com",
            "https://example.com/login?next=/dash"
        ));
        assert!(login_capture_matches_top_frame(
            "https://example.com/login",
            "https://example.com:443/auth"
        ));
        // Different host / scheme: no match (page A must not pose as B).
        assert!(!login_capture_matches_top_frame(
            "https://evil.example",
            "https://bank.example/login"
        ));
        assert!(!login_capture_matches_top_frame(
            "http://example.com",
            "https://example.com/login"
        ));
        // Non-web top frame or malformed payload: no match.
        assert!(!login_capture_matches_top_frame(
            "https://example.com",
            "about:blank"
        ));
        assert!(!login_capture_matches_top_frame("", "https://example.com/login"));
        assert!(!login_capture_matches_top_frame(
            "file:///C:/evil.html",
            "https://example.com/login"
        ));
    }

    #[test]
    fn dpapi_roundtrip_and_tamper_rejection() {
        let plain = b"{\"secret\":\"s3cr3t-pass!\"}";
        let cipher = dpapi_protect(plain).unwrap();
        assert_ne!(cipher, plain);
        let restored = dpapi_unprotect(&cipher).unwrap();
        assert_eq!(restored, plain);
        assert!(dpapi_unprotect(b"not-valid-dpapi").is_err());
    }

    #[test]
    fn vault_isolates_profiles_encrypts_disk_and_manages_never_origins() {
        let base = std::env::temp_dir().join(format!("roletab_vault_{}", Uuid::new_v4().simple()));
        let mgr = PasswordVaultManager::new(base.clone());

        let saved = mgr
            .upsert_credential(
                "admin-id",
                "https://panel.internal/login",
                "admin@internal",
                "Passw0rd!1",
                100,
            )
            .unwrap();
        assert_eq!(saved.origin, "https://panel.internal");

        // Verify disk file uses BRV2 AEAD header and does NOT store plaintext password or username.
        let disk_bytes = std::fs::read(base.join("admin-id.vault")).unwrap();
        assert!(disk_bytes.starts_with(VAULT_V2_MAGIC));
        assert!(base.join("vault.key").exists());
        assert!(
            !disk_bytes.windows("Passw0rd!1".len()).any(|w| w == b"Passw0rd!1"),
            "password must never appear in plaintext on disk"
        );
        assert!(
            !disk_bytes.windows("admin@internal".len()).any(|w| w == b"admin@internal"),
            "username must never appear in plaintext on disk"
        );

        // Update existing credential keeps same ID/count and updates password.
        mgr.upsert_credential(
            "admin-id",
            "https://panel.internal/settings",
            "admin@internal",
            "Passw0rd!2",
            200,
        )
        .unwrap();
        assert_eq!(mgr.list_for_profile("admin-id").len(), 1);
        assert_eq!(mgr.list_for_origin("admin-id", "https://panel.internal")[0].password, "Passw0rd!2");

        // Isolation across profiles.
        assert!(mgr.list_for_profile("user-id").is_empty());

        // Never-save origin block & reset.
        mgr.mark_origin_never_save("admin-id", "https://bank.local/signin")
            .unwrap();
        assert!(mgr.is_origin_never_saved("admin-id", "https://bank.local/other"));
        assert_eq!(mgr.never_count("admin-id"), 1);
        mgr.clear_never_origins("admin-id").unwrap();
        assert!(!mgr.is_origin_never_saved("admin-id", "https://bank.local/other"));

        // Reload fresh manager from disk -> decrypts via DPAPI cleanly.
        let reloaded = PasswordVaultManager::new(base.clone());
        let rows = reloaded.list_for_profile("admin-id");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].password, "Passw0rd!2");

        // Delete entry & remove profile.
        reloaded.delete_entry("admin-id", &rows[0].id).unwrap();
        assert!(reloaded.list_for_profile("admin-id").is_empty());
        reloaded.remove_profile("admin-id");
        assert!(!base.join("admin-id.vault").exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn generates_portable_scripts_and_gates_save_prompts() {
        let js_win = build_login_capture_script("function(m){window.chrome.webview.postMessage(m);}");
        assert!(js_win.contains("roletab_login_capture"));
        assert!(js_win.contains("window.chrome.webview.postMessage"));

        let js_mac = build_login_capture_script("function(m){window.webkit.messageHandlers.roletab.postMessage(m);}");
        assert!(js_mac.contains("window.webkit.messageHandlers.roletab"));

        let fill = build_autofill_script("https://app.example.com", "user\"1", "p@ss");
        assert!(fill.contains("https://app.example.com"));
        assert!(fill.contains("\"user\\\"1\""));

        let base = std::env::temp_dir().join(format!("roletab_gate_{}", Uuid::new_v4().simple()));
        let mgr = PasswordVaultManager::new(base.clone());
        assert_eq!(
            should_prompt_password_save(&mgr, false, false, "p1", "https://a.test", "u", "p"),
            None
        );
        assert_eq!(
            should_prompt_password_save(&mgr, true, true, "p1", "https://a.test", "u", "p"),
            None
        );
        assert_eq!(
            should_prompt_password_save(&mgr, true, false, "p1", "https://a.test/login", "u", "p"),
            Some("https://a.test".into())
        );
        mgr.upsert_credential("p1", "https://a.test", "u", "p", 1).unwrap();
        assert_eq!(
            should_prompt_password_save(&mgr, true, false, "p1", "https://a.test/login", "u", "p"),
            None
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn aead_v2_rejects_tamper_and_upgrades_legacy_v1_dpapi_vault() {
        let key = VaultKeyGuard([7_u8; 32]);
        let plain = b"{\"entries\":[],\"neverOrigins\":[]}";
        let mut blob = encrypt_vault_v2(&key, plain).unwrap();
        assert!(blob.starts_with(VAULT_V2_MAGIC));
        assert_eq!(decrypt_vault_v2(&key, &blob).unwrap(), plain);

        // Flip 1 byte in ciphertext -> AEAD authentication must reject.
        let last = blob.len() - 1;
        blob[last] ^= 0x01;
        assert!(decrypt_vault_v2(&key, &blob).is_err());

        // Legacy v1 DPAPI vault file auto-upgrades to BRV2 on first load.
        let base = std::env::temp_dir().join(format!("roletab_v1_upg_{}", Uuid::new_v4().simple()));
        std::fs::create_dir_all(&base).unwrap();
        let legacy_vault = ProfilePasswordVault {
            entries: vec![SavedPasswordEntry {
                id: "e1".into(),
                origin: "https://legacy.test".into(),
                username: "qa".into(),
                password: "OldPassword!9".into(),
                created_at: 10,
                updated_at: 10,
            }],
            never_origins: vec!["https://skip.test".into()],
        };
        let legacy_cipher = dpapi_protect(&serde_json::to_vec(&legacy_vault).unwrap()).unwrap();
        let legacy_path = base.join("legacy-p.vault");
        std::fs::write(&legacy_path, &legacy_cipher).unwrap();

        let mgr = PasswordVaultManager::new(base.clone());
        let rows = mgr.list_for_profile("legacy-p");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].password, "OldPassword!9");
        assert!(mgr.is_origin_never_saved("legacy-p", "https://skip.test"));
        assert!(std::fs::read(&legacy_path).unwrap().starts_with(VAULT_V2_MAGIC));

        // Cache eviction clears memory and still reloads cleanly from disk.
        mgr.clear_memory_cache();
        assert_eq!(mgr.list_for_profile("legacy-p")[0].password, "OldPassword!9");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn public_vault_label_never_exposes_crypto_algorithms() {
        let mgr = PasswordVaultManager::new(std::env::temp_dir().join("noop_label_check"));
        let label = mgr.vault_format_label().to_ascii_lowercase();
        for forbidden in ["chacha", "poly1305", "aead", "dpapi", "argon2", "brv", "v2"] {
            assert!(
                !label.contains(forbidden),
                "public label `{label}` must not disclose `{forbidden}`"
            );
        }
    }
    #[test]
    fn corrupt_vault_is_quarantined_and_blocks_writes_until_reset() {
        let base = std::env::temp_dir().join(format!(
            "roletab_vault_corrupt_{}",
            Uuid::new_v4().simple()
        ));
        let mgr = PasswordVaultManager::new(base.clone());
        mgr.upsert_credential(
            "pid1",
            "https://example.com/login",
            "user@x",
            "secret123",
            100,
        )
        .unwrap();
        let vault_path = base.join("pid1.vault");
        assert!(vault_path.exists());
        std::fs::write(&vault_path, b"garbage-not-a-vault").unwrap();

        // Fresh manager: corrupt file must quarantine + sticky error.
        let mgr2 = PasswordVaultManager::new(base.clone());
        assert!(mgr2.list_for_profile("pid1").is_empty());
        assert!(mgr2.vault_load_error("pid1").is_some());
        assert!(!vault_path.exists(), "corrupt vault must be moved aside");
        let quarantined = std::fs::read_dir(&base)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt-"));
        assert!(quarantined);

        // Mutations blocked (no empty-vault overwrite) until reset.
        assert!(mgr2
            .upsert_credential(
                "pid1",
                "https://example.com/login",
                "user@x",
                "secret123",
                200,
            )
            .is_err());
        mgr2.reset_vault("pid1").unwrap();
        assert!(mgr2.vault_load_error("pid1").is_none());
        mgr2.upsert_credential(
            "pid1",
            "https://example.com/login",
            "user@x",
            "secret123",
            300,
        )
        .unwrap();
        assert_eq!(mgr2.list_for_profile("pid1").len(), 1);

        let _ = std::fs::remove_dir_all(base);
    }
