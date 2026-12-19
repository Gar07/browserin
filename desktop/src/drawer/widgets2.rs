use super::*;

pub(super) fn compact_folder_label(full_path: &str) -> String {
    let trimmed = full_path.trim();
    if trimmed.is_empty() {
        return "Bawaan OS".to_string();
    }
    std::path::Path::new(trimmed)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| trimmed.to_string())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_btn(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    r: LogicalRect,
    label: &str,
    primary: bool,
    danger: bool,
    hover: Option<(f32, f32)>,
) {
    let hovered = hover.is_some_and(|(hx, hy)| r.contains(hx, hy));
    let bg = if primary {
        pal.accent
    } else if hovered {
        pal.hover_overlay
    } else {
        pal.surface_bg
    };
    fill_rounded(rt, r, 8.0, bg);
    if !primary {
        draw_rounded(rt, r, 8.0, 1.0, pal.border);
    }
    let fg = if primary {
        contrast_fg(pal.accent)
    } else if danger {
        pal.danger
    } else {
        pal.text_main
    };
    draw_text(rt, &f.ui_11, label, r, fg, TextAlign::Center);
}

pub(super) fn draw_disabled_btn(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    r: LogicalRect,
    label: &str,
) {
    fill_rounded(rt, r, 8.0, pal.panel_bg);
    draw_rounded(rt, r, 8.0, 1.0, pal.border);
    let fg = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
        a: 0.48,
        ..pal.text_muted
    };
    draw_text(rt, &f.ui_11, label, r, fg, TextAlign::Center);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn draw_subtab_strip<T: Copy + PartialEq, const N: usize>(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    area_x: f32,
    area_w: f32,
    y: f32,
    sub_h: f32,
    hover: Option<(f32, f32)>,
    rects: [LogicalRect; N],
    items: [(T, &str, fn(T) -> DrawerAction); N],
    selected: T,
    hits: &mut Vec<DrawerHit>,
) {
    fill_rect(
        rt,
        LogicalRect::new(area_x + 1.0, y, (area_w - 1.0).max(1.0), sub_h),
        pal.surface_bg,
    );
    let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
        a: 0.35,
        ..pal.text_muted
    };
    for (idx, (val, lbl, mk_act)) in items.into_iter().enumerate() {
        let r = rects[idx];
        let active = selected == val;
        let hovered = hover.is_some_and(|(hx, hy)| r.contains(hx, hy));
        if active {
            fill_rect(rt, r, pal.panel_bg);
            fill_rect(rt, LogicalRect::new(r.x, y, r.w, 2.5), pal.accent);
            if idx > 0 {
                draw_line(rt, r.x + 0.5, y, r.x + 0.5, y + sub_h, 1.0, pal.border);
            }
            if idx + 1 < N {
                draw_line(rt, r.x + r.w - 0.5, y, r.x + r.w - 0.5, y + sub_h, 1.0, pal.border);
            }
        } else {
            if hovered {
                fill_rect(rt, LogicalRect::new(r.x, y, r.w, sub_h - 1.0), pal.hover_overlay);
            }
            draw_line(rt, r.x, y + sub_h, r.x + r.w, y + sub_h, 1.0, pal.border);
            if idx + 1 < N && selected != items[idx + 1].0 && !hovered {
                let next_hov = hover.is_some_and(|(hx, hy)| rects[idx + 1].contains(hx, hy));
                if !next_hov {
                    draw_line(
                        rt,
                        r.x + r.w - 0.5,
                        y + 9.0,
                        r.x + r.w - 0.5,
                        y + sub_h - 9.0,
                        1.0,
                        sep_col,
                    );
                }
            }
        }
        draw_text(
            rt,
            &f.ui_tab,
            lbl,
            r,
            if active { pal.text_main } else { pal.text_muted },
            TextAlign::Center,
        );
        hits.push(DrawerHit {
            rect: r,
            action: mk_act(val),
        });
    }
}

pub fn has_pinned_subbar(tab: DrawerTab) -> bool {
    matches!(
        tab,
        DrawerTab::Bookmarks
            | DrawerTab::History
            | DrawerTab::Profiles
            | DrawerTab::Downloads
            | DrawerTab::Workspaces
            | DrawerTab::Monitor
            | DrawerTab::DeveloperToolbox
            | DrawerTab::AiAssistant
    )
}

/// Greedy word-wrap for sidebar text blocks (AI chat transcript):
/// splits on whitespace, hard-splits words wider than `max_w`.
pub(super) fn wrap_text_for_drawer(
    dwrite: &windows::Win32::Graphics::DirectWrite::IDWriteFactory,
    fmt: &windows::Win32::Graphics::DirectWrite::IDWriteTextFormat,
    text: &str,
    max_w: f32,
) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for para in text.split('\n') {
        if para.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut cur = String::new();
        for word in para.split_whitespace() {
            // Hard-split a single word wider than the line.
            if !cur.is_empty()
                && measure_text_width(dwrite, fmt, &format!("{cur} {word}")) > max_w
            {
                lines.push(std::mem::take(&mut cur));
            }
            if measure_text_width(dwrite, fmt, word) > max_w {
                let mut chunk = String::new();
                for ch in word.chars() {
                    let trial = format!("{chunk}{ch}");
                    if !chunk.is_empty() && measure_text_width(dwrite, fmt, &trial) > max_w {
                        lines.push(std::mem::take(&mut chunk));
                    }
                    chunk.push(ch);
                }
                cur = chunk;
            } else if cur.is_empty() {
                cur = word.to_string();
            } else {
                cur.push(' ');
                cur.push_str(word);
            }
        }
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

#[allow(clippy::too_many_arguments)]
