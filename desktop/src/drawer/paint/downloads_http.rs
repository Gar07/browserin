use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_row_http(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    body_hover: Option<(f32, f32)>,
    x: f32,
    card_w: f32,
    scroll_top: f32,
    clip_bottom: f32,
    hits: &mut Vec<DrawerHit>,
    dl: &DownloadEntry,
    idx: usize,
    row_r: LogicalRect,
    sep_col: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F,
    open_link_w: f32,
    dir_link_w: f32,
    ry: f32,
) {
    let show_bar = matches!(
        dl.status,
        DownloadStatus::InProgress
            | DownloadStatus::Paused
            | DownloadStatus::Cancelled
    );
    if row_r.y + row_r.h >= scroll_top && row_r.y <= clip_bottom {
        if idx > 0 {
            draw_line(rt, x + 12.0, ry, x + card_w - 12.0, ry, 1.0, sep_col);
        }

        let pcol = parse_hex_color(&dl.profile_color, pal.accent);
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
        let title_r = LogicalRect::new(
            row_r.x + 18.0,
            row_r.y + 5.0,
            (act_rects.more_btn.x - (row_r.x + 18.0) - 4.0).max(40.0),
            20.0,
        );
        draw_text(rt, &f.ui_12_bold, &dl.file_name, title_r, pal.text_main, TextAlign::Left);
        if dl.status == DownloadStatus::Completed {
            push_clipped_hit(&mut hits, title_r, DrawerAction::DownloadOpen(dl.path.clone()), scroll_top, clip_bottom);
        }

        if body_hover.is_some_and(|(hx, hy)| act_rects.more_btn.contains(hx, hy)) {
            fill_rounded(rt, act_rects.more_btn, 6.0, pal.panel_bg);
        }
        draw_icon(f, rt, IconKind::MoreVert, act_rects.more_btn, 14.0, pal.text_muted);
        push_clipped_hit(
            &mut hits,
            act_rects.more_btn,
            DrawerAction::DownloadItemMenu {
                id: dl.id.clone(),
                is_torrent: false,
            },
            scroll_top,
            clip_bottom,
        );

        let status_s = match dl.status {
            DownloadStatus::InProgress => {
                let rec_str = format_bytes_human(dl.received_bytes);
                let spd_str = if dl.speed_bps > 0 {
                    format!(" | {}", format_speed_human(dl.speed_bps))
                } else {
                    String::new()
                };
                match dl.total_bytes.filter(|&t| t > 0) {
                    Some(tot) => {
                        let pct = ((dl.received_bytes.min(tot) * 100) / tot)
                            .min(100);
                        let eta_str = compute_eta_secs(
                            dl.received_bytes,
                            Some(tot),
                            dl.speed_bps,
                        )
                        .map(|s| format!(" | {}", format_eta_human(s)))
                        .unwrap_or_default();
                        format!(
                            "{} | {} / {} ({}%){}{}",
                            dl.profile_name,
                            rec_str,
                            format_bytes_human(tot),
                            pct,
                            spd_str,
                            eta_str
                        )
                    }
                    None => format!(
                        "{} | {} / ?{}",
                        dl.profile_name, rec_str, spd_str
                    ),
                }
            }
            DownloadStatus::Paused => {
                let rec_str = format_bytes_human(dl.received_bytes);
                match dl.total_bytes.filter(|&t| t > 0) {
                    Some(tot) => format!(
                        "{} | {} / {} | Dijeda",
                        dl.profile_name,
                        rec_str,
                        format_bytes_human(tot)
                    ),
                    None => {
                        format!("{} | {} | Dijeda", dl.profile_name, rec_str)
                    }
                }
            }
            DownloadStatus::Completed => {
                let sz = dl.total_bytes.unwrap_or(dl.received_bytes);
                format!(
                    "{} | {} | Selesai",
                    dl.profile_name,
                    format_bytes_human(sz)
                )
            }
            DownloadStatus::Failed => {
                let prog_prefix = match dl.total_bytes.filter(|&t| t > 0) {
                    Some(tot) if dl.received_bytes > 0 => format!(
                        "{} / {} | ",
                        format_bytes_human(dl.received_bytes),
                        format_bytes_human(tot)
                    ),
                    _ if dl.received_bytes > 0 => {
                        format!("{} | ", format_bytes_human(dl.received_bytes))
                    }
                    _ => String::new(),
                };
                match &dl.error {
                    Some(err) if !err.trim().is_empty() => {
                        format!(
                            "{} | {}Gagal - {}",
                            dl.profile_name, prog_prefix, err
                        )
                    }
                    _ => format!(
                        "{} | {}Gagal",
                        dl.profile_name, prog_prefix
                    ),
                }
            }
            DownloadStatus::Cancelled => {
                let rec_str = format_bytes_human(dl.received_bytes);
                match dl.total_bytes.filter(|&t| t > 0) {
                    Some(tot) => {
                        let pct = ((dl.received_bytes.min(tot) * 100) / tot)
                            .min(100);
                        format!(
                            "{} | {} / {} ({}%) | Dibatalkan",
                            dl.profile_name,
                            rec_str,
                            format_bytes_human(tot),
                            pct
                        )
                    }
                    None => format!(
                        "{} | {} | Dibatalkan",
                        dl.profile_name, rec_str
                    ),
                }
            }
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
            if let Some(tot) = dl.total_bytes.filter(|&t| t > 0) {
                let ratio = (dl.received_bytes as f32 / tot as f32)
                    .clamp(0.0, 1.0);
                if ratio > 0.0 {
                    let bar_col = if dl.status == DownloadStatus::Paused {
                        pal.warn
                    } else if dl.status == DownloadStatus::Cancelled {
                        pal.text_muted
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

        match dl.status {
            DownloadStatus::InProgress => {
                let b_pause = LogicalRect::new(row_r.x + 4.0, btn_y, 64.0, 22.0);
                let b_cancel = LogicalRect::new(row_r.x + 74.0, btn_y, 64.0, 22.0);
                draw_btn(rt, f, pal, b_pause, "Jeda", false, false, body_hover);
                draw_btn(rt, f, pal, b_cancel, "Batal", false, true, body_hover);
                push_clipped_hit(&mut hits, b_pause, DrawerAction::DownloadPause(dl.id.clone()), scroll_top, clip_bottom);
                push_clipped_hit(&mut hits, b_cancel, DrawerAction::DownloadCancel(dl.id.clone()), scroll_top, clip_bottom);
            }
            DownloadStatus::Paused => {
                let b_res = LogicalRect::new(row_r.x + 4.0, btn_y, 68.0, 22.0);
                let b_cancel = LogicalRect::new(row_r.x + 78.0, btn_y, 64.0, 22.0);
                draw_btn(rt, f, pal, b_res, "Lanjut", true, false, body_hover);
                draw_btn(rt, f, pal, b_cancel, "Batal", false, true, body_hover);
                push_clipped_hit(&mut hits, b_res, DrawerAction::DownloadResume(dl.id.clone()), scroll_top, clip_bottom);
                push_clipped_hit(&mut hits, b_cancel, DrawerAction::DownloadCancel(dl.id.clone()), scroll_top, clip_bottom);
            }
            DownloadStatus::Completed => {
                draw_anchor_link(rt, f, pal, act_rects.open_link, "Buka File", false, body_hover, TextAlign::Left);
                draw_anchor_link(rt, f, pal, act_rects.folder_link, "Buka Folder", false, body_hover, TextAlign::Left);
                push_clipped_hit(&mut hits, act_rects.open_link, DrawerAction::DownloadOpen(dl.path.clone()), scroll_top, clip_bottom);
                push_clipped_hit(&mut hits, act_rects.folder_link, DrawerAction::DownloadReveal(dl.path.clone()), scroll_top, clip_bottom);
            }
            DownloadStatus::Failed | DownloadStatus::Cancelled => {
                let b_res = LogicalRect::new(row_r.x + 4.0, btn_y, 68.0, 22.0);
                draw_btn(rt, f, pal, b_res, "Lanjut", true, false, body_hover);
                push_clipped_hit(&mut hits, b_res, DrawerAction::DownloadResume(dl.id.clone()), scroll_top, clip_bottom);
            }
        }
    }
}
