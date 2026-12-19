    use super::{
        clamp_drawer_scroll, compute_monitor_tab_rects, compute_subtab_rects, filter_downloads,
        push_clipped_hit, DrawerAction,
    };
    use crate::d2d::LogicalRect;

    #[test]
    fn computes_download_filter_subtab_rects_without_overlap_or_overflow() {
        for width in [260.0_f32, 390.0_f32] {
            let rects = compute_subtab_rects(0.0, width, 94.0, 36.0, [1.0, 1.0, 1.0]);
            for i in 0..2 {
                assert!((rects[i].x + rects[i].w - rects[i + 1].x).abs() < 0.01);
            }
            assert!((rects[2].x + rects[2].w - width).abs() < 0.01);
        }
    }

    #[test]
    fn computes_monitor_subtab_rects_without_overlap_or_overflow() {
        for width in [260.0_f32, 390.0_f32] {
            let rects = compute_monitor_tab_rects(0.0, width, 44.0, 36.0);
            for i in 0..3 {
                assert!((rects[i].x + rects[i].w - rects[i + 1].x).abs() < 0.01, "gap/overlap at {i} for w={width}");
            }
            assert!((rects[3].x + rects[3].w - width).abs() < 0.01, "overflow for w={width}");
        }
    }

    #[test]
    fn clamps_drawer_scroll_within_content_bounds() {
        assert_eq!(clamp_drawer_scroll(200.0, 180.0, 400.0), 0.0);
        assert_eq!(clamp_drawer_scroll(-50.0, 800.0, 400.0), 0.0);
        assert_eq!(clamp_drawer_scroll(250.0, 800.0, 400.0), 250.0);
        assert_eq!(clamp_drawer_scroll(9999.0, 800.0, 400.0), 400.0);
    }

    #[test]
    fn filters_downloads_by_tab_and_search_query() {
        use roletab_core::state::{DownloadEngineKind, DownloadEntry, DownloadStatus};

        let mk = |id: &str, name: &str, url: &str, prof: &str, status: DownloadStatus| DownloadEntry {
            id: id.into(),
            tab_id: "t1".into(),
            profile_id: "p1".into(),
            profile_name: prof.into(),
            profile_color: "#2563eb".into(),
            is_ephemeral: false,
            url: url.into(),
            file_name: name.into(),
            path: format!("C:\\Downloads\\{name}"),
            status,
            received_bytes: 50,
            total_bytes: Some(100),
            speed_bps: 0,
            segments: 4,
            active_threads: 0,
            engine: DownloadEngineKind::Segmented,
            supports_range: true,
            error: None,
            started_at: 1,
            finished_at: None,
        };
        let list = vec![
            mk("1", "Invoice_2026.pdf", "https://billing.local/inv", "Admin", DownloadStatus::Completed),
            mk("2", "bundle.zip", "https://cdn.example.com/app", "Staff", DownloadStatus::InProgress),
        ];

        assert_eq!(filter_downloads(&list, super::DownloadFilter::All, "invoice").len(), 1);
        assert_eq!(filter_downloads(&list, super::DownloadFilter::All, "cdn.example").len(), 1);
        assert_eq!(filter_downloads(&list, super::DownloadFilter::All, "staff").len(), 1);
        assert_eq!(filter_downloads(&list, super::DownloadFilter::Completed, "bundle").len(), 0);
        assert_eq!(filter_downloads(&list, super::DownloadFilter::Active, "").len(), 1);
    }

    #[test]
    fn filters_unified_downloads_and_torrents_cleanly() {
        use roletab_core::state::{DownloadEngineKind, DownloadEntry, DownloadStatus};
        use roletab_core::torrent::{TorrentState, TorrentTaskEntry};

        let http = DownloadEntry {
            id: "d1".into(),
            tab_id: "t1".into(),
            profile_id: "p1".into(),
            profile_name: "Admin".into(),
            profile_color: "#2563eb".into(),
            is_ephemeral: false,
            url: "https://example.com/a.zip".into(),
            file_name: "a.zip".into(),
            path: "C:\\Downloads\\a.zip".into(),
            status: DownloadStatus::Completed,
            received_bytes: 100,
            total_bytes: Some(100),
            speed_bps: 0,
            segments: 4,
            active_threads: 0,
            engine: DownloadEngineKind::Segmented,
            supports_range: true,
            error: None,
            started_at: 10,
            finished_at: Some(12),
        };
        let tor = TorrentTaskEntry {
            id: "tor-1".into(),
            info_hash: "deadbeef".into(),
            name: "ubuntu-24.04.iso".into(),
            profile_id: "p1".into(),
            profile_name: "Admin".into(),
            profile_color: "#b91c1c".into(),
            is_ephemeral: false,
            source_uri: "magnet:?xt=urn:btih:deadbeef".into(),
            save_dir: "C:\\Downloads".into(),
            total_bytes: 1000,
            downloaded_bytes: 400,
            uploaded_bytes: 0,
            download_bps: 2048,
            upload_bps: 0,
            peers: 4,
            seeds: 2,
            state: TorrentState::Downloading,
            error: None,
            added_at_secs: 20,
            meta_file_name: None,
        };
        let dls = vec![http];
        let tors = vec![tor];
        assert_eq!(super::filter_unified_downloads(&dls, &tors, super::DownloadFilter::All, "").len(), 2);
        assert_eq!(super::filter_unified_downloads(&dls, &tors, super::DownloadFilter::Active, "").len(), 1);
        assert_eq!(super::filter_unified_downloads(&dls, &tors, super::DownloadFilter::Completed, "").len(), 1);
        assert_eq!(super::filter_unified_downloads(&dls, &tors, super::DownloadFilter::All, "torrent").len(), 1);
    }

    #[test]
    fn push_clipped_hit_ignores_and_clips_out_of_bounds_rects() {
        let mut hits = Vec::new();
        push_clipped_hit(
            &mut hits,
            LogicalRect::new(10.0, 10.0, 50.0, 20.0),
            DrawerAction::Close,
            44.0,
            400.0,
        );
        assert!(hits.is_empty());

        push_clipped_hit(
            &mut hits,
            LogicalRect::new(10.0, 36.0, 50.0, 24.0),
            DrawerAction::Close,
            44.0,
            400.0,
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].rect.y, 44.0);
        assert_eq!(hits[0].rect.h, 16.0);
    }

    #[test]
    fn push_clipped_tooltip_clips_and_compact_folder_formats_cleanly() {
        let mut tips = Vec::new();
        super::push_clipped_tooltip(
            &mut tips,
            LogicalRect::new(12.0, 20.0, 140.0, 24.0),
            "out",
            "hidden".into(),
            50.0,
            400.0,
        );
        assert!(tips.is_empty());

        super::push_clipped_tooltip(
            &mut tips,
            LogicalRect::new(12.0, 40.0, 140.0, 24.0),
            "set_theme",
            "Tema".into(),
            50.0,
            400.0,
        );
        assert_eq!(tips.len(), 1);
        assert_eq!(tips[0].rect.y, 50.0);
        assert_eq!(tips[0].rect.h, 14.0);

        assert_eq!(super::compact_folder_label("C:\\Users\\QA\\Downloads"), "Downloads");
        assert_eq!(super::compact_folder_label("  "), "Bawaan OS");
    }

    #[test]
    fn computes_toolbox_full_and_split_vertical_geometry_within_bounds() {
        let full = super::compute_toolbox_split_geometry(0.0, 390.0, 94.0, 720.0, false);
        assert_eq!(full.split_y, None);
        assert!(full.bot_clip.is_none());
        assert_eq!(full.top_clip.y, 94.0);
        assert_eq!(full.top_clip.h, 626.0);

        let split = super::compute_toolbox_split_geometry(0.0, 390.0, 94.0, 720.0, true);
        let sy = split.split_y.expect("split divider expected");
        let hdr = split.bot_header.expect("bottom header expected");
        let tabs = split.bot_tab_strip.expect("bottom tab strip expected");
        let bot = split.bot_clip.expect("bottom content expected");
        assert!((split.top_clip.y + split.top_clip.h - sy).abs() < 0.01);
        assert!(sy < hdr.y && hdr.y + hdr.h <= tabs.y + 0.01);
        assert!((tabs.y + tabs.h - bot.y).abs() < 0.01);
        assert!((bot.y + bot.h - 720.0).abs() < 0.01);

        let tiles = super::compute_toolbox_grid_rects(12.0, 362.0, 106.0, 2);
        assert_eq!(tiles.len(), 2);
        assert!(tiles[0].x + tiles[0].w <= tiles[1].x);
        assert!(tiles[1].x + tiles[1].w <= 390.0);

        let dyn_tabs = super::compute_subtab_rects_dyn(tabs.x, tabs.w, tabs.y, tabs.h, 3);
        assert_eq!(dyn_tabs.len(), 3);
        assert!((dyn_tabs[0].x + dyn_tabs[0].w - dyn_tabs[1].x).abs() < 0.01);
        assert!((dyn_tabs[1].x + dyn_tabs[1].w - dyn_tabs[2].x).abs() < 0.01);
        assert!((dyn_tabs[2].x + dyn_tabs[2].w - 390.0).abs() < 0.01);

        assert_eq!(clamp_drawer_scroll(120.0, 240.0, 180.0), 60.0);
    }

    #[test]
    fn filters_profiles_by_name_url_and_network_metadata() {
        use roletab_core::profile::{DnsMode, ProfileSummary, ProxyMode};

        let profiles = vec![
            ProfileSummary {
                id: "p1".into(),
                key: "p1".into(),
                name: "Admin Finance".into(),
                color: "#b91c1c".into(),
                path: "C:\\Profiles\\p1".into(),
                is_default: true,
                default_url: Some("https://erp.company.local".into()),
                size_bytes: 1024,
                open_tab_count: 2,
                dns_mode: DnsMode::Cloudflare,
                dns_template: None,
                proxy_mode: ProxyMode::Socks5,
                proxy_address: Some("127.0.0.1:1080".into()),
                last_used_at: 10,
            },
            ProfileSummary {
                id: "p2".into(),
                key: "p2".into(),
                name: "Guest QA".into(),
                color: "#2563eb".into(),
                path: "C:\\Profiles\\p2".into(),
                is_default: false,
                default_url: None,
                size_bytes: 512,
                open_tab_count: 0,
                dns_mode: DnsMode::System,
                dns_template: None,
                proxy_mode: ProxyMode::Direct,
                proxy_address: None,
                last_used_at: 5,
            },
        ];

        assert_eq!(super::filter_profiles(&profiles, "").len(), 2);
        assert_eq!(super::filter_profiles(&profiles, "finance").len(), 1);
        assert_eq!(super::filter_profiles(&profiles, "erp.company").len(), 1);
        assert_eq!(super::filter_profiles(&profiles, "socks5").len(), 1);
        assert_eq!(super::filter_profiles(&profiles, "cloudflare").len(), 1);
        assert_eq!(super::filter_profiles(&profiles, "guest").len(), 1);
        assert_eq!(super::filter_profiles(&profiles, "zzz").len(), 0);
    }

    #[test]
    fn computes_default_browser_card_buttons_within_390px_drawer_without_overflow() {
        use super::DefaultBrowserStatus;
        let drawer_w = 390.0_f32;
        let x = 14.0_f32;
        let card_w = drawer_w - 28.0;

        let (pri_unreg, lbl_unreg, sec_unreg) = super::compute_default_browser_action_layout(
            x,
            200.0,
            card_w,
            DefaultBrowserStatus::NotRegistered,
        );
        assert_eq!(lbl_unreg, "Jadikan Default");
        assert!(lbl_unreg.split_whitespace().count() <= 3);
        assert!(sec_unreg.is_none());
        assert!((pri_unreg.w - card_w).abs() < 0.01);

        for status in [
            DefaultBrowserStatus::RegisteredNotDefault,
            DefaultBrowserStatus::Default,
        ] {
            let (pri, lbl, sec) =
                super::compute_default_browser_action_layout(x, 200.0, card_w, status);
            let (unreg_r, unreg_lbl) = sec.expect("unregister button should render when registered");
            assert!(lbl.split_whitespace().count() <= 3);
            assert!(unreg_lbl.split_whitespace().count() <= 3);
            assert!(pri.x >= x);
            assert!(pri.x + pri.w <= unreg_r.x - 7.9);
            assert!(unreg_r.x + unreg_r.w <= x + card_w + 0.01);
        }

        let (title_w, clr_opt) = super::compute_profiles_header_layout(0.0, drawer_w, 94.0, true, 96.0);
        let clr_r = clr_opt.expect("Clear All Cache anchor rect expected");
        assert!("Clear All Cache".split_whitespace().count() <= 3);
        assert!(title_w >= 120.0);
        assert!(14.0 + title_w <= clr_r.x);
        assert!(clr_r.x + clr_r.w <= drawer_w - 48.0 + 0.01);

        let (bm_title_w, exp_opt) =
            super::compute_bookmarks_header_layout(0.0, drawer_w, 94.0, true, 54.0);
        let exp_r = exp_opt.expect("Ekspor anchor rect expected");
        assert!("Ekspor".split_whitespace().count() <= 3);
        assert!("Tambah Bookmark".split_whitespace().count() <= 3);
        assert!("Impor HTML".split_whitespace().count() <= 3);
        assert!(bm_title_w >= 160.0);
        assert!(14.0 + bm_title_w <= exp_r.x);
        assert!(exp_r.x + exp_r.w <= drawer_w - 48.0 + 0.01);

        let dl_act = super::compute_download_item_action_rects(x + 8.0, 200.0, card_w - 16.0, 240.0, 58.0, 72.0);
        assert!(dl_act.open_link.x + dl_act.open_link.w < dl_act.folder_link.x);
        assert!(dl_act.folder_link.x + dl_act.folder_link.w <= (x + 8.0) + (card_w - 16.0));
        assert!(dl_act.more_btn.x + dl_act.more_btn.w <= (x + 8.0) + (card_w - 16.0) + 0.01);
        assert!(dl_act.more_btn.y < dl_act.open_link.y);

        let (chk_r, ins_opt) = super::compute_info_update_link_rects(x, 200.0, 84.3, 81.2, true);
        let ins_r = ins_opt.expect("Pasang Update link rect expected when update available");
        assert!((ins_r.x - (chk_r.x + chk_r.w + 16.0)).abs() < 0.01);
        assert!(ins_r.x + ins_r.w <= x + card_w);
    }
