//! Direct2D floating sidebar rendering & hit-zone generation for History, Profiles,
//! Downloads, Workspaces, and Task Monitor / Settings / Updater.

use std::collections::{HashMap, HashSet};

use roletab_core::bookmarks::BookmarkEntry;
use roletab_core::downloads::{
    compute_eta_secs, format_bytes_human, format_eta_human, format_speed_human,
};
use roletab_core::history::{group_history_entries, HistoryEntry};
use roletab_core::passwords::SavedPasswordEntry;
use roletab_core::profile::{DnsMode, ProfileSummary, ProxyMode};
use roletab_core::responsive::ResponsiveSplitConfig;
use roletab_core::state::{
    filter_dev_tools, format_cache_limit_label, AppMode, AppPreferences, DevToolId,
    DownloadEntry, DownloadStatus, Language, TabEntry, ThemeMode, UiDensity,
};
use roletab_core::torrent::{resolve_torrent_open_path, TorrentState, TorrentTaskEntry};
use roletab_core::updater::UpdateCheckResult;
use roletab_core::workspace::WorkspacePreset;
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1HwndRenderTarget};

use crate::d2d::{
    decode_png_bitmap, draw_bitmap_rect, draw_line, draw_rounded, draw_text, fill_rect, fill_rounded,
    measure_text_width, D2dFactorySet, LogicalRect, TextAlign,
};
use crate::default_browser::DefaultBrowserStatus;
use crate::icons::{draw_icon, IconKind};
use crate::theme::{contrast_fg, parse_hex_color, ThemePalette};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DrawerTab {
    Bookmarks,
    History,
    Profiles,
    Downloads,
    Workspaces,
    Monitor,
    DeveloperToolbox,
    AiAssistant,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BookmarkScopeFilter {
    #[default]
    ActiveProfile,
    All,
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

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AiSubTab {
    #[default]
    Chat,
    Image,
}

/// One message in the AI sidebar chat transcript. `user == false`
/// entries are the (streaming) assistant reply, updated in place.
#[derive(Clone, Debug)]
pub struct AiChatEntry {
    pub user: bool,
    pub text: String,
}

/// One AI image generation result shown in the sidebar. `file_path`
/// points at the decoded image saved under the downloads folder.
#[derive(Clone, Debug)]
pub struct AiImageEntry {
    pub prompt: String,
    pub status: String,
    pub file_path: Option<String>,
}

/// Height (dip) of the AI prompt box in the sidebar header. The
/// native EDIT child is inset by 7 dip top/bottom, leaving room
/// for about five lines of prompt text.
pub const AI_PROMPT_BOX_H: f32 = 84.0;

/// Decoded AI result thumbnails keyed by saved file path. `None`
/// caches a decode failure so paint does not retry the file I/O
/// on every frame.
pub type AiImageBitmapCache = HashMap<String, Option<ID2D1Bitmap>>;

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropdownKind {
    AppMode,
    Theme,
    Density,
    SleepMinutes,
    SaveHistory,
    HistoryRetention,
    SavePasswords,
    CacheLimitMb,
    AdblockEnabled,
    AdblockLevel,
    AdblockCosmetic,
    DownloadsDir,
    GroupDownloads,
    SegmentedDownloads,
    DownloadThreads,
    OpenMediaInTab,
    TorrentEnabled,
    TorrentAutoStop,
    TorrentDht,
    TorrentMaxDown,
    TorrentMaxUp,
    TorrentProxy,
    SoundMuted,
    SoundVolume,
    BrowserLockAction,
    AutoLockMinutes,
    ExternalLinkTarget,
    NetworkProfile,
    ProfileDns(String),
    ProfileProxy(String),
    DualViewDesktopPreset,
    DualViewMobilePreset,
    SearchEngine,
    SessionRestore,
}

#[derive(Clone, Debug)]
pub enum DrawerAction {
    Close,
    SelectMonitorTab(MonitorSubTab),
    BookmarkClearQuery,
    BookmarkFilterSelect(BookmarkScopeFilter),
    BookmarkAddCurrent,
    BookmarkImportHtml,
    BookmarkExportHtml,
    BookmarkOpen(String),
    BookmarkMenu(String),
    ClearHistory,
    HistoryClearQuery,
    HistoryOpen(String),
    HistoryDelete(String),
    CreateProfile,
    ImportProfile,
    ProfileClearQuery,
    ProfileMenu(String),
    ConfirmClearAllCache,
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
    DownloadItemMenu { id: String, is_torrent: bool },
    DownloadsPickFolder,
    DownloadsResetFolder,
    EditTorrentProxy,
    WorkspaceCreate,
    WorkspaceLaunch(String),
    WorkspaceDelete(String),
    TabSleep(String),
    ProfileSetDnsPreset(String, DnsMode),
    ProfileEditDnsCustom(String),
    ProfileSetProxyDirect(String),
    ProfileEditProxy(String, Option<ProxyMode>),
    PasswordAddOpen(String),
    PasswordFill(String),
    PasswordToggleReveal(String),
    PasswordCopy(String),
    PasswordDelete(String, String),
    PasswordVaultReset(String),
    PasswordResetNever(String),
    ToggleSoundMuted,
    SetSoundVolume(u8),
    LockSetupOpen,
    LockNow,
    LockChangeOpen,
    LockDisableOpen,
    DefaultBrowserOpenSettings,
    DefaultBrowserUnregister,
    AdblockAddWhitelist,
    AdblockRemoveWhitelist(String),
    SitePermissionRevoke(String, String),
    OpenDropdown(DropdownKind),
    DevClearQuery,
    DevToggleTool(DevToolId),
    DevSelectConfigTab(DevToolId),
    DevSplitToggleSyncScroll,
    DevSplitToggleSyncInput,
    DevSplitToggleSyncClick,
    DevSplitToggleMobileUa,
    DevOpenDevTools,
    CheckUpdate,
    InstallUpdate,
    AiAskAboutActivePage,
    AiImageFromActivePage,
    SelectAiTab(AiSubTab),
    AiSendCurrent,
    AiStopCurrent,
    AiOpenGeneratorTab,
    AiOpenImageFile(String),
}

#[derive(Clone)]
pub struct DrawerTooltip {
    pub rect: LogicalRect,
    pub key: &'static str,
    pub text: String,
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
    pub password_load_error: Option<String>,
    pub site_permissions: Vec<roletab_core::site_permissions::SitePermissionEntry>,
    pub revealed_password_id: Option<String>,
    pub history: Vec<HistoryEntry>,
    pub history_query: String,
    pub bookmarks: Vec<BookmarkEntry>,
    pub bookmark_query: String,
    pub bookmark_filter: BookmarkScopeFilter,
    pub bookmark_notice: Option<String>,
    /// Generic result line for the last drawer action (audit item 19):
    /// destructive/export outcomes are shown here instead of being swallowed.
    pub action_notice: Option<String>,
    pub local_tz_offset_secs: i64,
    pub now_ms: u64,
    pub profiles: Vec<ProfileSummary>,
    pub profile_query: String,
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
    pub lock_enabled: bool,
    pub default_browser_status: DefaultBrowserStatus,
    pub default_browser_notice: Option<String>,
    pub update_result: Option<UpdateCheckResult>,
    pub update_status: String,
    pub update_percent: Option<u8>,
    pub webview2_version: String,
    pub dev_query: String,
    pub dev_dual_view_active: bool,
    pub dev_mobile_sim_active: bool,
    pub dev_split_config: ResponsiveSplitConfig,
    pub dev_desktop_zoom_pct: u32,
    pub dev_active_config_tab: DevToolId,
    pub dev_can_devtools: bool,
    pub ai_subtab: AiSubTab,
    pub ai_chat: Vec<AiChatEntry>,
    pub ai_chat_status: String,
    pub ai_images: Vec<AiImageEntry>,
    pub ai_image_status: String,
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

fn filter_profiles<'a>(profiles: &'a [ProfileSummary], query: &str) -> Vec<&'a ProfileSummary> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return profiles.iter().collect();
    }
    profiles
        .iter()
        .filter(|p| {
            let dns_s = p.dns_mode.label().to_ascii_lowercase();
            let px_s = match p.proxy_mode {
                ProxyMode::Direct => "direct",
                ProxyMode::Http => "http",
                ProxyMode::Socks5 => "socks5",
            };
            p.name.to_ascii_lowercase().contains(&q)
                || p.default_url
                    .as_deref()
                    .is_some_and(|u| u.to_ascii_lowercase().contains(&q))
                || dns_s.contains(&q)
                || px_s.contains(&q)
        })
        .collect()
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
    rows.sort_by_key(|r| std::cmp::Reverse(r.sort_ts()));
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

fn push_clipped_tooltip(
    tooltips: &mut Vec<DrawerTooltip>,
    r: LogicalRect,
    key: &'static str,
    text: String,
    clip_top: f32,
    clip_bottom: f32,
) {
    let top = r.y.max(clip_top);
    let bottom = (r.y + r.h).min(clip_bottom);
    if bottom > top + 1.0 {
        tooltips.push(DrawerTooltip {
            rect: LogicalRect::new(r.x, top, r.w, bottom - top),
            key,
            text,
        });
    }
}

/// Stable `&'static str` tooltip keys for AI image grid cells.
/// `DrawerTooltip.key` is `&'static str`, so per-index keys are
/// interned once (one small leak per distinct index, ever) and
/// reused for every subsequent paint.
fn ai_image_tooltip_key(index: usize) -> &'static str {
    static KEYS: std::sync::OnceLock<std::sync::Mutex<HashMap<usize, &'static str>>> =
        std::sync::OnceLock::new();
    let map = KEYS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let mut map = map.lock().unwrap_or_else(|e| e.into_inner());
    *map
        .entry(index)
        .or_insert_with(|| Box::leak(format!("ai_img_{index}").into_boxed_str()))
}

pub struct DrawerPaintOutput {
    pub hits: Vec<DrawerHit>,
    pub tooltips: Vec<DrawerTooltip>,
    pub max_scroll: f32,
    pub bottom_max_scroll: f32,
    pub split_y: Option<f32>,
}

#[derive(Clone)]
pub struct ToolboxSplitGeometry {
    pub top_clip: LogicalRect,
    pub split_y: Option<f32>,
    pub bot_header: Option<LogicalRect>,
    pub bot_tab_strip: Option<LogicalRect>,
    pub bot_clip: Option<LogicalRect>,
}

pub fn compute_toolbox_split_geometry(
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

pub fn compute_toolbox_grid_rects(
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

pub fn compute_subtab_rects_dyn(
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

pub fn clamp_drawer_scroll(scroll_y: f32, content_height: f32, viewport_height: f32) -> f32 {
    let max_scroll = (content_height - viewport_height).max(0.0);
    scroll_y.clamp(0.0, max_scroll)
}

/// Menghitung posisi tombol aksi kartu Browser Default serta memastikan label <= 3 kata.
pub fn compute_default_browser_action_layout(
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
pub fn compute_info_update_link_rects(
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
pub fn compute_profiles_header_layout(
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
pub fn compute_bookmarks_header_layout(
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

#[allow(clippy::too_many_arguments)]
fn draw_anchor_link(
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
struct DownloadRowActionRects {
    more_btn: LogicalRect,
    open_link: LogicalRect,
    folder_link: LogicalRect,
}

fn compute_download_item_action_rects(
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
fn draw_empty_state_card(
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
fn draw_search_box(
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

fn draw_subtle_remove_btn(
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
fn draw_small_pill(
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
fn draw_dropdown(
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

struct SettingGroupRow<'a> {
    label: &'a str,
    tooltip_key: &'static str,
    tooltip: String,
    value: String,
    badge_color: Option<&'a str>,
    dropdown: DropdownKind,
}

#[allow(clippy::too_many_arguments)]
fn draw_setting_group_card(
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

fn compact_folder_label(full_path: &str) -> String {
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

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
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
fn wrap_text_for_drawer(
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

    // Pinned top sub-bar for search/create controls (stays anchored while scrolling below)
    match data.active {
        DrawerTab::Bookmarks => {
            draw_search_box(
                rt,
                f,
                pal,
                x,
                scroll_top + 9.0,
                card_w,
                &data.bookmark_query,
                DrawerAction::BookmarkClearQuery,
                hover,
                &mut hits,
            );
            scroll_top += 50.0;
            draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);

            let sub_h = 36.0_f32;
            let rects = compute_subtab_rects(area.x, area.w, scroll_top, sub_h, [1.0_f32, 1.0]);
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
                    (
                        BookmarkScopeFilter::ActiveProfile,
                        "Profil Aktif",
                        DrawerAction::BookmarkFilterSelect as fn(BookmarkScopeFilter) -> DrawerAction,
                    ),
                    (
                        BookmarkScopeFilter::All,
                        "Semua",
                        DrawerAction::BookmarkFilterSelect,
                    ),
                ],
                data.bookmark_filter,
                &mut hits,
            );
            scroll_top += sub_h;
        }
        DrawerTab::History => {
            draw_search_box(
                rt,
                f,
                pal,
                x,
                scroll_top + 9.0,
                card_w,
                &data.history_query,
                DrawerAction::HistoryClearQuery,
                hover,
                &mut hits,
            );
            scroll_top += 50.0;
            draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);
        }
        DrawerTab::Profiles => {
            draw_search_box(
                rt,
                f,
                pal,
                x,
                scroll_top + 9.0,
                card_w,
                &data.profile_query,
                DrawerAction::ProfileClearQuery,
                hover,
                &mut hits,
            );
            scroll_top += 50.0;
            draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);
        }
        DrawerTab::Workspaces => {
            let sub_y = scroll_top + 9.0;
            let save_w = 88.0_f32;
            let name_box = LogicalRect::new(x, sub_y, (card_w - save_w - 8.0).max(80.0), 32.0);
            fill_rounded(rt, name_box, 8.0, pal.omnibox_bg);
            draw_rounded(rt, name_box, 8.0, 1.0, pal.border);
            let save_r = LogicalRect::new(x + card_w - save_w, sub_y, save_w, 32.0);
            draw_btn(rt, f, pal, save_r, "Simpan", true, false, hover);
            hits.push(DrawerHit {
                rect: save_r,
                action: DrawerAction::WorkspaceCreate,
            });
            scroll_top += 50.0;
            draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);
        }
        DrawerTab::Downloads => {
            draw_search_box(
                rt,
                f,
                pal,
                x,
                scroll_top + 9.0,
                card_w,
                &data.download_query,
                DrawerAction::DownloadClearQuery,
                hover,
                &mut hits,
            );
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
        DrawerTab::AiAssistant => {
            let sub_h = 36.0_f32;
            let rects = compute_subtab_rects(area.x, area.w, scroll_top, sub_h, [1.0_f32, 1.0]);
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
                    (AiSubTab::Chat, "Chat", DrawerAction::SelectAiTab as fn(AiSubTab) -> DrawerAction),
                    (AiSubTab::Image, "Image Generator", DrawerAction::SelectAiTab),
                ],
                data.ai_subtab,
                &mut hits,
            );
            scroll_top += sub_h;
            // Prompt box backdrop (the actual EDIT child is positioned
            // by drawer_win::layout_edit below the strip). Multi-line,
            // sized for about five rows of prompt text.
            let prompt_box = LogicalRect::new(x, scroll_top + 9.0, card_w, AI_PROMPT_BOX_H);
            if prompt_box.y + prompt_box.h >= area.y && prompt_box.y <= area.y + area.h {
                fill_rounded(rt, prompt_box, 8.0, pal.surface_bg);
                draw_rounded(rt, prompt_box, 8.0, 1.0, pal.border);
            }
            // Send / Stop row directly under the prompt box, in the
            // fixed header above the scrolling transcript/results.
            let btn_y = scroll_top + 9.0 + AI_PROMPT_BOX_H + 8.0;
            let half_w = ((card_w - 8.0) * 0.5).max(80.0);
            let send_r = LogicalRect::new(x, btn_y, half_w, 32.0);
            let stop_r = LogicalRect::new(x + half_w + 8.0, btn_y, (card_w - half_w - 8.0).max(80.0), 32.0);
            draw_btn(rt, f, pal, send_r, "Kirim", true, false, hover);
            draw_btn(rt, f, pal, stop_r, "Berhenti", false, true, hover);
            hits.push(DrawerHit { rect: send_r, action: DrawerAction::AiSendCurrent });
            hits.push(DrawerHit { rect: stop_r, action: DrawerAction::AiStopCurrent });
            scroll_top += 9.0 + AI_PROMPT_BOX_H + 48.0;
            draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);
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
        DrawerTab::DeveloperToolbox => {
            draw_search_box(
                rt,
                f,
                pal,
                x,
                scroll_top + 9.0,
                card_w,
                &data.dev_query,
                DrawerAction::DevClearQuery,
                hover,
                &mut hits,
            );
            scroll_top += 50.0;
            draw_line(rt, area.x + 1.0, scroll_top, area.x + area.w, scroll_top, 1.0, pal.border);
        }
    }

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
            if let Some(note) = data.bookmark_notice.as_deref() {
                let nr = LogicalRect::new(x, y, card_w, 28.0);
                if nr.y + nr.h >= scroll_top && nr.y <= clip_bottom {
                    fill_rounded(rt, nr, 6.0, pal.surface_bg);
                    draw_rounded(rt, nr, 6.0, 1.0, pal.border);
                    draw_text(
                        rt,
                        &f.ui_11,
                        note,
                        LogicalRect::new(nr.x + 10.0, nr.y, (nr.w - 20.0).max(20.0), nr.h),
                        pal.ok,
                        TextAlign::Left,
                    );
                }
                y += 36.0;
                unscroll_h += 36.0;
            }
            if data.bookmarks.is_empty() {
                let empty_card = LogicalRect::new(x, y + 4.0, card_w, 116.0);
                let has_filter = !data.bookmark_query.trim().is_empty()
                    || data.bookmark_filter == BookmarkScopeFilter::ActiveProfile;
                let (ico, heading, sub) = if has_filter {
                    (
                        IconKind::Search,
                        "Tidak Ada Hasil (0)",
                        "Ubah kata kunci cari atau pilih filter Semua.",
                    )
                } else {
                    (
                        IconKind::Bookmark,
                        "Bookmark Kosong (0)",
                        "Tekan Ctrl+D atau klik bintang di Address Bar untuk menyimpan situs.",
                    )
                };
                draw_empty_state_card(rt, f, pal, empty_card, ico, heading, sub);
                unscroll_h += 126.0;
            } else {
                let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                    a: 0.45,
                    ..pal.border
                };
                let mut grouped: Vec<(&str, Vec<&BookmarkEntry>)> = Vec::new();
                for bm in &data.bookmarks {
                    if let Some((_, items)) = grouped.iter_mut().find(|(f, _)| *f == bm.folder.as_str()) {
                        items.push(bm);
                    } else {
                        grouped.push((bm.folder.as_str(), vec![bm]));
                    }
                }
                for (folder, items) in grouped {
                    let hdr_lbl = format!("{folder} | {} link", items.len());
                    if y + 22.0 >= scroll_top && y <= clip_bottom {
                        draw_icon(
                            f,
                            rt,
                            IconKind::Folder,
                            LogicalRect::new(x + 2.0, y + 3.0, 14.0, 14.0),
                            12.0,
                            pal.text_muted,
                        );
                        draw_text(
                            rt,
                            &f.ui_11,
                            &hdr_lbl,
                            LogicalRect::new(x + 20.0, y, (card_w - 24.0).max(40.0), 20.0),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                    }
                    y += 22.0;
                    unscroll_h += 22.0;

                    let row_h = 48.0_f32;
                    let card_h = (items.len() as f32) * row_h + 4.0;
                    let group_card = LogicalRect::new(x, y, card_w, card_h);
                    if group_card.y + group_card.h >= scroll_top && group_card.y <= clip_bottom {
                        fill_rounded(rt, group_card, 8.0, pal.surface_bg);
                        draw_rounded(rt, group_card, 8.0, 1.0, pal.border);
                    }
                    for (idx, bm) in items.iter().enumerate() {
                        let ry = y + 2.0 + (idx as f32) * row_h;
                        let row_r = LogicalRect::new(x + 2.0, ry, card_w - 4.0, row_h);
                        if row_r.y + row_r.h >= scroll_top && row_r.y <= clip_bottom {
                            if idx > 0 {
                                draw_line(rt, x + 12.0, ry, x + card_w - 12.0, ry, 1.0, sep_col);
                            }
                            let row_hovered = body_hover.is_some_and(|(hx, hy)| row_r.contains(hx, hy));
                            if row_hovered {
                                fill_rounded(
                                    rt,
                                    LogicalRect::new(row_r.x + 3.0, row_r.y + 3.0, row_r.w - 6.0, row_r.h - 6.0),
                                    6.0,
                                    pal.hover_overlay,
                                );
                            }
                            let target_prof = bm.target_profile_id.as_deref().and_then(|pid| {
                                data.profiles.iter().find(|p| p.id == pid)
                            });
                            let ico_box = LogicalRect::new(row_r.x + 9.0, ry + 12.0, 24.0, 24.0);
                            fill_rounded(rt, ico_box, 6.0, pal.panel_bg);
                            draw_icon(
                                f,
                                rt,
                                IconKind::StarFilled,
                                ico_box,
                                12.5,
                                target_prof
                                    .map(|p| parse_hex_color(&p.color, pal.accent))
                                    .unwrap_or(pal.accent),
                            );

                            let more_r = LogicalRect::new(row_r.x + row_r.w - 32.0, ry + 11.0, 26.0, 26.0);
                            if body_hover.is_some_and(|(hx, hy)| more_r.contains(hx, hy)) {
                                fill_rounded(rt, more_r, 6.0, pal.surface_bg);
                            }
                            draw_icon(f, rt, IconKind::MoreVert, more_r, 13.5, pal.text_main);
                            push_clipped_hit(
                                &mut hits,
                                more_r,
                                DrawerAction::BookmarkMenu(bm.id.clone()),
                                scroll_top,
                                clip_bottom,
                            );

                            let text_x = ico_box.x + ico_box.w + 9.0;
                            let mut title_right = more_r.x - 4.0;
                            if let Some(tp) = target_prof {
                                let short: String = tp.name.chars().take(7).collect();
                                let pw = (measure_text_width(&f.dwrite, &f.ui_10_bold, &short) + 10.0)
                                    .clamp(28.0, 66.0);
                                let pr = LogicalRect::new(title_right - pw, ry + 7.0, pw, 16.0);
                                let pcol = parse_hex_color(&tp.color, pal.accent);
                                draw_small_pill(rt, f, pr, &short, pcol, contrast_fg(pcol), None);
                                title_right = pr.x - 5.0;
                            }
                            let title_w = (title_right - text_x).max(40.0);
                            let url_w = (more_r.x - text_x - 4.0).max(40.0);
                            draw_text(
                                rt,
                                &f.ui_12_bold,
                                &bm.title,
                                LogicalRect::new(text_x, ry + 6.0, title_w, 18.0),
                                pal.text_main,
                                TextAlign::Left,
                            );
                            draw_text(
                                rt,
                                &f.ui_11,
                                &bm.url,
                                LogicalRect::new(text_x, ry + 25.0, url_w, 16.0),
                                pal.text_muted,
                                TextAlign::Left,
                            );
                            push_clipped_hit(
                                &mut hits,
                                LogicalRect::new(row_r.x, ry, (more_r.x - row_r.x).max(20.0), row_h),
                                DrawerAction::BookmarkOpen(bm.id.clone()),
                                scroll_top,
                                clip_bottom,
                            );
                            push_clipped_tooltip(
                                &mut tooltips,
                                LogicalRect::new(text_x, ry + 4.0, url_w, row_h - 8.0),
                                "bm_item",
                                bm.url.clone(),
                                scroll_top,
                                clip_bottom,
                            );
                        }
                    }
                    y += card_h + 10.0;
                    unscroll_h += card_h + 10.0;
                }
            }
        }
        DrawerTab::History => {
            if data.is_ephemeral || data.history.is_empty() {
                let empty_card = LogicalRect::new(x, y + 4.0, card_w, 116.0);
                let (ico, heading, sub) = if data.is_ephemeral {
                    (
                        IconKind::ShieldOff,
                        "Mode Ephemeral",
                        "Riwayat penjelajahan tidak disimpan ke disk di tab sementara.",
                    )
                } else if !data.history_query.is_empty() {
                    (
                        IconKind::Search,
                        "Tidak Ada Hasil",
                        "Coba kata kunci judul atau domain situs lainnya.",
                    )
                } else {
                    (
                        IconKind::History,
                        "Riwayat Kosong (0)",
                        "Halaman yang Anda kunjungi di profil ini akan tercatat di sini.",
                    )
                };
                draw_empty_state_card(rt, f, pal, empty_card, ico, heading, sub);
                unscroll_h += 126.0;
            } else {
                let shown_slice = &data.history[..data.history.len().min(150)];
                let groups = group_history_entries(
                    shown_slice,
                    data.now_ms,
                    data.local_tz_offset_secs,
                );
                let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                    a: 0.45,
                    ..pal.border
                };
                for (grp, items) in groups {
                    let grp_lbl = format!("{} | {} halaman", grp.label(), items.len());
                    if y + 22.0 >= scroll_top && y <= area.y + area.h {
                        draw_text(
                            rt,
                            &f.ui_11,
                            &grp_lbl,
                            LogicalRect::new(x + 2.0, y, card_w - 4.0, 20.0),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                    }
                    y += 22.0;
                    unscroll_h += 22.0;

                    let row_h = 46.0_f32;
                    let card_h = (items.len() as f32) * row_h + 4.0;
                    let group_card = LogicalRect::new(x, y, card_w, card_h);
                    let card_vis = group_card.y + group_card.h >= scroll_top && group_card.y <= area.y + area.h;
                    if card_vis {
                        fill_rounded(rt, group_card, 8.0, pal.surface_bg);
                        draw_rounded(rt, group_card, 8.0, 1.0, pal.border);
                    }

                    for (idx, (entry, meta)) in items.iter().enumerate() {
                        let ry = y + 2.0 + (idx as f32) * row_h;
                        let row_r = LogicalRect::new(x + 2.0, ry, card_w - 4.0, row_h);
                        if row_r.y + row_r.h >= scroll_top && row_r.y <= area.y + area.h {
                            if idx > 0 {
                                draw_line(
                                    rt,
                                    x + 12.0,
                                    ry,
                                    x + card_w - 12.0,
                                    ry,
                                    1.0,
                                    sep_col,
                                );
                            }
                            let row_hovered = body_hover.is_some_and(|(hx, hy)| row_r.contains(hx, hy));
                            if row_hovered {
                                fill_rounded(
                                    rt,
                                    LogicalRect::new(row_r.x + 3.0, row_r.y + 3.0, row_r.w - 6.0, row_r.h - 6.0),
                                    6.0,
                                    pal.hover_overlay,
                                );
                            }

                            let ico_box = LogicalRect::new(row_r.x + 9.0, ry + 11.0, 24.0, 24.0);
                            fill_rounded(rt, ico_box, 6.0, pal.panel_bg);
                            draw_icon(
                                f,
                                rt,
                                IconKind::Compass,
                                ico_box,
                                12.5,
                                if row_hovered { pal.accent } else { pal.text_muted },
                            );

                            let del_r = LogicalRect::new(row_r.x + row_r.w - 32.0, ry + 10.0, 26.0, 26.0);
                            let del_hovered = body_hover.is_some_and(|(hx, hy)| del_r.contains(hx, hy));
                            let text_x = ico_box.x + ico_box.w + 9.0;
                            let text_right_limit = if row_hovered { del_r.x - 4.0 } else { row_r.x + row_r.w - 10.0 };
                            let text_w = (text_right_limit - text_x).max(40.0);

                            let title_t = if entry.title.trim().is_empty() {
                                entry.url.as_str()
                            } else {
                                entry.title.as_str()
                            };
                            draw_text(
                                rt,
                                &f.ui_12_bold,
                                title_t,
                                LogicalRect::new(text_x, ry + 5.0, text_w, 18.0),
                                pal.text_main,
                                TextAlign::Left,
                            );
                            draw_text(
                                rt,
                                &f.ui_11,
                                meta,
                                LogicalRect::new(text_x, ry + 24.0, text_w, 16.0),
                                pal.text_muted,
                                TextAlign::Left,
                            );

                            if row_hovered {
                                if del_hovered {
                                    fill_rounded(rt, del_r, 6.0, pal.surface_bg);
                                }
                                draw_icon(
                                    f,
                                    rt,
                                    IconKind::Xmark,
                                    del_r,
                                    11.0,
                                    if del_hovered { pal.danger } else { pal.text_muted },
                                );
                            }
                            push_clipped_hit(
                                &mut hits,
                                del_r,
                                DrawerAction::HistoryDelete(entry.url.clone()),
                                scroll_top,
                                area.y + area.h,
                            );
                            let open_r = LogicalRect::new(row_r.x, ry, (del_r.x - row_r.x - 2.0).max(20.0), row_h);
                            push_clipped_hit(
                                &mut hits,
                                open_r,
                                DrawerAction::HistoryOpen(entry.url.clone()),
                                scroll_top,
                                area.y + area.h,
                            );
                            push_clipped_tooltip(
                                &mut tooltips,
                                open_r,
                                "hist_url",
                                entry.url.clone(),
                                scroll_top,
                                area.y + area.h,
                            );
                        }
                    }
                    y += card_h + 10.0;
                    unscroll_h += card_h + 10.0;
                }
            }
        }
        DrawerTab::Profiles => {
            let filtered_profiles = filter_profiles(&data.profiles, &data.profile_query);
            if filtered_profiles.is_empty() {
                let empty_card = LogicalRect::new(x, y + 4.0, card_w, 116.0);
                let (ico, heading, sub) = if data.profiles.is_empty() {
                    (
                        IconKind::Users,
                        "Belum Ada Profil (0)",
                        "Buat profil peran untuk memisahkan cookies dan sesi login.",
                    )
                } else {
                    (
                        IconKind::Search,
                        "Tidak Ada Hasil (0)",
                        "Coba kata kunci nama profil, URL default, atau DNS/Proxy.",
                    )
                };
                draw_empty_state_card(rt, f, pal, empty_card, ico, heading, sub);
                unscroll_h += 126.0;
            } else {
                let open_tabs_total: usize = filtered_profiles.iter().map(|p| p.open_tab_count).sum();
                let grp_lbl = format!(
                    "Daftar Profil | {} profil | {} tab",
                    filtered_profiles.len(),
                    open_tabs_total
                );
                if y + 22.0 >= scroll_top && y <= clip_bottom {
                    draw_text(
                        rt,
                        &f.ui_11,
                        &grp_lbl,
                        LogicalRect::new(x + 2.0, y, card_w - 4.0, 20.0),
                        pal.text_muted,
                        TextAlign::Left,
                    );
                }
                y += 22.0;
                unscroll_h += 22.0;

                let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                    a: 0.45,
                    ..pal.border
                };
                let row_heights: Vec<f32> = filtered_profiles
                    .iter()
                    .map(|p| {
                        if p.default_url.as_ref().is_some_and(|u| !u.trim().is_empty()) {
                            62.0
                        } else {
                            52.0
                        }
                    })
                    .collect();
                let card_h = row_heights.iter().sum::<f32>() + 4.0;
                let group_card = LogicalRect::new(x, y, card_w, card_h);
                if group_card.y + group_card.h >= scroll_top && group_card.y <= clip_bottom {
                    fill_rounded(rt, group_card, 8.0, pal.surface_bg);
                    draw_rounded(rt, group_card, 8.0, 1.0, pal.border);
                }

                let mut ry = y + 2.0;
                for (idx, prof) in filtered_profiles.iter().enumerate() {
                    let row_h = row_heights[idx];
                    let row_r = LogicalRect::new(x + 2.0, ry, card_w - 4.0, row_h);
                    if row_r.y + row_r.h >= scroll_top && row_r.y <= clip_bottom {
                        if idx > 0 {
                            draw_line(rt, x + 12.0, ry, x + card_w - 12.0, ry, 1.0, sep_col);
                        }
                        let row_hovered = body_hover.is_some_and(|(hx, hy)| row_r.contains(hx, hy));
                        if row_hovered {
                            fill_rounded(
                                rt,
                                LogicalRect::new(row_r.x + 3.0, row_r.y + 3.0, row_r.w - 6.0, row_r.h - 6.0),
                                6.0,
                                pal.hover_overlay,
                            );
                        }

                        let dot_col = parse_hex_color(&prof.color, pal.accent);
                        let avatar_r = LogicalRect::new(row_r.x + 10.0, ry + (row_h - 28.0) * 0.5, 28.0, 28.0);
                        fill_rounded(rt, avatar_r, 7.0, dot_col);
                        let initial: String = prof
                            .name
                            .chars()
                            .next()
                            .map(|c| c.to_uppercase().to_string())
                            .unwrap_or_else(|| "R".into());
                        draw_text(rt, &f.ui_12_bold, &initial, avatar_r, contrast_fg(dot_col), TextAlign::Center);

                        let more_r = LogicalRect::new(row_r.x + row_r.w - 34.0, ry + (row_h - 28.0) * 0.5, 28.0, 28.0);
                        if body_hover.is_some_and(|(hx, hy)| more_r.contains(hx, hy)) {
                            fill_rounded(rt, more_r, 6.0, pal.surface_bg);
                        }
                        draw_icon(f, rt, IconKind::MoreVert, more_r, 14.0, pal.text_main);
                        push_clipped_hit(
                            &mut hits,
                            more_r,
                            DrawerAction::ProfileMenu(prof.id.clone()),
                            scroll_top,
                            clip_bottom,
                        );

                        let text_x = avatar_r.x + avatar_r.w + 10.0;
                        let is_active_prof = data.active_tab_profile_id.as_deref() == Some(prof.id.as_str());
                        let mut badge_right = more_r.x - 4.0;
                        if prof.is_default {
                            let def_r = LogicalRect::new(badge_right - 46.0, ry + 8.0, 46.0, 17.0);
                            draw_small_pill(rt, f, def_r, "Default", pal.panel_bg, pal.text_muted, Some(pal.border));
                            badge_right = def_r.x - 4.0;
                        }
                        if is_active_prof {
                            let act_r = LogicalRect::new(badge_right - 38.0, ry + 8.0, 38.0, 17.0);
                            draw_small_pill(rt, f, act_r, "Aktif", pal.accent, contrast_fg(pal.accent), None);
                            badge_right = act_r.x - 4.0;
                        }

                        let name_w = (badge_right - text_x).max(48.0);
                        let meta_w = (more_r.x - text_x - 6.0).max(60.0);
                        draw_text(
                            rt,
                            &f.ui_12_bold,
                            &prof.name,
                            LogicalRect::new(text_x, ry + 7.0, name_w, 18.0),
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
                            LogicalRect::new(text_x, ry + 26.0, meta_w, 16.0),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                        if let Some(u) = prof.default_url.as_ref().filter(|s| !s.trim().is_empty()) {
                            let url_r = LogicalRect::new(text_x, ry + 42.0, meta_w, 15.0);
                            draw_text(rt, &f.ui_11, u, url_r, pal.text_muted, TextAlign::Left);
                            push_clipped_tooltip(&mut tooltips, url_r, "prof_url", u.clone(), scroll_top, clip_bottom);
                        }
                    }
                    ry += row_h;
                }
                unscroll_h += card_h + 10.0;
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
                            ry += row_h;
                        }
                        UnifiedDownloadRow::Torrent(tor) => {
                            let show_bar = matches!(
                                tor.state,
                                TorrentState::Initializing
                                    | TorrentState::Downloading
                                    | TorrentState::Seeding
                                    | TorrentState::Paused
                            );
                            if row_r.y + row_r.h >= scroll_top && row_r.y <= clip_bottom {
                                if idx > 0 {
                                    draw_line(rt, x + 12.0, ry, x + card_w - 12.0, ry, 1.0, sep_col);
                                }

                                let pcol = parse_hex_color(&tor.profile_color, pal.accent);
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
                                let open_path = resolve_torrent_open_path(tor).display().to_string();

                                // Borderless `torrent` label + MoreVert menu button on top-right
                                let tor_w = 48.0_f32;
                                let tor_r = LogicalRect::new(
                                    act_rects.more_btn.x - tor_w - 4.0,
                                    row_r.y + 7.5,
                                    tor_w,
                                    17.0,
                                );
                                fill_rounded(rt, tor_r, 4.0, pal.hover_overlay);
                                draw_text(
                                    rt,
                                    &f.ui_10_bold,
                                    "torrent",
                                    tor_r,
                                    pal.accent,
                                    TextAlign::Center,
                                );

                                let title_r = LogicalRect::new(
                                    row_r.x + 18.0,
                                    row_r.y + 5.0,
                                    (tor_r.x - (row_r.x + 18.0) - 4.0).max(40.0),
                                    20.0,
                                );
                                draw_text(rt, &f.ui_12_bold, &tor.name, title_r, pal.text_main, TextAlign::Left);
                                if tor.state == TorrentState::Completed {
                                    push_clipped_hit(&mut hits, title_r, DrawerAction::TorrentOpen(open_path.clone()), scroll_top, clip_bottom);
                                }

                                if body_hover.is_some_and(|(hx, hy)| act_rects.more_btn.contains(hx, hy)) {
                                    fill_rounded(rt, act_rects.more_btn, 6.0, pal.panel_bg);
                                }
                                draw_icon(f, rt, IconKind::MoreVert, act_rects.more_btn, 14.0, pal.text_muted);
                                push_clipped_hit(
                                    &mut hits,
                                    act_rects.more_btn,
                                    DrawerAction::DownloadItemMenu {
                                        id: tor.id.clone(),
                                        is_torrent: true,
                                    },
                                    scroll_top,
                                    clip_bottom,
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
                                            let pct = (tor.downloaded_bytes.min(tor.total_bytes) * 100).checked_div(tor.total_bytes).unwrap_or(0).min(100);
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
                                            let pct = (tor.downloaded_bytes.min(tor.total_bytes) * 100).checked_div(tor.total_bytes).unwrap_or(0).min(100);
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
                                                2.0,
                                                bar_col,
                                            );
                                        }
                                    }
                                }

                                match tor.state {
                                    TorrentState::Initializing
                                    | TorrentState::Downloading
                                    | TorrentState::Seeding => {
                                        let b_pause = LogicalRect::new(row_r.x + 4.0, btn_y, 64.0, 22.0);
                                        draw_btn(rt, f, pal, b_pause, "Jeda", false, false, body_hover);
                                        push_clipped_hit(&mut hits, b_pause, DrawerAction::TorrentPause(tor.id.clone()), scroll_top, clip_bottom);
                                    }
                                    TorrentState::Paused | TorrentState::Error => {
                                        let b_res = LogicalRect::new(row_r.x + 4.0, btn_y, 68.0, 22.0);
                                        draw_btn(rt, f, pal, b_res, "Lanjut", true, false, body_hover);
                                        push_clipped_hit(&mut hits, b_res, DrawerAction::TorrentResume(tor.id.clone()), scroll_top, clip_bottom);
                                    }
                                    TorrentState::Completed => {
                                        draw_anchor_link(rt, f, pal, act_rects.open_link, "Buka File", false, body_hover, TextAlign::Left);
                                        draw_anchor_link(rt, f, pal, act_rects.folder_link, "Buka Folder", false, body_hover, TextAlign::Left);
                                        push_clipped_hit(&mut hits, act_rects.open_link, DrawerAction::TorrentOpen(open_path.clone()), scroll_top, clip_bottom);
                                        push_clipped_hit(&mut hits, act_rects.folder_link, DrawerAction::TorrentReveal(open_path), scroll_top, clip_bottom);
                                    }
                                }
                            }
                            ry += row_h;
                        }
                    }
                }
                unscroll_h += card_h + 10.0;
            }
        }
        DrawerTab::Workspaces => {
            if data.workspaces.is_empty() {
                let empty_card = LogicalRect::new(x, y + 4.0, card_w, 116.0);
                draw_empty_state_card(
                    rt,
                    f,
                    pal,
                    empty_card,
                    IconKind::Layers,
                    "Belum Ada Workspace (0)",
                    "Simpan kombinasi tab aktif Anda untuk diluncurkan lagi 1 klik.",
                );
                unscroll_h += 126.0;
            } else {
                let grp_lbl = format!("Preset Tersimpan | {} workspace", data.workspaces.len());
                if y + 22.0 >= scroll_top && y <= area.y + area.h {
                    draw_text(
                        rt,
                        &f.ui_11,
                        &grp_lbl,
                        LogicalRect::new(x + 2.0, y, card_w - 4.0, 20.0),
                        pal.text_muted,
                        TextAlign::Left,
                    );
                }
                y += 22.0;
                unscroll_h += 22.0;

                let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                    a: 0.45,
                    ..pal.border
                };
                let row_h = 56.0_f32;
                let card_h = (data.workspaces.len() as f32) * row_h + 4.0;
                let group_card = LogicalRect::new(x, y, card_w, card_h);
                if group_card.y + group_card.h >= scroll_top && group_card.y <= area.y + area.h {
                    fill_rounded(rt, group_card, 8.0, pal.surface_bg);
                    draw_rounded(rt, group_card, 8.0, 1.0, pal.border);
                }

                for (idx, ws) in data.workspaces.iter().enumerate() {
                    let ry = y + 2.0 + (idx as f32) * row_h;
                    let row_r = LogicalRect::new(x + 2.0, ry, card_w - 4.0, row_h);
                    if row_r.y + row_r.h >= scroll_top && row_r.y <= area.y + area.h {
                        if idx > 0 {
                            draw_line(rt, x + 12.0, ry, x + card_w - 12.0, ry, 1.0, sep_col);
                        }
                        let row_hovered = body_hover.is_some_and(|(hx, hy)| row_r.contains(hx, hy));
                        if row_hovered {
                            fill_rounded(
                                rt,
                                LogicalRect::new(row_r.x + 3.0, row_r.y + 3.0, row_r.w - 6.0, row_r.h - 6.0),
                                6.0,
                                pal.hover_overlay,
                            );
                        }

                        let del_r = LogicalRect::new(row_r.x + row_r.w - 32.0, ry + 15.0, 26.0, 26.0);
                        let launch_r = LogicalRect::new(del_r.x - 66.0, ry + 14.0, 60.0, 28.0);
                        let text_w = (launch_r.x - row_r.x - 16.0).max(60.0);

                        draw_text(
                            rt,
                            &f.ui_12_bold,
                            &ws.name,
                            LogicalRect::new(row_r.x + 10.0, ry + 8.0, text_w, 18.0),
                            pal.text_main,
                            TextAlign::Left,
                        );

                        let mut role_pairs: Vec<(&str, &str)> = Vec::new();
                        for ts in &ws.tabs {
                            if !role_pairs.iter().any(|(n, _)| *n == ts.profile_name.as_str()) {
                                role_pairs.push((ts.profile_name.as_str(), ts.profile_color.as_str()));
                            }
                        }
                        let mut dot_x = row_r.x + 10.0;
                        for (_, col_hex) in role_pairs.iter().take(4) {
                            let c = parse_hex_color(col_hex, pal.accent);
                            fill_rounded(rt, LogicalRect::new(dot_x, ry + 33.0, 8.0, 8.0), 4.0, c);
                            dot_x += 11.0;
                        }
                        let role_names: Vec<&str> = role_pairs.iter().take(3).map(|(n, _)| *n).collect();
                        let meta_txt = if role_names.is_empty() {
                            format!("{} tab", ws.tabs.len())
                        } else if role_pairs.len() > 3 {
                            format!("{} tab | {}, ...", ws.tabs.len(), role_names.join(", "))
                        } else {
                            format!("{} tab | {}", ws.tabs.len(), role_names.join(", "))
                        };
                        let meta_x = if role_pairs.is_empty() { row_r.x + 10.0 } else { dot_x + 3.0 };
                        draw_text(
                            rt,
                            &f.ui_11,
                            &meta_txt,
                            LogicalRect::new(meta_x, ry + 29.0, (launch_r.x - meta_x - 6.0).max(30.0), 16.0),
                            pal.text_muted,
                            TextAlign::Left,
                        );

                        draw_btn(rt, f, pal, launch_r, "Buka", true, false, body_hover);
                        draw_subtle_remove_btn(rt, f, pal, del_r, IconKind::Xmark, body_hover);
                        push_clipped_hit(
                            &mut hits,
                            launch_r,
                            DrawerAction::WorkspaceLaunch(ws.id.clone()),
                            scroll_top,
                            area.y + area.h,
                        );
                        push_clipped_hit(
                            &mut hits,
                            del_r,
                            DrawerAction::WorkspaceDelete(ws.id.clone()),
                            scroll_top,
                            area.y + area.h,
                        );
                    }
                }
                unscroll_h += card_h + 10.0;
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
                                        let slp = LogicalRect::new(mem_card.x + card_w - 60.0, ty + 1.0, 48.0, 20.0);
                                        draw_anchor_link(rt, f, pal, slp, "Sleep", false, body_hover, TextAlign::Right);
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
                        let lnk_y = up_card.y + up_card_h - 32.0;
                        let show_install = data
                            .update_result
                            .as_ref()
                            .is_some_and(|u| u.available && u.download_url.is_some());
                        let chk_tw = measure_text_width(&f.dwrite, &f.ui_11, "Cek Pembaruan");
                        let ins_tw = if show_install {
                            measure_text_width(&f.dwrite, &f.ui_11, "Pasang Update")
                        } else {
                            0.0
                        };
                        let (chk_r, ins_r_opt) = compute_info_update_link_rects(
                            up_card.x,
                            lnk_y,
                            chk_tw,
                            ins_tw,
                            show_install,
                        );
                        draw_anchor_link(rt, f, pal, chk_r, "Cek Pembaruan", false, body_hover, TextAlign::Left);
                        push_clipped_hit(&mut hits, chk_r, DrawerAction::CheckUpdate, scroll_top, clip_bottom);

                        if let Some(ins_r) = ins_r_opt {
                            draw_anchor_link(rt, f, pal, ins_r, "Pasang Update", false, body_hover, TextAlign::Left);
                            push_clipped_hit(&mut hits, ins_r, DrawerAction::InstallUpdate, scroll_top, clip_bottom);
                        }
                    }
                    y += up_card.h + 10.0;
                    unscroll_h += up_card.h + 10.0;

                    // Browser Default (Windows) card
                    let db_sub = format!(
                        "Status: {} | HTTP, HTTPS & HTML",
                        data.default_browser_status.label()
                    );
                    let db_card_h = draw_setting_group_card(
                        rt,
                        f,
                        pal,
                        x,
                        y,
                        card_w,
                        "Browser Default (Windows)",
                        Some(&db_sub),
                        vec![SettingGroupRow {
                            label: "Tautan Eksternal",
                            tooltip_key: "set_ext_link",
                            tooltip: "Pilih profil pembuka saat tautan atau file HTML dibuka dari aplikasi lain.".into(),
                            value: data.prefs.external_link_target.label().into(),
                            badge_color: None,
                            dropdown: DropdownKind::ExternalLinkTarget,
                        }],
                        scroll_top,
                        clip_bottom,
                        body_hover,
                        &mut hits,
                        &mut tooltips,
                    );
                    y += db_card_h + 8.0;
                    unscroll_h += db_card_h + 8.0;

                    let (pri_r, db_primary_lbl, unreg_opt) =
                        compute_default_browser_action_layout(x, y, card_w, data.default_browser_status);
                    let db_btn_h = pri_r.h;
                    if y + db_btn_h >= scroll_top && y <= clip_bottom {
                        draw_btn(rt, f, pal, pri_r, db_primary_lbl, true, false, body_hover);
                        push_clipped_hit(
                            &mut hits,
                            pri_r,
                            DrawerAction::DefaultBrowserOpenSettings,
                            scroll_top,
                            clip_bottom,
                        );
                        if let Some((unreg_r, unreg_lbl)) = unreg_opt {
                            draw_btn(rt, f, pal, unreg_r, unreg_lbl, false, true, body_hover);
                            push_clipped_hit(
                                &mut hits,
                                unreg_r,
                                DrawerAction::DefaultBrowserUnregister,
                                scroll_top,
                                clip_bottom,
                            );
                        }
                    }
                    y += db_btn_h;
                    unscroll_h += db_btn_h;

                    if let Some(msg) = data.default_browser_notice.as_deref() {
                        y += 6.0;
                        unscroll_h += 6.0;
                        let msg_r = LogicalRect::new(x + 4.0, y, card_w - 8.0, 18.0);
                        if msg_r.y + msg_r.h >= scroll_top && msg_r.y <= clip_bottom {
                            draw_text(rt, &f.ui_11, msg, msg_r, pal.text_muted, TextAlign::Left);
                        }
                        unscroll_h += 18.0;
                    }
                }
                MonitorSubTab::Settings => {
                    let mode_val = match data.prefs.app_mode {
                        AppMode::Casual => "Kasual",
                        AppMode::Developer => "Developer",
                    };
                    let theme_val = match data.prefs.theme {
                        ThemeMode::System => "Sistem",
                        ThemeMode::Dark => "Gelap",
                        ThemeMode::Light => "Terang",
                        ThemeMode::HighContrast => "Kontras Tinggi",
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
                    let search_val = data.prefs.search_engine.label();
                    let session_val = if data.prefs.session_restore_enabled { "Aktif" } else { "Mati" };
                    let ab_en_val = if data.prefs.adblock.enabled { "Aktif" } else { "Mati" };
                    let ab_lvl_val = match data.prefs.adblock.level {
                        roletab_core::adblock::AdblockLevel::Aggressive => "Agresif",
                        roletab_core::adblock::AdblockLevel::Standard => "Standar",
                    };
                    let ab_cos_val = if data.prefs.adblock.cosmetic_enabled { "Aktif" } else { "Mati" };
                    let ab_info = roletab_core::adblock::bundled_filter_info();

                    let dl_loc_val = if data.has_custom_downloads_dir {
                        compact_folder_label(&data.downloads_dir_display)
                    } else {
                        "Bawaan OS".to_string()
                    };
                    let grp_val = if data.prefs.group_downloads_by_profile { "Aktif" } else { "Mati" };
                    let seg_val = if data.prefs.segmented_downloads_enabled { "Aktif" } else { "Mati" };
                    let th_val = format!("{} Thread", data.prefs.download_threads.clamp(1, 8));
                    let media_open_val = if data.prefs.open_downloaded_media_in_tab {
                        "Tab Browserin"
                    } else {
                        "Aplikasi OS"
                    };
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
                        } else if kbps >= 1024 && kbps.is_multiple_of(1024) {
                            format!("{} MB/s", kbps / 1024)
                        } else {
                            format!("{kbps} KB/s")
                        }
                    };
                    let (cur_vol, cur_eff_muted) = data.prefs.effective_audio_state();
                    let sound_status_val = if data.prefs.sound_muted { "Dibisukan" } else { "Aktif" };
                    let sound_vol_val = if cur_eff_muted && cur_vol == 0 {
                        "0% (Bisu)".to_string()
                    } else {
                        format!("{cur_vol}%")
                    };
                    let lock_status_val = if data.lock_enabled { "Aktif" } else { "Nonaktif" };
                    let auto_lock_val = if data.prefs.auto_lock_minutes == 0 {
                        "Mati".to_string()
                    } else {
                        format!("{} menit", data.prefs.auto_lock_minutes)
                    };

                    // 0. Mode Aplikasi
                    let h0 = draw_setting_group_card(
                        rt,
                        f,
                        pal,
                        x,
                        y,
                        card_w,
                        "Mode Aplikasi",
                        Some("Mode Developer membuka Developer Toolbox & F12."),
                        vec![SettingGroupRow {
                            label: "Mode Saat Ini",
                            tooltip_key: "set_mode",
                            tooltip: "Kasual menyembunyikan alat debug; Developer membuka Developer Toolbox dan Dual-View.".into(),
                            value: mode_val.into(),
                            badge_color: if data.prefs.app_mode == AppMode::Developer {
                                Some("#2563EB")
                            } else {
                                None
                            },
                            dropdown: DropdownKind::AppMode,
                        }],
                        scroll_top,
                        clip_bottom,
                        body_hover,
                        &mut hits,
                        &mut tooltips,
                    );
                    y += h0 + 10.0;
                    unscroll_h += h0 + 10.0;

                    // 1. Tampilan & Tab
                    let h1 = draw_setting_group_card(
                        rt,
                        f,
                        pal,
                        x,
                        y,
                        card_w,
                        "Tampilan & Tab",
                        None,
                        vec![
                            SettingGroupRow {
                                label: "Tema Tampilan",
                                tooltip_key: "set_theme",
                                tooltip: "Pilih warna tema gelap, terang, atau mengikuti sistem Windows.".into(),
                                value: theme_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::Theme,
                            },
                            SettingGroupRow {
                                label: "Kepadatan UI",
                                tooltip_key: "set_density",
                                tooltip: "Atur tinggi bilah tab dan toolbar atas (Nyaman atau Ringkas).".into(),
                                value: dens_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::Density,
                            },
                            SettingGroupRow {
                                label: "Sleep Otomatis",
                                tooltip_key: "set_sleep",
                                tooltip: "Tidurkan tab latar belakang yang diam otomatis untuk menghemat RAM.".into(),
                                value: sleep_val,
                                badge_color: None,
                                dropdown: DropdownKind::SleepMinutes,
                            },
                        ],
                        scroll_top,
                        clip_bottom,
                        body_hover,
                        &mut hits,
                        &mut tooltips,
                    );
                    y += h1 + 10.0;
                    unscroll_h += h1 + 10.0;

                    // 2. Privasi & Kata Sandi
                    let h2 = draw_setting_group_card(
                        rt,
                        f,
                        pal,
                        x,
                        y,
                        card_w,
                        "Privasi & Data",
                        None,
                        vec![
                            SettingGroupRow {
                                label: "Simpan Riwayat",
                                tooltip_key: "set_hist",
                                tooltip: "Catat halaman kunjungan per profil untuk saran Address Bar.".into(),
                                value: hist_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::SaveHistory,
                            },
                            SettingGroupRow {
                                label: "Retensi Riwayat",
                                tooltip_key: "set_ret",
                                tooltip: "Lama penyimpanan riwayat kunjungan sebelum dibersihkan otomatis.".into(),
                                value: ret_val,
                                badge_color: None,
                                dropdown: DropdownKind::HistoryRetention,
                            },
                            SettingGroupRow {
                                label: "Simpan Sandi",
                                tooltip_key: "set_pw",
                                tooltip: "Tawarkan simpan kredensial login dan isi form otomatis terenkripsi.".into(),
                                value: pw_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::SavePasswords,
                            },
                            SettingGroupRow {
                                label: "Batas Cache Profil",
                                tooltip_key: "set_cache_limit",
                                tooltip: "Bersihkan otomatis Cache, Code Cache, dan GPUCache saat ukuran profil melebihi batas tanpa menghapus login.".into(),
                                value: format_cache_limit_label(data.prefs.cache_limit_mb),
                                badge_color: None,
                                dropdown: DropdownKind::CacheLimitMb,
                            },
                            SettingGroupRow {
                                label: "Mesin Pencari",
                                tooltip_key: "set_search_engine",
                                tooltip: "Mesin untuk kata kunci di Address Bar. Tanpa Pencarian: Address Bar hanya membuka URL, tidak ada pencarian keluar.".into(),
                                value: search_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::SearchEngine,
                            },
                            SettingGroupRow {
                                label: "Pulihkan Sesi",
                                tooltip_key: "set_session_restore",
                                tooltip: "Simpan tab reguler (tanpa tab Ephemeral) dan tawarkan pemulihan saat aplikasi dibuka berikutnya. Mati secara default.".into(),
                                value: session_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::SessionRestore,
                            },
                        ],
                        scroll_top,
                        clip_bottom,
                        body_hover,
                        &mut hits,
                        &mut tooltips,
                    );
                    y += h2 + 10.0;
                    unscroll_h += h2 + 10.0;

                    // 2b. Ad Blocker & Whitelist Domain
                    let h_ab = draw_setting_group_card(
                        rt,
                        f,
                        pal,
                        x,
                        y,
                        card_w,
                        "Ad Blocker",
                        Some(&format!(
                            "{} aturan • SHA-256 {} • snapshot lokal kurasi, bukan daftar EasyList lengkap",
                            ab_info.rule_count,
                            if ab_info.hash_matches { "terverifikasi" } else { "GAGAL VERIFIKASI" }
                        )),
                        vec![
                            SettingGroupRow {
                                label: "Ad Blocker Global",
                                tooltip_key: "set_ab_global",
                                tooltip: "Blokir request iklan dan tracker pihak ketiga dengan filter offline.".into(),
                                value: ab_en_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::AdblockEnabled,
                            },
                            SettingGroupRow {
                                label: "Tingkat Blokir",
                                tooltip_key: "set_ab_level",
                                tooltip: "Agresif menahan tab/pop-up cross-origin liar dan scriptlet iklan di halaman.".into(),
                                value: ab_lvl_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::AdblockLevel,
                            },
                            SettingGroupRow {
                                label: "Cosmetic Filter",
                                tooltip_key: "set_ab_cosmetic",
                                tooltip: "Sembunyikan kontainer slot iklan kosong di halaman web.".into(),
                                value: ab_cos_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::AdblockCosmetic,
                            },
                        ],
                        scroll_top,
                        clip_bottom,
                        body_hover,
                        &mut hits,
                        &mut tooltips,
                    );
                    y += h_ab + 10.0;
                    unscroll_h += h_ab + 10.0;

                    let wl = &data.prefs.adblock.whitelist;
                    let wl_h = if wl.is_empty() {
                        68.0
                    } else {
                        40.0 + (wl.len() as f32) * 32.0 + 4.0
                    };
                    let wl_card = LogicalRect::new(x, y, card_w, wl_h);
                    if wl_card.y + wl_card.h >= scroll_top && wl_card.y <= clip_bottom {
                        fill_rounded(rt, wl_card, 8.0, pal.surface_bg);
                        draw_rounded(rt, wl_card, 8.0, 1.0, pal.border);
                        draw_text(
                            rt,
                            &f.ui_12_bold,
                            "Whitelist Domain",
                            LogicalRect::new(wl_card.x + 12.0, wl_card.y + 8.0, card_w - 134.0, 20.0),
                            pal.text_main,
                            TextAlign::Left,
                        );
                        let add_wl_r = LogicalRect::new(wl_card.x + card_w - 114.0, wl_card.y + 6.0, 102.0, 24.0);
                        draw_btn(rt, f, pal, add_wl_r, "Tambah Domain", false, false, body_hover);
                        push_clipped_hit(
                            &mut hits,
                            add_wl_r,
                            DrawerAction::AdblockAddWhitelist,
                            scroll_top,
                            clip_bottom,
                        );
                        if wl.is_empty() {
                            draw_text(
                                rt,
                                &f.ui_11,
                                "0 domain dikecualikan",
                                LogicalRect::new(wl_card.x + 12.0, wl_card.y + 38.0, card_w - 24.0, 18.0),
                                pal.text_muted,
                                TextAlign::Left,
                            );
                        } else {
                            let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                                a: 0.45,
                                ..pal.border
                            };
                            for (idx, dom) in wl.iter().enumerate() {
                                let ry = wl_card.y + 38.0 + (idx as f32) * 32.0;
                                if idx > 0 {
                                    draw_line(
                                        rt,
                                        wl_card.x + 12.0,
                                        ry,
                                        wl_card.x + card_w - 12.0,
                                        ry,
                                        1.0,
                                        sep_col,
                                    );
                                }
                                draw_text(
                                    rt,
                                    &f.ui_11,
                                    dom,
                                    LogicalRect::new(wl_card.x + 12.0, ry + 4.0, card_w - 84.0, 24.0),
                                    pal.text_main,
                                    TextAlign::Left,
                                );
                                let del_r = LogicalRect::new(wl_card.x + card_w - 64.0, ry + 5.0, 52.0, 22.0);
                                draw_anchor_link(rt, f, pal, del_r, "Hapus", true, body_hover, TextAlign::Right);
                                push_clipped_hit(
                                    &mut hits,
                                    del_r,
                                    DrawerAction::AdblockRemoveWhitelist(dom.clone()),
                                    scroll_top,
                                    clip_bottom,
                                );
                            }
                        }
                    }
                    y += wl_h + 10.0;
                    unscroll_h += wl_h + 10.0;

                    // Izin Situs (kamera/mik/geolokasi/notifikasi per origin,
                    // disimpan per profil; lihat docs/WEBVIEW_BRIDGE.md)
                    let sp = &data.site_permissions;
                    let sp_h = if sp.is_empty() {
                        68.0
                    } else {
                        40.0 + (sp.len() as f32) * 32.0 + 4.0
                    };
                    let sp_card = LogicalRect::new(x, y, card_w, sp_h);
                    if sp_card.y + sp_card.h >= scroll_top && sp_card.y <= clip_bottom {
                        fill_rounded(rt, sp_card, 8.0, pal.surface_bg);
                        draw_rounded(rt, sp_card, 8.0, 1.0, pal.border);
                        draw_text(
                            rt,
                            &f.ui_12_bold,
                            "Izin Situs",
                            LogicalRect::new(sp_card.x + 12.0, sp_card.y + 8.0, card_w - 24.0, 20.0),
                            pal.text_main,
                            TextAlign::Left,
                        );
                        if sp.is_empty() {
                            draw_text(
                                rt,
                                &f.ui_11,
                                "Belum ada izin situs yang disimpan",
                                LogicalRect::new(sp_card.x + 12.0, sp_card.y + 38.0, card_w - 24.0, 18.0),
                                pal.text_muted,
                                TextAlign::Left,
                            );
                        } else {
                            let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                                a: 0.45,
                                ..pal.border
                            };
                            for (idx, entry) in sp.iter().enumerate() {
                                let ry = sp_card.y + 38.0 + (idx as f32) * 32.0;
                                if idx > 0 {
                                    draw_line(
                                        rt,
                                        sp_card.x + 12.0,
                                        ry,
                                        sp_card.x + card_w - 12.0,
                                        ry,
                                        1.0,
                                        sep_col,
                                    );
                                }
                                let label = format!(
                                    "{} — {}: {}",
                                    entry.origin,
                                    roletab_core::site_permissions::site_permission_kind_label(&entry.kind),
                                    entry.state.label()
                                );
                                draw_text(
                                    rt,
                                    &f.ui_11,
                                    &label,
                                    LogicalRect::new(sp_card.x + 12.0, ry + 4.0, card_w - 84.0, 24.0),
                                    pal.text_main,
                                    TextAlign::Left,
                                );
                                let del_r = LogicalRect::new(sp_card.x + card_w - 64.0, ry + 5.0, 52.0, 22.0);
                                draw_anchor_link(rt, f, pal, del_r, "Hapus", true, body_hover, TextAlign::Right);
                                push_clipped_hit(
                                    &mut hits,
                                    del_r,
                                    DrawerAction::SitePermissionRevoke(entry.origin.clone(), entry.kind.clone()),
                                    scroll_top,
                                    clip_bottom,
                                );
                            }
                        }
                    }
                    y += sp_h + 10.0;
                    unscroll_h += sp_h + 10.0;

                    // 3. Unduhan & Torrent (including Lokasi Unduhan)
                    let h3 = draw_setting_group_card(
                        rt,
                        f,
                        pal,
                        x,
                        y,
                        card_w,
                        "Unduhan & Torrent",
                        None,
                        vec![
                            SettingGroupRow {
                                label: "Lokasi Unduhan",
                                tooltip_key: "set_dl_dir",
                                tooltip: format!("Folder saat ini: {}", data.downloads_dir_display),
                                value: dl_loc_val,
                                badge_color: None,
                                dropdown: DropdownKind::DownloadsDir,
                            },
                            SettingGroupRow {
                                label: "Folder per Profil",
                                tooltip_key: "set_dl_grp",
                                tooltip: "Kelompokkan berkas unduhan ke subfolder sesuai nama profil.".into(),
                                value: grp_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::GroupDownloads,
                            },
                            SettingGroupRow {
                                label: "Unduhan Multi-Thread",
                                tooltip_key: "set_dl_seg",
                                tooltip: "Unduh file besar dengan beberapa koneksi paralel agar lebih cepat.".into(),
                                value: seg_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::SegmentedDownloads,
                            },
                            SettingGroupRow {
                                label: "Koneksi per File",
                                tooltip_key: "set_dl_th",
                                tooltip: "Jumlah thread paralel per file untuk pengunduh multi-thread.".into(),
                                value: th_val,
                                badge_color: None,
                                dropdown: DropdownKind::DownloadThreads,
                            },
                            SettingGroupRow {
                                label: "Buka Media Unduhan",
                                tooltip_key: "set_dl_media",
                                tooltip: "Buka file PDF, gambar, video, dan audio langsung di tab Browserin atau pakai aplikasi OS.".into(),
                                value: media_open_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::OpenMediaInTab,
                            },
                            SettingGroupRow {
                                label: "Engine Torrent",
                                tooltip_key: "set_tor_en",
                                tooltip: "Aktifkan pengunduh magnet:? dan berkas .torrent bawaan browser.".into(),
                                value: tor_en_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::TorrentEnabled,
                            },
                            SettingGroupRow {
                                label: "Stop Seed Otomatis",
                                tooltip_key: "set_tor_stop",
                                tooltip: "Hentikan seeding otomatis begitu unduhan torrent mencapai 100%.".into(),
                                value: tor_stop_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::TorrentAutoStop,
                            },
                            SettingGroupRow {
                                label: "Aktifkan DHT",
                                tooltip_key: "set_tor_dht",
                                tooltip: "Gunakan jaringan DHT untuk mencari peer (nonaktif otomatis saat SOCKS5 aktif).".into(),
                                value: tor_dht_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::TorrentDht,
                            },
                            SettingGroupRow {
                                label: "Batas Unduh Torrent",
                                tooltip_key: "set_tor_down",
                                tooltip: "Batasi kecepatan unduh maksimal engine torrent.".into(),
                                value: fmt_limit(data.prefs.torrent.max_download_kbps),
                                badge_color: None,
                                dropdown: DropdownKind::TorrentMaxDown,
                            },
                            SettingGroupRow {
                                label: "Batas Unggah Torrent",
                                tooltip_key: "set_tor_up",
                                tooltip: "Batasi kecepatan unggah maksimal saat proses torrent berjalan.".into(),
                                value: fmt_limit(data.prefs.torrent.max_upload_kbps),
                                badge_color: None,
                                dropdown: DropdownKind::TorrentMaxUp,
                            },
                            SettingGroupRow {
                                label: "Proxy Torrent",
                                tooltip_key: "set_tor_px",
                                tooltip: "Arahkan koneksi peer torrent melalui proxy SOCKS5 atau Direct.".into(),
                                value: tor_px_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::TorrentProxy,
                            },
                        ],
                        scroll_top,
                        clip_bottom,
                        body_hover,
                        &mut hits,
                        &mut tooltips,
                    );
                    y += h3 + 10.0;
                    unscroll_h += h3 + 10.0;

                    // 4. Suara Universal
                    let h4 = draw_setting_group_card(
                        rt,
                        f,
                        pal,
                        x,
                        y,
                        card_w,
                        "Suara Universal",
                        None,
                        vec![
                            SettingGroupRow {
                                label: "Status Suara",
                                tooltip_key: "set_snd_mute",
                                tooltip: "Bisukan atau aktifkan seluruh output suara tab WebView2.".into(),
                                value: sound_status_val.into(),
                                badge_color: None,
                                dropdown: DropdownKind::SoundMuted,
                            },
                            SettingGroupRow {
                                label: "Volume Suara",
                                tooltip_key: "set_snd_vol",
                                tooltip: "Atur persentase volume suara universal untuk semua profil.".into(),
                                value: sound_vol_val,
                                badge_color: None,
                                dropdown: DropdownKind::SoundVolume,
                            },
                        ],
                        scroll_top,
                        clip_bottom,
                        body_hover,
                        &mut hits,
                        &mut tooltips,
                    );
                    y += h4 + 10.0;
                    unscroll_h += h4 + 10.0;

                    // 5. Keamanan & Kunci Browser
                    let mut sec_rows = vec![SettingGroupRow {
                        label: "Kunci Browser",
                        tooltip_key: "set_lock",
                        tooltip: "Kunci akses membuka Browserin dan vault kata sandi dengan sandi utama.".into(),
                        value: lock_status_val.into(),
                        badge_color: None,
                        dropdown: DropdownKind::BrowserLockAction,
                    }];
                    if data.lock_enabled {
                        sec_rows.push(SettingGroupRow {
                            label: "Kunci Otomatis",
                            tooltip_key: "set_autolock",
                            tooltip: "Kunci browser otomatis setelah tidak ada aktivitas selama durasi terpilih.".into(),
                            value: auto_lock_val,
                            badge_color: None,
                            dropdown: DropdownKind::AutoLockMinutes,
                        });
                    }
                    let h5 = draw_setting_group_card(
                        rt,
                        f,
                        pal,
                        x,
                        y,
                        card_w,
                        "Keamanan & Kunci Browser",
                        None,
                        sec_rows,
                        scroll_top,
                        clip_bottom,
                        body_hover,
                        &mut hits,
                        &mut tooltips,
                    );
                    unscroll_h += h5;
                }
                MonitorSubTab::Dns => {
                    if let Some(prof) = profile_target {
                        let dns_val = match prof.dns_mode {
                            DnsMode::System => "Sistem",
                            DnsMode::Cloudflare => "Cloudflare",
                            DnsMode::Google => "Google",
                            DnsMode::Quad9 => "Quad9",
                            DnsMode::AdGuard => "AdGuard",
                            DnsMode::Custom => "Custom URL",
                        };
                        let px_val = match prof.proxy_mode {
                            ProxyMode::Direct => "Direct",
                            ProxyMode::Http => "HTTP",
                            ProxyMode::Socks5 => "SOCKS5",
                        };
                        let net_h = draw_setting_group_card(
                            rt,
                            f,
                            pal,
                            x,
                            y,
                            card_w,
                            "Jaringan Profil",
                            None,
                            vec![
                                SettingGroupRow {
                                    label: "Profil Aktif",
                                    tooltip_key: "net_prof",
                                    tooltip: "Pilih profil persisten yang pengaturan DNS dan Proxy-nya ingin diatur.".into(),
                                    value: prof.name.clone(),
                                    badge_color: Some(&prof.color),
                                    dropdown: DropdownKind::NetworkProfile,
                                },
                                SettingGroupRow {
                                    label: "DNS (DoH)",
                                    tooltip_key: "net_dns",
                                    tooltip: "Atur DNS over HTTPS khusus profil ini tanpa mengubah DNS Windows.".into(),
                                    value: dns_val.into(),
                                    badge_color: None,
                                    dropdown: DropdownKind::ProfileDns(prof.id.clone()),
                                },
                                SettingGroupRow {
                                    label: "Proxy Profil",
                                    tooltip_key: "net_proxy",
                                    tooltip: "Arahkan lalu lintas WebView2, Download HTTP, dan .torrent profil ini lewat proxy.".into(),
                                    value: px_val.into(),
                                    badge_color: None,
                                    dropdown: DropdownKind::ProfileProxy(prof.id.clone()),
                                },
                            ],
                            scroll_top,
                            clip_bottom,
                            body_hover,
                            &mut hits,
                            &mut tooltips,
                        );
                        unscroll_h += net_h + 10.0;

                        let info_y = y + net_h + 10.0;
                        let info_card = LogicalRect::new(x, info_y, card_w, 86.0);
                        if info_card.y + info_card.h >= scroll_top && info_card.y <= clip_bottom {
                            fill_rounded(rt, info_card, 8.0, pal.surface_bg);
                            draw_rounded(rt, info_card, 8.0, 1.0, pal.border);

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
                            let px_endpoint = match prof.proxy_mode {
                                ProxyMode::Direct => "Proxy: Direct (Tanpa proxy)".to_string(),
                                ProxyMode::Http => format!(
                                    "Proxy: http://{}",
                                    prof.proxy_address.as_deref().unwrap_or("-")
                                ),
                                ProxyMode::Socks5 => format!(
                                    "Proxy: socks5://{}",
                                    prof.proxy_address.as_deref().unwrap_or("-")
                                ),
                            };
                            let pending = data.pending_dns_profiles.contains(&prof.id)
                                || data.pending_proxy_profiles.contains(&prof.id);
                            let hint = if data.is_ephemeral {
                                "Tab Ephemeral mengikuti jaringan sistem (Direct)"
                            } else if pending {
                                "Tersimpan | Aktif di tab baru atau refresh manual"
                            } else {
                                "Perubahan berlaku di tab baru atau refresh manual"
                            };
                            draw_text(
                                rt,
                                &f.ui_11,
                                &endpoint,
                                LogicalRect::new(info_card.x + 12.0, info_card.y + 10.0, card_w - 24.0, 18.0),
                                pal.text_muted,
                                TextAlign::Left,
                            );
                            draw_text(
                                rt,
                                &f.ui_11,
                                &px_endpoint,
                                LogicalRect::new(info_card.x + 12.0, info_card.y + 32.0, card_w - 24.0, 18.0),
                                pal.text_muted,
                                TextAlign::Left,
                            );
                            draw_text(
                                rt,
                                &f.ui_11,
                                hint,
                                LogicalRect::new(info_card.x + 12.0, info_card.y + 56.0, card_w - 24.0, 18.0),
                                if pending { pal.accent } else { pal.text_muted },
                                TextAlign::Left,
                            );
                        }
                        unscroll_h += info_card.h;
                    } else {
                        let empty_card = LogicalRect::new(x, y, card_w, 64.0);
                        if empty_card.y + empty_card.h >= scroll_top && empty_card.y <= clip_bottom {
                            fill_rounded(rt, empty_card, 8.0, pal.surface_bg);
                            draw_rounded(rt, empty_card, 8.0, 1.0, pal.border);
                            draw_text(
                                rt,
                                &f.ui_11,
                                "Belum ada profil persisten untuk diatur.",
                                LogicalRect::new(empty_card.x + 12.0, empty_card.y + 20.0, card_w - 24.0, 20.0),
                                pal.text_muted,
                                TextAlign::Left,
                            );
                        }
                        unscroll_h += empty_card.h;
                    }
                }
                MonitorSubTab::Passwords => {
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
        }
        DrawerTab::DeveloperToolbox => {
            let mut active_config_tools: Vec<DevToolId> = Vec::new();
            if data.dev_dual_view_active {
                active_config_tools.push(DevToolId::DualView);
            }
            let geom = compute_toolbox_split_geometry(
                area.x,
                area.w,
                scroll_top,
                body_bottom,
                !active_config_tools.is_empty(),
            );
            out_split_y = geom.split_y;

            let tools = filter_dev_tools(&data.dev_query);
            let top_clip = geom.top_clip;
            let top_clip_bottom = top_clip.y + top_clip.h;
            let top_hover = hover.filter(|&(_, hy)| hy >= top_clip.y && hy <= top_clip_bottom);

            unsafe {
                rt.PushAxisAlignedClip(
                    &top_clip.to_d2d(),
                    windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                );
            }

            let tile_rects = compute_toolbox_grid_rects(x, card_w, y, tools.len());
            let mut top_unscroll = pad * 2.0;
            if tools.is_empty() {
                let empty_r = LogicalRect::new(x, y, card_w, 84.0);
                if empty_r.y + empty_r.h >= top_clip.y && empty_r.y <= top_clip_bottom {
                    fill_rounded(rt, empty_r, 8.0, pal.surface_bg);
                    draw_rounded(rt, empty_r, 8.0, 1.0, pal.border);
                    draw_icon(
                        f,
                        rt,
                        IconKind::Toolbox,
                        LogicalRect::new(empty_r.x + (card_w - 24.0) * 0.5, empty_r.y + 14.0, 24.0, 24.0),
                        20.0,
                        pal.text_muted,
                    );
                    draw_text(
                        rt,
                        &f.ui_12,
                        "0 alat ditemukan",
                        LogicalRect::new(empty_r.x + 12.0, empty_r.y + 46.0, card_w - 24.0, 20.0),
                        pal.text_muted,
                        TextAlign::Center,
                    );
                }
                top_unscroll += 84.0;
            } else {
                let rows_cnt = tools.len().div_ceil(2);
                top_unscroll += rows_cnt as f32 * 70.0 + (rows_cnt.saturating_sub(1)) as f32 * 8.0;
                for (tool, tr) in tools.iter().zip(tile_rects.iter()) {
                    let is_active = match tool.id {
                        DevToolId::DualView => data.dev_dual_view_active,
                        DevToolId::MobileSimulator => data.dev_mobile_sim_active,
                        DevToolId::DevTools => false,
                    };
                    if tr.y + tr.h >= top_clip.y && tr.y <= top_clip_bottom {
                        let hovered = top_hover.is_some_and(|(hx, hy)| tr.contains(hx, hy));
                        let bg = if hovered { pal.hover_overlay } else { pal.surface_bg };
                        let brd = if is_active { pal.accent } else { pal.border };
                        fill_rounded(rt, *tr, 8.0, bg);
                        draw_rounded(rt, *tr, 8.0, if is_active { 1.4 } else { 1.0 }, brd);

                        let ico = match tool.id {
                            DevToolId::DualView => IconKind::ResponsiveSplit,
                            DevToolId::MobileSimulator => IconKind::Smartphone,
                            DevToolId::DevTools => IconKind::Code,
                        };
                        let ico_col = if is_active { pal.accent } else { pal.text_main };
                        draw_icon(
                            f,
                            rt,
                            ico,
                            LogicalRect::new(tr.x + 10.0, tr.y + 9.0, 20.0, 20.0),
                            16.0,
                            ico_col,
                        );

                        let status_lbl = if is_active { "Aktif" } else { "Siap" };
                        let st_w = if is_active { 40.0 } else { 36.0 };
                        let st_r = LogicalRect::new(tr.x + tr.w - st_w - 8.0, tr.y + 10.0, st_w, 17.0);
                        let st_bg = if is_active { pal.accent } else { pal.omnibox_bg };
                        let st_fg = if is_active { contrast_fg(pal.accent) } else { pal.text_muted };
                        fill_rounded(rt, st_r, 6.0, st_bg);
                        if !is_active {
                            draw_rounded(rt, st_r, 6.0, 1.0, pal.border);
                        }
                        draw_text(rt, &f.ui_10_bold, status_lbl, st_r, st_fg, TextAlign::Center);

                        draw_text(
                            rt,
                            &f.ui_12_bold,
                            tool.title,
                            LogicalRect::new(tr.x + 10.0, tr.y + 33.0, tr.w - 18.0, 18.0),
                            pal.text_main,
                            TextAlign::Left,
                        );
                        draw_text(
                            rt,
                            &f.ui_11,
                            tool.summary,
                            LogicalRect::new(tr.x + 10.0, tr.y + 50.0, tr.w - 18.0, 15.0),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                    }
                    push_clipped_hit(
                        &mut hits,
                        *tr,
                        DrawerAction::DevToggleTool(tool.id),
                        top_clip.y,
                        top_clip_bottom,
                    );
                }
            }

            let top_max = (top_unscroll - top_clip.h).max(0.0);
            if top_max > 0.5 && top_clip.h > 20.0 && geom.split_y.is_some() {
                let track_h = top_clip.h - 8.0;
                let thumb_h = ((top_clip.h / top_unscroll) * track_h).clamp(24.0, track_h);
                let thumb_y = top_clip.y + 4.0 + (scroll_y.clamp(0.0, top_max) / top_max) * (track_h - thumb_h);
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

            if let (Some(split_y), Some(bot_hdr), Some(bot_tab_r), Some(bot_clip)) =
                (geom.split_y, geom.bot_header, geom.bot_tab_strip, geom.bot_clip)
            {
                top_max_scroll_override = Some(top_max);
                unscroll_h = 0.0;

                draw_line(rt, area.x + 1.0, split_y, area.x + area.w, split_y, 1.0, pal.border);
                fill_rect(rt, bot_hdr, pal.surface_bg);
                draw_text(
                    rt,
                    &f.ui_12_bold,
                    "Konfigurasi Space",
                    LogicalRect::new(bot_hdr.x + 12.0, bot_hdr.y, bot_hdr.w - 24.0, bot_hdr.h),
                    pal.text_muted,
                    TextAlign::Left,
                );
                draw_line(
                    rt,
                    area.x + 1.0,
                    bot_hdr.y + bot_hdr.h,
                    area.x + area.w,
                    bot_hdr.y + bot_hdr.h,
                    1.0,
                    pal.border,
                );

                // Horizontal configuration tabs matching Unduhan subtab style
                let tab_rects = compute_subtab_rects_dyn(
                    bot_tab_r.x,
                    bot_tab_r.w,
                    bot_tab_r.y,
                    bot_tab_r.h,
                    active_config_tools.len(),
                );
                fill_rect(
                    rt,
                    LogicalRect::new(bot_tab_r.x + 1.0, bot_tab_r.y, (bot_tab_r.w - 1.0).max(1.0), bot_tab_r.h),
                    pal.surface_bg,
                );
                let tab_hover = hover.filter(|&(_, hy)| hy >= bot_tab_r.y && hy <= bot_tab_r.y + bot_tab_r.h);
                let selected_tool = if active_config_tools.contains(&data.dev_active_config_tab) {
                    data.dev_active_config_tab
                } else {
                    active_config_tools[0]
                };
                let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                    a: 0.35,
                    ..pal.text_muted
                };
                for (idx, (tid, tr)) in active_config_tools.iter().zip(tab_rects.iter()).enumerate() {
                    let active = *tid == selected_tool;
                    let hovered = tab_hover.is_some_and(|(hx, hy)| tr.contains(hx, hy));
                    if active {
                        fill_rect(rt, *tr, pal.panel_bg);
                        fill_rect(rt, LogicalRect::new(tr.x, bot_tab_r.y, tr.w, 2.5), pal.accent);
                        if idx > 0 {
                            draw_line(rt, tr.x + 0.5, bot_tab_r.y, tr.x + 0.5, bot_tab_r.y + bot_tab_r.h, 1.0, pal.border);
                        }
                        if idx + 1 < tab_rects.len() {
                            draw_line(rt, tr.x + tr.w - 0.5, bot_tab_r.y, tr.x + tr.w - 0.5, bot_tab_r.y + bot_tab_r.h, 1.0, pal.border);
                        }
                    } else {
                        if hovered {
                            fill_rect(rt, LogicalRect::new(tr.x, bot_tab_r.y, tr.w, bot_tab_r.h - 1.0), pal.hover_overlay);
                        }
                        draw_line(rt, tr.x, bot_tab_r.y + bot_tab_r.h - 0.5, tr.x + tr.w, bot_tab_r.y + bot_tab_r.h - 0.5, 1.0, pal.border);
                        if idx + 1 < tab_rects.len() && active_config_tools[idx + 1] != selected_tool {
                            draw_line(rt, tr.x + tr.w - 0.5, bot_tab_r.y + 8.0, tr.x + tr.w - 0.5, bot_tab_r.y + bot_tab_r.h - 8.0, 1.0, sep_col);
                        }
                    }
                    let lbl = match tid {
                        DevToolId::DualView => "Dual-View",
                        DevToolId::MobileSimulator => "Mobile Sim",
                        DevToolId::DevTools => "DevTools",
                    };
                    draw_text(
                        rt,
                        if active { &f.ui_12_bold } else { &f.ui_12 },
                        lbl,
                        *tr,
                        if active { pal.text_main } else { pal.text_muted },
                        TextAlign::Center,
                    );
                    hits.push(DrawerHit {
                        rect: *tr,
                        action: DrawerAction::DevSelectConfigTab(*tid),
                    });
                }

                // Bottom pane clipped scrollable config body
                let bot_clip_bottom = bot_clip.y + bot_clip.h;
                let bot_hover = hover.filter(|&(_, hy)| hy >= bot_clip.y && hy <= bot_clip_bottom);
                unsafe {
                    rt.PushAxisAlignedClip(
                        &bot_clip.to_d2d(),
                        windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    );
                }

                let mut by = bot_clip.y + pad - scroll_bottom_y.max(0.0);
                let mut bot_unscroll = pad * 2.0;

                if selected_tool == DevToolId::DualView {
                    let sep_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                        a: 0.45,
                        ..pal.border
                    };
                    let desk_lbl = format!(
                        "{} - {}%",
                        data.dev_split_config.desktop_preset.label(),
                        data.dev_desktop_zoom_pct
                    );
                    let vp_h = draw_setting_group_card(
                        rt,
                        f,
                        pal,
                        x,
                        by,
                        card_w,
                        "Preset Viewport",
                        None,
                        vec![
                            SettingGroupRow {
                                label: "Desktop",
                                tooltip_key: "dv_desktop",
                                tooltip: "Pilih lebar target viewport Desktop untuk simulasi responsif.".into(),
                                value: desk_lbl,
                                badge_color: None,
                                dropdown: DropdownKind::DualViewDesktopPreset,
                            },
                            SettingGroupRow {
                                label: "Mobile",
                                tooltip_key: "dv_mobile",
                                tooltip: "Pilih lebar perangkat Mobile untuk simulasi responsif.".into(),
                                value: data.dev_split_config.mobile_preset.label().into(),
                                badge_color: None,
                                dropdown: DropdownKind::DualViewMobilePreset,
                            },
                        ],
                        bot_clip.y,
                        bot_clip_bottom,
                        bot_hover,
                        &mut hits,
                        &mut tooltips,
                    );
                    by += vp_h + 10.0;
                    bot_unscroll += vp_h + 10.0;

                    // Card 2: Sinkronisasi & Emulasi
                    let sync_items = [
                        ("Mobile UA", data.dev_split_config.mobile_ua, DrawerAction::DevSplitToggleMobileUa, "Gunakan User-Agent Android mobile pada pane Mobile."),
                        ("Sync Scroll", data.dev_split_config.sync_scroll, DrawerAction::DevSplitToggleSyncScroll, "Gulir halaman bersamaan di pane Desktop dan Mobile."),
                        ("Sync Input", data.dev_split_config.sync_input, DrawerAction::DevSplitToggleSyncInput, "Sinkronkan ketikan input antar pane."),
                        ("Sync Click", data.dev_split_config.sync_click, DrawerAction::DevSplitToggleSyncClick, "Tiru klik antar pane (berisiko double POST pada tombol aksi)."),
                    ];
                    let sync_card_h = 34.0 + sync_items.len() as f32 * 32.0 + 4.0;
                    let sync_card = LogicalRect::new(x, by, card_w, sync_card_h);
                    if sync_card.y + sync_card.h >= bot_clip.y && sync_card.y <= bot_clip_bottom {
                        fill_rounded(rt, sync_card, 8.0, pal.surface_bg);
                        draw_rounded(rt, sync_card, 8.0, 1.0, pal.border);
                        draw_text(
                            rt,
                            &f.ui_12_bold,
                            "Sinkronisasi & Emulasi",
                            LogicalRect::new(sync_card.x + 12.0, sync_card.y + 8.0, card_w - 24.0, 18.0),
                            pal.text_main,
                            TextAlign::Left,
                        );
                        for (idx, (lbl, checked, act, tip)) in sync_items.into_iter().enumerate() {
                            let ry = sync_card.y + 34.0 + idx as f32 * 32.0;
                            if idx > 0 {
                                draw_line(rt, sync_card.x + 12.0, ry, sync_card.x + card_w - 12.0, ry, 1.0, sep_col);
                            }
                            let row_r = LogicalRect::new(sync_card.x + 8.0, ry + 2.0, card_w - 16.0, 28.0);
                            if bot_hover.is_some_and(|(hx, hy)| row_r.contains(hx, hy)) {
                                fill_rounded(rt, row_r, 6.0, pal.hover_overlay);
                            }
                            let lbl_r = LogicalRect::new(sync_card.x + 14.0, ry + 4.0, card_w - 56.0, 24.0);
                            draw_text(rt, &f.ui_11, lbl, lbl_r, pal.text_main, TextAlign::Left);
                            let tip_key = match idx {
                                0 => "dv_ua",
                                1 => "dv_scroll",
                                2 => "dv_input",
                                _ => "dv_click",
                            };
                            push_clipped_tooltip(&mut tooltips, lbl_r, tip_key, tip.into(), bot_clip.y, bot_clip_bottom);

                            let chk_r = LogicalRect::new(sync_card.x + card_w - 30.0, ry + 8.0, 16.0, 16.0);
                            if checked {
                                fill_rounded(rt, chk_r, 4.0, pal.accent);
                                draw_icon(f, rt, IconKind::Check, chk_r, 11.0, contrast_fg(pal.accent));
                            } else {
                                fill_rounded(rt, chk_r, 4.0, pal.omnibox_bg);
                                draw_rounded(rt, chk_r, 4.0, 1.0, pal.border);
                            }
                            push_clipped_hit(&mut hits, row_r, act, bot_clip.y, bot_clip_bottom);
                        }
                    }
                    by += sync_card_h + 10.0;
                    bot_unscroll += sync_card_h + 10.0;

                    // Actions Row: Buka DevTools + Matikan
                    let act_h = 32.0_f32;
                    let half_w = ((card_w - 8.0) * 0.5).max(80.0);
                    let dt_r = LogicalRect::new(x, by, half_w, act_h);
                    let off_r = LogicalRect::new(x + half_w + 8.0, by, card_w - half_w - 8.0, act_h);
                    if by + act_h >= bot_clip.y && by <= bot_clip_bottom {
                        if data.dev_can_devtools {
                            draw_btn(rt, f, pal, dt_r, "Buka DevTools", false, false, bot_hover);
                            push_clipped_hit(&mut hits, dt_r, DrawerAction::DevOpenDevTools, bot_clip.y, bot_clip_bottom);
                        } else {
                            draw_disabled_btn(rt, f, pal, dt_r, "Buka DevTools");
                        }
                        draw_btn(rt, f, pal, off_r, "Matikan", false, true, bot_hover);
                        push_clipped_hit(
                            &mut hits,
                            off_r,
                            DrawerAction::DevToggleTool(DevToolId::DualView),
                            bot_clip.y,
                            bot_clip_bottom,
                        );
                    }
                    bot_unscroll += act_h;
                }

                bottom_max_scroll = (bot_unscroll - bot_clip.h).max(0.0);
                if bottom_max_scroll > 0.5 && bot_clip.h > 20.0 {
                    let track_h = bot_clip.h - 8.0;
                    let thumb_h = ((bot_clip.h / bot_unscroll) * track_h).clamp(24.0, track_h);
                    let thumb_y = bot_clip.y + 4.0 + (scroll_bottom_y.clamp(0.0, bottom_max_scroll) / bottom_max_scroll) * (track_h - thumb_h);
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
            } else {
                unscroll_h = top_unscroll;
            }
        }
        DrawerTab::AiAssistant => {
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
            DrawerAction::Close,
            44.0,
            400.0,
        );
        assert!(hits.is_empty());

        push_clipped_hit(
            &mut hits,
            LogicalRect::new(10.0, 36.0, 50.0, 24.0),
            DrawerAction::Close,
            44.0,
            400.0,
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].rect.y, 44.0);
        assert_eq!(hits[0].rect.h, 16.0);
    }

    #[test]
    fn push_clipped_tooltip_clips_and_compact_folder_formats_cleanly() {
        let mut tips = Vec::new();
        super::push_clipped_tooltip(
            &mut tips,
            LogicalRect::new(12.0, 20.0, 140.0, 24.0),
            "out",
            "hidden".into(),
            50.0,
            400.0,
        );
        assert!(tips.is_empty());

        super::push_clipped_tooltip(
            &mut tips,
            LogicalRect::new(12.0, 40.0, 140.0, 24.0),
            "set_theme",
            "Tema".into(),
            50.0,
            400.0,
        );
        assert_eq!(tips.len(), 1);
        assert_eq!(tips[0].rect.y, 50.0);
        assert_eq!(tips[0].rect.h, 14.0);

        assert_eq!(super::compact_folder_label("C:\\Users\\QA\\Downloads"), "Downloads");
        assert_eq!(super::compact_folder_label("  "), "Bawaan OS");
    }

    #[test]
    fn computes_toolbox_full_and_split_vertical_geometry_within_bounds() {
        let full = super::compute_toolbox_split_geometry(0.0, 390.0, 94.0, 720.0, false);
        assert_eq!(full.split_y, None);
        assert!(full.bot_clip.is_none());
        assert_eq!(full.top_clip.y, 94.0);
        assert_eq!(full.top_clip.h, 626.0);

        let split = super::compute_toolbox_split_geometry(0.0, 390.0, 94.0, 720.0, true);
        let sy = split.split_y.expect("split divider expected");
        let hdr = split.bot_header.expect("bottom header expected");
        let tabs = split.bot_tab_strip.expect("bottom tab strip expected");
        let bot = split.bot_clip.expect("bottom content expected");
        assert!((split.top_clip.y + split.top_clip.h - sy).abs() < 0.01);
        assert!(sy < hdr.y && hdr.y + hdr.h <= tabs.y + 0.01);
        assert!((tabs.y + tabs.h - bot.y).abs() < 0.01);
        assert!((bot.y + bot.h - 720.0).abs() < 0.01);

        let tiles = super::compute_toolbox_grid_rects(12.0, 362.0, 106.0, 2);
        assert_eq!(tiles.len(), 2);
        assert!(tiles[0].x + tiles[0].w <= tiles[1].x);
        assert!(tiles[1].x + tiles[1].w <= 390.0);

        let dyn_tabs = super::compute_subtab_rects_dyn(tabs.x, tabs.w, tabs.y, tabs.h, 3);
        assert_eq!(dyn_tabs.len(), 3);
        assert!((dyn_tabs[0].x + dyn_tabs[0].w - dyn_tabs[1].x).abs() < 0.01);
        assert!((dyn_tabs[1].x + dyn_tabs[1].w - dyn_tabs[2].x).abs() < 0.01);
        assert!((dyn_tabs[2].x + dyn_tabs[2].w - 390.0).abs() < 0.01);

        assert_eq!(clamp_drawer_scroll(120.0, 240.0, 180.0), 60.0);
    }

    #[test]
    fn filters_profiles_by_name_url_and_network_metadata() {
        use roletab_core::profile::{DnsMode, ProfileSummary, ProxyMode};

        let profiles = vec![
            ProfileSummary {
                id: "p1".into(),
                key: "p1".into(),
                name: "Admin Finance".into(),
                color: "#b91c1c".into(),
                path: "C:\\Profiles\\p1".into(),
                is_default: true,
                default_url: Some("https://erp.company.local".into()),
                size_bytes: 1024,
                open_tab_count: 2,
                dns_mode: DnsMode::Cloudflare,
                dns_template: None,
                proxy_mode: ProxyMode::Socks5,
                proxy_address: Some("127.0.0.1:1080".into()),
                last_used_at: 10,
            },
            ProfileSummary {
                id: "p2".into(),
                key: "p2".into(),
                name: "Guest QA".into(),
                color: "#2563eb".into(),
                path: "C:\\Profiles\\p2".into(),
                is_default: false,
                default_url: None,
                size_bytes: 512,
                open_tab_count: 0,
                dns_mode: DnsMode::System,
                dns_template: None,
                proxy_mode: ProxyMode::Direct,
                proxy_address: None,
                last_used_at: 5,
            },
        ];

        assert_eq!(super::filter_profiles(&profiles, "").len(), 2);
        assert_eq!(super::filter_profiles(&profiles, "finance").len(), 1);
        assert_eq!(super::filter_profiles(&profiles, "erp.company").len(), 1);
        assert_eq!(super::filter_profiles(&profiles, "socks5").len(), 1);
        assert_eq!(super::filter_profiles(&profiles, "cloudflare").len(), 1);
        assert_eq!(super::filter_profiles(&profiles, "guest").len(), 1);
        assert_eq!(super::filter_profiles(&profiles, "zzz").len(), 0);
    }

    #[test]
    fn computes_default_browser_card_buttons_within_390px_drawer_without_overflow() {
        use super::DefaultBrowserStatus;
        let drawer_w = 390.0_f32;
        let x = 14.0_f32;
        let card_w = drawer_w - 28.0;

        let (pri_unreg, lbl_unreg, sec_unreg) = super::compute_default_browser_action_layout(
            x,
            200.0,
            card_w,
            DefaultBrowserStatus::NotRegistered,
        );
        assert_eq!(lbl_unreg, "Jadikan Default");
        assert!(lbl_unreg.split_whitespace().count() <= 3);
        assert!(sec_unreg.is_none());
        assert!((pri_unreg.w - card_w).abs() < 0.01);

        for status in [
            DefaultBrowserStatus::RegisteredNotDefault,
            DefaultBrowserStatus::Default,
        ] {
            let (pri, lbl, sec) =
                super::compute_default_browser_action_layout(x, 200.0, card_w, status);
            let (unreg_r, unreg_lbl) = sec.expect("unregister button should render when registered");
            assert!(lbl.split_whitespace().count() <= 3);
            assert!(unreg_lbl.split_whitespace().count() <= 3);
            assert!(pri.x >= x);
            assert!(pri.x + pri.w <= unreg_r.x - 7.9);
            assert!(unreg_r.x + unreg_r.w <= x + card_w + 0.01);
        }

        let (title_w, clr_opt) = super::compute_profiles_header_layout(0.0, drawer_w, 94.0, true, 96.0);
        let clr_r = clr_opt.expect("Clear All Cache anchor rect expected");
        assert!("Clear All Cache".split_whitespace().count() <= 3);
        assert!(title_w >= 120.0);
        assert!(14.0 + title_w <= clr_r.x);
        assert!(clr_r.x + clr_r.w <= drawer_w - 48.0 + 0.01);

        let (bm_title_w, exp_opt) =
            super::compute_bookmarks_header_layout(0.0, drawer_w, 94.0, true, 54.0);
        let exp_r = exp_opt.expect("Ekspor anchor rect expected");
        assert!("Ekspor".split_whitespace().count() <= 3);
        assert!("Tambah Bookmark".split_whitespace().count() <= 3);
        assert!("Impor HTML".split_whitespace().count() <= 3);
        assert!(bm_title_w >= 160.0);
        assert!(14.0 + bm_title_w <= exp_r.x);
        assert!(exp_r.x + exp_r.w <= drawer_w - 48.0 + 0.01);

        let dl_act = super::compute_download_item_action_rects(x + 8.0, 200.0, card_w - 16.0, 240.0, 58.0, 72.0);
        assert!(dl_act.open_link.x + dl_act.open_link.w < dl_act.folder_link.x);
        assert!(dl_act.folder_link.x + dl_act.folder_link.w <= (x + 8.0) + (card_w - 16.0));
        assert!(dl_act.more_btn.x + dl_act.more_btn.w <= (x + 8.0) + (card_w - 16.0) + 0.01);
        assert!(dl_act.more_btn.y < dl_act.open_link.y);

        let (chk_r, ins_opt) = super::compute_info_update_link_rects(x, 200.0, 84.3, 81.2, true);
        let ins_r = ins_opt.expect("Pasang Update link rect expected when update available");
        assert!((ins_r.x - (chk_r.x + chk_r.w + 16.0)).abs() < 0.01);
        assert!(ins_r.x + ins_r.w <= x + card_w);
    }
}
