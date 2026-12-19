use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_body_devtools(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    area: LogicalRect,
    hover: Option<(f32, f32)>,
    scroll_y: f32,
    scroll_bottom_y: f32,
    data: &DrawerSnapshot,
    x: f32,
    card_w: f32,
    pad: f32,
    scroll_top: f32,
    body_bottom: f32,
    hits: &mut Vec<DrawerHit>,
    tooltips: &mut Vec<DrawerTooltip>,
    y: f32,
    mut unscroll_h: f32,
    mut top_max_scroll_override: Option<f32>,
    mut bottom_max_scroll: f32,
    mut out_split_y: Option<f32>,
) -> (f32, Option<f32>, f32, Option<f32>) {
    let mut active_config_tools: Vec<DevToolId> = Vec::new();
    if data.dev_dual_view_active {
        active_config_tools.push(DevToolId::DualView);
    }
    let geom = compute_toolbox_split_geometry(
        area.x,
        area.w,
        scroll_top,
        body_bottom,
        !active_config_tools.is_empty(),
    );
    out_split_y = geom.split_y;

    let tools = filter_dev_tools(&data.dev_query);
    let top_clip = geom.top_clip;
    let top_clip_bottom = top_clip.y + top_clip.h;
    let top_hover = hover.filter(|&(_, hy)| hy >= top_clip.y && hy <= top_clip_bottom);

    unsafe {
        rt.PushAxisAlignedClip(
            &top_clip.to_d2d(),
            windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        );
    }

    let tile_rects = compute_toolbox_grid_rects(x, card_w, y, tools.len());
    let mut top_unscroll = pad * 2.0;
    if tools.is_empty() {
        let empty_r = LogicalRect::new(x, y, card_w, 84.0);
        if empty_r.y + empty_r.h >= top_clip.y && empty_r.y <= top_clip_bottom {
            fill_rounded(rt, empty_r, 8.0, pal.surface_bg);
            draw_rounded(rt, empty_r, 8.0, 1.0, pal.border);
            draw_icon(
                f,
                rt,
                IconKind::Toolbox,
                LogicalRect::new(empty_r.x + (card_w - 24.0) * 0.5, empty_r.y + 14.0, 24.0, 24.0),
                20.0,
                pal.text_muted,
            );
            draw_text(
                rt,
                &f.ui_12,
                "0 alat ditemukan",
                LogicalRect::new(empty_r.x + 12.0, empty_r.y + 46.0, card_w - 24.0, 20.0),
                pal.text_muted,
                TextAlign::Center,
            );
        }
        top_unscroll += 84.0;
    } else {
        let rows_cnt = tools.len().div_ceil(2);
        top_unscroll += rows_cnt as f32 * 70.0 + (rows_cnt.saturating_sub(1)) as f32 * 8.0;
        for (tool, tr) in tools.iter().zip(tile_rects.iter()) {
            let is_active = match tool.id {
                DevToolId::DualView => data.dev_dual_view_active,
                DevToolId::MobileSimulator => data.dev_mobile_sim_active,
                DevToolId::DevTools => false,
            };
            if tr.y + tr.h >= top_clip.y && tr.y <= top_clip_bottom {
                let hovered = top_hover.is_some_and(|(hx, hy)| tr.contains(hx, hy));
                let bg = if hovered { pal.hover_overlay } else { pal.surface_bg };
                let brd = if is_active { pal.accent } else { pal.border };
                fill_rounded(rt, *tr, 8.0, bg);
                draw_rounded(rt, *tr, 8.0, if is_active { 1.4 } else { 1.0 }, brd);

                let ico = match tool.id {
                    DevToolId::DualView => IconKind::ResponsiveSplit,
                    DevToolId::MobileSimulator => IconKind::Smartphone,
                    DevToolId::DevTools => IconKind::Code,
                };
                let ico_col = if is_active { pal.accent } else { pal.text_main };
                draw_icon(
                    f,
                    rt,
                    ico,
                    LogicalRect::new(tr.x + 10.0, tr.y + 9.0, 20.0, 20.0),
                    16.0,
                    ico_col,
                );

                let status_lbl = if is_active { "Aktif" } else { "Siap" };
                let st_w = if is_active { 40.0 } else { 36.0 };
                let st_r = LogicalRect::new(tr.x + tr.w - st_w - 8.0, tr.y + 10.0, st_w, 17.0);
                let st_bg = if is_active { pal.accent } else { pal.omnibox_bg };
                let st_fg = if is_active { contrast_fg(pal.accent) } else { pal.text_muted };
                fill_rounded(rt, st_r, 6.0, st_bg);
                if !is_active {
                    draw_rounded(rt, st_r, 6.0, 1.0, pal.border);
                }
                draw_text(rt, &f.ui_10_bold, status_lbl, st_r, st_fg, TextAlign::Center);

                draw_text(
                    rt,
                    &f.ui_12_bold,
                    tool.title,
                    LogicalRect::new(tr.x + 10.0, tr.y + 33.0, tr.w - 18.0, 18.0),
                    pal.text_main,
                    TextAlign::Left,
                );
                draw_text(
                    rt,
                    &f.ui_11,
                    tool.summary,
                    LogicalRect::new(tr.x + 10.0, tr.y + 50.0, tr.w - 18.0, 15.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
            }
            push_clipped_hit(
                &mut hits,
                *tr,
                DrawerAction::DevToggleTool(tool.id),
                top_clip.y,
                top_clip_bottom,
            );
        }
    }

    let top_max = (top_unscroll - top_clip.h).max(0.0);
    if top_max > 0.5 && top_clip.h > 20.0 && geom.split_y.is_some() {
        let track_h = top_clip.h - 8.0;
        let thumb_h = ((top_clip.h / top_unscroll) * track_h).clamp(24.0, track_h);
        let thumb_y = top_clip.y + 4.0 + (scroll_y.clamp(0.0, top_max) / top_max) * (track_h - thumb_h);
        fill_rounded(
            rt,
            LogicalRect::new(area.x + area.w - 6.0, thumb_y, 3.5, thumb_h),
            1.75,
            pal.border,
        );
    }

    unsafe {
        rt.PopAxisAlignedClip();
    }

    if let (Some(split_y), Some(bot_hdr), Some(bot_tab_r), Some(bot_clip)) =
        (geom.split_y, geom.bot_header, geom.bot_tab_strip, geom.bot_clip)
    {
        top_max_scroll_override = Some(top_max);
        unscroll_h = 0.0;

        draw_line(rt, area.x + 1.0, split_y, area.x + area.w, split_y, 1.0, pal.border);
        fill_rect(rt, bot_hdr, pal.surface_bg);
        draw_text(
            rt,
            &f.ui_12_bold,
            "Konfigurasi Space",
            LogicalRect::new(bot_hdr.x + 12.0, bot_hdr.y, bot_hdr.w - 24.0, bot_hdr.h),
            pal.text_muted,
            TextAlign::Left,
        );
        draw_line(
            rt,
            area.x + 1.0,
            bot_hdr.y + bot_hdr.h,
            area.x + area.w,
            bot_hdr.y + bot_hdr.h,
            1.0,
            pal.border,
        );

        // Horizontal configuration tabs matching Unduhan subtab style
        let tab_rects = compute_subtab_rects_dyn(
            bot_tab_r.x,
            bot_tab_r.w,
            bot_tab_r.y,
            bot_tab_r.h,
            active_config_tools.len(),
        );
        fill_rect(
            rt,
            LogicalRect::new(bot_tab_r.x + 1.0, bot_tab_r.y, (bot_tab_r.w - 1.0).max(1.0), bot_tab_r.h),
            pal.surface_bg,
        );
        let tab_hover = hover.filter(|&(_, hy)| hy >= bot_tab_r.y && hy <= bot_tab_r.y + bot_tab_r.h);
        let selected_tool = if active_config_tools.contains(&data.dev_active_config_tab) {
            data.dev_active_config_tab
        } else {
            active_config_tools[0]
        };
        let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
            a: 0.35,
            ..pal.text_muted
        };
        for (idx, (tid, tr)) in active_config_tools.iter().zip(tab_rects.iter()).enumerate() {
            let active = *tid == selected_tool;
            let hovered = tab_hover.is_some_and(|(hx, hy)| tr.contains(hx, hy));
            if active {
                fill_rect(rt, *tr, pal.panel_bg);
                fill_rect(rt, LogicalRect::new(tr.x, bot_tab_r.y, tr.w, 2.5), pal.accent);
                if idx > 0 {
                    draw_line(rt, tr.x + 0.5, bot_tab_r.y, tr.x + 0.5, bot_tab_r.y + bot_tab_r.h, 1.0, pal.border);
                }
                if idx + 1 < tab_rects.len() {
                    draw_line(rt, tr.x + tr.w - 0.5, bot_tab_r.y, tr.x + tr.w - 0.5, bot_tab_r.y + bot_tab_r.h, 1.0, pal.border);
                }
            } else {
                if hovered {
                    fill_rect(rt, LogicalRect::new(tr.x, bot_tab_r.y, tr.w, bot_tab_r.h - 1.0), pal.hover_overlay);
                }
                draw_line(rt, tr.x, bot_tab_r.y + bot_tab_r.h - 0.5, tr.x + tr.w, bot_tab_r.y + bot_tab_r.h - 0.5, 1.0, pal.border);
                if idx + 1 < tab_rects.len() && active_config_tools[idx + 1] != selected_tool {
                    draw_line(rt, tr.x + tr.w - 0.5, bot_tab_r.y + 8.0, tr.x + tr.w - 0.5, bot_tab_r.y + bot_tab_r.h - 8.0, 1.0, sep_col);
                }
            }
            let lbl = match tid {
                DevToolId::DualView => "Dual-View",
                DevToolId::MobileSimulator => "Mobile Sim",
                DevToolId::DevTools => "DevTools",
            };
            draw_text(
                rt,
                if active { &f.ui_12_bold } else { &f.ui_12 },
                lbl,
                *tr,
                if active { pal.text_main } else { pal.text_muted },
                TextAlign::Center,
            );
            hits.push(DrawerHit {
                rect: *tr,
                action: DrawerAction::DevSelectConfigTab(*tid),
            });
        }

        // Bottom pane clipped scrollable config body
        let bot_clip_bottom = bot_clip.y + bot_clip.h;
        let bot_hover = hover.filter(|&(_, hy)| hy >= bot_clip.y && hy <= bot_clip_bottom);
        unsafe {
            rt.PushAxisAlignedClip(
                &bot_clip.to_d2d(),
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }

        let mut by = bot_clip.y + pad - scroll_bottom_y.max(0.0);
        let mut bot_unscroll = pad * 2.0;

        if selected_tool == DevToolId::DualView {
            let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                a: 0.45,
                ..pal.border
            };
            let desk_lbl = format!(
                "{} - {}%",
                data.dev_split_config.desktop_preset.label(),
                data.dev_desktop_zoom_pct
            );
            let vp_h = draw_setting_group_card(
                rt,
                f,
                pal,
                x,
                by,
                card_w,
                "Preset Viewport",
                None,
                vec![
                    SettingGroupRow {
                        label: "Desktop",
                        tooltip_key: "dv_desktop",
                        tooltip: "Pilih lebar target viewport Desktop untuk simulasi responsif.".into(),
                        value: desk_lbl,
                        badge_color: None,
                        dropdown: DropdownKind::DualViewDesktopPreset,
                    },
                    SettingGroupRow {
                        label: "Mobile",
                        tooltip_key: "dv_mobile",
                        tooltip: "Pilih lebar perangkat Mobile untuk simulasi responsif.".into(),
                        value: data.dev_split_config.mobile_preset.label().into(),
                        badge_color: None,
                        dropdown: DropdownKind::DualViewMobilePreset,
                    },
                ],
                bot_clip.y,
                bot_clip_bottom,
                bot_hover,
                &mut hits,
                &mut tooltips,
            );
            by += vp_h + 10.0;
            bot_unscroll += vp_h + 10.0;

            // Card 2: Sinkronisasi & Emulasi
            let sync_items = [
                ("Mobile UA", data.dev_split_config.mobile_ua, DrawerAction::DevSplitToggleMobileUa, "Gunakan User-Agent Android mobile pada pane Mobile."),
                ("Sync Scroll", data.dev_split_config.sync_scroll, DrawerAction::DevSplitToggleSyncScroll, "Gulir halaman bersamaan di pane Desktop dan Mobile."),
                ("Sync Input", data.dev_split_config.sync_input, DrawerAction::DevSplitToggleSyncInput, "Sinkronkan ketikan input antar pane."),
                ("Sync Click", data.dev_split_config.sync_click, DrawerAction::DevSplitToggleSyncClick, "Tiru klik antar pane (berisiko double POST pada tombol aksi)."),
            ];
            let sync_card_h = 34.0 + sync_items.len() as f32 * 32.0 + 4.0;
            let sync_card = LogicalRect::new(x, by, card_w, sync_card_h);
            if sync_card.y + sync_card.h >= bot_clip.y && sync_card.y <= bot_clip_bottom {
                fill_rounded(rt, sync_card, 8.0, pal.surface_bg);
                draw_rounded(rt, sync_card, 8.0, 1.0, pal.border);
                draw_text(
                    rt,
                    &f.ui_12_bold,
                    "Sinkronisasi & Emulasi",
                    LogicalRect::new(sync_card.x + 12.0, sync_card.y + 8.0, card_w - 24.0, 18.0),
                    pal.text_main,
                    TextAlign::Left,
                );
                for (idx, (lbl, checked, act, tip)) in sync_items.into_iter().enumerate() {
                    let ry = sync_card.y + 34.0 + idx as f32 * 32.0;
                    if idx > 0 {
                        draw_line(rt, sync_card.x + 12.0, ry, sync_card.x + card_w - 12.0, ry, 1.0, sep_col);
                    }
                    let row_r = LogicalRect::new(sync_card.x + 8.0, ry + 2.0, card_w - 16.0, 28.0);
                    if bot_hover.is_some_and(|(hx, hy)| row_r.contains(hx, hy)) {
                        fill_rounded(rt, row_r, 6.0, pal.hover_overlay);
                    }
                    let lbl_r = LogicalRect::new(sync_card.x + 14.0, ry + 4.0, card_w - 56.0, 24.0);
                    draw_text(rt, &f.ui_11, lbl, lbl_r, pal.text_main, TextAlign::Left);
                    let tip_key = match idx {
                        0 => "dv_ua",
                        1 => "dv_scroll",
                        2 => "dv_input",
                        _ => "dv_click",
                    };
                    push_clipped_tooltip(&mut tooltips, lbl_r, tip_key, tip.into(), bot_clip.y, bot_clip_bottom);

                    let chk_r = LogicalRect::new(sync_card.x + card_w - 30.0, ry + 8.0, 16.0, 16.0);
                    if checked {
                        fill_rounded(rt, chk_r, 4.0, pal.accent);
                        draw_icon(f, rt, IconKind::Check, chk_r, 11.0, contrast_fg(pal.accent));
                    } else {
                        fill_rounded(rt, chk_r, 4.0, pal.omnibox_bg);
                        draw_rounded(rt, chk_r, 4.0, 1.0, pal.border);
                    }
                    push_clipped_hit(&mut hits, row_r, act, bot_clip.y, bot_clip_bottom);
                }
            }
            by += sync_card_h + 10.0;
            bot_unscroll += sync_card_h + 10.0;

            // Actions Row: Buka DevTools + Matikan
            let act_h = 32.0_f32;
            let half_w = ((card_w - 8.0) * 0.5).max(80.0);
            let dt_r = LogicalRect::new(x, by, half_w, act_h);
            let off_r = LogicalRect::new(x + half_w + 8.0, by, card_w - half_w - 8.0, act_h);
            if by + act_h >= bot_clip.y && by <= bot_clip_bottom {
                if data.dev_can_devtools {
                    draw_btn(rt, f, pal, dt_r, "Buka DevTools", false, false, bot_hover);
                    push_clipped_hit(&mut hits, dt_r, DrawerAction::DevOpenDevTools, bot_clip.y, bot_clip_bottom);
                } else {
                    draw_disabled_btn(rt, f, pal, dt_r, "Buka DevTools");
                }
                draw_btn(rt, f, pal, off_r, "Matikan", false, true, bot_hover);
                push_clipped_hit(
                    &mut hits,
                    off_r,
                    DrawerAction::DevToggleTool(DevToolId::DualView),
                    bot_clip.y,
                    bot_clip_bottom,
                );
            }
            bot_unscroll += act_h;
        }

        bottom_max_scroll = (bot_unscroll - bot_clip.h).max(0.0);
        if bottom_max_scroll > 0.5 && bot_clip.h > 20.0 {
            let track_h = bot_clip.h - 8.0;
            let thumb_h = ((bot_clip.h / bot_unscroll) * track_h).clamp(24.0, track_h);
            let thumb_y = bot_clip.y + 4.0 + (scroll_bottom_y.clamp(0.0, bottom_max_scroll) / bottom_max_scroll) * (track_h - thumb_h);
            fill_rounded(
                rt,
                LogicalRect::new(area.x + area.w - 6.0, thumb_y, 3.5, thumb_h),
                1.75,
                pal.border,
            );
        }
        unsafe {
            rt.PopAxisAlignedClip();
        }
    } else {
        unscroll_h = top_unscroll;
    }
    (unscroll_h, top_max_scroll_override, bottom_max_scroll, out_split_y)
}
