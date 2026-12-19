use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_body_profiles(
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
    let filtered_profiles = filter_profiles(&data.profiles, &data.profile_query);
    if filtered_profiles.is_empty() {
        let empty_card = LogicalRect::new(x, y + 4.0, card_w, 116.0);
        let (ico, heading, sub) = if data.profiles.is_empty() {
            (
                IconKind::Users,
                "Belum Ada Profil (0)",
                "Buat profil peran untuk memisahkan cookies dan sesi login.",
            )
        } else {
            (
                IconKind::Search,
                "Tidak Ada Hasil (0)",
                "Coba kata kunci nama profil, URL default, atau DNS/Proxy.",
            )
        };
        draw_empty_state_card(rt, f, pal, empty_card, ico, heading, sub);
        unscroll_h += 126.0;
    } else {
        let open_tabs_total: usize = filtered_profiles.iter().map(|p| p.open_tab_count).sum();
        let grp_lbl = format!(
            "Daftar Profil | {} profil | {} tab",
            filtered_profiles.len(),
            open_tabs_total
        );
        if y + 22.0 >= scroll_top && y <= clip_bottom {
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
        let row_heights: Vec<f32> = filtered_profiles
            .iter()
            .map(|p| {
                if p.default_url.as_ref().is_some_and(|u| !u.trim().is_empty()) {
                    62.0
                } else {
                    52.0
                }
            })
            .collect();
        let card_h = row_heights.iter().sum::<f32>() + 4.0;
        let group_card = LogicalRect::new(x, y, card_w, card_h);
        if group_card.y + group_card.h >= scroll_top && group_card.y <= clip_bottom {
            fill_rounded(rt, group_card, 8.0, pal.surface_bg);
            draw_rounded(rt, group_card, 8.0, 1.0, pal.border);
        }

        let mut ry = y + 2.0;
        for (idx, prof) in filtered_profiles.iter().enumerate() {
            let row_h = row_heights[idx];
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

                let dot_col = parse_hex_color(&prof.color, pal.accent);
                let avatar_r = LogicalRect::new(row_r.x + 10.0, ry + (row_h - 28.0) * 0.5, 28.0, 28.0);
                fill_rounded(rt, avatar_r, 7.0, dot_col);
                let initial: String = prof
                    .name
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_else(|| "R".into());
                draw_text(rt, &f.ui_12_bold, &initial, avatar_r, contrast_fg(dot_col), TextAlign::Center);

                let more_r = LogicalRect::new(row_r.x + row_r.w - 34.0, ry + (row_h - 28.0) * 0.5, 28.0, 28.0);
                if body_hover.is_some_and(|(hx, hy)| more_r.contains(hx, hy)) {
                    fill_rounded(rt, more_r, 6.0, pal.surface_bg);
                }
                draw_icon(f, rt, IconKind::MoreVert, more_r, 14.0, pal.text_main);
                push_clipped_hit(
                    &mut hits,
                    more_r,
                    DrawerAction::ProfileMenu(prof.id.clone()),
                    scroll_top,
                    clip_bottom,
                );

                let text_x = avatar_r.x + avatar_r.w + 10.0;
                let is_active_prof = data.active_tab_profile_id.as_deref() == Some(prof.id.as_str());
                let mut badge_right = more_r.x - 4.0;
                if prof.is_default {
                    let def_r = LogicalRect::new(badge_right - 46.0, ry + 8.0, 46.0, 17.0);
                    draw_small_pill(rt, f, def_r, "Default", pal.panel_bg, pal.text_muted, Some(pal.border));
                    badge_right = def_r.x - 4.0;
                }
                if is_active_prof {
                    let act_r = LogicalRect::new(badge_right - 38.0, ry + 8.0, 38.0, 17.0);
                    draw_small_pill(rt, f, act_r, "Aktif", pal.accent, contrast_fg(pal.accent), None);
                    badge_right = act_r.x - 4.0;
                }

                let name_w = (badge_right - text_x).max(48.0);
                let meta_w = (more_r.x - text_x - 6.0).max(60.0);
                draw_text(
                    rt,
                    &f.ui_12_bold,
                    &prof.name,
                    LogicalRect::new(text_x, ry + 7.0, name_w, 18.0),
                    pal.text_main,
                    TextAlign::Left,
                );

                let mut meta = format!("{} | {} tab", format_bytes(prof.size_bytes), prof.open_tab_count);
                if prof.dns_mode != DnsMode::System {
                    meta.push_str(&format!(" | DNS {}", prof.dns_mode.label()));
                    if data.pending_dns_profiles.contains(&prof.id) {
                        meta.push_str(" (Baru)");
                    }
                } else if data.pending_dns_profiles.contains(&prof.id) {
                    meta.push_str(" | DNS Sistem (Baru)");
                }
                if prof.proxy_mode != ProxyMode::Direct {
                    let mode_s = match prof.proxy_mode {
                        ProxyMode::Direct => "Direct",
                        ProxyMode::Http => "HTTP",
                        ProxyMode::Socks5 => "SOCKS5",
                    };
                    meta.push_str(&format!(" | {mode_s}"));
                    if data.pending_proxy_profiles.contains(&prof.id) {
                        meta.push_str(" (Baru)");
                    }
                } else if data.pending_proxy_profiles.contains(&prof.id) {
                    meta.push_str(" | Direct (Baru)");
                }
                draw_text(
                    rt,
                    &f.ui_11,
                    &meta,
                    LogicalRect::new(text_x, ry + 26.0, meta_w, 16.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
                if let Some(u) = prof.default_url.as_ref().filter(|s| !s.trim().is_empty()) {
                    let url_r = LogicalRect::new(text_x, ry + 42.0, meta_w, 15.0);
                    draw_text(rt, &f.ui_11, u, url_r, pal.text_muted, TextAlign::Left);
                    push_clipped_tooltip(&mut tooltips, url_r, "prof_url", u.clone(), scroll_top, clip_bottom);
                }
            }
            ry += row_h;
        }
        unscroll_h += card_h + 10.0;
    }
    (y, unscroll_h)
}
