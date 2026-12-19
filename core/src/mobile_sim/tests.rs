use super::*;

    #[test]
    fn device_catalog_has_valid_profiles() {
        assert_eq!(MOBILE_DEVICE_CATALOG.len(), 6);
        for prof in MOBILE_DEVICE_CATALOG {
            assert!(prof.width >= 320);
            assert!(prof.height >= 568);
            assert!(prof.dpr >= 1.0 && prof.dpr <= 4.0);
        }
    }

    #[test]
    fn orientation_and_virtual_keyboard_adjust_effective_dimensions() {
        let mut cfg = MobileSimConfig::default();
        assert_eq!(device_logical_dimensions(&cfg), (393, 852, 3.0));
        assert_eq!(effective_viewport_dimensions(&cfg), (393, 852, 3.0));

        cfg.virtual_keyboard = true;
        assert_eq!(effective_viewport_dimensions(&cfg), (393, 852 - 280, 3.0));

        cfg.orientation = MobileOrientation::Landscape;
        assert_eq!(device_logical_dimensions(&cfg), (852, 393, 3.0));
        assert_eq!(effective_viewport_dimensions(&cfg), (852, 160, 3.0));
    }

    #[test]
    fn stage_layout_never_overlaps_across_window_sizes() {
        for (cw, ch) in [(1440.0_f32, 820.0_f32), (1024.0, 680.0), (640.0, 520.0)] {
            for preset in DevicePresetId::ALL {
                for kb in [false, true] {
                    let cfg = MobileSimConfig {
                        enabled: true,
                        preset,
                        virtual_keyboard: kb,
                        ..MobileSimConfig::default()
                    };
                    let layout = compute_stage_layout(StageRect::new(0.0, 80.0, cw, ch), &cfg);
                    assert!(!layout.chassis.overlaps(layout.control_panel));
                    assert!(!layout.webview.overlaps(layout.control_panel));
                    assert!(!layout.pill_bar.overlaps(layout.chassis));
                    assert!(layout.webview.x >= layout.chassis.x);
                    assert!(layout.webview.right() <= layout.chassis.right());
                    assert!(layout.webview.y >= layout.chassis.y);
                    assert!(layout.webview.bottom() <= layout.chassis.bottom());
                    if let Some(kb_rect) = layout.keyboard {
                        assert!(!layout.webview.overlaps(kb_rect));
                        assert!(kb_rect.bottom() <= layout.chassis.bottom());
                    }
                }
            }
        }
    }

    #[test]
    fn medan_random_points_stay_within_five_km_radius() {
        for u1 in [0.0_f64, 0.05, 0.25, 0.5, 0.85, 1.0] {
            for u2 in [0.0_f64, 0.125, 0.37, 0.5, 0.75, 0.999] {
                let (lat, lon) = point_within_radius_m(
                    MEDAN_BASE_LAT,
                    MEDAN_BASE_LON,
                    MEDAN_RANDOM_RADIUS_M,
                    u1,
                    u2,
                );
                let dist = haversine_distance_m(MEDAN_BASE_LAT, MEDAN_BASE_LON, lat, lon);
                assert!(
                    dist <= MEDAN_RANDOM_RADIUS_M + 0.01,
                    "u1={u1} u2={u2} dist={dist}m exceeded 5km"
                );
            }
        }
        let mut geo = MobileGeoOverride::default();
        for _ in 0..16 {
            geo.apply_preset(GeoPresetId::Medan);
            let dist = haversine_distance_m(
                MEDAN_BASE_LAT,
                MEDAN_BASE_LON,
                geo.latitude,
                geo.longitude,
            );
            assert!(dist <= MEDAN_RANDOM_RADIUS_M + 0.01);
        }
    }

    #[test]
    fn custom_device_and_coords_validators_reject_invalid_values() {
        assert_eq!(parse_custom_device_inputs("412", "915", "2.625").unwrap(), (412, 915, 2.625));
        assert!(parse_custom_device_inputs("100", "915", "2.0").is_err());
        assert!(parse_custom_device_inputs("400", "900", "5.0").is_err());

        assert_eq!(parse_custom_coords_inputs("3.6105", "98.7149", "20").unwrap(), (3.6105, 98.7149, 20.0));
        assert!(parse_custom_coords_inputs("95.0", "98.0", "15").is_err());
        assert!(parse_custom_coords_inputs("3.6", "-181.0", "15").is_err());
        assert!(parse_custom_coords_inputs("3.6", "98.7", "0").is_err());
    }

    #[test]
    fn randomizes_any_preset_and_custom_within_selected_radius() {
        for (preset, radius) in [
            (GeoPresetId::Medan, GeoRandomRadius::Km1),
            (GeoPresetId::Jakarta, GeoRandomRadius::Km5),
            (GeoPresetId::Tokyo, GeoRandomRadius::Km10),
            (GeoPresetId::London, GeoRandomRadius::Km15),
        ] {
            let mut geo = MobileGeoOverride {
                random_radius: radius,
                ..Default::default()
            };
            geo.apply_preset(preset);
            for _ in 0..8 {
                geo.randomize_within_radius();
                let dist = haversine_distance_m(
                    geo.base_latitude,
                    geo.base_longitude,
                    geo.latitude,
                    geo.longitude,
                );
                assert!(
                    dist <= radius.meters() + 0.01,
                    "preset={preset:?} radius={radius:?} dist={dist} exceeded limit"
                );
            }
        }

        let mut custom = MobileGeoOverride::default();
        custom.set_custom_coords(-6.9175, 107.6191, 20.0);
        assert_eq!(custom.latitude, -6.9175);
        assert_eq!(custom.longitude, 107.6191);
        custom.random_radius = GeoRandomRadius::Km10;
        custom.randomize_within_radius();
        let dist = haversine_distance_m(-6.9175, 107.6191, custom.latitude, custom.longitude);
        assert!(dist <= 10_000.01);
    }

    #[test]
    fn cdp_json_builders_produce_valid_payloads() {
        let mut cfg = MobileSimConfig {
            enabled: true,
            preset: DevicePresetId::Pixel8,
            color_scheme: ColorSchemeMode::Dark,
            ..MobileSimConfig::default()
        };
        cfg.geo.apply_preset(GeoPresetId::Jakarta);

        let metrics: Value = serde_json::from_str(&build_device_metrics_cdp_json(&cfg, 0.72)).unwrap();
        assert_eq!(metrics["width"], 412);
        assert_eq!(metrics["height"], 915);
        assert_eq!(metrics["mobile"], true);
        assert_eq!(metrics["fitWindow"], false);
        assert!((metrics["scale"].as_f64().unwrap() - 0.72).abs() < 0.001);
        assert_eq!(metrics["screenOrientation"]["type"], "portraitPrimary");

        let ua_ov = build_user_agent_cdp_json(&cfg).expect("pixel 8 ua");
        let ua_val: Value = serde_json::from_str(&ua_ov.cdp_json).unwrap();
        assert_eq!(ua_val["userAgentMetadata"]["platform"], "Android");
        assert_eq!(ua_val["userAgentMetadata"]["mobile"], true);

        let media: Value =
            serde_json::from_str(&build_emulated_media_cdp_json(ColorSchemeMode::Dark, true)).unwrap();
        let feats = media["features"].as_array().unwrap();
        assert!(feats.iter().any(|f| f["name"] == "pointer" && f["value"] == "coarse"));
        assert!(feats.iter().any(|f| f["name"] == "prefers-color-scheme" && f["value"] == "dark"));

        let geo_json = build_geolocation_cdp_json(&cfg.geo).expect("jakarta geo");
        let geo_val: Value = serde_json::from_str(&geo_json).unwrap();
        assert_eq!(geo_val["latitude"], -6.2088);
        assert_eq!(geo_val["longitude"], 106.8456);

        cfg.geo.apply_preset(GeoPresetId::System);
        assert!(build_geolocation_cdp_json(&cfg.geo).is_none());
    }