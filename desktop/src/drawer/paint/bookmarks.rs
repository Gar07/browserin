use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_body_bookmarks(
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
    if let Some(note) = data.bookmark_notice.as_deref() {
        let nr = LogicalRect::new(x, y, card_w, 28.0);
        if nr.y + nr.h >= scroll_top && nr.y <= clip_bottom {
            fill_rounded(rt, nr, 6.0, pal.surface_bg);
            draw_rounded(rt, nr, 6.0, 1.0, pal.border);
            draw_text(
                rt,
                &f.ui_11,
                note,
                LogicalRect::new(nr.x + 10.0, nr.y, (nr.w - 20.0).max(20.0), nr.h),
                pal.ok,
                TextAlign::Left,
            );
        }
        y += 36.0;
        unscroll_h += 36.0;
    }
    if data.bookmarks.is_empty() {
        let empty_card = LogicalRect::new(x, y + 4.0, card_w, 116.0);
        let has_filter = !data.bookmark_query.trim().is_empty()
            || data.bookmark_filter == BookmarkScopeFilter::ActiveProfile;
        let (ico, heading, sub) = if has_filter {
            (
                IconKind::Search,
                "Tidak Ada Hasil (0)",
                "Ubah kata kunci cari atau pilih filter Semua.",
            )
        } else {
            (
                IconKind::Bookmark,
                "Bookmark Kosong (0)",
                "Tekan Ctrl+D atau klik bintang di Address Bar untuk menyimpan situs.",
            )
        };
        draw_empty_state_card(rt, f, pal, empty_card, ico, heading, sub);
        unscroll_h += 126.0;
    } else {
        let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
            a: 0.45,
            ..pal.border
        };
        let mut grouped: Vec<(&str, Vec<&BookmarkEntry>)> = Vec::new();
        for bm in &data.bookmarks {
            if let Some((_, items)) = grouped.iter_mut().find(|(f, _)| *f == bm.folder.as_str()) {
                items.push(bm);
            } else {
                grouped.push((bm.folder.as_str(), vec![bm]));
            }
        }
        for (folder, items) in grouped {
            let hdr_lbl = format!("{folder} | {} link", items.len());
            if y + 22.0 >= scroll_top && y <= clip_bottom {
                draw_icon(
                    f,
                    rt,
                    IconKind::Folder,
                    LogicalRect::new(x + 2.0, y + 3.0, 14.0, 14.0),
                    12.0,
                    pal.text_muted,
                );
                draw_text(
                    rt,
                    &f.ui_11,
                    &hdr_lbl,
                    LogicalRect::new(x + 20.0, y, (card_w - 24.0).max(40.0), 20.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
            }
            y += 22.0;
            unscroll_h += 22.0;

            let row_h = 48.0_f32;
            let card_h = (items.len() as f32) * row_h + 4.0;
            let group_card = LogicalRect::new(x, y, card_w, card_h);
            if group_card.y + group_card.h >= scroll_top && group_card.y <= clip_bottom {
                fill_rounded(rt, group_card, 8.0, pal.surface_bg);
                draw_rounded(rt, group_card, 8.0, 1.0, pal.border);
            }
            for (idx, bm) in items.iter().enumerate() {
                let ry = y + 2.0 + (idx as f32) * row_h;
                let row_r = LogicalRect::new(x + 2.0, ry, card_w - 4.0, row_h);
                if row_r.y + row_r.h >= scroll_top && row_r.y <= clip_bottom {
                    if idx > 0 {
                        draw_line(rt, x + 12.0, ry, x + card_w - 12.0, ry, 1.0, sep_col);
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
                    let target_prof = bm.target_profile_id.as_deref().and_then(|pid| {
                        data.profiles.iter().find(|p| p.id == pid)
                    });
                    let ico_box = LogicalRect::new(row_r.x + 9.0, ry + 12.0, 24.0, 24.0);
                    fill_rounded(rt, ico_box, 6.0, pal.panel_bg);
                    draw_icon(
                        f,
                        rt,
                        IconKind::StarFilled,
                        ico_box,
                        12.5,
                        target_prof
                            .map(|p| parse_hex_color(&p.color, pal.accent))
                            .unwrap_or(pal.accent),
                    );

                    let more_r = LogicalRect::new(row_r.x + row_r.w - 32.0, ry + 11.0, 26.0, 26.0);
                    if body_hover.is_some_and(|(hx, hy)| more_r.contains(hx, hy)) {
                        fill_rounded(rt, more_r, 6.0, pal.surface_bg);
                    }
                    draw_icon(f, rt, IconKind::MoreVert, more_r, 13.5, pal.text_main);
                    push_clipped_hit(
                        &mut hits,
                        more_r,
                        DrawerAction::BookmarkMenu(bm.id.clone()),
                        scroll_top,
                        clip_bottom,
                    );

                    let text_x = ico_box.x + ico_box.w + 9.0;
                    let mut title_right = more_r.x - 4.0;
                    if let Some(tp) = target_prof {
                        let short: String = tp.name.chars().take(7).collect();
                        let pw = (measure_text_width(&f.dwrite, &f.ui_10_bold, &short) + 10.0)
                            .clamp(28.0, 66.0);
                        let pr = LogicalRect::new(title_right - pw, ry + 7.0, pw, 16.0);
                        let pcol = parse_hex_color(&tp.color, pal.accent);
                        draw_small_pill(rt, f, pr, &short, pcol, contrast_fg(pcol), None);
                        title_right = pr.x - 5.0;
                    }
                    let title_w = (title_right - text_x).max(40.0);
                    let url_w = (more_r.x - text_x - 4.0).max(40.0);
                    draw_text(
                        rt,
                        &f.ui_12_bold,
                        &bm.title,
                        LogicalRect::new(text_x, ry + 6.0, title_w, 18.0),
                        pal.text_main,
                        TextAlign::Left,
                    );
                    draw_text(
                        rt,
                        &f.ui_11,
                        &bm.url,
                        LogicalRect::new(text_x, ry + 25.0, url_w, 16.0),
                        pal.text_muted,
                        TextAlign::Left,
                    );
                    push_clipped_hit(
                        &mut hits,
                        LogicalRect::new(row_r.x, ry, (more_r.x - row_r.x).max(20.0), row_h),
                        DrawerAction::BookmarkOpen(bm.id.clone()),
                        scroll_top,
                        clip_bottom,
                    );
                    push_clipped_tooltip(
                        &mut tooltips,
                        LogicalRect::new(text_x, ry + 4.0, url_w, row_h - 8.0),
                        "bm_item",
                        bm.url.clone(),
                        scroll_top,
                        clip_bottom,
                    );
                }
            }
            y += card_h + 10.0;
            unscroll_h += card_h + 10.0;
        }
    }
    (y, unscroll_h)
}
