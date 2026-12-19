use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_monitor_passwords(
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
    profile_target: Option<&ProfileSummary>,
    y: f32,
    mut unscroll_h: f32,
) -> f32 {
            let vault_h = if profile_target.is_some() {
                let list_h = if data.password_load_error.is_some() {
                    84.0
                } else if data.passwords.is_empty() {
                    26.0
                } else {
                    (data.passwords.len() as f32) * 58.0
                };
                let never_h = if data.password_never_count > 0 { 28.0 } else { 0.0 };
                46.0 + list_h + never_h
            } else {
                64.0
            };
            let vault_card = LogicalRect::new(x, y, card_w, vault_h);
            if vault_card.y + vault_card.h >= scroll_top && vault_card.y <= clip_bottom {
                fill_rounded(rt, vault_card, 8.0, pal.surface_bg);
                draw_rounded(rt, vault_card, 8.0, 1.0, pal.border);
                draw_text(
                    rt,
                    &f.ui_12_bold,
                    "Kata Sandi",
                    LogicalRect::new(vault_card.x + 12.0, vault_card.y + 8.0, 96.0, 20.0),
                    pal.text_main,
                    TextAlign::Left,
                );
                if let Some(prof) = profile_target {
                    let add_r = LogicalRect::new(vault_card.x + card_w - 76.0, vault_card.y + 7.0, 64.0, 22.0);
                    draw_btn(rt, f, pal, add_r, "Tambah", false, false, body_hover);
                    push_clipped_hit(
                        &mut hits,
                        add_r,
                        DrawerAction::PasswordAddOpen(prof.id.clone()),
                        scroll_top,
                        clip_bottom,
                    );

                    let chip_w = (add_r.x - (vault_card.x + 102.0) - 6.0).min(134.0);
                    if chip_w >= 64.0 {
                        let chip_r = LogicalRect::new(add_r.x - chip_w - 6.0, vault_card.y + 6.0, chip_w, 24.0);
                        draw_dropdown(
                            rt,
                            f,
                            pal,
                            chip_r,
                            &prof.name,
                            Some(&prof.color),
                            body_hover,
                        );
                        push_clipped_hit(
                            &mut hits,
                            chip_r,
                            DrawerAction::OpenDropdown(DropdownKind::NetworkProfile),
                            scroll_top,
                            clip_bottom,
                        );
                    }

                    let mut py_row = vault_card.y + 38.0;
                    if let Some(load_err) = data.password_load_error.as_deref() {
                        draw_text(
                            rt,
                            &f.ui_11,
                            "Brankas sandi tidak dapat dibuka. File aslinya dikarantina agar tidak tertimpa.",
                            LogicalRect::new(vault_card.x + 12.0, py_row, card_w - 24.0, 20.0),
                            pal.danger,
                            TextAlign::Left,
                        );
                        draw_text(
                            rt,
                            &f.ui_11,
                            load_err,
                            LogicalRect::new(vault_card.x + 12.0, py_row + 20.0, card_w - 24.0, 20.0),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                        let reset_r = LogicalRect::new(
                            vault_card.x + 12.0,
                            py_row + 46.0,
                            132.0,
                            24.0,
                        );
                        draw_btn(rt, f, pal, reset_r, "Reset Brankas", false, false, body_hover);
                        push_clipped_hit(
                            &mut hits,
                            reset_r,
                            DrawerAction::PasswordVaultReset(prof.id.clone()),
                            scroll_top,
                            clip_bottom,
                        );
                    } else if data.passwords.is_empty() {
                        draw_text(
                            rt,
                            &f.ui_11,
                            "Belum ada sandi tersimpan (0).",
                            LogicalRect::new(vault_card.x + 12.0, py_row, card_w - 24.0, 20.0),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                    } else {
                        for entry in &data.passwords {
                            let is_match = data.active_tab_profile_id.as_deref() == Some(prof.id.as_str())
                                && data.active_origin.as_deref() == Some(entry.origin.as_str());
                            let row_box = LogicalRect::new(vault_card.x + 10.0, py_row, card_w - 20.0, 52.0);
                            if row_box.y + row_box.h >= scroll_top && row_box.y <= clip_bottom {
                                fill_rounded(rt, row_box, 8.0, pal.panel_bg);
                                draw_rounded(
                                    rt,
                                    row_box,
                                    8.0,
                                    1.0,
                                    if is_match { pal.accent } else { pal.border },
                                );
                                draw_text(
                                    rt,
                                    &f.ui_11,
                                    &format!("{} | {}", entry.username, entry.origin),
                                    LogicalRect::new(row_box.x + 8.0, row_box.y + 5.0, row_box.w - 16.0, 16.0),
                                    pal.text_main,
                                    TextAlign::Left,
                                );

                                let is_revealed = data.revealed_password_id.as_deref() == Some(entry.id.as_str());
                                let pw_disp = if is_revealed {
                                    entry.password.as_str()
                                } else {
                                    "••••••••"
                                };

                                let del_r = LogicalRect::new(row_box.x + row_box.w - 28.0, row_box.y + 24.0, 22.0, 22.0);
                                if body_hover.is_some_and(|(hx, hy)| del_r.contains(hx, hy)) {
                                    fill_rounded(rt, del_r, 6.0, pal.hover_overlay);
                                }
                                draw_icon(f, rt, IconKind::Trash, del_r, 11.0, pal.danger);
                                push_clipped_hit(
                                    &mut hits,
                                    del_r,
                                    DrawerAction::PasswordDelete(prof.id.clone(), entry.id.clone()),
                                    scroll_top,
                                    clip_bottom,
                                );

                                let copy_r = LogicalRect::new(del_r.x - 50.0, row_box.y + 24.0, 46.0, 22.0);
                                draw_btn(rt, f, pal, copy_r, "Salin", false, false, body_hover);
                                push_clipped_hit(
                                    &mut hits,
                                    copy_r,
                                    DrawerAction::PasswordCopy(entry.id.clone()),
                                    scroll_top,
                                    clip_bottom,
                                );

                                let eye_r = LogicalRect::new(copy_r.x - 52.0, row_box.y + 24.0, 48.0, 22.0);
                                draw_btn(
                                    rt,
                                    f,
                                    pal,
                                    eye_r,
                                    if is_revealed { "Tutup" } else { "Lihat" },
                                    false,
                                    false,
                                    body_hover,
                                );
                                push_clipped_hit(
                                    &mut hits,
                                    eye_r,
                                    DrawerAction::PasswordToggleReveal(entry.id.clone()),
                                    scroll_top,
                                    clip_bottom,
                                );

                                let mut pw_max_x = eye_r.x - 6.0;
                                if is_match {
                                    let fill_r = LogicalRect::new(eye_r.x - 68.0, row_box.y + 24.0, 64.0, 22.0);
                                    draw_btn(rt, f, pal, fill_r, "Isi Form", true, false, body_hover);
                                    push_clipped_hit(
                                        &mut hits,
                                        fill_r,
                                        DrawerAction::PasswordFill(entry.id.clone()),
                                        scroll_top,
                                        clip_bottom,
                                    );
                                    pw_max_x = fill_r.x - 6.0;
                                }

                                let pw_w = (pw_max_x - (row_box.x + 8.0)).max(24.0);
                                draw_text(
                                    rt,
                                    &f.ui_11,
                                    pw_disp,
                                    LogicalRect::new(row_box.x + 8.0, row_box.y + 26.0, pw_w, 18.0),
                                    if is_revealed { pal.text_main } else { pal.text_muted },
                                    TextAlign::Left,
                                );
                            }
                            py_row += 58.0;
                        }
                    }

                    if data.password_never_count > 0 {
                        let foot_y = vault_card.y + vault_card.h - 26.0;
                        draw_text(
                            rt,
                            &f.ui_11,
                            &format!("{} situs diabaikan", data.password_never_count),
                            LogicalRect::new(vault_card.x + 12.0, foot_y, card_w - 116.0, 18.0),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                        let rst_n = LogicalRect::new(vault_card.x + card_w - 94.0, foot_y - 2.0, 82.0, 22.0);
                        draw_btn(rt, f, pal, rst_n, "Reset Abai", false, false, body_hover);
                        push_clipped_hit(
                            &mut hits,
                            rst_n,
                            DrawerAction::PasswordResetNever(prof.id.clone()),
                            scroll_top,
                            clip_bottom,
                        );
                    }
                } else {
                    draw_text(
                        rt,
                        &f.ui_11,
                        "Belum ada profil persisten.",
                        LogicalRect::new(vault_card.x + 12.0, vault_card.y + 34.0, card_w - 24.0, 20.0),
                        pal.text_muted,
                        TextAlign::Left,
                    );
                }
            }
            unscroll_h += vault_card.h;
        }
    }
    unscroll_h
}
