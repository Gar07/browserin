use super::*;

pub(crate) fn compute_subtab_rects<const N: usize>(
    area_x: f32,
    area_w: f32,
    y: f32,
    h: f32,
    weights: [f32; N],
) -> [LogicalRect; N] {
    let left = area_x + 1.0;
    let avail = (area_w - 1.0).max(80.0);
    let total_w: f32 = weights.iter().sum();
    let mut out = [LogicalRect::new(0.0, 0.0, 0.0, 0.0); N];
    let mut cx = left;
    for (i, w) in weights.iter().enumerate() {
        let tw = if i + 1 == N {
            (left + avail - cx).max(16.0)
        } else {
            (avail * (*w / total_w)).round()
        };
        out[i] = LogicalRect::new(cx, y, tw, h);
        cx += tw;
    }
    out
}

pub(crate) fn compute_monitor_tab_rects(area_x: f32, area_w: f32, y: f32, h: f32) -> [LogicalRect; 4] {
    compute_subtab_rects(area_x, area_w, y, h, [0.68_f32, 1.14, 1.09, 1.09])
}


pub(crate) fn compute_toolbox_split_geometry(
    area_x: f32,
    area_w: f32,
    scroll_top: f32,
    body_bottom: f32,
    has_active_config_tools: bool,
) -> ToolboxSplitGeometry {
    let body_h = (body_bottom - scroll_top).max(1.0);
    if !has_active_config_tools {
        return ToolboxSplitGeometry {
            top_clip: LogicalRect::new(area_x, scroll_top, area_w, body_h),
            split_y: None,
            bot_header: None,
            bot_tab_strip: None,
            bot_clip: None,
        };
    }
    let min_top = 128.0_f32.min(body_h * 0.45);
    let max_top = (body_h - 170.0).max(min_top);
    let top_h = (body_h * 0.42).clamp(min_top, max_top);
    let split_y = scroll_top + top_h;
    let bot_hdr = LogicalRect::new(area_x + 1.0, split_y + 1.0, (area_w - 1.0).max(1.0), 26.0);
    let bot_tab_y = split_y + 27.0;
    let bot_tab = LogicalRect::new(area_x, bot_tab_y, area_w, 34.0);
    let bot_content_top = bot_tab_y + 34.0;
    let bot_content_h = (body_bottom - bot_content_top).max(1.0);
    ToolboxSplitGeometry {
        top_clip: LogicalRect::new(area_x, scroll_top, area_w, (split_y - scroll_top).max(1.0)),
        split_y: Some(split_y),
        bot_header: Some(bot_hdr),
        bot_tab_strip: Some(bot_tab),
        bot_clip: Some(LogicalRect::new(area_x, bot_content_top, area_w, bot_content_h)),
    }
}

pub(crate) fn compute_toolbox_grid_rects(
    x: f32,
    card_w: f32,
    start_y: f32,
    count: usize,
) -> Vec<LogicalRect> {
    let col_gap = 8.0_f32;
    let row_gap = 8.0_f32;
    let tile_h = 70.0_f32;
    let tile_w = ((card_w - col_gap) * 0.5).max(80.0);
    (0..count)
        .map(|i| {
            let col = (i % 2) as f32;
            let row = (i / 2) as f32;
            LogicalRect::new(
                x + col * (tile_w + col_gap),
                start_y + row * (tile_h + row_gap),
                tile_w,
                tile_h,
            )
        })
        .collect()
}

pub(crate) fn compute_subtab_rects_dyn(
    area_x: f32,
    area_w: f32,
    y: f32,
    h: f32,
    count: usize,
) -> Vec<LogicalRect> {
    if count == 0 {
        return Vec::new();
    }
    let left = area_x + 1.0;
    let avail = (area_w - 1.0).max(80.0);
    let mut out = Vec::with_capacity(count);
    let mut cx = left;
    for i in 0..count {
        let tw = if i + 1 == count {
            (left + avail - cx).max(16.0)
        } else {
            (avail / count as f32).round()
        };
        out.push(LogicalRect::new(cx, y, tw, h));
        cx += tw;
    }
    out
}

pub(crate) fn clamp_drawer_scroll(scroll_y: f32, content_height: f32, viewport_height: f32) -> f32 {
    let max_scroll = (content_height - viewport_height).max(0.0);
    scroll_y.clamp(0.0, max_scroll)
}

/// Menghitung posisi tombol aksi kartu Browser Default serta memastikan label <= 3 kata.
pub(crate) fn compute_default_browser_action_layout(
    x: f32,
    y: f32,
    card_w: f32,
    status: DefaultBrowserStatus,
) -> (LogicalRect, &'static str, Option<(LogicalRect, &'static str)>) {
    let btn_h = 30.0_f32;
    let primary_lbl = if status == DefaultBrowserStatus::Default {
        "Buka Setelan OS"
    } else {
        "Jadikan Default"
    };
    if status.is_registered() {
        let half_w = ((card_w - 8.0) * 0.5).max(80.0);
        let pri_r = LogicalRect::new(x, y, half_w, btn_h);
        let unreg_r = LogicalRect::new(x + half_w + 8.0, y, (card_w - half_w - 8.0).max(80.0), btn_h);
        (pri_r, primary_lbl, Some((unreg_r, "Hapus Registrasi")))
    } else {
        (LogicalRect::new(x, y, card_w, btn_h), primary_lbl, None)
    }
}

/// Computes compact horizontal rects for the Info tab updater anchor links without a pipe separator.
pub(crate) fn compute_info_update_link_rects(
    card_x: f32,
    lnk_y: f32,
    chk_text_w: f32,
    ins_text_w: f32,
    show_install: bool,
) -> (LogicalRect, Option<LogicalRect>) {
    let chk_w = chk_text_w.ceil().clamp(64.0, 140.0);
    let chk_r = LogicalRect::new(card_x + 12.0, lnk_y, chk_w, 22.0);
    let ins_r = if show_install {
        let ins_w = ins_text_w.ceil().clamp(64.0, 140.0);
        Some(LogicalRect::new(chk_r.x + chk_r.w + 16.0, lnk_y, ins_w, 22.0))
    } else {
        None
    };
    (chk_r, ins_r)
}

/// Menghitung posisi tombol link header `Clear All Cache` pada sidebar Kelola Profil agar tidak tumpang tindih.
pub(crate) fn compute_profiles_header_layout(
    area_x: f32,
    area_w: f32,
    area_y: f32,
    show_clear_all: bool,
    link_w: f32,
) -> (f32, Option<LogicalRect>) {
    let close_x = area_x + area_w - 38.0;
    if !show_clear_all {
        return (area_w - 54.0, None);
    }
    let w = link_w.clamp(84.0, 122.0);
    let clr_r = LogicalRect::new(close_x - w - 10.0, area_y + 11.0, w, 22.0);
    let title_w = (clr_r.x - area_x - 18.0).max(52.0);
    (title_w, Some(clr_r))
}

/// Menghitung posisi tombol link header `Ekspor` pada sidebar Bookmark kiri.
pub(crate) fn compute_bookmarks_header_layout(
    area_x: f32,
    area_w: f32,
    area_y: f32,
    show_export: bool,
    link_w: f32,
) -> (f32, Option<LogicalRect>) {
    let close_x = area_x + area_w - 38.0;
    if !show_export {
        return (area_w - 54.0, None);
    }
    let w = link_w.clamp(48.0, 76.0);
    let exp_r = LogicalRect::new(close_x - w - 10.0, area_y + 11.0, w, 22.0);
    let title_w = (exp_r.x - area_x - 18.0).max(52.0);
    (title_w, Some(exp_r))
}

