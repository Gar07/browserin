use super::*;

    #[test]
    fn manages_crud_folders_search_and_persistence() {
        let base = std::env::temp_dir().join(format!("roletab_bm_{}", Uuid::new_v4().simple()));
        let path = base.join("bookmarks.json");
        {
            let mgr = BookmarkManager::new(path.clone());
            let b1 = mgr
                .upsert_bookmark(
                    None,
                    "Staging Admin",
                    "https://admin.example.local/login",
                    "Kerja QA",
                    Some("prof_admin".into()),
                    true,
                    None,
                    100,
                )
                .unwrap();
            let _b2 = mgr
                .upsert_bookmark(
                    None,
                    "Rust Docs",
                    "https://doc.rust-lang.org/std/",
                    "",
                    None,
                    false,
                    None,
                    110,
                )
                .unwrap();

            assert!(mgr.is_bookmarked("https://admin.example.local/login"));
            // `profile_only = true` stays hidden from tab `Semua` (`None`), shown only on its profile (`Some("prof_admin")`)
            assert_eq!(mgr.list(None, "").len(), 1);
            assert_eq!(mgr.list(Some("prof_admin"), "").len(), 1);
            assert_eq!(mgr.list(Some("prof_user"), "").len(), 0);
            assert_eq!(mgr.list(None, "rust").len(), 1);
            assert_eq!(mgr.folders(), vec!["Umum".to_string(), "Kerja QA".to_string()]);

            // Omnibox suggestions isolate `profile_only` bookmarks
            assert_eq!(mgr.search_suggestions(Some("prof_admin"), false, "staging", 5).len(), 1);
            assert_eq!(mgr.search_suggestions(Some("prof_user"), false, "staging", 5).len(), 0);
            assert_eq!(mgr.search_suggestions(None, true, "staging", 5).len(), 0);

            // Reject dangerous schemes
            assert!(mgr
                .upsert_bookmark(None, "XSS", "javascript:alert(1)", "Umum", None, false, None, 120)
                .is_err());

            // Update existing bookmark in place (turning off profile_only makes it visible in `Semua`)
            let updated = mgr
                .upsert_bookmark(
                    Some(&b1.id),
                    "Staging Admin v2",
                    "https://admin.example.local/dashboard",
                    "Kerja QA",
                    None,
                    false,
                    None,
                    130,
                )
                .unwrap();
            assert_eq!(updated.id, b1.id);
            assert_eq!(mgr.list(None, "").len(), 2);
        }

        // Reload from disk and verify delete + profile cleanup
        let reloaded = BookmarkManager::new(path);
        assert_eq!(reloaded.list(None, "").len(), 2);
        let hits = reloaded.search_suggestions(None, false, "staging", 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Staging Admin v2");
        assert!(reloaded.remove_bookmark(&hits[0].id).unwrap());
        assert_eq!(reloaded.list(None, "").len(), 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn resolves_bookmark_target_profile_safely() {
        let profiles = vec!["p_admin".to_string(), "p_user".to_string()];

        // Bound to Admin while currently in User -> opens/switches to Admin
        assert_eq!(
            resolve_bookmark_open_profile(Some("p_admin"), &profiles, Some("p_user"), false),
            (Some("p_admin".to_string()), true)
        );
        // Bound to Admin while already in Admin -> navigates active tab
        assert_eq!(
            resolve_bookmark_open_profile(Some("p_admin"), &profiles, Some("p_admin"), false),
            (None, false)
        );
        // Ephemeral tab ignores active match and opens bound profile cleanly
        assert_eq!(
            resolve_bookmark_open_profile(Some("p_admin"), &profiles, Some("p_admin"), true),
            (Some("p_admin".to_string()), true)
        );
        // Deleted profile falls back safely to active tab
        assert_eq!(
            resolve_bookmark_open_profile(Some("deleted_prof"), &profiles, Some("p_user"), false),
            (None, false)
        );
        // Unbound follows active tab
        assert_eq!(
            resolve_bookmark_open_profile(None, &profiles, Some("p_user"), false),
            (None, false)
        );
    }

    #[test]
    fn imports_and_exports_netscape_html_roundtrip_and_rejects_javascript() {
        let base = std::env::temp_dir().join(format!("roletab_bm_html_{}", Uuid::new_v4().simple()));
        let mgr = BookmarkManager::new(base.join("bookmarks.json"));

        let sample_html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<DL><p>
    <DT><H3>Referensi &amp; Tools</H3>
    <DL><p>
        <DT><A HREF="https://github.com/insansimple/browserin">Repo &amp; Release</A>
        <DT><A HREF="javascript:alert(1)">Bad Script</A>
    </DL><p>
    <DT><A HREF="https://example.org/">Top Link</A>
</DL><p>"#;

        let count = mgr.import_html(sample_html, 200).unwrap();
        assert_eq!(count, 2);
        let list = mgr.list(None, "");
        assert!(list.iter().any(|b| b.folder == "Referensi & Tools" && b.title == "Repo & Release"));
        assert!(list.iter().any(|b| b.folder == "Umum" && b.url == "https://example.org/"));

        let exported = mgr.export_html();
        let mgr2 = BookmarkManager::new(base.join("bookmarks2.json"));
        let count2 = mgr2.import_html(&exported, 300).unwrap();
        assert_eq!(count2, 2);
        assert_eq!(mgr2.list(None, "").len(), 2);

        let _ = std::fs::remove_dir_all(&base);
    }
}