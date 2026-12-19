use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_body_history(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    area: LogicalRect,
    body_hover: Option<(f32, f32)>,
    data: &DrawerSnapshot,
    x: f32,
    card_w: f32,
    scroll_top: f32,
    hits: &mut Vec<DrawerHit>,
    tooltips: &mut Vec<DrawerTooltip>,
    mut y: f32,
    mut unscroll_h: f32,
) -> (f32, f32) {
    if data.is_ephemeral || data.history.is_empty() {
        let empty_card = LogicalRect::new(x, y + 4.0, card_w, 116.0);
        let (ico, heading, sub) = if data.is_ephemeral {
            (
                IconKind::ShieldOff,
                "Mode Ephemeral",
                "Riwayat penjelajahan tidak disimpan ke disk di tab sementara.",
            )
        } else if !data.history_query.is_empty() {
            (
                IconKind::Search,
                "Tidak Ada Hasil",
                "Coba kata kunci judul atau domain situs lainnya.",
            )
        } else {
            (
                IconKind::History,
                "Riwayat Kosong (0)",
                "Halaman yang Anda kunjungi di profil ini akan tercatat di sini.",
            )
        };
        draw_empty_state_card(rt, f, pal, empty_card, ico, heading, sub);
        unscroll_h += 126.0;
    } else {
        let shown_slice = &data.history[..data.history.len().min(150)];
        let groups = group_history_entries(
            shown_slice,
            data.now_ms,
            data.local_tz_offset_secs,
        );
        let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
            a: 0.45,
            ..pal.border
        };
        for (grp, items) in groups {
            let grp_lbl = format!("{} | {} halaman", grp.label(), items.len());
            if y + 22.0 >= scroll_top && y <= area.y + area.h {
                draw_text(
                    rt,
                    &f.ui_11,
                    &grp_lbl,
                    LogicalRect::new(x + 2.0, y, card_w - 4.0, 20.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
            }
            y += 22.0;
            unscroll_h += 22.0;

            let row_h = 46.0_f32;
            let card_h = (items.len() as f32) * row_h + 4.0;
            let group_card = LogicalRect::new(x, y, card_w, card_h);
            let card_vis = group_card.y + group_card.h >= scroll_top && group_card.y <= area.y + area.h;
            if card_vis {
                fill_rounded(rt, group_card, 8.0, pal.surface_bg);
                draw_rounded(rt, group_card, 8.0, 1.0, pal.border);
            }

            for (idx, (entry, meta)) in items.iter().enumerate() {
                let ry = y + 2.0 + (idx as f32) * row_h;
                let row_r = LogicalRect::new(x + 2.0, ry, card_w - 4.0, row_h);
                if row_r.y + row_r.h >= scroll_top && row_r.y <= area.y + area.h {
                    if idx > 0 {
                        draw_line(
                            rt,
                            x + 12.0,
                            ry,
                            x + card_w - 12.0,
                            ry,
                            1.0,
                            sep_col,
                        );
                    }
                    let row_hovered = body_hover.is_some_and(|(hx, hy)| row_r.contains(hx, hy));
                    if row_hovered {
                        fill_rounded(
                            rt,
                            LogicalRect::new(row_r.x + 3.0, row_r.y + 3.0, row_r.w - 6.0, row_r.h - 6.0),
                            6.0,
                            pal.hover_overlay,
                        );
                    }

                    let ico_box = LogicalRect::new(row_r.x + 9.0, ry + 11.0, 24.0, 24.0);
                    fill_rounded(rt, ico_box, 6.0, pal.panel_bg);
                    draw_icon(
                        f,
                        rt,
                        IconKind::Compass,
                        ico_box,
                        12.5,
                        if row_hovered { pal.accent } else { pal.text_muted },
                    );

                    let del_r = LogicalRect::new(row_r.x + row_r.w - 32.0, ry + 10.0, 26.0, 26.0);
                    let del_hovered = body_hover.is_some_and(|(hx, hy)| del_r.contains(hx, hy));
                    let text_x = ico_box.x + ico_box.w + 9.0;
                    let text_right_limit = if row_hovered { del_r.x - 4.0 } else { row_r.x + row_r.w - 10.0 };
                    let text_w = (text_right_limit - text_x).max(40.0);

                    let title_t = if entry.title.trim().is_empty() {
                        entry.url.as_str()
                    } else {
                        entry.title.as_str()
                    };
                    draw_text(
                        rt,
                        &f.ui_12_bold,
                        title_t,
                        LogicalRect::new(text_x, ry + 5.0, text_w, 18.0),
                        pal.text_main,
                        TextAlign::Left,
                    );
                    draw_text(
                        rt,
                        &f.ui_11,
                        meta,
                        LogicalRect::new(text_x, ry + 24.0, text_w, 16.0),
                        pal.text_muted,
                        TextAlign::Left,
                    );

                    if row_hovered {
                        if del_hovered {
                            fill_rounded(rt, del_r, 6.0, pal.surface_bg);
                        }
                        draw_icon(
                            f,
                            rt,
                            IconKind::Xmark,
                            del_r,
                            11.0,
                            if del_hovered { pal.danger } else { pal.text_muted },
                        );
                    }
                    push_clipped_hit(
                        &mut hits,
                        del_r,
                        DrawerAction::HistoryDelete(entry.url.clone()),
                        scroll_top,
                        area.y + area.h,
                    );
                    let open_r = LogicalRect::new(row_r.x, ry, (del_r.x - row_r.x - 2.0).max(20.0), row_h);
                    push_clipped_hit(
                        &mut hits,
                        open_r,
                        DrawerAction::HistoryOpen(entry.url.clone()),
                        scroll_top,
                        area.y + area.h,
                    );
                    push_clipped_tooltip(
                        &mut tooltips,
                        open_r,
                        "hist_url",
                        entry.url.clone(),
                        scroll_top,
                        area.y + area.h,
                    );
                }
            }
            y += card_h + 10.0;
            unscroll_h += card_h + 10.0;
        }
    }
    (y, unscroll_h)
}
