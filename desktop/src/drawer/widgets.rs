use super::*;
use super::filter::*;
use super::widgets2::*;

pub(super) fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_anchor_link(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    r: LogicalRect,
    label: &str,
    danger: bool,
    hover: Option<(f32, f32)>,
    align: TextAlign,
) {
    let hovered = hover.is_some_and(|(hx, hy)| r.contains(hx, hy));
    let fg = if danger { pal.danger } else { pal.accent };
    draw_text(rt, &f.ui_11, label, r, fg, align);
    let tw = measure_text_width(&f.dwrite, &f.ui_11, label).min(r.w);
    let ux = match align {
        TextAlign::Left => r.x,
        TextAlign::Right => r.x + r.w - tw,
        TextAlign::Center => r.x + (r.w - tw) * 0.5,
    };
    let uy = r.y + r.h * 0.5 + 7.5;
    let line_col = if hovered {
        fg
    } else {
        windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F { a: 0.45, ..fg }
    };
    draw_line(rt, ux, uy, ux + tw, uy, 1.0, line_col);
}

#[derive(Clone, Copy)]
pub(super) struct DownloadRowActionRects {
    pub(super) more_btn: LogicalRect,
    pub(super) open_link: LogicalRect,
    pub(super) folder_link: LogicalRect,
}

pub(super) fn compute_download_item_action_rects(
    row_x: f32,
    row_y: f32,
    row_w: f32,
    btn_y: f32,
    open_w: f32,
    folder_w: f32,
) -> DownloadRowActionRects {
    let more_btn = LogicalRect::new(row_x + row_w - 28.0, row_y + 4.0, 26.0, 24.0);
    let open_link = LogicalRect::new(row_x + 4.0, btn_y, open_w, 22.0);
    let folder_link = LogicalRect::new(open_link.x + open_w + 12.0, btn_y, folder_w, 22.0);
    DownloadRowActionRects {
        more_btn,
        open_link,
        folder_link,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_empty_state_card(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    card: LogicalRect,
    ico: IconKind,
    heading: &str,
    subtitle: &str,
) {
    fill_rounded(rt, card, 8.0, pal.surface_bg);
    draw_rounded(rt, card, 8.0, 1.0, pal.border);
    draw_icon(
        f,
        rt,
        ico,
        LogicalRect::new(card.x + (card.w - 30.0) * 0.5, card.y + 16.0, 30.0, 30.0),
        21.0,
        pal.text_muted,
    );
    draw_text(
        rt,
        &f.ui_12_bold,
        heading,
        LogicalRect::new(card.x + 14.0, card.y + 52.0, card.w - 28.0, 20.0),
        pal.text_main,
        TextAlign::Center,
    );
    draw_text(
        rt,
        &f.ui_11,
        subtitle,
        LogicalRect::new(card.x + 14.0, card.y + 74.0, card.w - 28.0, 32.0),
        pal.text_muted,
        TextAlign::Center,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_search_box(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    x: f32,
    sub_y: f32,
    w: f32,
    query: &str,
    clear_act: DrawerAction,
    hover: Option<(f32, f32)>,
    hits: &mut Vec<DrawerHit>,
) {
    let search_box = LogicalRect::new(x, sub_y, w, 32.0);
    fill_rounded(rt, search_box, 8.0, pal.omnibox_bg);
    draw_rounded(rt, search_box, 8.0, 1.0, pal.border);
    draw_icon(
        f,
        rt,
        IconKind::Search,
        LogicalRect::new(search_box.x + 6.0, sub_y + 4.0, 22.0, 24.0),
        12.5,
        pal.text_muted,
    );
    if !query.is_empty() {
        let clr_q_r = LogicalRect::new(
            search_box.x + search_box.w - 28.0,
            sub_y + 3.0,
            26.0,
            26.0,
        );
        if hover.is_some_and(|(hx, hy)| clr_q_r.contains(hx, hy)) {
            fill_rounded(rt, clr_q_r, 6.0, pal.hover_overlay);
        }
        draw_icon(f, rt, IconKind::Xmark, clr_q_r, 11.0, pal.text_muted);
        hits.push(DrawerHit {
            rect: clr_q_r,
            action: clear_act,
        });
    }
}

pub(super) fn draw_subtle_remove_btn(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    r: LogicalRect,
    ico: IconKind,
    hover: Option<(f32, f32)>,
) {
    let hov = hover.is_some_and(|(hx, hy)| r.contains(hx, hy));
    if hov {
        fill_rounded(rt, r, 6.0, pal.hover_overlay);
    }
    draw_icon(
        f,
        rt,
        ico,
        r,
        12.0,
        if hov { pal.danger } else { pal.text_muted },
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_small_pill(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    r: LogicalRect,
    label: &str,
    bg: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F,
    fg: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F,
    border: Option<windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F>,
) {
    fill_rounded(rt, r, 5.0, bg);
    if let Some(bc) = border {
        draw_rounded(rt, r, 5.0, 1.0, bc);
    }
    draw_text(rt, &f.ui_10_bold, label, r, fg, TextAlign::Center);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_dropdown(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    r: LogicalRect,
    value_text: &str,
    badge_color: Option<&str>,
    hover: Option<(f32, f32)>,
) {
    let hovered = hover.is_some_and(|(hx, hy)| r.contains(hx, hy));
    fill_rounded(
        rt,
        r,
        8.0,
        if hovered { pal.hover_overlay } else { pal.panel_bg },
    );
    draw_rounded(rt, r, 8.0, 1.0, if hovered { pal.accent } else { pal.border });
    let mut tx = r.x + 8.0;
    if let Some(hex) = badge_color {
        let dot_col = parse_hex_color(hex, pal.accent);
        fill_rounded(
            rt,
            LogicalRect::new(tx, r.y + (r.h - 8.0) * 0.5, 8.0, 8.0),
            4.0,
            dot_col,
        );
        tx += 13.0;
    }
    let text_w = (r.x + r.w - 22.0 - tx).max(16.0);
    draw_text(
        rt,
        &f.ui_11,
        value_text,
        LogicalRect::new(tx, r.y, text_w, r.h),
        pal.text_main,
        TextAlign::Left,
    );
    draw_icon(
        f,
        rt,
        IconKind::ChevronDown,
        LogicalRect::new(r.x + r.w - 20.0, r.y, 16.0, r.h),
        10.5,
        pal.text_muted,
    );
}

pub(super) struct SettingGroupRow<'a> {
    pub(super) label: &'a str,
    pub(super) tooltip_key: &'static str,
    pub(super) tooltip: String,
    pub(super) value: String,
    pub(super) badge_color: Option<&'a str>,
    pub(super) dropdown: DropdownKind,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_setting_group_card(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    x: f32,
    y: f32,
    card_w: f32,
    title: &str,
    subtitle: Option<&str>,
    rows: Vec<SettingGroupRow<'_>>,
    scroll_top: f32,
    clip_bottom: f32,
    body_hover: Option<(f32, f32)>,
    hits: &mut Vec<DrawerHit>,
    tooltips: &mut Vec<DrawerTooltip>,
) -> f32 {
    let header_h = if subtitle.is_some() { 52.0 } else { 32.0 };
    let row_h = 34.0_f32;
    let card_h = header_h + rows.len() as f32 * row_h + 6.0;
    let card = LogicalRect::new(x, y, card_w, card_h);
    if card.y + card.h >= scroll_top && card.y <= clip_bottom {
        fill_rounded(rt, card, 8.0, pal.surface_bg);
        draw_rounded(rt, card, 8.0, 1.0, pal.border);
        draw_text(
            rt,
            &f.ui_12_bold,
            title,
            LogicalRect::new(card.x + 12.0, card.y + 8.0, card_w - 24.0, 18.0),
            pal.text_main,
            TextAlign::Left,
        );
        if let Some(sub) = subtitle {
            draw_text(
                rt,
                &f.ui_11,
                sub,
                LogicalRect::new(card.x + 12.0, card.y + 28.0, card_w - 24.0, 16.0),
                pal.text_muted,
                TextAlign::Left,
            );
        }
        let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
            a: 0.45,
            ..pal.border
        };
        let dd_w = 134.0_f32.min((card_w * 0.44).max(96.0));
        for (idx, row) in rows.into_iter().enumerate() {
            let ry = card.y + header_h + idx as f32 * row_h;
            if idx > 0 {
                draw_line(
                    rt,
                    card.x + 12.0,
                    ry,
                    card.x + card_w - 12.0,
                    ry,
                    1.0,
                    sep_col,
                );
            }
            let lbl_r = LogicalRect::new(card.x + 12.0, ry + 5.0, card_w - dd_w - 30.0, 24.0);
            draw_text(rt, &f.ui_11, row.label, lbl_r, pal.text_main, TextAlign::Left);
            push_clipped_tooltip(
                tooltips,
                lbl_r,
                row.tooltip_key,
                row.tooltip,
                scroll_top,
                clip_bottom,
            );

            let dd_r = LogicalRect::new(card.x + card_w - dd_w - 12.0, ry + 5.0, dd_w, 24.0);
            draw_dropdown(rt, f, pal, dd_r, &row.value, row.badge_color, body_hover);
            push_clipped_hit(
                hits,
                dd_r,
                DrawerAction::OpenDropdown(row.dropdown),
                scroll_top,
                clip_bottom,
            );
        }
    }
    card_h
}

