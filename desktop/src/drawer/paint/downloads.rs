use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;
use super::downloads_http;
use super::downloads_torrent;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_body_downloads(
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
    y: f32,
    mut unscroll_h: f32,
) -> f32 {
    let filtered = filter_unified_downloads(
        &data.downloads,
        &data.torrents,
        data.download_filter,
        &data.download_query,
    );

    if filtered.is_empty() {
        let empty_card = LogicalRect::new(x, y + 4.0, card_w, 116.0);
        let (ico, heading, sub) = if !data.download_query.trim().is_empty() {
            (
                IconKind::Search,
                "Tidak Ada Hasil (0)",
                "Coba kata kunci nama berkas atau profil lainnya.",
            )
        } else {
            match data.download_filter {
                DownloadFilter::All => (
                    IconKind::Download,
                    "Belum Ada Unduhan (0)",
                    "Unduhan web maupun torrent akan muncul dan dipantau di sini.",
                ),
                DownloadFilter::Active => (
                    IconKind::Download,
                    "Tidak Ada Unduhan Aktif (0)",
                    "Saat ada file atau torrent berjalan, progresnya tampil di sini.",
                ),
                DownloadFilter::Completed => (
                    IconKind::Check,
                    "Belum Ada Unduhan Selesai (0)",
                    "Berkas yang sudah selesai diunduh dapat dibuka langsung dari sini.",
                ),
            }
        };
        draw_empty_state_card(rt, f, pal, empty_card, ico, heading, sub);
        unscroll_h += 126.0;
    } else {
        let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
            a: 0.45,
            ..pal.border
        };
        let open_link_w = measure_text_width(&f.dwrite, &f.ui_11, "Buka File").max(46.0) + 4.0;
        let dir_link_w = measure_text_width(&f.dwrite, &f.ui_11, "Buka Folder").max(58.0) + 4.0;
        let row_heights: Vec<f32> = filtered
            .iter()
            .map(|row| {
                let show_bar = match row {
                    UnifiedDownloadRow::Http(dl) => matches!(
                        dl.status,
                        DownloadStatus::InProgress
                            | DownloadStatus::Paused
                            | DownloadStatus::Cancelled
                    ),
                    UnifiedDownloadRow::Torrent(tor) => matches!(
                        tor.state,
                        TorrentState::Initializing
                            | TorrentState::Downloading
                            | TorrentState::Seeding
                            | TorrentState::Paused
                    ),
                };
                if show_bar { 82.0 } else { 66.0 }
            })
            .collect();
        let card_h = row_heights.iter().sum::<f32>() + 4.0;
        let group_card = LogicalRect::new(x, y, card_w, card_h);
        if group_card.y + group_card.h >= scroll_top && group_card.y <= clip_bottom {
            fill_rounded(rt, group_card, 8.0, pal.surface_bg);
            draw_rounded(rt, group_card, 8.0, 1.0, pal.border);
        }

        let mut ry = y + 2.0;
        for (idx, row) in filtered.into_iter().enumerate() {
            let row_h = row_heights[idx];
            let row_r = LogicalRect::new(x + 8.0, ry, card_w - 16.0, row_h);
        match row {
            UnifiedDownloadRow::Http(dl) => {
                downloads_http::paint_row_http(rt, f, pal, body_hover, x, card_w, scroll_top, clip_bottom, &mut hits, dl, idx, row_r, sep_col, open_link_w, dir_link_w, ry);
                ry += row_h;
            }
            UnifiedDownloadRow::Torrent(tor) => {
                downloads_torrent::paint_row_torrent(rt, f, pal, body_hover, x, card_w, scroll_top, clip_bottom, &mut hits, tor, idx, row_r, sep_col, open_link_w, dir_link_w, ry);
                ry += row_h;
            }
        }
    }
        unscroll_h += card_h + 10.0;
    }
    unscroll_h
}
