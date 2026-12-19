use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_row_torrent(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    body_hover: Option<(f32, f32)>,
    x: f32,
    card_w: f32,
    scroll_top: f32,
    clip_bottom: f32,
    hits: &mut Vec<DrawerHit>,
    tor: &TorrentTaskEntry,
    idx: usize,
    row_r: LogicalRect,
    sep_col: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F,
    open_link_w: f32,
    dir_link_w: f32,
    ry: f32,
) {
    let show_bar = matches!(
        tor.state,
        TorrentState::Initializing
            | TorrentState::Downloading
            | TorrentState::Seeding
            | TorrentState::Paused
    );
    if row_r.y + row_r.h >= scroll_top && row_r.y <= clip_bottom {
        if idx > 0 {
            draw_line(rt, x + 12.0, ry, x + card_w - 12.0, ry, 1.0, sep_col);
        }

        let pcol = parse_hex_color(&tor.profile_color, pal.accent);
        fill_rounded(
            rt,
            LogicalRect::new(row_r.x + 4.0, row_r.y + 11.0, 8.0, 8.0),
            4.0,
            pcol,
        );

        let btn_y = if show_bar { row_r.y + 52.0 } else { row_r.y + 40.0 };
        let act_rects = compute_download_item_action_rects(
            row_r.x,
            row_r.y,
            row_r.w,
            btn_y,
            open_link_w,
            dir_link_w,
        );
        let open_path = resolve_torrent_open_path(tor).display().to_string();

        // Borderless `torrent` label + MoreVert menu button on top-right
        let tor_w = 48.0_f32;
        let tor_r = LogicalRect::new(
            act_rects.more_btn.x - tor_w - 4.0,
            row_r.y + 7.5,
            tor_w,
            17.0,
        );
        fill_rounded(rt, tor_r, 4.0, pal.hover_overlay);
        draw_text(
            rt,
            &f.ui_10_bold,
            "torrent",
            tor_r,
            pal.accent,
            TextAlign::Center,
        );

        let title_r = LogicalRect::new(
            row_r.x + 18.0,
            row_r.y + 5.0,
            (tor_r.x - (row_r.x + 18.0) - 4.0).max(40.0),
            20.0,
        );
        draw_text(rt, &f.ui_12_bold, &tor.name, title_r, pal.text_main, TextAlign::Left);
        if tor.state == TorrentState::Completed {
            push_clipped_hit(&mut hits, title_r, DrawerAction::TorrentOpen(open_path.clone()), scroll_top, clip_bottom);
        }

        if body_hover.is_some_and(|(hx, hy)| act_rects.more_btn.contains(hx, hy)) {
            fill_rounded(rt, act_rects.more_btn, 6.0, pal.panel_bg);
        }
        draw_icon(f, rt, IconKind::MoreVert, act_rects.more_btn, 14.0, pal.text_muted);
        push_clipped_hit(
            &mut hits,
            act_rects.more_btn,
            DrawerAction::DownloadItemMenu {
                id: tor.id.clone(),
                is_torrent: true,
            },
            scroll_top,
            clip_bottom,
        );

        let status_s = match tor.state {
            TorrentState::Initializing => {
                if tor.total_bytes > 0 {
                    format!(
                        "{} | {} | Memulai...",
                        tor.profile_name,
                        format_bytes_human(tor.total_bytes)
                    )
                } else {
                    format!("{} | Mengambil metadata...", tor.profile_name)
                }
            }
            TorrentState::Downloading => {
                let spd = if tor.download_bps > 0 {
                    format!(" | {}", format_speed_human(tor.download_bps))
                } else {
                    String::new()
                };
                let peers_s = if tor.peers > 0 {
                    format!(" | {} peer", tor.peers)
                } else {
                    String::new()
                };
                if tor.total_bytes > 0 {
                    let pct = (tor.downloaded_bytes.min(tor.total_bytes) * 100).checked_div(tor.total_bytes).unwrap_or(0).min(100);
                    format!(
                        "{} | {} / {} ({}%){}{}",
                        tor.profile_name,
                        format_bytes_human(tor.downloaded_bytes),
                        format_bytes_human(tor.total_bytes),
                        pct,
                        spd,
                        peers_s
                    )
                } else {
                    format!(
                        "{} | {}{}{}",
                        tor.profile_name,
                        format_bytes_human(tor.downloaded_bytes),
                        spd,
                        peers_s
                    )
                }
            }
            TorrentState::Seeding => {
                let up = if tor.upload_bps > 0 {
                    format!(" | Seeding {}", format_speed_human(tor.upload_bps))
                } else {
                    " | Seeding".to_string()
                };
                format!(
                    "{} | {}{} | {} peer",
                    tor.profile_name,
                    format_bytes_human(tor.total_bytes.max(tor.downloaded_bytes)),
                    up,
                    tor.peers
                )
            }
            TorrentState::Paused => {
                if tor.total_bytes > 0 {
                    let pct = (tor.downloaded_bytes.min(tor.total_bytes) * 100).checked_div(tor.total_bytes).unwrap_or(0).min(100);
                    format!(
                        "{} | {} / {} ({}%) | Dijeda",
                        tor.profile_name,
                        format_bytes_human(tor.downloaded_bytes),
                        format_bytes_human(tor.total_bytes),
                        pct
                    )
                } else {
                    format!(
                        "{} | {} | Dijeda",
                        tor.profile_name,
                        format_bytes_human(tor.downloaded_bytes)
                    )
                }
            }
            TorrentState::Completed => {
                let sz = tor.total_bytes.max(tor.downloaded_bytes);
                format!(
                    "{} | {} | Selesai",
                    tor.profile_name,
                    format_bytes_human(sz)
                )
            }
            TorrentState::Error => match &tor.error {
                Some(e) if !e.trim().is_empty() => {
                    format!("{} | Gagal - {}", tor.profile_name, e)
                }
                _ => format!("{} | Gagal", tor.profile_name),
            },
        };
        draw_text(
            rt,
            &f.ui_11,
            &status_s,
            LogicalRect::new(row_r.x + 4.0, row_r.y + 24.0, row_r.w - 8.0, 16.0),
            pal.text_muted,
            TextAlign::Left,
        );

        if show_bar {
            let track = LogicalRect::new(
                row_r.x + 4.0,
                row_r.y + 42.0,
                row_r.w - 8.0,
                4.0,
            );
            fill_rounded(rt, track, 2.0, pal.omnibox_bg);
            if tor.total_bytes > 0 {
                let ratio = (tor.downloaded_bytes as f32
                    / tor.total_bytes as f32)
                    .clamp(0.0, 1.0);
                if ratio > 0.0 {
                    let bar_col = if tor.state == TorrentState::Paused {
                        pal.warn
                    } else {
                        pal.accent
                    };
                    fill_rounded(
                        rt,
                        LogicalRect::new(
                            track.x,
                            track.y,
                            (track.w * ratio).max(4.0),
                            track.h,
                        ),
                        2.0,
                        bar_col,
                    );
                }
            }
        }

        match tor.state {
            TorrentState::Initializing
            | TorrentState::Downloading
            | TorrentState::Seeding => {
                let b_pause = LogicalRect::new(row_r.x + 4.0, btn_y, 64.0, 22.0);
                draw_btn(rt, f, pal, b_pause, "Jeda", false, false, body_hover);
                push_clipped_hit(&mut hits, b_pause, DrawerAction::TorrentPause(tor.id.clone()), scroll_top, clip_bottom);
            }
            TorrentState::Paused | TorrentState::Error => {
                let b_res = LogicalRect::new(row_r.x + 4.0, btn_y, 68.0, 22.0);
                draw_btn(rt, f, pal, b_res, "Lanjut", true, false, body_hover);
                push_clipped_hit(&mut hits, b_res, DrawerAction::TorrentResume(tor.id.clone()), scroll_top, clip_bottom);
            }
            TorrentState::Completed => {
                draw_anchor_link(rt, f, pal, act_rects.open_link, "Buka File", false, body_hover, TextAlign::Left);
                draw_anchor_link(rt, f, pal, act_rects.folder_link, "Buka Folder", false, body_hover, TextAlign::Left);
                push_clipped_hit(&mut hits, act_rects.open_link, DrawerAction::TorrentOpen(open_path.clone()), scroll_top, clip_bottom);
                push_clipped_hit(&mut hits, act_rects.folder_link, DrawerAction::TorrentReveal(open_path), scroll_top, clip_bottom);
            }
        }
    }
}
