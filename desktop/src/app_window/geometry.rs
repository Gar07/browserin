use super::*;

pub(super) struct NavLayout {
    pub(super) nav_y: f32,
    pub(super) nav_xs: [f32; 4],
    pub(super) role_rect: LogicalRect,
    pub(super) role_compact_icon_only: bool,
    pub(super) omnibox_rect: LogicalRect,
    pub(super) update_rect: Option<LogicalRect>,
    pub(super) tool_rects: [LogicalRect; 7],
    pub(super) tool_count: usize,
}

#[derive(Clone, Copy)]
pub(super) struct TabStripLayout {
    pub(super) bookmark_btn: LogicalRect,
    pub(super) tabs_start_x: f32,
    pub(super) avail_tabs_w: f32,
    pub(super) tab_w: f32,
    pub(super) clamped_scroll_x: f32,
    pub(super) add_x: f32,
}

pub(super) fn compute_tab_strip_layout(
    w_dip: f32,
    tab_h: f32,
    tab_count: usize,
    scroll_x: f32,
) -> TabStripLayout {
    let bm_w = 32.0_f32;
    let bookmark_btn = LogicalRect::new(6.0, 5.0, bm_w, (tab_h - 5.0).max(20.0));
    let tabs_start_x = 42.0_f32;
    let right_caption_w = 166.0_f32; // overflow + 3 window buttons
    let add_controls_w = 34.0_f32;
    let avail_tabs_w = (w_dip - tabs_start_x - right_caption_w - add_controls_w - 8.0).max(60.0);
    let tab_w = compute_tab_width(avail_tabs_w, tab_count);
    let total_tabs_w = tab_w * tab_count as f32;
    let max_scroll = (total_tabs_w - avail_tabs_w).max(0.0);
    let clamped_scroll_x = scroll_x.clamp(0.0, max_scroll);
    let add_x = (tabs_start_x + total_tabs_w - clamped_scroll_x).min(tabs_start_x + avail_tabs_w) + 4.0;
    TabStripLayout {
        bookmark_btn,
        tabs_start_x,
        avail_tabs_w,
        tab_w,
        clamped_scroll_x,
        add_x,
    }
}

#[derive(Clone, Copy)]
pub(super) struct SplitBarRects {
    pub(super) bar: LogicalRect,
    pub(super) desktop_lbl: Option<LogicalRect>,
    pub(super) desktop_btn: LogicalRect,
    pub(super) sync_scroll_btn: LogicalRect,
    pub(super) sync_input_btn: LogicalRect,
    pub(super) sync_click_btn: LogicalRect,
    pub(super) mobile_ua_btn: LogicalRect,
    pub(super) mobile_lbl: Option<LogicalRect>,
    pub(super) mobile_btn: LogicalRect,
    pub(super) close_btn: LogicalRect,
}

pub(super) fn split_rect_to_logical(r: SplitRect) -> LogicalRect {
    LogicalRect::new(r.x, r.y, r.w, r.h)
}

pub(super) fn stage_rect_to_logical(r: StageRect) -> LogicalRect {
    LogicalRect::new(r.x, r.y, r.w, r.h)
}

pub(super) fn compute_mobile_sim_stage_container(vp: LogicalRect, drawer: Option<DrawerTab>) -> StageRect {
    match drawer {
        Some(DrawerTab::Bookmarks) => {
            let eff_w = (vp.w - DRAWER_WIDTH_DIP).max(260.0);
            let dw = (vp.w - eff_w).max(0.0);
            StageRect::new(vp.x + dw, vp.y, eff_w, vp.h)
        }
        Some(_) => {
            let eff_w = (vp.w - DRAWER_WIDTH_DIP).max(260.0);
            StageRect::new(vp.x, vp.y, eff_w, vp.h)
        }
        None => StageRect::new(vp.x, vp.y, vp.w, vp.h),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MobileSimDropdownKind {
    Device,
    Orientation,
    UaMode,
    ColorScheme,
    Zoom,
    Keyboard,
    GeoPreset,
    GeoRadius,
}

pub(super) fn logical_to_px_rect(r: LogicalRect, dpi: u32) -> RECT {
    RECT {
        left: dip_to_px(r.x, dpi),
        top: dip_to_px(r.y, dpi),
        right: dip_to_px(r.x + r.w, dpi),
        bottom: dip_to_px(r.y + r.h, dpi),
    }
}

pub(super) fn compute_split_bar_rects(bar_sr: SplitRect) -> SplitBarRects {
    let bar = split_rect_to_logical(bar_sr);
    let cy = bar.y + (bar.h - 24.0) * 0.5;
    let right = bar.x + bar.w;
    let close_btn = LogicalRect::new((right - 30.0).max(bar.x + 8.0), cy, 24.0, 24.0);
    let mobile_btn = LogicalRect::new((close_btn.x - 78.0).max(bar.x + 8.0), cy, 72.0, 24.0);
    let show_labels = bar.w >= 860.0;
    let mobile_lbl = if show_labels {
        Some(LogicalRect::new(mobile_btn.x - 46.0, bar.y, 42.0, bar.h))
    } else {
        None
    };
    let right_limit = mobile_lbl.map(|r| r.x).unwrap_or(mobile_btn.x) - 6.0;

    let mut x = bar.x + 10.0;
    let desktop_lbl = if show_labels {
        let r = LogicalRect::new(x, bar.y, 48.0, bar.h);
        x += 50.0;
        Some(r)
    } else {
        None
    };
    let desktop_w: f32 = if bar.w >= 540.0 { 118.0 } else { 96.0 };
    let desktop_btn = LogicalRect::new(x, cy, desktop_w.min((right_limit - x).max(40.0)), 24.0);
    x = desktop_btn.x + desktop_btn.w + 6.0;

    let take_slot = |cur_x: &mut f32, want: f32, min_vis: f32| -> LogicalRect {
        let w = (right_limit - *cur_x).clamp(0.0, want);
        if w < min_vis {
            return LogicalRect::new(*cur_x, cy, 0.0, 24.0);
        }
        let r = LogicalRect::new(*cur_x, cy, w, 24.0);
        *cur_x += w + 6.0;
        r
    };

    let sync_scroll_btn = take_slot(&mut x, 88.0, 70.0);
    let sync_input_btn = take_slot(&mut x, 86.0, 68.0);
    let sync_click_btn = take_slot(&mut x, 84.0, 66.0);
    let mobile_ua_btn = take_slot(&mut x, 84.0, 66.0);

    SplitBarRects {
        bar,
        desktop_lbl,
        desktop_btn,
        sync_scroll_btn,
        sync_input_btn,
        sync_click_btn,
        mobile_ua_btn,
        mobile_lbl,
        mobile_btn,
        close_btn,
    }
}

/// Draws hardware-styled Monitor (left) and Smartphone (right) mockup frames around the
/// responsive split WebView viewports using native Direct2D primitives.

pub(super) fn draw_rect_outline(rt: &ID2D1HwndRenderTarget, r: LogicalRect, color: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F) {
    draw_rounded(rt, r, 0.0, 1.0, color);
}

pub(super) fn is_blank_url(url: &str) -> bool {
    let s = url.trim();
    s.is_empty() || s.eq_ignore_ascii_case("about:blank")
}

pub(super) fn palette_bg_rgb(palette: &ThemePalette) -> (u8, u8, u8) {
    (
        (palette.toolbar_bg.r * 255.0).round().clamp(0.0, 255.0) as u8,
        (palette.toolbar_bg.g * 255.0).round().clamp(0.0, 255.0) as u8,
        (palette.toolbar_bg.b * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

pub(super) fn compute_omnibox_adblock_chip_w(omni_w: f32, enabled: bool, show_count: bool) -> f32 {
    if !enabled || omni_w <= 190.0 {
        0.0
    } else if show_count {
        48.0
    } else {
        28.0
    }
}

pub(super) fn compute_nav_layout(
    w_dip: f32,
    tab_h: f32,
    bar_h: f32,
    role_name_w: f32,
    has_update: bool,
    mode: AppMode,
) -> NavLayout {
    let tight = w_dip < 560.0;
    let nav_y = tab_h + (bar_h - 28.0) * 0.5;
    let nav_xs = if tight {
        [6.0, 34.0, 62.0, 90.0]
    } else {
        [8.0, 38.0, 68.0, 98.0]
    };
    let role_x = if tight { 120.0 } else { 132.0 };
    let role_compact_icon_only = w_dip < 500.0;
    let role_w = if role_compact_icon_only {
        28.0
    } else if w_dip < 640.0 {
        (role_name_w + 30.0).clamp(58.0, 86.0)
    } else {
        (role_name_w + 34.0).clamp(70.0, 128.0)
    };
    let role_rect = LogicalRect::new(role_x, nav_y + 2.0, role_w, 24.0);

    let (tool_size, tool_step, right_margin) = if tight {
        (24.0_f32, 26.0_f32, 6.0_f32)
    } else {
        (28.0_f32, 30.0_f32, 8.0_f32)
    };
    // 5 base tools + AI assistant (first slot) + optional dev toolbox.
    let tool_count: usize = if feature_allowed_in_mode(mode, DevFeature::DeveloperToolbox) {
        7
    } else {
        6
    };
    let tool_block_w = tool_step * (tool_count.saturating_sub(1) as f32) + tool_size + right_margin;
    let rx_start = (w_dip - tool_block_w).max(role_x + role_w + 56.0);
    let tool_y = tab_h + (bar_h - tool_size) * 0.5;
    let mut tool_rects = [LogicalRect::new(0.0, 0.0, 0.0, 0.0); 7];
    for (i, slot) in tool_rects.iter_mut().take(tool_count).enumerate() {
        *slot = LogicalRect::new(rx_start + i as f32 * tool_step, tool_y, tool_size, tool_size);
    }

    let (update_rect, right_edge) = if has_update && w_dip >= 680.0 {
        (
            Some(LogicalRect::new(rx_start - 74.0, nav_y + 2.0, 68.0, 24.0)),
            rx_start - 80.0,
        )
    } else {
        (None, rx_start - 6.0)
    };

    let omni_x = role_x + role_w + 8.0;
    let omni_w = (right_edge - omni_x).max(48.0);
    let omnibox_rect = LogicalRect::new(omni_x, nav_y, omni_w, 28.0);

    NavLayout {
        nav_y,
        nav_xs,
        role_rect,
        role_compact_icon_only,
        omnibox_rect,
        update_rect,
        tool_rects,
        tool_count,
    }
}

#[derive(Clone)]

pub(super) fn compute_viewport_rect_dip(w_dip: f32, h_dip: f32, top_h_dip: f32, is_fullscreen: bool) -> LogicalRect {
    if is_fullscreen {
        LogicalRect::new(0.0, 0.0, w_dip.max(100.0), h_dip.max(80.0))
    } else {
        LogicalRect::new(0.0, top_h_dip, w_dip.max(100.0), (h_dip - top_h_dip).max(80.0))
    }
}

/// Resolves Dual-View visibility when one of the split panes enters HTML5 DOM fullscreen.
pub(super) fn resolve_split_fullscreen_visibility(
    desktop_key: &str,
    mobile_key: &str,
    tab_visible: bool,
    html_fullscreen_ctrl: Option<&str>,
) -> (bool, bool, bool) {
    match html_fullscreen_ctrl {
        Some(fs) if fs == desktop_key => (tab_visible, false, false),
        Some(fs) if fs == mobile_key => (false, tab_visible, false),
        _ => (tab_visible, tab_visible, true),
    }
}

