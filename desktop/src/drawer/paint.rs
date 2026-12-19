use super::*;
use super::filter::*;
use super::widgets::*;
use super::widgets2::*;

mod ai;
mod header;
mod bookmarks;
mod devtools;
mod downloads;
mod downloads_http;
mod downloads_torrent;
mod history;
mod monitor;
mod monitor_dns;
mod monitor_info;
mod monitor_passwords;
mod monitor_settings_a;
mod monitor_settings_b;
mod profiles;
mod workspaces;

pub fn paint_drawer(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    area: LogicalRect,
    hover: Option<(f32, f32)>,
    scroll_y: f32,
    scroll_bottom_y: f32,
    data: &DrawerSnapshot,
    ai_image_cache: &mut AiImageBitmapCache,
) -> DrawerPaintOutput {
    let mut hits = Vec::new();
    let mut tooltips: Vec<DrawerTooltip> = Vec::new();
    fill_rect(rt, area, pal.panel_bg);

    // Header (fixed, square, full-bleed inside left border)
    let hdr = LogicalRect::new(area.x + 1.0, area.y, (area.w - 1.0).max(1.0), 44.0);
    fill_rect(rt, hdr, pal.surface_bg);
    draw_line(
        rt,
        area.x + 1.0,
        hdr.y + hdr.h,
        area.x + area.w,
        hdr.y + hdr.h,
        1.0,
        pal.border,
    );

    let title = match data.active {
        DrawerTab::Bookmarks => "Bookmark",
        DrawerTab::History => "Riwayat",
        DrawerTab::Profiles => "Kelola Profil",
        DrawerTab::Downloads => "Unduhan",
        DrawerTab::Workspaces => "Workspace",
        DrawerTab::Monitor => "Monitor & Setelan",
        DrawerTab::DeveloperToolbox => "Developer Toolbox",
        DrawerTab::AiAssistant => "AI Assistant",
    };
    let close_r = LogicalRect::new(area.x + area.w - 38.0, area.y + 7.0, 30.0, 30.0);
    let title_w = if data.active == DrawerTab::Bookmarks {
        let meas_w = measure_text_width(&f.dwrite, &f.ui_11, "Ekspor");
        let (tw, exp_opt) = compute_bookmarks_header_layout(
            area.x,
            area.w,
            area.y,
            !data.bookmarks.is_empty(),
            meas_w,
        );
        if let Some(exp_r) = exp_opt {
            draw_anchor_link(rt, f, pal, exp_r, "Ekspor", true, hover, TextAlign::Right);
            hits.push(DrawerHit {
                rect: exp_r,
                action: DrawerAction::BookmarkExportHtml,
            });
            tooltips.push(DrawerTooltip {
                rect: exp_r,
                key: "bm_export",
                text: "Ekspor semua bookmark ke berkas bookmarks.html.".into(),
            });
        }
        tw
    } else if data.active == DrawerTab::Downloads {
        let has_clearable = data
            .downloads
            .iter()
            .any(|d| !matches!(d.status, DownloadStatus::InProgress | DownloadStatus::Paused))
            || data
                .torrents
                .iter()
                .any(|t| matches!(t.state, TorrentState::Completed | TorrentState::Error));
        if has_clearable {
            let clr_w = measure_text_width(&f.dwrite, &f.ui_11, "Bersihkan").clamp(60.0, 84.0);
            let clr_r = LogicalRect::new(close_r.x - clr_w - 10.0, area.y + 11.0, clr_w, 22.0);
            draw_anchor_link(rt, f, pal, clr_r, "Bersihkan", true, hover, TextAlign::Right);
            hits.push(DrawerHit {
                rect: clr_r,
                action: DrawerAction::DownloadConfirmClear,
            });
            tooltips.push(DrawerTooltip {
                rect: clr_r,
                key: "dl_clear",
                text: "Bersihkan daftar unduhan yang selesai atau gagal.".into(),
            });
            (clr_r.x - area.x - 18.0).max(52.0)
        } else {
            area.w - 54.0
        }
    } else if data.active == DrawerTab::History && !data.is_ephemeral && !data.history.is_empty() {
        let clr_w = measure_text_width(&f.dwrite, &f.ui_11, "Bersihkan").clamp(60.0, 84.0);
        let clr_r = LogicalRect::new(close_r.x - clr_w - 10.0, area.y + 11.0, clr_w, 22.0);
        draw_anchor_link(rt, f, pal, clr_r, "Bersihkan", true, hover, TextAlign::Right);
        hits.push(DrawerHit {
            rect: clr_r,
            action: DrawerAction::ClearHistory,
        });
        tooltips.push(DrawerTooltip {
            rect: clr_r,
            key: "hist_clear",
            text: "Hapus seluruh riwayat profil ini.".into(),
        });
        (clr_r.x - area.x - 18.0).max(52.0)
    } else if data.active == DrawerTab::Profiles && !data.profiles.is_empty() {
        let meas_w = measure_text_width(&f.dwrite, &f.ui_11, "Clear All Cache");
        let (tw, clr_opt) =
            compute_profiles_header_layout(area.x, area.w, area.y, true, meas_w);
        if let Some(clr_r) = clr_opt {
            draw_anchor_link(rt, f, pal, clr_r, "Clear All Cache", true, hover, TextAlign::Right);
            hits.push(DrawerHit {
                rect: clr_r,
                action: DrawerAction::ConfirmClearAllCache,
            });
            tooltips.push(DrawerTooltip {
                rect: clr_r,
                key: "prof_clear_all_cache",
                text: "Bersihkan Cache, Code Cache, dan GPUCache semua profil tanpa menghapus login.".into(),
            });
        }
        tw
    } else if data.active == DrawerTab::Monitor && data.prefs.app_mode == AppMode::Developer {
        let tw = measure_text_width(&f.dwrite, &f.ui_14_bold, title);
        let badge_x = (area.x + 14.0 + tw + 8.0).min(close_r.x - 42.0);
        let dev_badge = LogicalRect::new(badge_x, area.y + 13.0, 34.0, 18.0);
        fill_rounded(rt, dev_badge, 6.0, pal.accent);
        draw_text(
            rt,
            &f.ui_10_bold,
            "DEV",
            dev_badge,
            contrast_fg(pal.accent),
            TextAlign::Center,
        );
        (badge_x - area.x - 18.0).max(52.0)
    } else {
        area.w - 54.0
    };
    draw_text(
        rt,
        &f.ui_14_bold,
        title,
        LogicalRect::new(area.x + 14.0, area.y, title_w, 44.0),
        pal.text_main,
        TextAlign::Left,
    );

    if hover.is_some_and(|(hx, hy)| close_r.contains(hx, hy)) {
        fill_rounded(rt, close_r, 6.0, pal.hover_overlay);
    }
    draw_icon(f, rt, IconKind::Xmark, close_r, 13.0, pal.text_main);
    hits.push(DrawerHit {
        rect: close_r,
        action: DrawerAction::Close,
    });

    let pad = 12.0_f32;
    let x = area.x + pad;
    let card_w = (area.w - pad * 2.0 - 4.0).max(120.0);
    let mut scroll_top = area.y + 44.0;

    scroll_top = header::paint_header(rt, f, pal, area, hover, data, x, card_w, scroll_top, &mut hits);


    let footer_h = if matches!(
        data.active,
        DrawerTab::Bookmarks | DrawerTab::Downloads | DrawerTab::Profiles
    ) {
        48.0_f32
    } else {
        0.0
    };
    let body_bottom = (area.y + area.h - footer_h).max(scroll_top + 1.0);
    let body_h = (body_bottom - scroll_top).max(1.0);
    let clip_bottom = body_bottom;
    let content_start_y = scroll_top + pad;
    let body_hover = hover.filter(|&(_, hy)| hy >= scroll_top && hy <= body_bottom);

    let mut top_max_scroll_override: Option<f32> = None;
    let mut bottom_max_scroll = 0.0_f32;
    let mut out_split_y: Option<f32> = None;

    unsafe {
        rt.PushAxisAlignedClip(
            &LogicalRect::new(area.x, scroll_top, area.w, body_h).to_d2d(),
            windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        );
    }

    let mut y = content_start_y - scroll_y.max(0.0);
    let mut unscroll_h = pad * 2.0;

    // Audit item 19: result of the last drawer action, shown for every tab
    // so failures are never silently swallowed.
    if let Some(note) = data.action_notice.as_deref() {
        let nr = LogicalRect::new(x, y, card_w, 28.0);
        if nr.y + nr.h >= scroll_top && nr.y <= clip_bottom {
            fill_rounded(rt, nr, 6.0, pal.surface_bg);
            draw_rounded(rt, nr, 6.0, 1.0, pal.border);
            draw_text(
                rt,
                &f.ui_11,
                note,
                LogicalRect::new(nr.x + 10.0, nr.y, (nr.w - 20.0).max(20.0), nr.h),
                pal.text_main,
                TextAlign::Left,
            );
        }
        y += 36.0;
        unscroll_h += 36.0;
    }

    match data.active {
        DrawerTab::Bookmarks => {
            let (r_y, r_unscroll_h) = bookmarks::paint_body_bookmarks(rt, f, pal, body_hover, data, x, card_w, scroll_top, clip_bottom, &mut hits, &mut tooltips, y, unscroll_h);
            y = r_y; unscroll_h = r_unscroll_h;
        }
        DrawerTab::History => {
            let (r_y, r_unscroll_h) = history::paint_body_history(rt, f, pal, area, body_hover, data, x, card_w, scroll_top, &mut hits, &mut tooltips, y, unscroll_h);
            y = r_y; unscroll_h = r_unscroll_h;
        }
        DrawerTab::Profiles => {
            let (r_y, r_unscroll_h) = profiles::paint_body_profiles(rt, f, pal, body_hover, data, x, card_w, scroll_top, clip_bottom, &mut hits, &mut tooltips, y, unscroll_h);
            y = r_y; unscroll_h = r_unscroll_h;
        }
        DrawerTab::Downloads => {
            unscroll_h = downloads::paint_body_downloads(rt, f, pal, body_hover, data, x, card_w, scroll_top, clip_bottom, &mut hits, y, unscroll_h);
        }
        DrawerTab::Workspaces => {
            let (r_y, r_unscroll_h) = workspaces::paint_body_workspaces(rt, f, pal, area, body_hover, data, x, card_w, scroll_top, &mut hits, y, unscroll_h);
            y = r_y; unscroll_h = r_unscroll_h;
        }
        DrawerTab::Monitor => {
            let (r_y, r_unscroll_h) = monitor::paint_body_monitor(rt, f, pal, area, body_hover, data, x, card_w, scroll_top, clip_bottom, &mut hits, &mut tooltips, y, unscroll_h);
            y = r_y;
            unscroll_h = r_unscroll_h;
        }
        DrawerTab::DeveloperToolbox => {
            let (r_unscroll_h, r_top_max_scroll_override, r_bottom_max_scroll, r_out_split_y) = devtools::paint_body_devtools(rt, f, pal, area, hover, scroll_y, scroll_bottom_y, data, x, card_w, pad, scroll_top, body_bottom, &mut hits, &mut tooltips, y, unscroll_h, top_max_scroll_override, bottom_max_scroll, out_split_y);
            unscroll_h = r_unscroll_h; top_max_scroll_override = r_top_max_scroll_override; bottom_max_scroll = r_bottom_max_scroll; out_split_y = r_out_split_y;
        }
        DrawerTab::AiAssistant => {
            let (r_y, r_unscroll_h) = ai::paint_body_ai(rt, f, pal, area, body_hover, data, ai_image_cache, x, card_w, scroll_top, clip_bottom, &mut hits, &mut tooltips, y, unscroll_h);
            y = r_y; unscroll_h = r_unscroll_h;
        }
    }

    let max_scroll = top_max_scroll_override.unwrap_or_else(|| (unscroll_h - body_h).max(0.0));
    if top_max_scroll_override.is_none() && max_scroll > 0.5 && body_h > 20.0 {
        let track_h = body_h - 8.0;
        let thumb_h = ((body_h / unscroll_h) * track_h).clamp(24.0, track_h);
        let thumb_y = scroll_top + 4.0 + (scroll_y.clamp(0.0, max_scroll) / max_scroll) * (track_h - thumb_h);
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

    if matches!(
        data.active,
        DrawerTab::Bookmarks | DrawerTab::Downloads | DrawerTab::Profiles
    ) {
        let fy = area.y + area.h - footer_h;
        fill_rect(
            rt,
            LogicalRect::new(area.x + 1.0, fy, (area.w - 1.0).max(1.0), footer_h),
            pal.surface_bg,
        );
        draw_line(rt, area.x + 1.0, fy, area.x + area.w, fy, 1.0, pal.border);
        let half_w = ((card_w - 8.0) * 0.5).max(80.0);
        let left_r = LogicalRect::new(x, fy + 8.0, half_w, 32.0);
        let right_r = LogicalRect::new(x + half_w + 8.0, fy + 8.0, (card_w - half_w - 8.0).max(80.0), 32.0);
        let ((l_lbl, l_act), (r_lbl, r_act)) = match data.active {
            DrawerTab::Bookmarks => (
                ("Tambah Bookmark", DrawerAction::BookmarkAddCurrent),
                ("Impor HTML", DrawerAction::BookmarkImportHtml),
            ),
            DrawerTab::Profiles => (
                ("Buat Profil", DrawerAction::CreateProfile),
                ("Impor Zip", DrawerAction::ImportProfile),
            ),
            _ => (
                ("Unduh URL", DrawerAction::DownloadPromptUrl),
                ("Unduh Torrent", DrawerAction::DownloadPromptTorrent),
            ),
        };
        draw_btn(rt, f, pal, left_r, l_lbl, true, false, hover);
        draw_btn(rt, f, pal, right_r, r_lbl, false, false, hover);
        hits.push(DrawerHit { rect: left_r, action: l_act });
        hits.push(DrawerHit { rect: right_r, action: r_act });
    }

    // Continuous border separating webpage and docked sidebar (right edge for left-docked Bookmarks)
    let border_x = if data.active == DrawerTab::Bookmarks {
        area.x + area.w - 0.5
    } else {
        area.x + 0.5
    };
    draw_line(
        rt,
        border_x,
        area.y,
        border_x,
        area.y + area.h,
        1.0,
        pal.border,
    );

    let _ = Language::Id;
    DrawerPaintOutput {
        hits,
        tooltips,
        max_scroll,
        bottom_max_scroll,
        split_y: out_split_y,
    }
}
