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
pub(crate) enum DrawerTab {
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
pub(crate) enum BookmarkScopeFilter {
    #[default]
    ActiveProfile,
    All,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum DownloadFilter {
    #[default]
    All,
    Active,
    Completed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum MonitorSubTab {
    #[default]
    Info,
    Settings,
    Dns,
    Passwords,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum AiSubTab {
    #[default]
    Chat,
    Image,
}

/// One message in the AI sidebar chat transcript. `user == false`
/// entries are the (streaming) assistant reply, updated in place.
#[derive(Clone, Debug)]
pub(crate) struct AiChatEntry {
    pub user: bool,
    pub text: String,
}

/// One AI image generation result shown in the sidebar. `file_path`
/// points at the decoded image saved under the downloads folder.
#[derive(Clone, Debug)]
pub(crate) struct AiImageEntry {
    pub prompt: String,
    pub status: String,
    pub file_path: Option<String>,
}

/// Height (dip) of the AI prompt box in the sidebar header. The
/// native EDIT child is inset by 7 dip top/bottom, leaving room
/// for about five lines of prompt text.
pub(crate) const AI_PROMPT_BOX_H: f32 = 84.0;

/// Decoded AI result thumbnails keyed by saved file path. `None`
/// caches a decode failure so paint does not retry the file I/O
/// on every frame.
pub(crate) type AiImageBitmapCache = HashMap<String, Option<ID2D1Bitmap>>;
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DropdownKind {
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
pub(crate) enum DrawerAction {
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
pub(crate) struct DrawerTooltip {
    pub rect: LogicalRect,
    pub key: &'static str,
    pub text: String,
}

#[derive(Clone)]
pub(crate) struct DrawerHit {
    pub rect: LogicalRect,
    pub action: DrawerAction,
}

#[derive(Clone)]
pub(crate) struct DrawerSnapshot {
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

#[derive(Clone)]
pub(crate) struct DrawerPaintOutput {
    pub hits: Vec<DrawerHit>,
    pub tooltips: Vec<DrawerTooltip>,
    pub max_scroll: f32,
    pub bottom_max_scroll: f32,
    pub split_y: Option<f32>,
}

#[derive(Clone)]
pub(crate) struct ToolboxSplitGeometry {
    pub top_clip: LogicalRect,
    pub split_y: Option<f32>,
    pub bot_header: Option<LogicalRect>,
    pub bot_tab_strip: Option<LogicalRect>,
    pub bot_clip: Option<LogicalRect>,
}

mod filter;
mod layout;
mod paint;
mod widgets;
mod widgets2;

#[cfg(test)]
mod tests;

pub(crate) use layout::{
    clamp_drawer_scroll, compute_bookmarks_header_layout,
    compute_default_browser_action_layout, compute_info_update_link_rects,
    compute_monitor_tab_rects, compute_profiles_header_layout, compute_subtab_rects,
    compute_subtab_rects_dyn, compute_toolbox_grid_rects, compute_toolbox_split_geometry,
};
pub(crate) use paint::paint_drawer;
pub(crate) use widgets2::has_pinned_subbar;

#[cfg(test)]
use filter::{
    filter_downloads, filter_profiles, filter_unified_downloads, push_clipped_hit,
    push_clipped_tooltip,
};
#[cfg(test)]
use widgets::compute_download_item_action_rects;
#[cfg(test)]
use widgets2::compact_folder_label;
