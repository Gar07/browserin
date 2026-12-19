use super::*;

/// Computes responsive split pane bounds inside hardware-framed Desktop Monitor and Mobile
/// Smartphone silhouettes, keeping mobile at 1:1 CSS scale and scaling desktop proportionally.
pub fn compute_split_layout(
    vp_x: f32,
    vp_y: f32,
    vp_w: f32,
    vp_h: f32,
    cfg: &ResponsiveSplitConfig,
) -> SplitLayout {
    let safe_w = vp_w.max(480.0);
    let safe_h = vp_h.max(160.0);
    let bar = SplitRect {
        x: vp_x,
        y: vp_y,
        w: safe_w,
        h: SPLIT_BAR_HEIGHT_DIP,
    };
    let body_y = vp_y + SPLIT_BAR_HEIGHT_DIP;
    let body_h = (safe_h - SPLIT_BAR_HEIGHT_DIP).max(120.0);

    // Hardware frame constants
    let phone_side_bezel = 9.0_f32;
    let phone_stage_pad_x = 12.0_f32;
    let phone_top_bezel = 24.0_f32;
    let phone_bottom_bezel = 18.0_f32;
    let phone_overhead_w = (phone_side_bezel + phone_stage_pad_x) * 2.0; // 42.0

    let max_mobile_screen_w = (safe_w * 0.46 - phone_overhead_w).max(240.0);
    let mobile_screen_w = cfg.mobile_preset.width_dip().min(max_mobile_screen_w).max(240.0);
    let phone_stage_w = mobile_screen_w + phone_overhead_w;
    let div_w = SPLIT_DIVIDER_WIDTH_DIP;
    let monitor_stage_w = (safe_w - phone_stage_w - div_w).max(220.0);

    // Desktop Monitor mockup geometry (standless, flush-aligned vertically with Mobile frame)
    let compact_h = body_h < 320.0;
    let mon_stage_pad_x = if monitor_stage_w >= 420.0 { 16.0 } else { 8.0 };
    let stage_pad_y = if compact_h { 6.0 } else { 12.0 };
    let mon_bezel_side = 8.0_f32;
    let mon_bezel_top = 8.0_f32;
    let mon_chin_h = if compact_h { 12.0 } else { 18.0 };

    let mon_bezel_w = (monitor_stage_w - mon_stage_pad_x * 2.0).max(180.0);
    let desktop_w = (mon_bezel_w - mon_bezel_side * 2.0).max(160.0);
    let mon_bezel_total_h = (body_h - stage_pad_y * 2.0).max(110.0);
    let desktop_h = (mon_bezel_total_h - mon_bezel_top - mon_chin_h).max(80.0);

    let mon_bezel_x = vp_x + (monitor_stage_w - mon_bezel_w) * 0.5;
    let mon_bezel_y = body_y + stage_pad_y;
    let mon_bezel = SplitRect {
        x: mon_bezel_x,
        y: mon_bezel_y,
        w: mon_bezel_w,
        h: desktop_h + mon_bezel_top + mon_chin_h,
    };
    let mon_chin = SplitRect {
        x: mon_bezel_x + 1.0,
        y: mon_bezel.y + mon_bezel_top + desktop_h,
        w: (mon_bezel_w - 2.0).max(40.0),
        h: mon_chin_h,
    };

    // Mobile Smartphone mockup geometry (1:1 screen width, top-aligned with Monitor frame)
    let phone_stage_x = vp_x + monitor_stage_w + div_w;
    let avail_phone_screen_h = (body_h - stage_pad_y * 2.0 - phone_top_bezel - phone_bottom_bezel).max(90.0);
    let ideal_max_phone_h = (mobile_screen_w * 2.22).max(520.0);
    let mobile_screen_h = avail_phone_screen_h.min(ideal_max_phone_h);

    let chassis_w = mobile_screen_w + phone_side_bezel * 2.0;
    let chassis_h = mobile_screen_h + phone_top_bezel + phone_bottom_bezel;
    let chassis_x = phone_stage_x + (phone_stage_w - chassis_w) * 0.5;
    let chassis_y = mon_bezel_y;
    let mobile_screen_x = chassis_x + phone_side_bezel;
    let mobile_screen_y = chassis_y + phone_top_bezel;

    let island_w = (mobile_screen_w * 0.22).clamp(64.0, 92.0);
    let island = SplitRect {
        x: chassis_x + (chassis_w - island_w) * 0.5,
        y: chassis_y + (phone_top_bezel - 9.0) * 0.5,
        w: island_w,
        h: 9.0,
    };
    let home_w = (mobile_screen_w * 0.30).clamp(80.0, 128.0);
    let home_bar = SplitRect {
        x: chassis_x + (chassis_w - home_w) * 0.5,
        y: mobile_screen_y + mobile_screen_h + (phone_bottom_bezel - 4.0) * 0.5,
        w: home_w,
        h: 4.0,
    };
    let side_power = SplitRect {
        x: chassis_x + chassis_w,
        y: chassis_y + (chassis_h * 0.23).min(130.0),
        w: 2.5,
        h: 42.0,
    };
    let side_vol_up = SplitRect {
        x: chassis_x - 2.5,
        y: chassis_y + (chassis_h * 0.20).min(112.0),
        w: 2.5,
        h: 32.0,
    };
    let side_vol_dn = SplitRect {
        x: chassis_x - 2.5,
        y: side_vol_up.y + side_vol_up.h + 8.0,
        w: 2.5,
        h: 32.0,
    };

    let desktop_zoom = match cfg.desktop_preset.target_width_dip() {
        Some(target_w) => f64::from((desktop_w / target_w).clamp(0.35, 1.0)),
        None => 1.0,
    };

    SplitLayout {
        bar,
        desktop: SplitRect {
            x: mon_bezel_x + mon_bezel_side,
            y: mon_bezel_y + mon_bezel_top,
            w: desktop_w,
            h: desktop_h,
        },
        divider: SplitRect {
            x: vp_x + monitor_stage_w,
            y: body_y,
            w: div_w,
            h: body_h,
        },
        mobile: SplitRect {
            x: mobile_screen_x,
            y: mobile_screen_y,
            w: mobile_screen_w,
            h: mobile_screen_h,
        },
        monitor: MonitorFrameRects {
            stage: SplitRect {
                x: vp_x,
                y: body_y,
                w: monitor_stage_w,
                h: body_h,
            },
            bezel: mon_bezel,
            chin: mon_chin,
        },
        phone: PhoneFrameRects {
            stage: SplitRect {
                x: phone_stage_x,
                y: body_y,
                w: phone_stage_w,
                h: body_h,
            },
            chassis: SplitRect {
                x: chassis_x,
                y: chassis_y,
                w: chassis_w,
                h: chassis_h,
            },
            island,
            camera_x: island.x + island.w - 11.0,
            camera_y: island.y + island.h * 0.5,
            home_bar,
            side_power,
            side_vol_up,
            side_vol_dn,
        },
        desktop_zoom,
    }
}