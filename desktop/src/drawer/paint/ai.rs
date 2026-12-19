use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_body_ai(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    area: LogicalRect,
    body_hover: Option<(f32, f32)>,
    data: &DrawerSnapshot,
    ai_image_cache: &mut AiImageBitmapCache,
    x: f32,
    card_w: f32,
    scroll_top: f32,
    clip_bottom: f32,
    hits: &mut Vec<DrawerHit>,
    tooltips: &mut Vec<DrawerTooltip>,
    mut y: f32,
    mut unscroll_h: f32,
) -> (f32, f32) {
    // Drop cached thumbnails whose entries no longer exist.
    let cur_paths: HashSet<&str> = data
        .ai_images
        .iter()
        .filter_map(|img| img.file_path.as_deref())
        .collect();
    ai_image_cache.retain(|path, _| cur_paths.contains(path.as_str()));
    let status = if data.ai_subtab == AiSubTab::Chat {
        data.ai_chat_status.as_str()
    } else {
        data.ai_image_status.as_str()
    };
    if y + 20.0 >= scroll_top && y <= clip_bottom {
        draw_text(
            rt,
            &f.ui_11,
            status,
            LogicalRect::new(x, y, card_w, 18.0),
            pal.text_muted,
            TextAlign::Left,
        );
    }
    y += 22.0;
    unscroll_h += 22.0;

    if data.ai_subtab == AiSubTab::Chat {
        if data.ai_chat.is_empty() {
            let hint = LogicalRect::new(x, y, card_w, 76.0);
            if hint.y + hint.h >= scroll_top && hint.y <= clip_bottom {
                fill_rounded(rt, hint, 8.0, pal.surface_bg);
                draw_rounded(rt, hint, 8.0, 1.0, pal.border);
                draw_text(
                    rt,
                    &f.ui_11,
                    "Tulis pertanyaan di kotak atas, lalu klik Kirim (atau Ctrl+Enter).",
                    LogicalRect::new(hint.x + 12.0, hint.y + 10.0, card_w - 24.0, 40.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
            }
            y += 84.0;
            unscroll_h += 84.0;
        } else {
            // Chat bubbles: user messages right-aligned,
            // assistant messages left-aligned; each bubble
            // hugs the width of its longest wrapped line.
            for entry in &data.ai_chat {
                let label = if entry.user { "Kamu" } else { "AI" };
                let body = if entry.text.is_empty() && !entry.user {
                    "…"
                } else {
                    entry.text.as_str()
                };
                let max_bw = if entry.user {
                    (card_w * 0.82).max(140.0)
                } else {
                    card_w
                };
                let inner_w = (max_bw - 24.0).max(60.0);
                let lines = wrap_text_for_drawer(&f.dwrite, &f.ui_11, body, inner_w);
                let text_w = lines
                    .iter()
                    .map(|line| measure_text_width(&f.dwrite, &f.ui_11, line))
                    .fold(0.0_f32, f32::max);
                let bw = (text_w + 24.0).clamp(110.0, max_bw);
                let bx = if entry.user { x + card_w - bw } else { x };
                let card_h = 26.0 + (lines.len() as f32) * 15.0 + 8.0;
                let cr = LogicalRect::new(bx, y, bw, card_h);
                if cr.y + cr.h >= scroll_top && cr.y <= clip_bottom {
                    let bg = if entry.user { pal.hover_overlay } else { pal.surface_bg };
                    fill_rounded(rt, cr, 8.0, bg);
                    draw_rounded(rt, cr, 8.0, 1.0, pal.border);
                    draw_text(
                        rt,
                        &f.ui_10_bold,
                        label,
                        LogicalRect::new(cr.x + 12.0, cr.y + 5.0, (bw - 24.0).max(40.0), 16.0),
                        if entry.user { pal.accent } else { pal.text_muted },
                        TextAlign::Left,
                    );
                    for (li, line) in lines.iter().enumerate() {
                        draw_text(
                            rt,
                            &f.ui_11,
                            line,
                            LogicalRect::new(
                                cr.x + 12.0,
                                cr.y + 24.0 + (li as f32) * 15.0,
                                (bw - 24.0).max(40.0),
                                15.0,
                            ),
                            pal.text_main,
                            TextAlign::Left,
                        );
                    }
                }
                y += card_h + 8.0;
                unscroll_h += card_h + 8.0;
            }
        }
    } else if data.ai_images.is_empty() {
        let hint = LogicalRect::new(x, y, card_w, 76.0);
        if hint.y + hint.h >= scroll_top && hint.y <= clip_bottom {
            fill_rounded(rt, hint, 8.0, pal.surface_bg);
            draw_rounded(rt, hint, 8.0, 1.0, pal.border);
            draw_text(
                rt,
                &f.ui_11,
                "Tulis deskripsi gambar di kotak atas, lalu klik Kirim (atau Ctrl+Enter).",
                LogicalRect::new(hint.x + 12.0, hint.y + 10.0, card_w - 24.0, 40.0),
                pal.text_muted,
                TextAlign::Left,
            );
        }
        y += 84.0;
        unscroll_h += 84.0;
    } else {
        // Results grid: two thumbnail cells per row. Finished
        // images are decoded once and cached by file path;
        // clicking a cell opens the full saved image.
        let cell_w = ((card_w - 8.0) * 0.5).max(90.0);
        let img_h = cell_w * 0.75;
        let cap_h = 34.0_f32;
        let cell_h = img_h + cap_h;
        let mut idx = 0_usize;
        while idx < data.ai_images.len() {
            for col in 0..2_usize {
                let gi = idx + col;
                let Some(img) = data.ai_images.get(gi) else {
                    break;
                };
                let cx = x + (col as f32) * (cell_w + 8.0);
                let cell = LogicalRect::new(cx, y, cell_w, cell_h);
                if cell.y + cell.h >= scroll_top && cell.y <= clip_bottom {
                    fill_rounded(rt, cell, 8.0, pal.surface_bg);
                    draw_rounded(rt, cell, 8.0, 1.0, pal.border);
                    let img_rect = LogicalRect::new(cx, y, cell_w, img_h);
                    let mut drew = false;
                    if let Some(path) = &img.file_path {
                        let bmp = ai_image_cache.entry(path.clone()).or_insert_with(|| {
                            std::fs::read(path)
                                .ok()
                                .and_then(|bytes| decode_png_bitmap(f, rt, &bytes))
                        });
                        if let Some(bmp) = bmp {
                            let sz = unsafe { bmp.GetSize() };
                            if sz.width > 0.0 && sz.height > 0.0 {
                                let scale = (img_rect.w / sz.width).min(img_rect.h / sz.height);
                                let dw = sz.width * scale;
                                let dh = sz.height * scale;
                                let dest = LogicalRect::new(
                                    img_rect.x + (img_rect.w - dw) * 0.5,
                                    img_rect.y + (img_rect.h - dh) * 0.5,
                                    dw,
                                    dh,
                                );
                                draw_bitmap_rect(rt, bmp, dest);
                                drew = true;
                            }
                        }
                    }
                    if !drew {
                        if img.file_path.is_none() {
                            // Still generating: prompt preview in
                            // the image area, status in the caption.
                            let lines = wrap_text_for_drawer(
                                &f.dwrite,
                                &f.ui_11,
                                &img.prompt,
                                (img_rect.w - 16.0).max(60.0),
                            );
                            for (li, line) in lines.iter().take(4).enumerate() {
                                draw_text(
                                    rt,
                                    &f.ui_11,
                                    line,
                                    LogicalRect::new(
                                        img_rect.x + 8.0,
                                        img_rect.y + 8.0 + (li as f32) * 15.0,
                                        (img_rect.w - 16.0).max(60.0),
                                        15.0,
                                    ),
                                    pal.text_main,
                                    TextAlign::Left,
                                );
                            }
                        } else {
                            draw_text(
                                rt,
                                &f.ui_11,
                                "Gambar tidak dapat dimuat",
                                LogicalRect::new(img_rect.x + 8.0, img_rect.y + 10.0, (img_rect.w - 16.0).max(60.0), 15.0),
                                pal.text_muted,
                                TextAlign::Left,
                            );
                        }
                    }
                    // Caption: prompt (first wrapped line) + status.
                    let cap_lines = wrap_text_for_drawer(
                        &f.dwrite,
                        &f.ui_11,
                        &img.prompt,
                        (cell_w - 16.0).max(60.0),
                    );
                    let mut cap = cap_lines.first().cloned().unwrap_or_default();
                    if cap_lines.len() > 1 && !cap.is_empty() {
                        cap.push('…');
                    }
                    let cap_y = y + img_h + 3.0;
                    draw_text(
                        rt,
                        &f.ui_11,
                        &cap,
                        LogicalRect::new(cx + 8.0, cap_y, (cell_w - 16.0).max(60.0), 15.0),
                        pal.text_main,
                        TextAlign::Left,
                    );
                    draw_text(
                        rt,
                        &f.ui_11,
                        &img.status,
                        LogicalRect::new(cx + 8.0, cap_y + 16.0, (cell_w - 16.0).max(60.0), 15.0),
                        pal.text_muted,
                        TextAlign::Left,
                    );
                    if let Some(path) = &img.file_path {
                        let hovered = body_hover.is_some_and(|(hx, hy)| cell.contains(hx, hy));
                        if hovered {
                            draw_rounded(rt, cell, 8.0, 1.5, pal.accent);
                        }
                        push_clipped_hit(
                            &mut hits,
                            cell,
                            DrawerAction::AiOpenImageFile(path.clone()),
                            scroll_top,
                            clip_bottom,
                        );
                        tooltips.push(DrawerTooltip {
                            rect: cell,
                            key: ai_image_tooltip_key(gi),
                            text: format!("{}\nKlik untuk membuka gambar.", img.prompt),
                        });
                    }
                }
            }
            idx += 2;
            y += cell_h + 8.0;
            unscroll_h += cell_h + 8.0;
        }
    }

    // Send / Stop live in the fixed header directly under the
    // prompt box (see the AiAssistant header arm above).

    // Page-context actions (explicit click only).
    let (ctx_label, ctx_action) = if data.ai_subtab == AiSubTab::Chat {
        ("Tanya AI tentang halaman ini", DrawerAction::AiAskAboutActivePage)
    } else {
        ("Buat gambar dari halaman ini", DrawerAction::AiImageFromActivePage)
    };
    let ctx_r = LogicalRect::new(x, y, card_w, 32.0);
    if y + 32.0 >= scroll_top && y <= clip_bottom {
        draw_btn(rt, f, pal, ctx_r, ctx_label, false, false, body_hover);
        push_clipped_hit(&mut hits, ctx_r, ctx_action, scroll_top, clip_bottom);
    }
    y += 44.0;
    unscroll_h += 44.0;

    // Privacy note (below the context button; previously
    // drawn on top of it due to a y-offset bug).
    if y + 30.0 >= scroll_top && y <= clip_bottom {
        draw_text(
            rt,
            &f.ui_11,
            "Prompt & teks halaman yang dikirim ke AI keluar ke",
            LogicalRect::new(x, y, card_w, 15.0),
            pal.text_muted,
            TextAlign::Left,
        );
        draw_text(
            rt,
            &f.ui_11,
            "server Perchance (generator pihak ketiga).",
            LogicalRect::new(x, y + 15.0, card_w, 15.0),
            pal.text_muted,
            TextAlign::Left,
        );
    }
    y += 30.0;
    unscroll_h += 30.0;

    // Manual fallback: open the generator as a visible tab.
    let fb_r = LogicalRect::new(x, y, card_w, 32.0);
    if y + 32.0 >= scroll_top && y <= clip_bottom {
        draw_btn(rt, f, pal, fb_r, "Buka generator sebagai tab", false, false, body_hover);
        push_clipped_hit(&mut hits, fb_r, DrawerAction::AiOpenGeneratorTab, scroll_top, clip_bottom);
    }
    unscroll_h += 40.0;
    (y, unscroll_h)
}
