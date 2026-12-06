//! Direct2D floating sidebar rendering & hit-zone generation for History, Profiles,
//! Downloads, Workspaces, and Task Monitor / Settings / Updater.

use std::collections::HashSet;

use roletab_core::downloads::{
    compute_eta_secs, format_bytes_human, format_eta_human, format_speed_human,
};
use roletab_core::history::HistoryEntry;
use roletab_core::passwords::SavedPasswordEntry;
use roletab_core::profile::{DnsMode, ProfileSummary, ProxyMode};
use roletab_core::state::{
    AppPreferences, DownloadEngineKind, DownloadEntry, DownloadStatus, Language, TabEntry,
    ThemeMode, UiDensity,
};
use roletab_core::torrent::{resolve_torrent_open_path, TorrentState, TorrentTaskEntry};
use roletab_core::updater::UpdateCheckResult;
use roletab_core::workspace::WorkspacePreset;
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;

use crate::d2d::{
    draw_line, draw_rounded, draw_text, fill_rect, fill_rounded, D2dFactorySet, LogicalRect,
    TextAlign,
};
use crate::icons::{draw_icon, IconKind};
use crate::theme::{contrast_fg, parse_hex_color, ThemePalette};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DrawerTab {
    History,
    Profiles,
    Downloads,
    Workspaces,
    Monitor,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DownloadFilter {
    #[default]
    All,
    Active,
    Completed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MonitorSubTab {
    #[default]
    Info,
    Settings,
    Dns,
    Passwords,
}

pub fn compute_subtab_rects<const N: usize>(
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

pub fn compute_monitor_tab_rects(area_x: f32, area_w: f32, y: f32, h: f32) -> [LogicalRect; 4] {
    compute_subtab_rects(area_x, area_w, y, h, [0.68_f32, 1.14, 1.09, 1.09])
}

#[derive(Clone, Debug)]
pub enum DrawerAction {
    Close,
    SelectMonitorTab(MonitorSubTab),
    ClearHistory,
    HistoryOpen(String),
    HistoryDelete(String),
    CreateProfile,
    ImportProfile,
    ProfileMenu(String),
    DownloadOpen(String),
    DownloadReveal(String),
    DownloadFilterSelect(DownloadFilter),
    DownloadClearQuery,
    DownloadPromptUrl,
    DownloadPromptTorrent,
    DownloadConfirmClear,
    DownloadPause(String),
    DownloadResume(String),
    DownloadCancel(String),
    DownloadRemove(String),
    TorrentPause(String),
    TorrentResume(String),
    TorrentRemove(String),
    TorrentOpen(String),
    TorrentReveal(String),
    DownloadsPickFolder,
    DownloadsResetFolder,
    ToggleGroupDownloads,
    ToggleSegmentedDownloads,
    CycleDownloadThreads,
    ToggleTorrentEnabled,
    ToggleTorrentAutoStop,
    ToggleTorrentDht,
    CycleTorrentMaxDown,
    CycleTorrentMaxUp,
    EditTorrentProxy,
    WorkspaceCreate,
    WorkspaceLaunch(String),
    WorkspaceDelete(String),
    TabSleep(String),
    CycleTheme,
    CycleDensity,
    CycleSleepMinutes,
    ToggleSaveHistory,
    CycleHistoryRetention,
    ToggleSavePasswords,
    MonitorCycleProfile,
    ProfileSetDnsPreset(String, DnsMode),
    ProfileEditDnsCustom(String),
    ProfileSetProxyDirect(String),
    ProfileEditProxy(String, Option<ProxyMode>),
    PasswordAddOpen(String),
    PasswordFill(String),
    PasswordToggleReveal(String),
    PasswordCopy(String),
    PasswordDelete(String, String),
    PasswordResetNever(String),
    CheckUpdate,
    InstallUpdate,
}

#[derive(Clone)]
pub struct DrawerHit {
    pub rect: LogicalRect,
    pub action: DrawerAction,
}

#[derive(Clone)]
pub struct DrawerSnapshot {
    pub active: DrawerTab,
    pub monitor_subtab: MonitorSubTab,
    pub is_ephemeral: bool,
    pub active_tab_profile_id: Option<String>,
    pub active_origin: Option<String>,
    pub monitor_dns_profile_id: Option<String>,
    pub pending_dns_profiles: HashSet<String>,
    pub pending_proxy_profiles: HashSet<String>,
    pub passwords: Vec<SavedPasswordEntry>,
    pub password_never_count: usize,
    pub revealed_password_id: Option<String>,
    pub history: Vec<HistoryEntry>,
    pub profiles: Vec<ProfileSummary>,
    pub downloads: Vec<DownloadEntry>,
    pub torrents: Vec<TorrentTaskEntry>,
    pub download_filter: DownloadFilter,
    pub download_query: String,
    pub downloads_dir_display: String,
    pub has_custom_downloads_dir: bool,
    pub workspaces: Vec<WorkspacePreset>,
    pub tabs: Vec<TabEntry>,
    pub total_memory_mb: u64,
    pub prefs: AppPreferences,
    pub update_result: Option<UpdateCheckResult>,
    pub update_status: String,
    pub update_percent: Option<u8>,
    pub webview2_version: String,
}

#[derive(Clone, Copy)]
enum UnifiedDownloadRow<'a> {
    Http(&'a DownloadEntry),
    Torrent(&'a TorrentTaskEntry),
}

impl<'a> UnifiedDownloadRow<'a> {
    fn sort_ts(&self) -> u64 {
        match self {
            Self::Http(d) => d.started_at,
            Self::Torrent(t) => t.added_at_secs,
        }
    }
}

fn filter_unified_downloads<'a>(
    downloads: &'a [DownloadEntry],
    torrents: &'a [TorrentTaskEntry],
    filter: DownloadFilter,
    query: &str,
) -> Vec<UnifiedDownloadRow<'a>> {
    let q = query.trim().to_ascii_lowercase();
    let mut rows = Vec::new();
    for d in downloads {
        let tab_ok = match filter {
            DownloadFilter::All => true,
            DownloadFilter::Active => {
                d.status == DownloadStatus::InProgress || d.status == DownloadStatus::Paused
            }
            DownloadFilter::Completed => d.status == DownloadStatus::Completed,
        };
        if !tab_ok {
            continue;
        }
        let q_ok = q.is_empty()
            || d.file_name.to_ascii_lowercase().contains(&q)
            || d.url.to_ascii_lowercase().contains(&q)
            || d.profile_name.to_ascii_lowercase().contains(&q);
        if q_ok {
            rows.push(UnifiedDownloadRow::Http(d));
        }
    }
    for t in torrents {
        let tab_ok = match filter {
            DownloadFilter::All => true,
            DownloadFilter::Active => matches!(
                t.state,
                TorrentState::Initializing
                    | TorrentState::Downloading
                    | TorrentState::Seeding
                    | TorrentState::Paused
            ),
            DownloadFilter::Completed => t.state == TorrentState::Completed,
        };
        if !tab_ok {
            continue;
        }
        let q_ok = q.is_empty()
            || t.name.to_ascii_lowercase().contains(&q)
            || t.info_hash.to_ascii_lowercase().contains(&q)
            || t.source_uri.to_ascii_lowercase().contains(&q)
            || t.profile_name.to_ascii_lowercase().contains(&q)
            || (q.len() >= 3 && "torrent".starts_with(&q));
        if q_ok {
            rows.push(UnifiedDownloadRow::Torrent(t));
        }
    }
    rows.sort_by(|a, b| b.sort_ts().cmp(&a.sort_ts()));
    rows
}

#[cfg(test)]
fn filter_downloads<'a>(
    downloads: &'a [DownloadEntry],
    filter: DownloadFilter,
    query: &str,
) -> Vec<&'a DownloadEntry> {
    filter_unified_downloads(downloads, &[], filter, query)
        .into_iter()
        .filter_map(|row| match row {
            UnifiedDownloadRow::Http(d) => Some(d),
            UnifiedDownloadRow::Torrent(_) => None,
        })
        .collect()
}

fn push_clipped_hit(
    hits: &mut Vec<DrawerHit>,
    r: LogicalRect,
    action: DrawerAction,
    clip_top: f32,
    clip_bottom: f32,
) {
    let top = r.y.max(clip_top);
    let bottom = (r.y + r.h).min(clip_bottom);
    if bottom > top + 1.0 {
        hits.push(DrawerHit {
            rect: LogicalRect::new(r.x, top, r.w, bottom - top),
            action,
        });
    }
}

pub struct DrawerPaintOutput {
    pub hits: Vec<DrawerHit>,
    pub max_scroll: f32,
}

pub fn clamp_drawer_scroll(scroll_y: f32, content_height: f32, viewport_height: f32) -> f32 {
    let max_scroll = (content_height - viewport_height).max(0.0);
    scroll_y.clamp(0.0, max_scroll)
}

fn format_bytes(bytes: u64) -> String {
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

fn draw_btn(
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

fn draw_disabled_btn(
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

#[allow(clippy::too_many_arguments)]
fn draw_subtab_strip<T: Copy + PartialEq, const N: usize>(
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
        DrawerTab::History
            | DrawerTab::Profiles
            | DrawerTab::Downloads
            | DrawerTab::Workspaces
            | DrawerTab::Monitor
    )
}

pub fn paint_drawer(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    area: LogicalRect,
    hover: Option<(f32, f32)>,
    scroll_y: f32,
    data: &DrawerSnapshot,
) -> DrawerPaintOutput {
    let mut hits = Vec::new();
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
        DrawerTab::History => "Riwayat",
        DrawerTab::Profiles => "Kelola Profil",
        DrawerTab::Downloads => "Unduhan",
        DrawerTab::Workspaces => "Workspace",
        DrawerTab::Monitor => "Monitor & Setelan",
    };
    let close_r = LogicalRect::new(area.x + area.w - 38.0, area.y + 7.0, 30.0, 30.0);
    let title_w = if data.active == DrawerTab::Downloads {
        let tor_r = LogicalRect::new(close_r.x - 102.0, area.y + 9.0, 96.0, 26.0);
        let url_r = LogicalRect::new(tor_r.x - 82.0, area.y + 9.0, 76.0, 26.0);
        draw_btn(rt, f, pal, url_r, "Unduh URL", true, false, hover);
        draw_btn(rt, f, pal, tor_r, "Unduh Torrent", false, false, hover);
        hits.push(DrawerHit {
            rect: url_r,
            action: DrawerAction::DownloadPromptUrl,
        });
        hits.push(DrawerHit {
            rect: tor_r,
            action: DrawerAction::DownloadPromptTorrent,
        });
        (url_r.x - area.x - 20.0).max(52.0)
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

    // Pinned top sub-bar for search/create controls (stays anchored while scrolling below)
    match data.active {
        DrawerTab::History => {
            let sub_y = scroll_top + 10.0;
            let search_box = LogicalRect::new(x, sub_y, card_w - 116.0, 32.0);
            fill_rounded(rt, search_box, 8.0, pal.omnibox_bg);
            draw_rounded(rt, search_box, 8.0, 1.0, pal.border);
            let clear_r = LogicalRect::new(x + card_w - 108.0, sub_y, 108.0, 32.0);
            draw_btn(rt, f, pal, clear_r, "Bersihkan", false, true, hover);
            if !data.is_ephemeral {
                hits.push(DrawerHit {
                    rect: clear_r,
                    action: DrawerAction::ClearHistory,
                });
            }
            scroll_top += 50.0;
            draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);
        }
        DrawerTab::Profiles => {
            let sub_y = scroll_top + 10.0;
            let create_r = LogicalRect::new(x, sub_y, 108.0, 32.0);
            let import_r = LogicalRect::new(x + 116.0, sub_y, 96.0, 32.0);
            draw_btn(rt, f, pal, create_r, "Buat Profil", true, false, hover);
            draw_btn(rt, f, pal, import_r, "Impor Zip", false, false, hover);
            hits.push(DrawerHit {
                rect: create_r,
                action: DrawerAction::CreateProfile,
            });
            hits.push(DrawerHit {
                rect: import_r,
                action: DrawerAction::ImportProfile,
            });
            scroll_top += 50.0;
            draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);
        }
        DrawerTab::Workspaces => {
            let sub_y = scroll_top + 10.0;
            let name_box = LogicalRect::new(x, sub_y, card_w - 134.0, 32.0);
            fill_rounded(rt, name_box, 8.0, pal.omnibox_bg);
            draw_rounded(rt, name_box, 8.0, 1.0, pal.border);
            let save_r = LogicalRect::new(x + card_w - 128.0, sub_y, 128.0, 32.0);
            draw_btn(rt, f, pal, save_r, "Simpan Workspace", true, false, hover);
            hits.push(DrawerHit {
                rect: save_r,
                action: DrawerAction::WorkspaceCreate,
            });
            scroll_top += 50.0;
            draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);
        }
        DrawerTab::Downloads => {
            let sub_y = scroll_top + 9.0;
            let search_box = LogicalRect::new(x, sub_y, card_w, 32.0);
            fill_rounded(rt, search_box, 8.0, pal.omnibox_bg);
            draw_rounded(rt, search_box, 8.0, 1.0, pal.border);
            if !data.download_query.is_empty() {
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
                    action: DrawerAction::DownloadClearQuery,
                });
            }
            scroll_top += 50.0;
            draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);

            let sub_h = 36.0_f32;
            let rects = compute_subtab_rects(area.x, area.w, scroll_top, sub_h, [1.0_f32, 1.0, 1.0]);
            draw_subtab_strip(
                rt,
                f,
                pal,
                area.x,
                area.w,
                scroll_top,
                sub_h,
                hover,
                rects,
                [
                    (DownloadFilter::All, "Semua", DrawerAction::DownloadFilterSelect as fn(DownloadFilter) -> DrawerAction),
                    (DownloadFilter::Active, "Aktif", DrawerAction::DownloadFilterSelect),
                    (DownloadFilter::Completed, "Selesai", DrawerAction::DownloadFilterSelect),
                ],
                data.download_filter,
                &mut hits,
            );
            scroll_top += sub_h;
        }
        DrawerTab::Monitor => {
            let sub_h = 36.0_f32;
            let rects = compute_monitor_tab_rects(area.x, area.w, scroll_top, sub_h);
            draw_subtab_strip(
                rt,
                f,
                pal,
                area.x,
                area.w,
                scroll_top,
                sub_h,
                hover,
                rects,
                [
                    (MonitorSubTab::Info, "Info", DrawerAction::SelectMonitorTab as fn(MonitorSubTab) -> DrawerAction),
                    (MonitorSubTab::Settings, "Pengaturan", DrawerAction::SelectMonitorTab),
                    (MonitorSubTab::Dns, "Jaringan", DrawerAction::SelectMonitorTab),
                    (MonitorSubTab::Passwords, "Kata Sandi", DrawerAction::SelectMonitorTab),
                ],
                data.monitor_subtab,
                &mut hits,
            );
            scroll_top += sub_h;
        }
    }

    let footer_h = if data.active == DrawerTab::Downloads { 48.0_f32 } else { 0.0 };
    let body_bottom = (area.y + area.h - footer_h).max(scroll_top + 1.0);
    let body_h = (body_bottom - scroll_top).max(1.0);
    let clip_bottom = body_bottom;
    let content_start_y = scroll_top + pad;
    let body_hover = hover.filter(|&(_, hy)| hy >= scroll_top && hy <= body_bottom);

    unsafe {
        rt.PushAxisAlignedClip(
            &LogicalRect::new(area.x, scroll_top, area.w, body_h).to_d2d(),
            windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        );
    }

    let mut y = content_start_y - scroll_y.max(0.0);
    let mut unscroll_h = pad * 2.0;

    match data.active {
        DrawerTab::History => {
            if data.is_ephemeral {
                draw_text(
                    rt,
                    &f.ui_12_wrap,
                    "Tab Ephemeral tidak menyimpan riwayat ke disk.",
                    LogicalRect::new(x + 4.0, y + 6.0, card_w - 8.0, 48.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
                unscroll_h += 54.0;
            } else if data.history.is_empty() {
                draw_text(
                    rt,
                    &f.ui_12,
                    "Belum ada riwayat penjelajahan (0).",
                    LogicalRect::new(x + 4.0, y + 6.0, card_w - 8.0, 28.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
                unscroll_h += 34.0;
            } else {
                for entry in data.history.iter().take(120) {
                    let card = LogicalRect::new(x, y, card_w, 52.0);
                    if card.y + card.h >= scroll_top && card.y <= area.y + area.h {
                        fill_rounded(rt, card, 8.0, pal.surface_bg);
                        draw_rounded(rt, card, 8.0, 1.0, pal.border);
                        let open_r = LogicalRect::new(card.x + 8.0, card.y + 4.0, card.w - 46.0, 44.0);
                        let title_t = if entry.title.trim().is_empty() {
                            entry.url.as_str()
                        } else {
                            entry.title.as_str()
                        };
                        draw_text(
                            rt,
                            &f.ui_12_bold,
                            title_t,
                            LogicalRect::new(open_r.x, open_r.y, open_r.w, 20.0),
                            pal.text_main,
                            TextAlign::Left,
                        );
                        draw_text(
                            rt,
                            &f.ui_11,
                            &entry.url,
                            LogicalRect::new(open_r.x, open_r.y + 21.0, open_r.w, 18.0),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                        hits.push(DrawerHit {
                            rect: open_r,
                            action: DrawerAction::HistoryOpen(entry.url.clone()),
                        });
                        let del_r = LogicalRect::new(card.x + card.w - 34.0, card.y + 12.0, 28.0, 28.0);
                        if body_hover.is_some_and(|(hx, hy)| del_r.contains(hx, hy)) {
                            fill_rounded(rt, del_r, 6.0, pal.hover_overlay);
                        }
                        draw_icon(f, rt, IconKind::Trash, del_r, 12.0, pal.danger);
                        hits.push(DrawerHit {
                            rect: del_r,
                            action: DrawerAction::HistoryDelete(entry.url.clone()),
                        });
                    }
                    y += 58.0;
                    unscroll_h += 58.0;
                }
            }
        }
        DrawerTab::Profiles => {
            if data.profiles.is_empty() {
                draw_text(
                    rt,
                    &f.ui_12,
                    "Belum ada profil (0).",
                    LogicalRect::new(x + 4.0, y + 6.0, card_w - 8.0, 28.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
                unscroll_h += 34.0;
            } else {
                for prof in &data.profiles {
                    let has_url = prof.default_url.as_ref().is_some_and(|u| !u.trim().is_empty());
                    let card_h = if has_url { 62.0 } else { 52.0 };
                    let card = LogicalRect::new(x, y, card_w, card_h);
                    if card.y + card.h >= scroll_top && card.y <= area.y + area.h {
                        let dot_col = parse_hex_color(&prof.color, pal.accent);
                        fill_rounded(rt, card, 8.0, pal.surface_bg);
                        draw_rounded(
                            rt,
                            card,
                            8.0,
                            1.0,
                            if prof.is_default { dot_col } else { pal.border },
                        );

                        let dot = LogicalRect::new(card.x + 12.0, card.y + (card_h - 10.0) * 0.5, 10.0, 10.0);
                        fill_rounded(rt, dot, 5.0, dot_col);

                        let more_r = LogicalRect::new(
                            card.x + card.w - 36.0,
                            card.y + (card_h - 28.0) * 0.5,
                            28.0,
                            28.0,
                        );
                        if body_hover.is_some_and(|(hx, hy)| more_r.contains(hx, hy)) {
                            fill_rounded(rt, more_r, 6.0, pal.hover_overlay);
                        }
                        draw_icon(f, rt, IconKind::MoreVert, more_r, 14.0, pal.text_main);
                        hits.push(DrawerHit {
                            rect: more_r,
                            action: DrawerAction::ProfileMenu(prof.id.clone()),
                        });

                        let text_x = card.x + 30.0;
                        let text_w = (more_r.x - text_x - 6.0).max(60.0);

                        let mut title_row = prof.name.clone();
                        if prof.is_default {
                            title_row.push_str(" | Default");
                        }
                        draw_text(
                            rt,
                            &f.ui_12_bold,
                            &title_row,
                            LogicalRect::new(text_x, card.y + 7.0, text_w, 18.0),
                            pal.text_main,
                            TextAlign::Left,
                        );
                        let mut meta = format!("{} | {} tab", format_bytes(prof.size_bytes), prof.open_tab_count);
                        if prof.dns_mode != DnsMode::System {
                            meta.push_str(&format!(" | DNS {}", prof.dns_mode.label()));
                            if data.pending_dns_profiles.contains(&prof.id) {
                                meta.push_str(" (Baru)");
                            }
                        } else if data.pending_dns_profiles.contains(&prof.id) {
                            meta.push_str(" | DNS Sistem (Baru)");
                        }
                        if prof.proxy_mode != ProxyMode::Direct {
                            let mode_s = match prof.proxy_mode {
                                ProxyMode::Direct => "Direct",
                                ProxyMode::Http => "HTTP",
                                ProxyMode::Socks5 => "SOCKS5",
                            };
                            meta.push_str(&format!(" | {mode_s}"));
                            if data.pending_proxy_profiles.contains(&prof.id) {
                                meta.push_str(" (Baru)");
                            }
                        } else if data.pending_proxy_profiles.contains(&prof.id) {
                            meta.push_str(" | Direct (Baru)");
                        }
                        draw_text(
                            rt,
                            &f.ui_11,
                            &meta,
                            LogicalRect::new(text_x, card.y + 26.0, text_w, 16.0),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                        if let Some(u) = prof.default_url.as_ref().filter(|s| !s.trim().is_empty()) {
                            draw_text(
                                rt,
                                &f.ui_11,
                                u,
                                LogicalRect::new(text_x, card.y + 42.0, text_w, 15.0),
                                pal.accent,
                                TextAlign::Left,
                            );
                        }
                    }
                    y += card_h + 8.0;
                    unscroll_h += card_h + 8.0;
                }
            }
        }
        DrawerTab::Downloads => {
            let filtered = filter_unified_downloads(
                &data.downloads,
                &data.torrents,
                data.download_filter,
                &data.download_query,
            );

            if filtered.is_empty() {
                let empty_msg = if !data.download_query.trim().is_empty() {
                    "Tidak ada file unduhan yang cocok (0)."
                } else {
                    match data.download_filter {
                        DownloadFilter::All => "Belum ada unduhan (0).",
                        DownloadFilter::Active => "Tidak ada unduhan aktif saat ini (0).",
                        DownloadFilter::Completed => "Belum ada unduhan selesai (0).",
                    }
                };
                draw_text(
                    rt,
                    &f.ui_12,
                    empty_msg,
                    LogicalRect::new(x + 4.0, y + 6.0, card_w - 8.0, 26.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
                unscroll_h += 34.0;
            } else {
                for row in filtered {
                    match row {
                        UnifiedDownloadRow::Http(dl) => {
                            let show_bar = matches!(
                                dl.status,
                                DownloadStatus::InProgress
                                    | DownloadStatus::Paused
                                    | DownloadStatus::Cancelled
                            );
                            let card_h = if show_bar { 104.0 } else { 86.0 };
                            let card = LogicalRect::new(x, y, card_w, card_h);
                            if card.y + card.h >= scroll_top && card.y <= clip_bottom {
                                fill_rounded(rt, card, 8.0, pal.surface_bg);
                                draw_rounded(rt, card, 8.0, 1.0, pal.border);

                                let pcol = parse_hex_color(&dl.profile_color, pal.accent);
                                fill_rounded(
                                    rt,
                                    LogicalRect::new(card.x + 10.0, card.y + 13.0, 8.0, 8.0),
                                    4.0,
                                    pcol,
                                );
                                let eng_lbl = if dl.engine == DownloadEngineKind::Segmented {
                                    let total_t = dl.segments.max(1);
                                    if dl.status == DownloadStatus::InProgress && dl.active_threads > 0 {
                                        format!("{}/{} thread", dl.active_threads.min(total_t), total_t)
                                    } else {
                                        format!("{} thread", total_t)
                                    }
                                } else {
                                    "WebView".to_string()
                                };
                                let eng_w = 72.0_f32;
                                let eng_r = LogicalRect::new(
                                    card.x + card.w - eng_w - 10.0,
                                    card.y + 8.0,
                                    eng_w,
                                    18.0,
                                );
                                fill_rounded(rt, eng_r, 5.0, pal.panel_bg);
                                draw_rounded(rt, eng_r, 5.0, 1.0, pal.border);
                                draw_text(
                                    rt,
                                    &f.ui_10_bold,
                                    &eng_lbl,
                                    eng_r,
                                    pal.text_muted,
                                    TextAlign::Center,
                                );

                                draw_text(
                                    rt,
                                    &f.ui_12_bold,
                                    &dl.file_name,
                                    LogicalRect::new(
                                        card.x + 23.0,
                                        card.y + 7.0,
                                        card.w - eng_w - 38.0,
                                        20.0,
                                    ),
                                    pal.text_main,
                                    TextAlign::Left,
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
                                    LogicalRect::new(card.x + 10.0, card.y + 28.0, card.w - 20.0, 16.0),
                                    pal.text_muted,
                                    TextAlign::Left,
                                );

                                let btn_y = if show_bar {
                                    let track = LogicalRect::new(
                                        card.x + 10.0,
                                        card.y + 50.0,
                                        card.w - 20.0,
                                        5.0,
                                    );
                                    fill_rounded(rt, track, 2.5, pal.omnibox_bg);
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
                                                2.5,
                                                bar_col,
                                            );
                                        }
                                    }
                                    card.y + 67.0
                                } else {
                                    card.y + 51.0
                                };

                                let del_r = LogicalRect::new(card.x + card.w - 36.0, btn_y, 26.0, 24.0);
                                match dl.status {
                                    DownloadStatus::InProgress => {
                                        let b_pause = LogicalRect::new(card.x + 10.0, btn_y, 74.0, 24.0);
                                        let b_cancel = LogicalRect::new(card.x + 90.0, btn_y, 74.0, 24.0);
                                        draw_btn(rt, f, pal, b_pause, "Jeda", false, false, body_hover);
                                        draw_btn(rt, f, pal, b_cancel, "Batal", false, true, body_hover);
                                        push_clipped_hit(&mut hits, b_pause, DrawerAction::DownloadPause(dl.id.clone()), scroll_top, clip_bottom);
                                        push_clipped_hit(&mut hits, b_cancel, DrawerAction::DownloadCancel(dl.id.clone()), scroll_top, clip_bottom);
                                    }
                                    DownloadStatus::Paused => {
                                        let b_res = LogicalRect::new(card.x + 10.0, btn_y, 78.0, 24.0);
                                        let b_cancel = LogicalRect::new(card.x + 94.0, btn_y, 74.0, 24.0);
                                        draw_btn(rt, f, pal, b_res, "Lanjut", true, false, body_hover);
                                        draw_btn(rt, f, pal, b_cancel, "Batal", false, true, body_hover);
                                        push_clipped_hit(&mut hits, b_res, DrawerAction::DownloadResume(dl.id.clone()), scroll_top, clip_bottom);
                                        push_clipped_hit(&mut hits, b_cancel, DrawerAction::DownloadCancel(dl.id.clone()), scroll_top, clip_bottom);
                                    }
                                    DownloadStatus::Completed => {
                                        let b_open = LogicalRect::new(card.x + 10.0, btn_y, 82.0, 24.0);
                                        let b_dir = LogicalRect::new(card.x + 98.0, btn_y, 118.0, 24.0);
                                        draw_btn(rt, f, pal, b_open, "Buka File", false, false, body_hover);
                                        draw_btn(rt, f, pal, b_dir, "Buka Folder", false, false, body_hover);
                                        if body_hover.is_some_and(|(hx, hy)| del_r.contains(hx, hy)) {
                                            fill_rounded(rt, del_r, 6.0, pal.hover_overlay);
                                        }
                                        draw_icon(f, rt, IconKind::Trash, del_r, 13.0, pal.danger);
                                        push_clipped_hit(&mut hits, b_open, DrawerAction::DownloadOpen(dl.path.clone()), scroll_top, clip_bottom);
                                        push_clipped_hit(&mut hits, b_dir, DrawerAction::DownloadReveal(dl.path.clone()), scroll_top, clip_bottom);
                                        push_clipped_hit(&mut hits, del_r, DrawerAction::DownloadRemove(dl.id.clone()), scroll_top, clip_bottom);
                                    }
                                    DownloadStatus::Failed | DownloadStatus::Cancelled => {
                                        let b_res = LogicalRect::new(card.x + 10.0, btn_y, 78.0, 24.0);
                                        draw_btn(rt, f, pal, b_res, "Lanjut", true, false, body_hover);
                                        if body_hover.is_some_and(|(hx, hy)| del_r.contains(hx, hy)) {
                                            fill_rounded(rt, del_r, 6.0, pal.hover_overlay);
                                        }
                                        draw_icon(f, rt, IconKind::Trash, del_r, 13.0, pal.danger);
                                        push_clipped_hit(&mut hits, b_res, DrawerAction::DownloadResume(dl.id.clone()), scroll_top, clip_bottom);
                                        push_clipped_hit(&mut hits, del_r, DrawerAction::DownloadRemove(dl.id.clone()), scroll_top, clip_bottom);
                                    }
                                }
                            }
                            y += card_h + 6.0;
                            unscroll_h += card_h + 6.0;
                        }
                        UnifiedDownloadRow::Torrent(tor) => {
                            let show_bar = matches!(
                                tor.state,
                                TorrentState::Initializing
                                    | TorrentState::Downloading
                                    | TorrentState::Seeding
                                    | TorrentState::Paused
                            );
                            let card_h = if show_bar { 104.0 } else { 86.0 };
                            let card = LogicalRect::new(x, y, card_w, card_h);
                            if card.y + card.h >= scroll_top && card.y <= clip_bottom {
                                fill_rounded(rt, card, 8.0, pal.surface_bg);
                                draw_rounded(rt, card, 8.0, 1.0, pal.border);

                                let pcol = parse_hex_color(&tor.profile_color, pal.accent);
                                fill_rounded(
                                    rt,
                                    LogicalRect::new(card.x + 10.0, card.y + 13.0, 8.0, 8.0),
                                    4.0,
                                    pcol,
                                );

                                // Small `torrent` pill label distinguishing P2P downloads in the unified list
                                let tor_w = 56.0_f32;
                                let tor_r = LogicalRect::new(
                                    card.x + card.w - tor_w - 10.0,
                                    card.y + 8.0,
                                    tor_w,
                                    18.0,
                                );
                                fill_rounded(rt, tor_r, 5.0, pal.panel_bg);
                                draw_rounded(rt, tor_r, 5.0, 1.0, pal.accent);
                                draw_text(
                                    rt,
                                    &f.ui_10_bold,
                                    "torrent",
                                    tor_r,
                                    pal.accent,
                                    TextAlign::Center,
                                );

                                draw_text(
                                    rt,
                                    &f.ui_12_bold,
                                    &tor.name,
                                    LogicalRect::new(
                                        card.x + 23.0,
                                        card.y + 7.0,
                                        card.w - tor_w - 38.0,
                                        20.0,
                                    ),
                                    pal.text_main,
                                    TextAlign::Left,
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
                                            let pct = ((tor.downloaded_bytes.min(tor.total_bytes) * 100)
                                                / tor.total_bytes)
                                                .min(100);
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
                                            let pct = ((tor.downloaded_bytes.min(tor.total_bytes) * 100)
                                                / tor.total_bytes)
                                                .min(100);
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
                                    LogicalRect::new(card.x + 10.0, card.y + 28.0, card.w - 20.0, 16.0),
                                    pal.text_muted,
                                    TextAlign::Left,
                                );

                                let btn_y = if show_bar {
                                    let track = LogicalRect::new(
                                        card.x + 10.0,
                                        card.y + 50.0,
                                        card.w - 20.0,
                                        5.0,
                                    );
                                    fill_rounded(rt, track, 2.5, pal.omnibox_bg);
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
                                                2.5,
                                                bar_col,
                                            );
                                        }
                                    }
                                    card.y + 67.0
                                } else {
                                    card.y + 51.0
                                };

                                let del_r = LogicalRect::new(card.x + card.w - 36.0, btn_y, 26.0, 24.0);
                                let open_path = resolve_torrent_open_path(tor).display().to_string();
                                match tor.state {
                                    TorrentState::Initializing
                                    | TorrentState::Downloading
                                    | TorrentState::Seeding => {
                                        let b_pause = LogicalRect::new(card.x + 10.0, btn_y, 74.0, 24.0);
                                        draw_btn(rt, f, pal, b_pause, "Jeda", false, false, body_hover);
                                        if body_hover.is_some_and(|(hx, hy)| del_r.contains(hx, hy)) {
                                            fill_rounded(rt, del_r, 6.0, pal.hover_overlay);
                                        }
                                        draw_icon(f, rt, IconKind::Trash, del_r, 13.0, pal.danger);
                                        push_clipped_hit(&mut hits, b_pause, DrawerAction::TorrentPause(tor.id.clone()), scroll_top, clip_bottom);
                                        push_clipped_hit(&mut hits, del_r, DrawerAction::TorrentRemove(tor.id.clone()), scroll_top, clip_bottom);
                                    }
                                    TorrentState::Paused | TorrentState::Error => {
                                        let b_res = LogicalRect::new(card.x + 10.0, btn_y, 78.0, 24.0);
                                        draw_btn(rt, f, pal, b_res, "Lanjut", true, false, body_hover);
                                        if body_hover.is_some_and(|(hx, hy)| del_r.contains(hx, hy)) {
                                            fill_rounded(rt, del_r, 6.0, pal.hover_overlay);
                                        }
                                        draw_icon(f, rt, IconKind::Trash, del_r, 13.0, pal.danger);
                                        push_clipped_hit(&mut hits, b_res, DrawerAction::TorrentResume(tor.id.clone()), scroll_top, clip_bottom);
                                        push_clipped_hit(&mut hits, del_r, DrawerAction::TorrentRemove(tor.id.clone()), scroll_top, clip_bottom);
                                    }
                                    TorrentState::Completed => {
                                        let b_open = LogicalRect::new(card.x + 10.0, btn_y, 82.0, 24.0);
                                        let b_dir = LogicalRect::new(card.x + 98.0, btn_y, 118.0, 24.0);
                                        draw_btn(rt, f, pal, b_open, "Buka File", false, false, body_hover);
                                        draw_btn(rt, f, pal, b_dir, "Buka Folder", false, false, body_hover);
                                        if body_hover.is_some_and(|(hx, hy)| del_r.contains(hx, hy)) {
                                            fill_rounded(rt, del_r, 6.0, pal.hover_overlay);
                                        }
                                        draw_icon(f, rt, IconKind::Trash, del_r, 13.0, pal.danger);
                                        push_clipped_hit(&mut hits, b_open, DrawerAction::TorrentOpen(open_path.clone()), scroll_top, clip_bottom);
                                        push_clipped_hit(&mut hits, b_dir, DrawerAction::TorrentReveal(open_path), scroll_top, clip_bottom);
                                        push_clipped_hit(&mut hits, del_r, DrawerAction::TorrentRemove(tor.id.clone()), scroll_top, clip_bottom);
                                    }
                                }
                            }
                            y += card_h + 6.0;
                            unscroll_h += card_h + 6.0;
                        }
                    }
                }
            }
        }
        DrawerTab::Workspaces => {
            if data.workspaces.is_empty() {
                draw_text(
                    rt,
                    &f.ui_12,
                    "Belum ada workspace tersimpan (0).",
                    LogicalRect::new(x + 4.0, y + 6.0, card_w - 8.0, 26.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
                unscroll_h += 34.0;
            } else {
                for ws in &data.workspaces {
                    let card = LogicalRect::new(x, y, card_w, 58.0);
                    if card.y + card.h >= scroll_top && card.y <= area.y + area.h {
                        fill_rounded(rt, card, 8.0, pal.surface_bg);
                        draw_rounded(rt, card, 8.0, 1.0, pal.border);
                        draw_text(
                            rt,
                            &f.ui_12_bold,
                            &ws.name,
                            LogicalRect::new(card.x + 10.0, card.y + 8.0, card.w - 160.0, 20.0),
                            pal.text_main,
                            TextAlign::Left,
                        );
                        draw_text(
                            rt,
                            &f.ui_11,
                            &format!("{} tab", ws.tabs.len()),
                            LogicalRect::new(card.x + 10.0, card.y + 30.0, card.w - 160.0, 16.0),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                        let launch_r = LogicalRect::new(card.x + card.w - 140.0, card.y + 15.0, 68.0, 28.0);
                        let del_r = LogicalRect::new(card.x + card.w - 66.0, card.y + 15.0, 56.0, 28.0);
                        draw_btn(rt, f, pal, launch_r, "Lanjut", true, false, body_hover);
                        draw_btn(rt, f, pal, del_r, "Hapus", false, true, body_hover);
                        hits.push(DrawerHit {
                            rect: launch_r,
                            action: DrawerAction::WorkspaceLaunch(ws.id.clone()),
                        });
                        hits.push(DrawerHit {
                            rect: del_r,
                            action: DrawerAction::WorkspaceDelete(ws.id.clone()),
                        });
                    }
                    y += 66.0;
                    unscroll_h += 66.0;
                }
            }
        }
        DrawerTab::Monitor => {
            let clip_bottom = area.y + area.h;
            let profile_target = data
                .monitor_dns_profile_id
                .as_deref()
                .and_then(|pid| data.profiles.iter().find(|p| p.id == pid))
                .or_else(|| data.profiles.iter().find(|p| p.is_default))
                .or_else(|| data.profiles.first());

            match data.monitor_subtab {
                MonitorSubTab::Info => {
                    // Memory card
                    let tab_rows_h = if data.tabs.is_empty() {
                        22.0
                    } else {
                        (data.tabs.len() as f32) * 26.0
                    };
                    let mem_card = LogicalRect::new(x, y, card_w, 54.0 + tab_rows_h);
                    if mem_card.y + mem_card.h >= scroll_top && mem_card.y <= clip_bottom {
                        fill_rounded(rt, mem_card, 8.0, pal.surface_bg);
                        draw_rounded(rt, mem_card, 8.0, 1.0, pal.border);
                        draw_text(
                            rt,
                            &f.ui_12_bold,
                            "Memori WebView2",
                            LogicalRect::new(mem_card.x + 12.0, mem_card.y + 8.0, card_w - 24.0, 18.0),
                            pal.text_main,
                            TextAlign::Left,
                        );
                        let awake = data.tabs.iter().filter(|t| !t.is_sleeping).count();
                        let sleeping = data.tabs.len().saturating_sub(awake);
                        let mem_summary = if sleeping > 0 {
                            format!("Total: {} MB | {} aktif | {} sleep", data.total_memory_mb, awake, sleeping)
                        } else {
                            format!("Total: {} MB | {} tab aktif", data.total_memory_mb, awake)
                        };
                        draw_text(
                            rt,
                            &f.ui_11,
                            &mem_summary,
                            LogicalRect::new(mem_card.x + 12.0, mem_card.y + 27.0, card_w - 24.0, 17.0),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                        if data.tabs.is_empty() {
                            draw_text(
                                rt,
                                &f.ui_11,
                                "Tidak ada tab terbuka (0).",
                                LogicalRect::new(mem_card.x + 12.0, mem_card.y + 48.0, card_w - 24.0, 18.0),
                                pal.text_muted,
                                TextAlign::Left,
                            );
                        } else {
                            let mut ty = mem_card.y + 49.0;
                            for t in &data.tabs {
                                if ty + 22.0 >= scroll_top && ty <= clip_bottom {
                                    let dot_col = parse_hex_color(&t.profile_color, pal.accent);
                                    fill_rounded(rt, LogicalRect::new(mem_card.x + 12.0, ty + 7.0, 8.0, 8.0), 4.0, dot_col);

                                    let lbl = if t.title.trim().is_empty() { &t.url } else { &t.title };
                                    draw_text(
                                        rt,
                                        &f.ui_11,
                                        lbl,
                                        LogicalRect::new(mem_card.x + 26.0, ty + 1.0, card_w - 152.0, 20.0),
                                        pal.text_main,
                                        TextAlign::Left,
                                    );
                                    let mem_t = t
                                        .memory_mb
                                        .map(|m| format!("{m} MB"))
                                        .unwrap_or_else(|| if t.is_sleeping { "Sleep".into() } else { "0 MB".into() });
                                    draw_text(
                                        rt,
                                        &f.ui_11,
                                        &mem_t,
                                        LogicalRect::new(mem_card.x + card_w - 122.0, ty + 1.0, 54.0, 20.0),
                                        pal.text_muted,
                                        TextAlign::Right,
                                    );
                                    if !t.is_sleeping {
                                        let slp = LogicalRect::new(mem_card.x + card_w - 62.0, ty + 1.0, 50.0, 20.0);
                                        draw_btn(rt, f, pal, slp, "Sleep", false, false, body_hover);
                                        push_clipped_hit(
                                            &mut hits,
                                            slp,
                                            DrawerAction::TabSleep(t.id.clone()),
                                            scroll_top,
                                            clip_bottom,
                                        );
                                    }
                                }
                                ty += 26.0;
                            }
                        }
                    }
                    y += mem_card.h + 10.0;
                    unscroll_h += mem_card.h + 10.0;

                    // Updater & Version card
                    let has_prog = data.update_percent.is_some();
                    let up_card_h = if has_prog { 126.0 } else { 114.0 };
                    let up_card = LogicalRect::new(x, y, card_w, up_card_h);
                    if up_card.y + up_card.h >= scroll_top && up_card.y <= clip_bottom {
                        fill_rounded(rt, up_card, 8.0, pal.surface_bg);
                        draw_rounded(rt, up_card, 8.0, 1.0, pal.border);
                        draw_text(
                            rt,
                            &f.ui_12_bold,
                            "Versi & Pembaruan",
                            LogicalRect::new(up_card.x + 12.0, up_card.y + 8.0, card_w - 24.0, 18.0),
                            pal.text_main,
                            TextAlign::Left,
                        );
                        draw_text(
                            rt,
                            &f.ui_11,
                            &format!("Browserin v{} | WebView2 {}", env!("CARGO_PKG_VERSION"), data.webview2_version),
                            LogicalRect::new(up_card.x + 12.0, up_card.y + 28.0, card_w - 24.0, 18.0),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                        let mut status_y = up_card.y + 49.0;
                        if let Some(pct) = data.update_percent {
                            let bar_bg = LogicalRect::new(up_card.x + 12.0, up_card.y + 50.0, card_w - 24.0, 6.0);
                            fill_rounded(rt, bar_bg, 3.0, pal.omnibox_bg);
                            let fill_w = (bar_bg.w * (pct as f32 / 100.0)).max(4.0);
                            fill_rounded(rt, LogicalRect::new(bar_bg.x, bar_bg.y, fill_w, 6.0), 3.0, pal.accent);
                            status_y += 12.0;
                        }
                        draw_text(
                            rt,
                            &f.ui_11,
                            &data.update_status,
                            LogicalRect::new(up_card.x + 12.0, status_y, card_w - 24.0, 18.0),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                        let btn_y = up_card.y + up_card_h - 38.0;
                        let chk_r = LogicalRect::new(up_card.x + 12.0, btn_y, 120.0, 28.0);
                        draw_btn(rt, f, pal, chk_r, "Cek Pembaruan", false, false, body_hover);
                        push_clipped_hit(&mut hits, chk_r, DrawerAction::CheckUpdate, scroll_top, clip_bottom);

                        if data.update_result.as_ref().is_some_and(|u| u.available && u.download_url.is_some()) {
                            let ins_r = LogicalRect::new(up_card.x + 140.0, btn_y, 120.0, 28.0);
                            draw_btn(rt, f, pal, ins_r, "Pasang Update", true, false, body_hover);
                            push_clipped_hit(&mut hits, ins_r, DrawerAction::InstallUpdate, scroll_top, clip_bottom);
                        }
                    }
                    unscroll_h += up_card.h;
                }
                MonitorSubTab::Settings => {
                    let set_card = LogicalRect::new(x, y, card_w, 572.0);
                    if set_card.y + set_card.h >= scroll_top && set_card.y <= clip_bottom {
                        fill_rounded(rt, set_card, 8.0, pal.surface_bg);
                        draw_rounded(rt, set_card, 8.0, 1.0, pal.border);
                        draw_text(
                            rt,
                            &f.ui_12_bold,
                            "Pengaturan",
                            LogicalRect::new(set_card.x + 12.0, set_card.y + 8.0, card_w - 24.0, 20.0),
                            pal.text_main,
                            TextAlign::Left,
                        );

                        let theme_val = match data.prefs.theme {
                            ThemeMode::System => "Sistem",
                            ThemeMode::Dark => "Gelap",
                            ThemeMode::Light => "Terang",
                        };
                        let dens_val = match data.prefs.ui_density {
                            UiDensity::Comfortable => "Nyaman",
                            UiDensity::Compact => "Ringkas",
                        };
                        let sleep_val = if data.prefs.sleep_idle_minutes == 0 {
                            "Mati".to_string()
                        } else {
                            format!("{} menit", data.prefs.sleep_idle_minutes)
                        };
                        let hist_val = if data.prefs.save_history { "Aktif" } else { "Mati" };
                        let ret_val = if data.prefs.history_retention_days == 0 {
                            "Selamanya".to_string()
                        } else {
                            format!("{} Hari", data.prefs.history_retention_days)
                        };
                        let pw_val = if data.prefs.save_passwords { "Aktif" } else { "Mati" };
                        let grp_val = if data.prefs.group_downloads_by_profile { "Aktif" } else { "Mati" };
                        let seg_val = if data.prefs.segmented_downloads_enabled { "Aktif" } else { "Mati" };
                        let th_val = format!("{} Thread", data.prefs.download_threads.clamp(1, 8));
                        let tor_en_val = if data.prefs.torrent.enabled { "Aktif" } else { "Mati" };
                        let tor_stop_val = if data.prefs.torrent.auto_stop_seed { "Ya" } else { "Tidak" };
                        let has_socks = data
                            .prefs
                            .torrent
                            .socks5_proxy
                            .as_deref()
                            .is_some_and(|s| !s.trim().is_empty());
                        let tor_dht_val = if has_socks {
                            "Mati (SOCKS5)"
                        } else if data.prefs.torrent.enable_dht {
                            "Aktif"
                        } else {
                            "Mati"
                        };
                        let tor_px_val = if has_socks { "SOCKS5" } else { "Direct" };
                        let fmt_limit = |kbps: u32| -> String {
                            if kbps == 0 {
                                "Bebas".to_string()
                            } else if kbps >= 1024 && kbps % 1024 == 0 {
                                format!("{} MB/s", kbps / 1024)
                            } else {
                                format!("{kbps} KB/s")
                            }
                        };

                        let setting_rows = [
                            ("Tema Tampilan", theme_val.to_string(), DrawerAction::CycleTheme),
                            ("Kepadatan UI", dens_val.to_string(), DrawerAction::CycleDensity),
                            ("Sleep Otomatis", sleep_val, DrawerAction::CycleSleepMinutes),
                            ("Simpan Riwayat", hist_val.to_string(), DrawerAction::ToggleSaveHistory),
                            ("Retensi Riwayat", ret_val, DrawerAction::CycleHistoryRetention),
                            ("Simpan Sandi", pw_val.to_string(), DrawerAction::ToggleSavePasswords),
                            ("Folder per Profil", grp_val.to_string(), DrawerAction::ToggleGroupDownloads),
                            ("Download Multi-Thread", seg_val.to_string(), DrawerAction::ToggleSegmentedDownloads),
                            ("Koneksi per File", th_val, DrawerAction::CycleDownloadThreads),
                            ("Engine Torrent", tor_en_val.to_string(), DrawerAction::ToggleTorrentEnabled),
                            ("Stop Seed Otomatis", tor_stop_val.to_string(), DrawerAction::ToggleTorrentAutoStop),
                            ("Aktifkan DHT", tor_dht_val.to_string(), DrawerAction::ToggleTorrentDht),
                            ("Batas Unduh Torrent", fmt_limit(data.prefs.torrent.max_download_kbps), DrawerAction::CycleTorrentMaxDown),
                            ("Batas Unggah Torrent", fmt_limit(data.prefs.torrent.max_upload_kbps), DrawerAction::CycleTorrentMaxUp),
                            ("Proxy Torrent", tor_px_val.to_string(), DrawerAction::EditTorrentProxy),
                        ];
                        let val_btn_w = 110.0;
                        for (idx, (label, val, act)) in setting_rows.into_iter().enumerate() {
                            let row_y = set_card.y + 34.0 + idx as f32 * 30.0;
                            draw_text(
                                rt,
                                &f.ui_11,
                                label,
                                LogicalRect::new(set_card.x + 12.0, row_y + 2.0, card_w - val_btn_w - 30.0, 20.0),
                                pal.text_main,
                                TextAlign::Left,
                            );
                            let btn_r = LogicalRect::new(set_card.x + card_w - val_btn_w - 12.0, row_y, val_btn_w, 24.0);
                            draw_btn(rt, f, pal, btn_r, &val, false, false, body_hover);
                            push_clipped_hit(&mut hits, btn_r, act, scroll_top, clip_bottom);
                        }

                        let div_y = set_card.y + 488.0;
                        draw_line(
                            rt,
                            set_card.x + 12.0,
                            div_y,
                            set_card.x + card_w - 12.0,
                            div_y,
                            1.0,
                            pal.border,
                        );

                        let dl_y = div_y + 8.0;
                        draw_text(
                            rt,
                            &f.ui_11,
                            "Lokasi Unduhan",
                            LogicalRect::new(set_card.x + 12.0, dl_y, card_w - 24.0, 16.0),
                            pal.text_main,
                            TextAlign::Left,
                        );
                        draw_text(
                            rt,
                            &f.ui_11,
                            &data.downloads_dir_display,
                            LogicalRect::new(set_card.x + 12.0, dl_y + 18.0, card_w - 24.0, 16.0),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                        let pick_r = LogicalRect::new(set_card.x + 12.0, dl_y + 40.0, 110.0, 26.0);
                        draw_btn(rt, f, pal, pick_r, "Pilih Folder", false, false, body_hover);
                        push_clipped_hit(&mut hits, pick_r, DrawerAction::DownloadsPickFolder, scroll_top, clip_bottom);

                        if data.has_custom_downloads_dir {
                            let rst_r = LogicalRect::new(set_card.x + 130.0, dl_y + 40.0, 114.0, 26.0);
                            draw_btn(rt, f, pal, rst_r, "Folder Bawaan", false, false, body_hover);
                            push_clipped_hit(&mut hits, rst_r, DrawerAction::DownloadsResetFolder, scroll_top, clip_bottom);
                        }
                    }
                    unscroll_h += set_card.h;
                }
                MonitorSubTab::Dns => {
                    let dns_card_h = if profile_target.is_some() { 154.0 } else { 72.0 };
                    let dns_card = LogicalRect::new(x, y, card_w, dns_card_h);
                    if dns_card.y + dns_card.h >= scroll_top && dns_card.y <= clip_bottom {
                        fill_rounded(rt, dns_card, 8.0, pal.surface_bg);
                        draw_rounded(rt, dns_card, 8.0, 1.0, pal.border);
                        draw_text(
                            rt,
                            &f.ui_12_bold,
                            "DNS Profil",
                            LogicalRect::new(dns_card.x + 12.0, dns_card.y + 8.0, 90.0, 20.0),
                            pal.text_main,
                            TextAlign::Left,
                        );

                        if let Some(prof) = profile_target {
                            let chip_w = 136.0_f32.min((card_w - 116.0).max(80.0));
                            let chip_r = LogicalRect::new(dns_card.x + card_w - chip_w - 12.0, dns_card.y + 6.0, chip_w, 22.0);
                            if data.profiles.len() > 1 && body_hover.is_some_and(|(hx, hy)| chip_r.contains(hx, hy)) {
                                fill_rounded(rt, chip_r, 6.0, pal.hover_overlay);
                            }
                            let dot_col = parse_hex_color(&prof.color, pal.accent);
                            fill_rounded(rt, LogicalRect::new(chip_r.x + 6.0, chip_r.y + 7.0, 8.0, 8.0), 4.0, dot_col);
                            draw_text(
                                rt,
                                &f.ui_11,
                                &prof.name,
                                LogicalRect::new(chip_r.x + 18.0, chip_r.y, chip_r.w - 22.0, chip_r.h),
                                pal.text_main,
                                TextAlign::Left,
                            );
                            if data.profiles.len() > 1 {
                                draw_rounded(rt, chip_r, 6.0, 1.0, pal.border);
                                push_clipped_hit(
                                    &mut hits,
                                    chip_r,
                                    DrawerAction::MonitorCycleProfile,
                                    scroll_top,
                                    clip_bottom,
                                );
                            }

                            let modes = [
                                (DnsMode::System, "Sistem"),
                                (DnsMode::Cloudflare, "Cloudflare"),
                                (DnsMode::Google, "Google"),
                                (DnsMode::Quad9, "Quad9"),
                                (DnsMode::AdGuard, "AdGuard"),
                                (DnsMode::Custom, "Custom URL"),
                            ];
                            let col_gap = 6.0_f32;
                            let col_w = ((card_w - 24.0 - col_gap * 2.0) / 3.0).max(60.0);
                            for (idx, (mode, label)) in modes.into_iter().enumerate() {
                                let col = (idx % 3) as f32;
                                let row = (idx / 3) as f32;
                                let r = LogicalRect::new(
                                    dns_card.x + 12.0 + col * (col_w + col_gap),
                                    dns_card.y + 36.0 + row * 32.0,
                                    col_w,
                                    26.0,
                                );
                                let is_active = prof.dns_mode == mode;
                                draw_btn(rt, f, pal, r, label, is_active, false, body_hover);
                                let action = if mode == DnsMode::Custom {
                                    DrawerAction::ProfileEditDnsCustom(prof.id.clone())
                                } else {
                                    DrawerAction::ProfileSetDnsPreset(prof.id.clone(), mode)
                                };
                                push_clipped_hit(&mut hits, r, action, scroll_top, clip_bottom);
                            }

                            let endpoint = match prof.dns_mode {
                                DnsMode::System => "DNS: Sistem (Windows)".to_string(),
                                DnsMode::Custom => prof
                                    .dns_template
                                    .as_deref()
                                    .filter(|s| !s.is_empty())
                                    .map(|u| format!("DoH: {u}"))
                                    .unwrap_or_else(|| "DoH Custom belum diatur".to_string()),
                                ref other => other
                                    .preset_template()
                                    .map(|u| format!("DoH: {u}"))
                                    .unwrap_or_else(|| "DNS: Sistem".to_string()),
                            };
                            draw_text(
                                rt,
                                &f.ui_11,
                                &endpoint,
                                LogicalRect::new(dns_card.x + 12.0, dns_card.y + 104.0, card_w - 24.0, 18.0),
                                pal.text_muted,
                                TextAlign::Left,
                            );

                            let pending = data.pending_dns_profiles.contains(&prof.id);
                            let hint = if data.is_ephemeral {
                                "Tab Ephemeral ikut OS | Klik nama ganti profil"
                            } else if pending {
                                "Tersimpan | Aktif di tab baru / refresh manual"
                            } else {
                                "Berlaku pada tab baru atau refresh manual"
                            };
                            draw_text(
                                rt,
                                &f.ui_11,
                                hint,
                                LogicalRect::new(dns_card.x + 12.0, dns_card.y + 126.0, card_w - 24.0, 18.0),
                                if pending { pal.accent } else { pal.text_muted },
                                TextAlign::Left,
                            );
                        } else {
                            draw_text(
                                rt,
                                &f.ui_11,
                                "Belum ada profil persisten untuk diatur.",
                                LogicalRect::new(dns_card.x + 12.0, dns_card.y + 34.0, card_w - 24.0, 20.0),
                                pal.text_muted,
                                TextAlign::Left,
                            );
                        }
                    }
                    unscroll_h += dns_card.h;

                    if let Some(prof) = profile_target {
                        let proxy_y = y + dns_card.h + 10.0;
                        let proxy_card = LogicalRect::new(x, proxy_y, card_w, 134.0);
                        if proxy_card.y + proxy_card.h >= scroll_top && proxy_card.y <= clip_bottom {
                            fill_rounded(rt, proxy_card, 8.0, pal.surface_bg);
                            draw_rounded(rt, proxy_card, 8.0, 1.0, pal.border);
                            draw_text(
                                rt,
                                &f.ui_12_bold,
                                "Proxy Profil",
                                LogicalRect::new(proxy_card.x + 12.0, proxy_card.y + 8.0, card_w - 110.0, 20.0),
                                pal.text_main,
                                TextAlign::Left,
                            );
                            let edit_px_r = LogicalRect::new(proxy_card.x + card_w - 86.0, proxy_card.y + 7.0, 74.0, 22.0);
                            draw_btn(rt, f, pal, edit_px_r, "Ubah", false, false, body_hover);
                            push_clipped_hit(
                                &mut hits,
                                edit_px_r,
                                DrawerAction::ProfileEditProxy(prof.id.clone(), None),
                                scroll_top,
                                clip_bottom,
                            );

                            let px_modes = [
                                (ProxyMode::Direct, "Direct"),
                                (ProxyMode::Http, "HTTP"),
                                (ProxyMode::Socks5, "SOCKS5"),
                            ];
                            let col_gap = 6.0_f32;
                            let col_w = ((card_w - 24.0 - col_gap * 2.0) / 3.0).max(60.0);
                            for (idx, (pm, label)) in px_modes.into_iter().enumerate() {
                                let r = LogicalRect::new(
                                    proxy_card.x + 12.0 + idx as f32 * (col_w + col_gap),
                                    proxy_card.y + 36.0,
                                    col_w,
                                    26.0,
                                );
                                let is_active = prof.proxy_mode == pm;
                                draw_btn(rt, f, pal, r, label, is_active, false, body_hover);
                                let action = if pm == ProxyMode::Direct {
                                    DrawerAction::ProfileSetProxyDirect(prof.id.clone())
                                } else {
                                    DrawerAction::ProfileEditProxy(prof.id.clone(), Some(pm))
                                };
                                push_clipped_hit(&mut hits, r, action, scroll_top, clip_bottom);
                            }

                            let px_endpoint = match prof.proxy_mode {
                                ProxyMode::Direct => "Proxy: Direct (Tanpa proxy)".to_string(),
                                ProxyMode::Http => format!(
                                    "http://{}",
                                    prof.proxy_address.as_deref().unwrap_or("-")
                                ),
                                ProxyMode::Socks5 => format!(
                                    "socks5://{}",
                                    prof.proxy_address.as_deref().unwrap_or("-")
                                ),
                            };
                            draw_text(
                                rt,
                                &f.ui_11,
                                &px_endpoint,
                                LogicalRect::new(proxy_card.x + 12.0, proxy_card.y + 72.0, card_w - 24.0, 18.0),
                                pal.text_muted,
                                TextAlign::Left,
                            );

                            let px_pending = data.pending_proxy_profiles.contains(&prof.id);
                            let px_hint = if data.is_ephemeral {
                                "Tab Ephemeral langsung (Direct)"
                            } else if px_pending {
                                "Tersimpan | Aktif di tab baru / refresh manual"
                            } else {
                                "Mengatur WebView2, Download HTTP, & fetch .torrent"
                            };
                            draw_text(
                                rt,
                                &f.ui_11,
                                px_hint,
                                LogicalRect::new(proxy_card.x + 12.0, proxy_card.y + 94.0, card_w - 24.0, 18.0),
                                if px_pending { pal.accent } else { pal.text_muted },
                                TextAlign::Left,
                            );
                        }
                        unscroll_h += 10.0 + proxy_card.h;
                    }
                }
                MonitorSubTab::Passwords => {
                    let vault_h = if profile_target.is_some() {
                        let list_h = if data.passwords.is_empty() {
                            26.0
                        } else {
                            (data.passwords.len() as f32) * 58.0
                        };
                        let never_h = if data.password_never_count > 0 { 28.0 } else { 0.0 };
                        42.0 + list_h + never_h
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

                            let chip_w = (add_r.x - (vault_card.x + 102.0) - 6.0).min(126.0);
                            if chip_w >= 54.0 {
                                let chip_r = LogicalRect::new(add_r.x - chip_w - 6.0, vault_card.y + 7.0, chip_w, 22.0);
                                if data.profiles.len() > 1 && body_hover.is_some_and(|(hx, hy)| chip_r.contains(hx, hy)) {
                                    fill_rounded(rt, chip_r, 6.0, pal.hover_overlay);
                                }
                                let dot_col = parse_hex_color(&prof.color, pal.accent);
                                fill_rounded(rt, LogicalRect::new(chip_r.x + 5.0, chip_r.y + 7.0, 8.0, 8.0), 4.0, dot_col);
                                draw_text(
                                    rt,
                                    &f.ui_11,
                                    &prof.name,
                                    LogicalRect::new(chip_r.x + 16.0, chip_r.y, chip_r.w - 18.0, chip_r.h),
                                    pal.text_main,
                                    TextAlign::Left,
                                );
                                if data.profiles.len() > 1 {
                                    draw_rounded(rt, chip_r, 6.0, 1.0, pal.border);
                                    push_clipped_hit(
                                        &mut hits,
                                        chip_r,
                                        DrawerAction::MonitorCycleProfile,
                                        scroll_top,
                                        clip_bottom,
                                    );
                                }
                            }

                            let mut py_row = vault_card.y + 36.0;
                            if data.passwords.is_empty() {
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
        }
    }

    let max_scroll = (unscroll_h - body_h).max(0.0);
    if max_scroll > 0.5 && body_h > 20.0 {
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

    if data.active == DrawerTab::Downloads {
        let fy = area.y + area.h - footer_h;
        fill_rect(
            rt,
            LogicalRect::new(area.x + 1.0, fy, (area.w - 1.0).max(1.0), footer_h),
            pal.surface_bg,
        );
        draw_line(rt, area.x + 1.0, fy, area.x + area.w, fy, 1.0, pal.border);
        let has_clearable = data
            .downloads
            .iter()
            .any(|d| !matches!(d.status, DownloadStatus::InProgress | DownloadStatus::Paused))
            || data
                .torrents
                .iter()
                .any(|t| matches!(t.state, TorrentState::Completed | TorrentState::Error));
        let clr_r = LogicalRect::new(x, fy + 8.0, card_w, 32.0);
        if has_clearable {
            draw_btn(rt, f, pal, clr_r, "Bersihkan", false, true, hover);
            hits.push(DrawerHit {
                rect: clr_r,
                action: DrawerAction::DownloadConfirmClear,
            });
        } else {
            draw_disabled_btn(rt, f, pal, clr_r, "Bersihkan");
        }
    }

    // Continuous gray left border separating webpage and docked sidebar
    draw_line(
        rt,
        area.x + 0.5,
        area.y,
        area.x + 0.5,
        area.y + area.h,
        1.0,
        pal.border,
    );

    let _ = Language::Id;
    DrawerPaintOutput { hits, max_scroll }
}

#[cfg(test)]
mod tests {
    use super::{
        clamp_drawer_scroll, compute_monitor_tab_rects, compute_subtab_rects, filter_downloads,
        push_clipped_hit, DrawerAction,
    };
    use crate::d2d::LogicalRect;

    #[test]
    fn computes_download_filter_subtab_rects_without_overlap_or_overflow() {
        for width in [260.0_f32, 390.0_f32] {
            let rects = compute_subtab_rects(0.0, width, 94.0, 36.0, [1.0, 1.0, 1.0]);
            for i in 0..2 {
                assert!((rects[i].x + rects[i].w - rects[i + 1].x).abs() < 0.01);
            }
            assert!((rects[2].x + rects[2].w - width).abs() < 0.01);
        }
    }

    #[test]
    fn computes_monitor_subtab_rects_without_overlap_or_overflow() {
        for width in [260.0_f32, 390.0_f32] {
            let rects = compute_monitor_tab_rects(0.0, width, 44.0, 36.0);
            for i in 0..3 {
                assert!((rects[i].x + rects[i].w - rects[i + 1].x).abs() < 0.01, "gap/overlap at {i} for w={width}");
            }
            assert!((rects[3].x + rects[3].w - width).abs() < 0.01, "overflow for w={width}");
        }
    }

    #[test]
    fn clamps_drawer_scroll_within_content_bounds() {
        assert_eq!(clamp_drawer_scroll(200.0, 180.0, 400.0), 0.0);
        assert_eq!(clamp_drawer_scroll(-50.0, 800.0, 400.0), 0.0);
        assert_eq!(clamp_drawer_scroll(250.0, 800.0, 400.0), 250.0);
        assert_eq!(clamp_drawer_scroll(9999.0, 800.0, 400.0), 400.0);
    }

    #[test]
    fn filters_downloads_by_tab_and_search_query() {
        use roletab_core::state::{DownloadEngineKind, DownloadEntry, DownloadStatus};

        let mk = |id: &str, name: &str, url: &str, prof: &str, status: DownloadStatus| DownloadEntry {
            id: id.into(),
            tab_id: "t1".into(),
            profile_id: "p1".into(),
            profile_name: prof.into(),
            profile_color: "#2563eb".into(),
            is_ephemeral: false,
            url: url.into(),
            file_name: name.into(),
            path: format!("C:\\Downloads\\{name}"),
            status,
            received_bytes: 50,
            total_bytes: Some(100),
            speed_bps: 0,
            segments: 4,
            active_threads: 0,
            engine: DownloadEngineKind::Segmented,
            supports_range: true,
            error: None,
            started_at: 1,
            finished_at: None,
        };
        let list = vec![
            mk("1", "Invoice_2026.pdf", "https://billing.local/inv", "Admin", DownloadStatus::Completed),
            mk("2", "bundle.zip", "https://cdn.example.com/app", "Staff", DownloadStatus::InProgress),
        ];

        assert_eq!(filter_downloads(&list, super::DownloadFilter::All, "invoice").len(), 1);
        assert_eq!(filter_downloads(&list, super::DownloadFilter::All, "cdn.example").len(), 1);
        assert_eq!(filter_downloads(&list, super::DownloadFilter::All, "staff").len(), 1);
        assert_eq!(filter_downloads(&list, super::DownloadFilter::Completed, "bundle").len(), 0);
        assert_eq!(filter_downloads(&list, super::DownloadFilter::Active, "").len(), 1);
    }

    #[test]
    fn filters_unified_downloads_and_torrents_cleanly() {
        use roletab_core::state::{DownloadEngineKind, DownloadEntry, DownloadStatus};
        use roletab_core::torrent::{TorrentState, TorrentTaskEntry};

        let http = DownloadEntry {
            id: "d1".into(),
            tab_id: "t1".into(),
            profile_id: "p1".into(),
            profile_name: "Admin".into(),
            profile_color: "#2563eb".into(),
            is_ephemeral: false,
            url: "https://example.com/a.zip".into(),
            file_name: "a.zip".into(),
            path: "C:\\Downloads\\a.zip".into(),
            status: DownloadStatus::Completed,
            received_bytes: 100,
            total_bytes: Some(100),
            speed_bps: 0,
            segments: 4,
            active_threads: 0,
            engine: DownloadEngineKind::Segmented,
            supports_range: true,
            error: None,
            started_at: 10,
            finished_at: Some(12),
        };
        let tor = TorrentTaskEntry {
            id: "tor-1".into(),
            info_hash: "deadbeef".into(),
            name: "ubuntu-24.04.iso".into(),
            profile_id: "p1".into(),
            profile_name: "Admin".into(),
            profile_color: "#b91c1c".into(),
            is_ephemeral: false,
            source_uri: "magnet:?xt=urn:btih:deadbeef".into(),
            save_dir: "C:\\Downloads".into(),
            total_bytes: 1000,
            downloaded_bytes: 400,
            uploaded_bytes: 0,
            download_bps: 2048,
            upload_bps: 0,
            peers: 4,
            seeds: 2,
            state: TorrentState::Downloading,
            error: None,
            added_at_secs: 20,
            meta_file_name: None,
        };
        let dls = vec![http];
        let tors = vec![tor];
        assert_eq!(super::filter_unified_downloads(&dls, &tors, super::DownloadFilter::All, "").len(), 2);
        assert_eq!(super::filter_unified_downloads(&dls, &tors, super::DownloadFilter::Active, "").len(), 1);
        assert_eq!(super::filter_unified_downloads(&dls, &tors, super::DownloadFilter::Completed, "").len(), 1);
        assert_eq!(super::filter_unified_downloads(&dls, &tors, super::DownloadFilter::All, "torrent").len(), 1);
    }

    #[test]
    fn push_clipped_hit_ignores_and_clips_out_of_bounds_rects() {
        let mut hits = Vec::new();
        push_clipped_hit(
            &mut hits,
            LogicalRect::new(10.0, 10.0, 50.0, 20.0),
            DrawerAction::CycleTheme,
            44.0,
            400.0,
        );
        assert!(hits.is_empty());

        push_clipped_hit(
            &mut hits,
            LogicalRect::new(10.0, 36.0, 50.0, 24.0),
            DrawerAction::CycleTheme,
            44.0,
            400.0,
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].rect.y, 44.0);
        assert_eq!(hits[0].rect.h, 16.0);
    }
}
