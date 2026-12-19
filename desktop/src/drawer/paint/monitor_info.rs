use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_monitor_info(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    body_hover: Option<(f32, f32)>,
    data: &DrawerSnapshot,
    x: f32,
    card_w: f32,
    scroll_top: f32,
    clip_bottom: f32,
    hits: &mut Vec<DrawerHit>,
    tooltips: &mut Vec<DrawerTooltip>,
    mut y: f32,
    mut unscroll_h: f32,
) -> (f32, f32) {
    // Memory card
    let tab_rows_h = if data.tabs.is_empty() {
        22.0
    } else {
        (data.tabs.len() as f32) * 26.0
    };
    let mem_card = LogicalRect::new(x, y, card_w, 54.0 + tab_rows_h);
    if mem_card.y + mem_card.h >= scroll_top && mem_card.y <= clip_bottom {
        fill_rounded(rt, mem_card, 8.0, pal.surface_bg);
        draw_rounded(rt, mem_card, 8.0, 1.0, pal.border);
        draw_text(
            rt,
            &f.ui_12_bold,
            "Memori WebView2",
            LogicalRect::new(mem_card.x + 12.0, mem_card.y + 8.0, card_w - 24.0, 18.0),
            pal.text_main,
            TextAlign::Left,
        );
        let awake = data.tabs.iter().filter(|t| !t.is_sleeping).count();
        let sleeping = data.tabs.len().saturating_sub(awake);
        let mem_summary = if sleeping > 0 {
            format!("Total: {} MB | {} aktif | {} sleep", data.total_memory_mb, awake, sleeping)
        } else {
            format!("Total: {} MB | {} tab aktif", data.total_memory_mb, awake)
        };
        draw_text(
            rt,
            &f.ui_11,
            &mem_summary,
            LogicalRect::new(mem_card.x + 12.0, mem_card.y + 27.0, card_w - 24.0, 17.0),
            pal.text_muted,
            TextAlign::Left,
        );
        if data.tabs.is_empty() {
            draw_text(
                rt,
                &f.ui_11,
                "Tidak ada tab terbuka (0).",
                LogicalRect::new(mem_card.x + 12.0, mem_card.y + 48.0, card_w - 24.0, 18.0),
                pal.text_muted,
                TextAlign::Left,
            );
        } else {
            let mut ty = mem_card.y + 49.0;
            for t in &data.tabs {
                if ty + 22.0 >= scroll_top && ty <= clip_bottom {
                    let dot_col = parse_hex_color(&t.profile_color, pal.accent);
                    fill_rounded(rt, LogicalRect::new(mem_card.x + 12.0, ty + 7.0, 8.0, 8.0), 4.0, dot_col);

                    let lbl = if t.title.trim().is_empty() { &t.url } else { &t.title };
                    draw_text(
                        rt,
                        &f.ui_11,
                        lbl,
                        LogicalRect::new(mem_card.x + 26.0, ty + 1.0, card_w - 152.0, 20.0),
                        pal.text_main,
                        TextAlign::Left,
                    );
                    let mem_t = t
                        .memory_mb
                        .map(|m| format!("{m} MB"))
                        .unwrap_or_else(|| if t.is_sleeping { "Sleep".into() } else { "0 MB".into() });
                    draw_text(
                        rt,
                        &f.ui_11,
                        &mem_t,
                        LogicalRect::new(mem_card.x + card_w - 122.0, ty + 1.0, 54.0, 20.0),
                        pal.text_muted,
                        TextAlign::Right,
                    );
                    if !t.is_sleeping {
                        let slp = LogicalRect::new(mem_card.x + card_w - 60.0, ty + 1.0, 48.0, 20.0);
                        draw_anchor_link(rt, f, pal, slp, "Sleep", false, body_hover, TextAlign::Right);
                        push_clipped_hit(
                            &mut hits,
                            slp,
                            DrawerAction::TabSleep(t.id.clone()),
                            scroll_top,
                            clip_bottom,
                        );
                    }
                }
                ty += 26.0;
            }
        }
    }
    y += mem_card.h + 10.0;
    unscroll_h += mem_card.h + 10.0;

    // Updater & Version card
    let has_prog = data.update_percent.is_some();
    let up_card_h = if has_prog { 126.0 } else { 114.0 };
    let up_card = LogicalRect::new(x, y, card_w, up_card_h);
    if up_card.y + up_card.h >= scroll_top && up_card.y <= clip_bottom {
        fill_rounded(rt, up_card, 8.0, pal.surface_bg);
        draw_rounded(rt, up_card, 8.0, 1.0, pal.border);
        draw_text(
            rt,
            &f.ui_12_bold,
            "Versi & Pembaruan",
            LogicalRect::new(up_card.x + 12.0, up_card.y + 8.0, card_w - 24.0, 18.0),
            pal.text_main,
            TextAlign::Left,
        );
        draw_text(
            rt,
            &f.ui_11,
            &format!("Browserin v{} | WebView2 {}", env!("CARGO_PKG_VERSION"), data.webview2_version),
            LogicalRect::new(up_card.x + 12.0, up_card.y + 28.0, card_w - 24.0, 18.0),
            pal.text_muted,
            TextAlign::Left,
        );
        let mut status_y = up_card.y + 49.0;
        if let Some(pct) = data.update_percent {
            let bar_bg = LogicalRect::new(up_card.x + 12.0, up_card.y + 50.0, card_w - 24.0, 6.0);
            fill_rounded(rt, bar_bg, 3.0, pal.omnibox_bg);
            let fill_w = (bar_bg.w * (pct as f32 / 100.0)).max(4.0);
            fill_rounded(rt, LogicalRect::new(bar_bg.x, bar_bg.y, fill_w, 6.0), 3.0, pal.accent);
            status_y += 12.0;
        }
        draw_text(
            rt,
            &f.ui_11,
            &data.update_status,
            LogicalRect::new(up_card.x + 12.0, status_y, card_w - 24.0, 18.0),
            pal.text_muted,
            TextAlign::Left,
        );
        let lnk_y = up_card.y + up_card_h - 32.0;
        let show_install = data
            .update_result
            .as_ref()
            .is_some_and(|u| u.available && u.download_url.is_some());
        let chk_tw = measure_text_width(&f.dwrite, &f.ui_11, "Cek Pembaruan");
        let ins_tw = if show_install {
            measure_text_width(&f.dwrite, &f.ui_11, "Pasang Update")
        } else {
            0.0
        };
        let (chk_r, ins_r_opt) = compute_info_update_link_rects(
            up_card.x,
            lnk_y,
            chk_tw,
            ins_tw,
            show_install,
        );
        draw_anchor_link(rt, f, pal, chk_r, "Cek Pembaruan", false, body_hover, TextAlign::Left);
        push_clipped_hit(&mut hits, chk_r, DrawerAction::CheckUpdate, scroll_top, clip_bottom);

        if let Some(ins_r) = ins_r_opt {
            draw_anchor_link(rt, f, pal, ins_r, "Pasang Update", false, body_hover, TextAlign::Left);
            push_clipped_hit(&mut hits, ins_r, DrawerAction::InstallUpdate, scroll_top, clip_bottom);
        }
    }
    y += up_card.h + 10.0;
    unscroll_h += up_card.h + 10.0;

    // Browser Default (Windows) card
    let db_sub = format!(
        "Status: {} | HTTP, HTTPS & HTML",
        data.default_browser_status.label()
    );
    let db_card_h = draw_setting_group_card(
        rt,
        f,
        pal,
        x,
        y,
        card_w,
        "Browser Default (Windows)",
        Some(&db_sub),
        vec![SettingGroupRow {
            label: "Tautan Eksternal",
            tooltip_key: "set_ext_link",
            tooltip: "Pilih profil pembuka saat tautan atau file HTML dibuka dari aplikasi lain.".into(),
            value: data.prefs.external_link_target.label().into(),
            badge_color: None,
            dropdown: DropdownKind::ExternalLinkTarget,
        }],
        scroll_top,
        clip_bottom,
        body_hover,
        &mut hits,
        &mut tooltips,
    );
    y += db_card_h + 8.0;
    unscroll_h += db_card_h + 8.0;

    let (pri_r, db_primary_lbl, unreg_opt) =
        compute_default_browser_action_layout(x, y, card_w, data.default_browser_status);
    let db_btn_h = pri_r.h;
    if y + db_btn_h >= scroll_top && y <= clip_bottom {
        draw_btn(rt, f, pal, pri_r, db_primary_lbl, true, false, body_hover);
        push_clipped_hit(
            &mut hits,
            pri_r,
            DrawerAction::DefaultBrowserOpenSettings,
            scroll_top,
            clip_bottom,
        );
        if let Some((unreg_r, unreg_lbl)) = unreg_opt {
            draw_btn(rt, f, pal, unreg_r, unreg_lbl, false, true, body_hover);
            push_clipped_hit(
                &mut hits,
                unreg_r,
                DrawerAction::DefaultBrowserUnregister,
                scroll_top,
                clip_bottom,
            );
        }
    }
    y += db_btn_h;
    unscroll_h += db_btn_h;

    if let Some(msg) = data.default_browser_notice.as_deref() {
        y += 6.0;
        unscroll_h += 6.0;
        let msg_r = LogicalRect::new(x + 4.0, y, card_w - 8.0, 18.0);
        if msg_r.y + msg_r.h >= scroll_top && msg_r.y <= clip_bottom {
            draw_text(rt, &f.ui_11, msg, msg_r, pal.text_muted, TextAlign::Left);
        }
        unscroll_h += 18.0;
    }
    (y, unscroll_h)
}
