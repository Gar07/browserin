    use super::*;
    use roletab_core::state::UiDensity;

    #[test]
    fn computes_chrome_tab_widths_within_bounds() {
        assert_eq!(compute_tab_width(1000.0, 0), 190.0);
        assert_eq!(compute_tab_width(1000.0, 2), 214.0);
        assert_eq!(compute_tab_width(1000.0, 20), 112.0);
        assert!((compute_tab_width(1000.0, 6) - 166.666).abs() < 1.0);
    }

    #[test]
    fn ai_generator_urls_and_image_prompt_encoding() {
        assert!(is_ai_text_url("https://abc.perchance.org/browserin-text-generator"));
        assert!(is_ai_image_url("https://null.perchance.org/browserin-img-generator?prompt=x"));
        assert!(!is_ai_url("https://example.com/browserin"));
        assert_eq!(percent_encode_component("a b&c/d"), "a%20b%26c%2Fd");
        assert_eq!(percent_encode_component("café"), "caf%C3%A9");
        assert_eq!(
            build_ai_image_url("kucing oren"),
            "https://null.perchance.org/browserin-img-generator?prompt=kucing%20oren&count=1&auto=1"
        );
        // Base64 / data-URL decoding for AI image results.
        assert_eq!(decode_base64("aGVsbG8="), Some(b"hello".to_vec()));
        assert_eq!(decode_base64("aGVsbG8"), Some(b"hello".to_vec()));
        let (bytes, ext) = decode_image_data_url("data:image/jpeg;base64,aGVsbG8=").unwrap();
        assert_eq!(bytes, b"hello");
        assert_eq!(ext, "jpg");
        assert!(decode_image_data_url("bukan-url").is_none());
        // Send-on-ready scripts embed prompts as JSON strings, and
        // the shell poll scripts must use the real generator APIs
        // (`imgGen.getImages()` — there is no `imgGen.get()`).
        let js = ai_text_send_now_js("halo \"dunia\"");
        assert!(js.contains("browserinText.sendPrompt"));
        assert!(js.contains("halo \\\"dunia\\\""));
        let gjs = ai_image_generate_js("kucing oren");
        assert!(gjs.contains("imgGen.generate"));
        assert!(gjs.contains("kucing oren"));
        assert!(AI_TEXT_POLL_JS.contains("browserinText"));
        assert!(AI_IMAGE_POLL_JS.contains("getImages"));
        assert!(!AI_IMAGE_POLL_JS.contains("imgGen.get()"));
        assert!(AI_IMAGE_POLLER_JS.contains("getImages"));
        assert!(!AI_IMAGE_POLLER_JS.contains("imgGen.get()"));
        // Hidden controllers must defeat the shell's top-level
        // redirect to the perchance.org parent page.
        assert!(AI_TEXT_HIDDEN_URL.contains("allow_direct_iframe_view"));
        assert!(AI_IMAGE_HIDDEN_URL.contains("allow_direct_iframe_view"));
        assert!(AI_WEBDRIVER_SPOOF_JS.contains("webdriver"));
        assert!(AI_WEBDRIVER_SPOOF_JS.contains("window.top!==window"));
    }

    #[test]
    fn computes_ai_image_visible_rect_within_viewport() {
        let vp = RECT { left: 100, top: 200, right: 1100, bottom: 900 };
        let r = ai_image_visible_rect_px(vp, 96);
        assert_eq!((r.left, r.right - r.left), (100, 480));
        assert_eq!(r.bottom, 900);
        assert_eq!(r.bottom - r.top, 360);
        let small = RECT { left: 0, top: 0, right: 300, bottom: 200 };
        let r2 = ai_image_visible_rect_px(small, 96);
        assert_eq!((r2.right - r2.left, r2.bottom - r2.top), (300, 200));
        assert_eq!((r2.left, r2.top), (0, 0));
    }

    #[test]
    fn computes_shell_density_heights_cleanly() {
        assert_eq!(shell_metrics(UiDensity::Comfortable), (38.0, 40.0));
        assert_eq!(shell_metrics(UiDensity::Compact), (34.0, 36.0));
    }

    #[test]
    fn computes_responsive_nav_layout_without_overlap_or_overflow() {
        for (mode, expected_cnt) in [(AppMode::Casual, 6usize), (AppMode::Developer, 7usize)] {
            for (w, has_upd) in [(460.0, true), (540.0, false), (800.0, true), (1920.0, true)] {
                let nav = compute_nav_layout(w, 38.0, 40.0, 72.0, has_upd, mode);
                assert_eq!(nav.tool_count, expected_cnt);
                let omni_right = nav.omnibox_rect.x + nav.omnibox_rect.w;
                let first_tool = nav.tool_rects[0].x;
                let last_tool = nav.tool_rects[nav.tool_count - 1];
                assert!(omni_right <= first_tool + 0.1, "omnibox overlapped right tools at w={w}, mode={mode:?}");
                assert!(last_tool.x + last_tool.w <= w + 0.1, "right tools overflowed window at w={w}, mode={mode:?}");
                assert!(nav.nav_xs[3] + 28.0 <= nav.role_rect.x, "nav buttons overlapped role pill at w={w}, mode={mode:?}");
            }
        }
    }

    #[test]
    fn computes_split_bar_controls_within_bounds() {
        let cfg = ResponsiveSplitConfig {
            enabled: true,
            ..Default::default()
        };
        for vw in [520.0, 760.0, 1280.0, 1920.0] {
            let sl = compute_split_layout(0.0, 78.0, vw, 800.0, &cfg);
            let rects = compute_split_bar_rects(sl.bar);
            assert!(rects.desktop_btn.x + rects.desktop_btn.w <= rects.mobile_btn.x);
            for slot in [
                rects.sync_scroll_btn,
                rects.sync_input_btn,
                rects.sync_click_btn,
                rects.mobile_ua_btn,
            ] {
                if slot.w > 0.0 {
                    assert!(slot.x >= rects.desktop_btn.x + rects.desktop_btn.w);
                    assert!(slot.x + slot.w <= rects.mobile_btn.x);
                }
            }
            if vw >= 760.0 {
                assert!(rects.sync_input_btn.w > 0.0);
                assert!(rects.sync_click_btn.w > 0.0);
                assert!(rects.mobile_ua_btn.w > 0.0);
            }
            assert!(rects.mobile_btn.x + rects.mobile_btn.w <= rects.close_btn.x);
            assert!(rects.close_btn.x + rects.close_btn.w <= sl.bar.x + sl.bar.w);
            assert!(sl.monitor.bezel.x + sl.monitor.bezel.w <= sl.divider.x + 0.1);
            assert!(sl.divider.x + sl.divider.w <= sl.phone.chassis.x + 0.1);
            assert!(sl.desktop.w > 120.0 && sl.mobile.w >= 240.0);
        }
    }

    #[test]
    fn detects_blank_tab_urls_accurately() {
        assert!(is_blank_url(""));
        assert!(is_blank_url("   "));
        assert!(is_blank_url("about:blank"));
        assert!(is_blank_url("ABOUT:BLANK"));
        assert!(!is_blank_url("https://google.com"));
    }

    #[test]
    fn centers_url_edit_with_descender_headroom_across_dpis() {
        // 100% DPI (96): 28px omnibox, 20px font line height -> centered 20px box
        assert_eq!(compute_centered_edit_box(40, 28, 20), (44, 20));
        // 150% DPI (144): 42px omnibox, 31px font line height -> full 31px fits inside 42px box
        assert_eq!(compute_centered_edit_box(60, 42, 31), (65, 31));
        // 200% DPI (192): 56px omnibox, 40px font line height -> full 40px fits cleanly
        assert_eq!(compute_centered_edit_box(80, 56, 40), (88, 40));
    }

    #[test]
    fn computes_omnibox_adblock_chip_width_within_narrow_and_wide_bounds() {
        assert_eq!(compute_omnibox_adblock_chip_w(160.0, true, true), 0.0);
        assert_eq!(compute_omnibox_adblock_chip_w(260.0, false, true), 0.0);
        assert_eq!(compute_omnibox_adblock_chip_w(260.0, true, false), 28.0);
        assert_eq!(compute_omnibox_adblock_chip_w(260.0, true, true), 48.0);
    }

    #[test]
    fn computes_fullscreen_viewport_and_split_visibility() {
        let norm = compute_viewport_rect_dip(1280.0, 800.0, 78.0, false);
        assert_eq!((norm.x, norm.y, norm.w, norm.h), (0.0, 78.0, 1280.0, 722.0));
        let fs = compute_viewport_rect_dip(1920.0, 1080.0, 78.0, true);
        assert_eq!((fs.x, fs.y, fs.w, fs.h), (0.0, 0.0, 1920.0, 1080.0));

        assert_eq!(
            resolve_split_fullscreen_visibility("tab-1", "tab-1::mobile", true, None),
            (true, true, true)
        );
        assert_eq!(
            resolve_split_fullscreen_visibility("tab-1", "tab-1::mobile", true, Some("tab-1")),
            (true, false, false)
        );
        assert_eq!(
            resolve_split_fullscreen_visibility("tab-1", "tab-1::mobile", true, Some("tab-1::mobile")),
            (false, true, false)
        );
    }

    #[test]
    fn computes_mobile_sim_stage_and_panel_without_overlap() {
        let mut cfg = MobileSimConfig {
            enabled: true,
            preset: DevicePresetId::Iphone15Pro,
            virtual_keyboard: true,
            ..MobileSimConfig::default()
        };
        cfg.geo.apply_preset(GeoPresetId::Medan);
        let stage = compute_stage_layout(StageRect::new(0.0, 78.0, 1280.0, 720.0), &cfg);
        assert!(!stage.chassis.overlaps(stage.control_panel));
        assert!(!stage.webview.overlaps(stage.control_panel));
        assert!(stage.keyboard.is_some());
        let dist = roletab_core::mobile_sim::haversine_distance_m(
            roletab_core::mobile_sim::MEDAN_BASE_LAT,
            roletab_core::mobile_sim::MEDAN_BASE_LON,
            cfg.geo.latitude,
            cfg.geo.longitude,
        );
        assert!(dist <= roletab_core::mobile_sim::MEDAN_RANDOM_RADIUS_M + 0.01);

        // Hiding DeveloperToolbox shifts Mobile Sim stage container & expands webview scale consistently
        let vp = LogicalRect::new(0.0, 78.0, 1280.0, 720.0);
        let open_c = compute_mobile_sim_stage_container(vp, Some(DrawerTab::DeveloperToolbox));
        let closed_c = compute_mobile_sim_stage_container(vp, None);
        let s_open = compute_stage_layout(open_c, &cfg);
        let s_closed = compute_stage_layout(closed_c, &cfg);
        assert!(s_closed.webview.x > s_open.webview.x);
        assert!(s_closed.effective_scale >= s_open.effective_scale);

        let bm_c = compute_mobile_sim_stage_container(vp, Some(DrawerTab::Bookmarks));
        assert_eq!(bm_c.x, DRAWER_WIDTH_DIP);
    }

    #[test]
    fn computes_tab_strip_layout_with_top_left_bookmark_button_without_overlap() {
        for w in [460.0_f32, 800.0, 1280.0, 1920.0] {
            for cnt in [1usize, 3, 12] {
                let s = compute_tab_strip_layout(w, 38.0, cnt, 0.0);
                assert_eq!(s.bookmark_btn.x, 6.0);
                assert!(s.bookmark_btn.x + s.bookmark_btn.w < s.tabs_start_x);
                assert!(s.add_x + 26.0 <= w - 166.0 + 4.1);
                assert!(s.avail_tabs_w >= 60.0);
            }
        }
    }

    #[test]
    fn resolves_media_tab_icons_and_ignores_plain_web_or_html_urls() {
        assert_eq!(local_media_tab_kind("https://example.com/file.pdf"), None);
        assert_eq!(local_media_tab_kind("file:///C:/Docs/index.html"), None);
        assert_eq!(
            local_media_tab_kind("file:///C:/Docs/report.pdf"),
            Some(LocalMediaKind::Pdf)
        );
        assert_eq!(
            media_tab_icon(local_media_tab_kind("file:///C:/Docs/report.pdf").unwrap()),
            IconKind::FilePdf
        );
        assert_eq!(
            media_tab_icon(local_media_tab_kind("file:///C:/Pics/shot.webp").unwrap()),
            IconKind::Image
        );
        assert_eq!(
            media_tab_icon(local_media_tab_kind("file:///C:/Vids/demo.mp4").unwrap()),
            IconKind::Video
        );
        assert_eq!(
            media_tab_icon(local_media_tab_kind("file:///C:/Music/track.mp3").unwrap()),
            IconKind::Audio
        );
    }
}
