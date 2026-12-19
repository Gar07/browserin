use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_body_workspaces(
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
    mut y: f32,
    mut unscroll_h: f32,
) -> (f32, f32) {
    if data.workspaces.is_empty() {
        let empty_card = LogicalRect::new(x, y + 4.0, card_w, 116.0);
        draw_empty_state_card(
            rt,
            f,
            pal,
            empty_card,
            IconKind::Layers,
            "Belum Ada Workspace (0)",
            "Simpan kombinasi tab aktif Anda untuk diluncurkan lagi 1 klik.",
        );
        unscroll_h += 126.0;
    } else {
        let grp_lbl = format!("Preset Tersimpan | {} workspace", data.workspaces.len());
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

        let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
            a: 0.45,
            ..pal.border
        };
        let row_h = 56.0_f32;
        let card_h = (data.workspaces.len() as f32) * row_h + 4.0;
        let group_card = LogicalRect::new(x, y, card_w, card_h);
        if group_card.y + group_card.h >= scroll_top && group_card.y <= area.y + area.h {
            fill_rounded(rt, group_card, 8.0, pal.surface_bg);
            draw_rounded(rt, group_card, 8.0, 1.0, pal.border);
        }

        for (idx, ws) in data.workspaces.iter().enumerate() {
            let ry = y + 2.0 + (idx as f32) * row_h;
            let row_r = LogicalRect::new(x + 2.0, ry, card_w - 4.0, row_h);
            if row_r.y + row_r.h >= scroll_top && row_r.y <= area.y + area.h {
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

                let del_r = LogicalRect::new(row_r.x + row_r.w - 32.0, ry + 15.0, 26.0, 26.0);
                let launch_r = LogicalRect::new(del_r.x - 66.0, ry + 14.0, 60.0, 28.0);
                let text_w = (launch_r.x - row_r.x - 16.0).max(60.0);

                draw_text(
                    rt,
                    &f.ui_12_bold,
                    &ws.name,
                    LogicalRect::new(row_r.x + 10.0, ry + 8.0, text_w, 18.0),
                    pal.text_main,
                    TextAlign::Left,
                );

                let mut role_pairs: Vec<(&str, &str)> = Vec::new();
                for ts in &ws.tabs {
                    if !role_pairs.iter().any(|(n, _)| *n == ts.profile_name.as_str()) {
                        role_pairs.push((ts.profile_name.as_str(), ts.profile_color.as_str()));
                    }
                }
                let mut dot_x = row_r.x + 10.0;
                for (_, col_hex) in role_pairs.iter().take(4) {
                    let c = parse_hex_color(col_hex, pal.accent);
                    fill_rounded(rt, LogicalRect::new(dot_x, ry + 33.0, 8.0, 8.0), 4.0, c);
                    dot_x += 11.0;
                }
                let role_names: Vec<&str> = role_pairs.iter().take(3).map(|(n, _)| *n).collect();
                let meta_txt = if role_names.is_empty() {
                    format!("{} tab", ws.tabs.len())
                } else if role_pairs.len() > 3 {
                    format!("{} tab | {}, ...", ws.tabs.len(), role_names.join(", "))
                } else {
                    format!("{} tab | {}", ws.tabs.len(), role_names.join(", "))
                };
                let meta_x = if role_pairs.is_empty() { row_r.x + 10.0 } else { dot_x + 3.0 };
                draw_text(
                    rt,
                    &f.ui_11,
                    &meta_txt,
                    LogicalRect::new(meta_x, ry + 29.0, (launch_r.x - meta_x - 6.0).max(30.0), 16.0),
                    pal.text_muted,
                    TextAlign::Left,
                );

                draw_btn(rt, f, pal, launch_r, "Buka", true, false, body_hover);
                draw_subtle_remove_btn(rt, f, pal, del_r, IconKind::Xmark, body_hover);
                push_clipped_hit(
                    &mut hits,
                    launch_r,
                    DrawerAction::WorkspaceLaunch(ws.id.clone()),
                    scroll_top,
                    area.y + area.h,
                );
                push_clipped_hit(
                    &mut hits,
                    del_r,
                    DrawerAction::WorkspaceDelete(ws.id.clone()),
                    scroll_top,
                    area.y + area.h,
                );
            }
        }
        unscroll_h += card_h + 10.0;
    }
    (y, unscroll_h)
}
