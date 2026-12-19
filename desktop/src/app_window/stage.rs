use super::*;

/// Draws hardware-styled Monitor (left) and Smartphone (right) mockup frames around the
/// responsive split WebView viewports using native Direct2D primitives.
pub(super) fn draw_split_device_frames(rt: &ID2D1HwndRenderTarget, pal: &ThemePalette, sl: &SplitLayout) {
    let stage_bg = if pal.is_dark {
        d2d_rgb(19, 21, 26)
    } else {
        d2d_rgb(232, 236, 242)
    };
    let bezel_bg = if pal.is_dark {
        d2d_rgb(33, 37, 46)
    } else {
        d2d_rgb(34, 38, 48)
    };
    let bezel_rim = if pal.is_dark {
        d2d_rgb(66, 74, 92)
    } else {
        d2d_rgb(78, 86, 104)
    };
    let screen_rim = d2d_rgb(12, 14, 18);

    // Unified studio backdrop
    let mon_stage = split_rect_to_logical(sl.monitor.stage);
    let div_r = split_rect_to_logical(sl.divider);
    let ph_stage = split_rect_to_logical(sl.phone.stage);
    fill_rect(rt, mon_stage, stage_bg);
    fill_rect(rt, div_r, stage_bg);
    fill_rect(rt, ph_stage, stage_bg);
    let div_x = div_r.x + div_r.w * 0.5;
    draw_line(rt, div_x, div_r.y, div_x, div_r.y + div_r.h, 1.0, pal.border);

    // ---- Desktop Monitor Frame ----
    let bezel = split_rect_to_logical(sl.monitor.bezel);
    let chin = split_rect_to_logical(sl.monitor.chin);
    let desktop_scr = split_rect_to_logical(sl.desktop);

    // Outer monitor bezel (standless, flush-aligned with smartphone chassis)
    fill_rounded(rt, bezel, 10.0, bezel_bg);
    draw_rounded(rt, bezel, 10.0, 1.25, bezel_rim);

    // Tiny webcam pinhole centered in top bezel
    let cam_dot = LogicalRect::new(bezel.x + bezel.w * 0.5 - 2.0, bezel.y + 2.2, 4.0, 4.0);
    fill_rounded(rt, cam_dot, 2.0, d2d_rgb(18, 22, 30));

    // Inner display cutout stroke around desktop WebView
    draw_rect_outline(rt, desktop_scr, screen_rim);

    // Monitor bottom chin separator + brand mark + static power LED
    draw_line(rt, bezel.x + 2.0, chin.y, bezel.x + bezel.w - 2.0, chin.y, 1.0, d2d_rgb(52, 58, 72));
    let brand_bar = LogicalRect::new(bezel.x + bezel.w * 0.5 - 12.0, chin.y + chin.h * 0.5 - 1.25, 24.0, 2.5);
    fill_rounded(rt, brand_bar, 1.25, d2d_rgb(76, 84, 102));
    let power_led = LogicalRect::new(chin.x + chin.w - 14.0, chin.y + chin.h * 0.5 - 2.0, 4.0, 4.0);
    fill_rounded(rt, power_led, 2.0, pal.ok);

    // ---- Mobile Smartphone Frame ----
    let chassis = split_rect_to_logical(sl.phone.chassis);
    let mobile_scr = split_rect_to_logical(sl.mobile);
    let island = split_rect_to_logical(sl.phone.island);
    let home_bar = split_rect_to_logical(sl.phone.home_bar);
    let side_pwr = split_rect_to_logical(sl.phone.side_power);
    let side_vu = split_rect_to_logical(sl.phone.side_vol_up);
    let side_vd = split_rect_to_logical(sl.phone.side_vol_dn);

    let side_btn_col = d2d_rgb(68, 76, 94);
    fill_rounded(rt, side_pwr, 1.25, side_btn_col);
    fill_rounded(rt, side_vu, 1.25, side_btn_col);
    fill_rounded(rt, side_vd, 1.25, side_btn_col);

    // Phone chassis (radius 14px <= 15px limit)
    fill_rounded(rt, chassis, 14.0, bezel_bg);
    draw_rounded(rt, chassis, 14.0, 1.5, bezel_rim);

    // Dynamic island + front camera lens
    fill_rounded(rt, island, 4.5, d2d_rgb(13, 15, 20));
    draw_rounded(rt, island, 4.5, 1.0, d2d_rgb(50, 56, 70));
    let lens_outer = LogicalRect::new(sl.phone.camera_x - 2.4, sl.phone.camera_y - 2.4, 4.8, 4.8);
    fill_rounded(rt, lens_outer, 2.4, d2d_rgb(30, 38, 56));
    let lens_glint = LogicalRect::new(sl.phone.camera_x - 1.0, sl.phone.camera_y - 1.0, 2.0, 2.0);
    fill_rounded(rt, lens_glint, 1.0, d2d_rgb(90, 118, 170));

    // Inner display cutout stroke around mobile WebView
    draw_rect_outline(rt, mobile_scr, screen_rim);

    // Subtle bottom home gesture indicator bar
    fill_rounded(rt, home_bar, 2.0, d2d_rgb(104, 114, 134));
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_mobile_sim_stage(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: &ThemePalette,
    hover: Option<(f32, f32)>,
    tab: &LocalTab,
    msl: &MobileStageLayout,
    is_blank: bool,
    hits: &mut Vec<HitZone>,
    tooltips: &mut Vec<TooltipZone>,
) {
    let stage_bg = if pal.is_dark {
        d2d_rgb(19, 21, 26)
    } else {
        d2d_rgb(232, 236, 242)
    };
    let bezel_bg = d2d_rgb(33, 37, 46);
    let bezel_rim = if pal.is_dark {
        d2d_rgb(66, 74, 92)
    } else {
        d2d_rgb(78, 86, 104)
    };
    let screen_rim = d2d_rgb(12, 14, 18);

    let bg_r = stage_rect_to_logical(msl.stage_bg);
    let pill_r = stage_rect_to_logical(msl.pill_bar);
    let chassis_r = stage_rect_to_logical(msl.chassis);
    let wv_r = stage_rect_to_logical(msl.webview);
    let home_r = stage_rect_to_logical(msl.home_bar);
    let panel_r = stage_rect_to_logical(msl.control_panel);

    fill_rect(rt, bg_r, stage_bg);

    // Top compact status pill above device frame (real viewport dimensions & DPR)
    fill_rounded(rt, pill_r, 8.0, pal.surface_bg);
    draw_rounded(rt, pill_r, 8.0, 1.0, pal.border);
    let dpr_lbl = if (msl.dpr - msl.dpr.round()).abs() < 0.05 {
        format!("{:.1}", msl.dpr)
    } else {
        format!("{:.3}", msl.dpr).trim_end_matches('0').to_string()
    };
    let pill_txt = format!(
        "{} | {} x {} | DPR {} | {}%",
        tab.mobile_sim.preset_label(),
        msl.viewport_w,
        msl.viewport_h,
        dpr_lbl,
        (msl.effective_scale * 100.0).round() as u32
    );
    draw_text(rt, &f.ui_11, &pill_txt, pill_r, pal.text_main, TextAlign::Center);

    // Phone chassis (radius 14px <= 15px limit)
    fill_rounded(rt, chassis_r, 14.0, bezel_bg);
    draw_rounded(rt, chassis_r, 14.0, 1.5, bezel_rim);
    if let Some(notch_sr) = msl.notch {
        let notch_r = stage_rect_to_logical(notch_sr);
        fill_rounded(rt, notch_r, 5.0, d2d_rgb(13, 15, 20));
        draw_rounded(rt, notch_r, 5.0, 1.0, d2d_rgb(50, 56, 70));
    }
    fill_rounded(rt, home_r, 2.0, d2d_rgb(104, 114, 134));

    if is_blank {
        fill_rect(rt, wv_r, pal.toolbar_bg);
        let cx = wv_r.x + wv_r.w * 0.5;
        let cy = wv_r.y + wv_r.h * 0.5 - 24.0;
        draw_icon(
            f,
            rt,
            IconKind::Smartphone,
            LogicalRect::new(cx - 20.0, cy - 32.0, 40.0, 32.0),
            24.0,
            pal.accent,
        );
        draw_text(
            rt,
            &f.ui_12_bold,
            "Siap Uji Mobile",
            LogicalRect::new(wv_r.x + 12.0, cy + 6.0, (wv_r.w - 24.0).max(40.0), 20.0),
            pal.text_main,
            TextAlign::Center,
        );
        draw_text(
            rt,
            &f.ui_11,
            "Ketik URL di Address Bar",
            LogicalRect::new(wv_r.x + 12.0, cy + 28.0, (wv_r.w - 24.0).max(40.0), 18.0),
            pal.text_muted,
            TextAlign::Center,
        );
        let btn_w = (wv_r.w - 32.0).clamp(96.0, 136.0);
        let go_btn = LogicalRect::new(cx - btn_w * 0.5, cy + 54.0, btn_w, 28.0);
        if go_btn.y + go_btn.h <= wv_r.y + wv_r.h - 6.0 {
            let hov = hover.is_some_and(|(hx, hy)| go_btn.contains(hx, hy));
            fill_rounded(rt, go_btn, 8.0, if hov { pal.hover_overlay } else { pal.surface_bg });
            draw_rounded(rt, go_btn, 8.0, 1.0, pal.border);
            draw_text(rt, &f.ui_11, "Fokus URL", go_btn, pal.text_main, TextAlign::Center);
            hits.push(HitZone {
                rect: go_btn,
                action: HitAction::FocusOmnibox,
                in_caption_bar: false,
            });
        }
    }
    draw_rect_outline(rt, wv_r, screen_rim);

    // Realistic visual Virtual Keyboard at bottom of screen cutout when active
    if let Some(kb_sr) = msl.keyboard {
        let kb_r = stage_rect_to_logical(kb_sr);
        let kb_bg = if pal.is_dark { d2d_rgb(28, 31, 38) } else { d2d_rgb(212, 217, 225) };
        let key_bg = if pal.is_dark { d2d_rgb(56, 61, 74) } else { d2d_rgb(248, 250, 252) };
        fill_rect(rt, kb_r, kb_bg);
        draw_line(rt, kb_r.x, kb_r.y, kb_r.x + kb_r.w, kb_r.y, 1.0, pal.border);

        let top_lbl_h = if kb_r.h >= 72.0 { 16.0 } else { 0.0 };
        if top_lbl_h > 0.0 {
            draw_text(
                rt,
                &f.ui_11,
                "Virtual Keyboard - 280px",
                LogicalRect::new(kb_r.x + 6.0, kb_r.y + 2.0, kb_r.w - 12.0, 14.0),
                pal.text_muted,
                TextAlign::Center,
            );
        }
        let rows_top = kb_r.y + top_lbl_h + 4.0;
        let rows_avail = (kb_r.h - top_lbl_h - 8.0).max(16.0);
        let row_h = ((rows_avail - 9.0) / 4.0).max(4.0);
        for (ri, cols) in [10usize, 9, 7, 3].into_iter().enumerate() {
            let ry = rows_top + ri as f32 * (row_h + 3.0);
            if ry + row_h > kb_r.y + kb_r.h - 2.0 {
                break;
            }
            let row_pad = if ri == 1 { 10.0 } else if ri == 2 { 22.0 } else { 6.0 };
            let uw = (kb_r.w - row_pad * 2.0).max(20.0);
            let gap = 3.0_f32;
            if ri == 3 {
                let side_w = (uw * 0.22).max(16.0);
                let space_w = (uw - side_w * 2.0 - gap * 2.0).max(24.0);
                let k1 = LogicalRect::new(kb_r.x + row_pad, ry, side_w, row_h);
                let k2 = LogicalRect::new(k1.x + k1.w + gap, ry, space_w, row_h);
                let k3 = LogicalRect::new(k2.x + k2.w + gap, ry, side_w, row_h);
                for kr in [k1, k2, k3] {
                    fill_rounded(rt, kr, 3.0, key_bg);
                }
            } else {
                let kw = ((uw - gap * (cols.saturating_sub(1) as f32)) / cols as f32).max(4.0);
                for ci in 0..cols {
                    let kr = LogicalRect::new(kb_r.x + row_pad + ci as f32 * (kw + gap), ry, kw, row_h);
                    fill_rounded(rt, kr, 3.0, key_bg);
                }
            }
        }
        draw_rect_outline(rt, kb_r, screen_rim);
    }

    // ---- Inline Control Panel beside Device Frame ----
    fill_rounded(rt, panel_r, 12.0, pal.panel_bg);
    draw_rounded(rt, panel_r, 12.0, 1.0, pal.border);

    let pad = 12.0_f32;
    let inner_x = panel_r.x + pad;
    let inner_w = (panel_r.w - pad * 2.0).max(80.0);
    let mut y = panel_r.y + 10.0;

    // Header row
    let close_btn = LogicalRect::new(inner_x + inner_w - 26.0, y, 26.0, 26.0);
    let rot_btn = LogicalRect::new(close_btn.x - 30.0, y, 26.0, 26.0);
    let kb_btn = LogicalRect::new(rot_btn.x - 30.0, y, 26.0, 26.0);
    draw_icon(
        f,
        rt,
        IconKind::Smartphone,
        LogicalRect::new(inner_x, y + 3.0, 18.0, 20.0),
        15.0,
        pal.accent,
    );
    draw_text(
        rt,
        &f.ui_12_bold,
        "Mobile Sim",
        LogicalRect::new(inner_x + 22.0, y, (kb_btn.x - inner_x - 26.0).max(40.0), 26.0),
        pal.text_main,
        TextAlign::Left,
    );
    for (br, ico, active_flag, act, tip_k, tip_t) in [
        (kb_btn, IconKind::Keyboard, tab.mobile_sim.virtual_keyboard, HitAction::MobileSimToggleKeyboard, "msim_kb", "Tampilkan / Sembunyikan Virtual Keyboard"),
        (rot_btn, IconKind::RotateCw, false, HitAction::MobileSimRotate, "msim_rot", "Putar Portrait / Landscape"),
        (close_btn, IconKind::Xmark, false, HitAction::MobileSimClose, "msim_close", "Tutup Mobile Sim"),
    ] {
        let hov = hover.is_some_and(|(hx, hy)| br.contains(hx, hy));
        if active_flag || hov {
            fill_rounded(rt, br, 6.0, pal.hover_overlay);
        }
        draw_icon(f, rt, ico, br, 13.0, if active_flag { pal.accent } else { pal.text_main });
        hits.push(HitZone { rect: br, action: act, in_caption_bar: false });
        tooltips.push(TooltipZone {
            rect: br,
            key: tip_k,
            text: tip_t.into(),
            warning_title: None,
        });
    }
    y += 30.0;
    draw_line(rt, panel_r.x + 1.0, y, panel_r.x + panel_r.w - 1.0, y, 1.0, pal.border);
    y += 8.0;

    let panel_bottom = panel_r.y + panel_r.h;
    let draw_dd_row = |cur_y: &mut f32,
                       label: &str,
                       value: &str,
                       kind: MobileSimDropdownKind,
                       hits: &mut Vec<HitZone>| {
        if *cur_y + 25.0 > panel_bottom - 6.0 {
            return;
        }
        let lbl_w = (inner_w * 0.40).clamp(68.0, 102.0);
        let btn_w = (inner_w - lbl_w - 6.0).max(70.0);
        let lbl_r = LogicalRect::new(inner_x, *cur_y, lbl_w, 24.0);
        let btn_r = LogicalRect::new(inner_x + lbl_w + 6.0, *cur_y, btn_w, 24.0);
        draw_text(rt, &f.ui_11, label, lbl_r, pal.text_muted, TextAlign::Left);
        let hov = hover.is_some_and(|(hx, hy)| btn_r.contains(hx, hy));
        fill_rounded(rt, btn_r, 6.0, if hov { pal.hover_overlay } else { pal.surface_bg });
        draw_rounded(rt, btn_r, 6.0, 1.0, pal.border);
        draw_text(
            rt,
            &f.ui_11,
            value,
            LogicalRect::new(btn_r.x + 8.0, btn_r.y, (btn_r.w - 24.0).max(20.0), btn_r.h),
            pal.text_main,
            TextAlign::Left,
        );
        draw_icon(
            f,
            rt,
            IconKind::ChevronDown,
            LogicalRect::new(btn_r.x + btn_r.w - 18.0, btn_r.y, 14.0, btn_r.h),
            10.0,
            pal.text_muted,
        );
        hits.push(HitZone {
            rect: btn_r,
            action: HitAction::MobileSimDropdown(kind, btn_r),
            in_caption_bar: false,
        });
        *cur_y += 28.0;
    };

    let draw_action_btn = |rect: LogicalRect,
                           text: &str,
                           primary: bool,
                           act: HitAction,
                           hits: &mut Vec<HitZone>| {
        if rect.y + rect.h > panel_bottom - 6.0 {
            return;
        }
        let hov = hover.is_some_and(|(hx, hy)| rect.contains(hx, hy));
        let bg = if primary {
            pal.accent
        } else if hov {
            pal.hover_overlay
        } else {
            pal.surface_bg
        };
        let fg = if primary { contrast_fg(pal.accent) } else { pal.text_main };
        fill_rounded(rt, rect, 8.0, bg);
        if !primary {
            draw_rounded(rt, rect, 8.0, 1.0, pal.border);
        }
        draw_text(rt, &f.ui_11, text, rect, fg, TextAlign::Center);
        hits.push(HitZone {
            rect,
            action: act,
            in_caption_bar: false,
        });
    };

    // Global page reload button positioned above tool sections
    if y + 26.0 <= panel_bottom - 6.0 {
        draw_action_btn(
            LogicalRect::new(inner_x, y, inner_w, 26.0),
            "Reload Halaman",
            true,
            HitAction::MobileSimReload,
            hits,
        );
        y += 32.0;
    }
    if y + 8.0 <= panel_bottom - 6.0 {
        draw_line(rt, inner_x, y, inner_x + inner_w, y, 1.0, pal.border);
        y += 8.0;
    }

    if y + 18.0 <= panel_bottom - 6.0 {
        draw_text(
            rt,
            &f.ui_12_bold,
            "Perangkat & Tampilan",
            LogicalRect::new(inner_x, y, inner_w, 18.0),
            pal.text_main,
            TextAlign::Left,
        );
        y += 20.0;
    }

    draw_dd_row(&mut y, "Perangkat", tab.mobile_sim.preset_label(), MobileSimDropdownKind::Device, hits);
    draw_dd_row(&mut y, "Orientasi", tab.mobile_sim.orientation.label(), MobileSimDropdownKind::Orientation, hits);
    draw_dd_row(&mut y, "User-Agent", tab.mobile_sim.ua_mode.label(), MobileSimDropdownKind::UaMode, hits);
    draw_dd_row(&mut y, "Skema Warna", tab.mobile_sim.color_scheme.label(), MobileSimDropdownKind::ColorScheme, hits);
    draw_dd_row(&mut y, "Skala Zoom", tab.mobile_sim.zoom_mode.label(), MobileSimDropdownKind::Zoom, hits);
    draw_dd_row(
        &mut y,
        "Keyboard",
        if tab.mobile_sim.virtual_keyboard { "Tampil" } else { "Tersembunyi" },
        MobileSimDropdownKind::Keyboard,
        hits,
    );

    let half_w = ((inner_w - 6.0) * 0.5).max(56.0);
    if y + 26.0 <= panel_bottom - 6.0 {
        draw_action_btn(
            LogicalRect::new(inner_x, y, half_w, 26.0),
            "Atur Custom",
            false,
            HitAction::MobileSimOpenCustomDevice,
            hits,
        );
        draw_action_btn(
            LogicalRect::new(inner_x + half_w + 6.0, y, inner_w - half_w - 6.0, 26.0),
            "Putar Layar",
            false,
            HitAction::MobileSimRotate,
            hits,
        );
        y += 32.0;
    }

    if y + 8.0 <= panel_bottom - 6.0 {
        draw_line(rt, inner_x, y, inner_x + inner_w, y, 1.0, pal.border);
        y += 8.0;
    }

    // Section: Lokasi GPS (Latitude / Longitude)
    if y + 18.0 <= panel_bottom - 6.0 {
        draw_icon(
            f,
            rt,
            IconKind::MapPin,
            LogicalRect::new(inner_x, y + 1.0, 16.0, 16.0),
            13.0,
            pal.accent,
        );
        draw_text(
            rt,
            &f.ui_12_bold,
            "Lokasi GPS",
            LogicalRect::new(inner_x + 20.0, y, inner_w - 20.0, 18.0),
            pal.text_main,
            TextAlign::Left,
        );
        y += 20.0;
    }

    draw_dd_row(&mut y, "Lokasi", tab.mobile_sim.geo.preset.label(), MobileSimDropdownKind::GeoPreset, hits);
    draw_dd_row(&mut y, "Radius Acak", tab.mobile_sim.geo.random_radius.label(), MobileSimDropdownKind::GeoRadius, hits);

    if y + 24.0 <= panel_bottom - 6.0 {
        let coords_r = LogicalRect::new(inner_x, y, inner_w, 22.0);
        fill_rounded(rt, coords_r, 6.0, pal.omnibox_bg);
        draw_rounded(rt, coords_r, 6.0, 1.0, pal.border);
        draw_text(
            rt,
            &f.ui_11,
            &tab.mobile_sim.geo.summary_text(),
            LogicalRect::new(coords_r.x + 8.0, coords_r.y, (coords_r.w - 16.0).max(20.0), coords_r.h),
            if tab.mobile_sim.geo.is_overriding() { pal.text_main } else { pal.text_muted },
            TextAlign::Left,
        );
        y += 28.0;
    }

    if y + 26.0 <= panel_bottom - 6.0 {
        draw_action_btn(
            LogicalRect::new(inner_x, y, half_w, 26.0),
            "Atur Koordinat",
            false,
            HitAction::MobileSimOpenCustomCoords,
            hits,
        );
        draw_action_btn(
            LogicalRect::new(inner_x + half_w + 6.0, y, inner_w - half_w - 6.0, 26.0),
            "Acak Lokasi",
            tab.mobile_sim.geo.is_overriding(),
            HitAction::MobileSimRandomizeGeo,
            hits,
        );
        y += 32.0;
    }

    if tab.mobile_sim.geo.is_overriding() && y + 26.0 <= panel_bottom - 6.0 {
        draw_action_btn(
            LogicalRect::new(inner_x, y, inner_w, 26.0),
            "Reset Lokasi",
            false,
            HitAction::MobileSimResetGeo,
            hits,
        );
    }
}

