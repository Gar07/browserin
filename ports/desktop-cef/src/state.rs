use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use roletab_core::adblock::{
    add_whitelist, extract_http_host, remove_whitelist, toggle_site_whitelist, AdblockLevel,
    AdblockManager, AdblockTabStats,
};
use roletab_core::bookmarks::{
    normalize_bookmark_url, resolve_bookmark_open_profile, BookmarkEntry, BookmarkManager,
    DEFAULT_BOOKMARK_FOLDER,
};
use roletab_core::downloads::{
    compute_eta_secs, format_bytes_human, format_eta_human, format_speed_human,
    resolve_download_target_dir, DownloadManager,
};
use roletab_core::history::{group_history_entries, ClearRange, HistoryManager};
use roletab_core::media_viewer::{
    classify_local_media_url, extract_local_media_display_title, is_browser_viewable_file,
    LocalMediaKind,
};
use roletab_core::mobile_sim::{
    parse_custom_coords_inputs, parse_custom_device_inputs, profile_for_preset, ColorSchemeMode,
    DevicePresetId, GeoPresetId, GeoRandomRadius, MobileSimConfig, UaPlatformMode, ZoomMode,
    MOBILE_DEVICE_CATALOG,
};
use roletab_core::navigation_timing::NavigationTiming;
use roletab_core::network_simulation::{NetworkPreset, NetworkScope};
use roletab_core::omnibox::{
    build_suggestions_with_bookmarks, normalize_address_input_with_provider, SearchProvider,
    Suggestion,
};
use roletab_core::passwords::{
    normalize_manual_password_origin, normalize_password_origin, PasswordVaultManager,
};
use roletab_core::profile::{
    build_profile_proxy_url, clear_profile_cache_dirs, create_profile_record, default_color_for_name,
    delete_dir_with_retry, dir_size_bytes, resolve_profile_dns_template, save_profiles_store,
    set_default_profile_record, update_profile_dns_record, update_profile_record, DnsMode,
    ProfileRecord, ProxyMode, EPHEMERAL_BADGE_COLOR, PROFILE_COLOR_PRESETS,
};
use roletab_core::profile_transfer::{export_profile_dir_to_zip, import_profile_zip_to_dir};
use roletab_core::responsive::{DesktopTargetPreset, MobilePreset, ResponsiveSplitConfig};
use roletab_core::security::{BrowserLockManager, BrowserLockStatus};
use roletab_core::session::{load_session, save_session, SessionTab, SessionWindow};
use roletab_core::state::{
    compute_idle_sleep_candidates, compute_next_zoom, feature_allowed_in_mode, filter_dev_tools,
    normalize_cache_limit_mb, save_preferences, AppMode, AppPreferences, DevFeature,
    DevToolDescriptor, DevToolId, DownloadEngineKind, DownloadStatus, ExternalLinkTarget, Language,
    TabCrashKind, TabEntry, ThemeMode, UiDensity,
};
use roletab_core::torrent::{
    is_magnet_uri, normalize_torrent_socks5_proxy, parse_magnet_info, resolve_torrent_open_path,
    TorrentManager, TorrentState,
};
#[cfg(any(windows, test))]
use roletab_core::updater::compute_download_percent;
use roletab_core::updater::UpdateCheckResult;
use roletab_core::workspace::{
    create_workspace_preset, delete_workspace_preset, load_workspaces, WorkspacePreset,
    WorkspaceTabSpec,
};
use serde::{Deserialize, Serialize};

use crate::config::cef_profile_dir_under;
use crate::platform;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BookmarkScopeFilter {
    All,
    ActiveProfile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RightDrawerTab {
    History,
    Downloads,
    Workspaces,
    Profiles,
    Monitor,
    Toolbox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MonitorSubTab {
    Info,
    Settings,
    Dns,
    Passwords,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadFilter {
    All,
    Active,
    Completed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellTab {
    pub id: u64,
    pub profile_id: String,
    pub profile_name: String,
    pub profile_color: String,
    pub is_ephemeral: bool,
    pub hide_role_badge: bool,
    pub local_media_kind: Option<String>,
    pub url: String,
    pub title: String,
    pub favicon_url: Option<String>,
    pub loading: bool,
    pub can_back: bool,
    pub can_fwd: bool,
    pub is_sleeping: bool,
    pub is_pinned: bool,
    pub is_playing_audio: bool,
    pub is_muted: bool,
    pub zoom_percent: i32,
    pub has_cert_warning: bool,
    pub crash_kind: Option<TabCrashKind>,
    pub blocked_ads: u64,
    pub dual_view_active: bool,
    pub split_config: ResponsiveSplitConfig,
    pub desktop_zoom_pct: i32,
    pub mobile_sim: MobileSimConfig,
    pub diagnostics_open: bool,
    pub net_preset_key: &'static str,
    pub net_scope_key: &'static str,
    pub net_pending: bool,
    pub net_failed: bool,
    pub diag_timing_text: Option<String>,
    pub diag_timing_pending: bool,
    #[serde(skip)]
    pub net_preset: NetworkPreset,
    #[serde(skip)]
    pub net_scope: NetworkScope,
    #[serde(skip)]
    pub diag_timing: Option<NavigationTiming>,
    #[serde(skip)]
    pub last_active_ms: u64,
}

impl ShellTab {
    pub fn leave_dual_view(&mut self) {
        self.split_config.sync_click = false;
        if self.net_scope == NetworkScope::Mobile {
            self.net_preset = NetworkPreset::Normal;
            self.net_preset_key = "normal";
            self.diag_timing = None;
            self.diag_timing_text = None;
        }
        self.net_scope = NetworkScope::Desktop;
        self.net_scope_key = "desktop";
    }

    pub fn close_diagnostics(&mut self) {
        self.diagnostics_open = false;
        self.net_preset = NetworkPreset::Normal;
        self.net_preset_key = "normal";
        self.net_scope = NetworkScope::Desktop;
        self.net_scope_key = "desktop";
        self.diag_timing = None;
        self.diag_timing_text = None;
        self.diag_timing_pending = false;
    }
}

pub fn net_preset_from_key(k: &str) -> NetworkPreset {
    match k {
        "4g" => NetworkPreset::Fast4g,
        "3g" => NetworkPreset::Slow3g,
        "offline" => NetworkPreset::Offline,
        "strict" => NetworkPreset::StrictOffline,
        _ => NetworkPreset::Normal,
    }
}

pub fn net_preset_to_key(p: NetworkPreset) -> &'static str {
    match p {
        NetworkPreset::Normal => "normal",
        NetworkPreset::Fast4g => "4g",
        NetworkPreset::Slow3g => "3g",
        NetworkPreset::Offline => "offline",
        NetworkPreset::StrictOffline => "strict",
    }
}

pub fn net_scope_from_key(k: &str) -> NetworkScope {
    match k {
        "mobile" => NetworkScope::Mobile,
        "both" => NetworkScope::Both,
        _ => NetworkScope::Desktop,
    }
}

pub fn net_scope_to_key(s: NetworkScope) -> &'static str {
    match s {
        NetworkScope::Desktop => "desktop",
        NetworkScope::Mobile => "mobile",
        NetworkScope::Both => "both",
    }
}

#[derive(Debug, Clone)]
pub struct ClosedTabSpec {
    pub profile_id: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileViewRow {
    pub id: String,
    pub name: String,
    pub color: String,
    pub is_default: bool,
    pub default_url: Option<String>,
    pub proxy_mode: ProxyMode,
    pub proxy_address: Option<String>,
    pub dns_mode: DnsMode,
    pub dns_template: Option<String>,
    pub size_bytes: u64,
    pub open_tabs: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryViewRow {
    pub id: String,
    pub url: String,
    pub title: String,
    pub group_label: String,
    pub time_label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadViewRow {
    pub kind: &'static str,
    pub id: String,
    pub file_name: String,
    pub path: String,
    pub url: String,
    pub profile_id: String,
    pub profile_name: String,
    pub profile_color: String,
    pub status: &'static str,
    pub progress_ratio: Option<f32>,
    pub status_line: String,
    pub can_pause: bool,
    pub can_resume: bool,
    pub can_cancel: bool,
    pub can_open: bool,
    pub can_media_tab: bool,
    pub can_reveal: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceViewRow {
    pub id: String,
    pub name: String,
    pub tab_count: usize,
    pub tabs_summary: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasswordViewRow {
    pub id: String,
    pub origin: String,
    pub username: String,
    pub password: String,
    pub revealed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingPasswordPromptView {
    pub profile_id: String,
    pub profile_name: String,
    pub origin: String,
    pub username: String,
}

#[derive(Debug, Clone)]
pub struct PendingPasswordSave {
    pub profile_id: String,
    pub profile_name: String,
    pub origin: String,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PendingConfirmAction {
    #[serde(skip_deserializing)]
    EnableSyncClick { tab_id: u64 },
    DeleteProfile { id: String },
    DeleteDownload {
        id: String,
        is_torrent: bool,
        delete_from_disk: bool,
    },
    ClearHistory,
    ClearFinishedDownloads,
    ClearAllProfileCache,
    ClearProfilePasswords { profile_id: String },
    DeleteWorkspace { id: String },
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum ModalView {
    Confirm {
        title: String,
        message: String,
        confirm_label: String,
        is_warning: bool,
        pending: PendingConfirmAction,
    },
    ProfileForm {
        id: Option<String>,
        name: String,
        color: String,
        default_url: String,
        error: Option<String>,
    },
    BookmarkForm {
        id: Option<String>,
        title: String,
        url: String,
        folder: String,
        target_profile_id: Option<String>,
        profile_only: bool,
        error: Option<String>,
    },
    ProxyForm {
        profile_id: String,
        profile_name: String,
        mode: ProxyMode,
        address: String,
        error: Option<String>,
    },
    DnsForm {
        profile_id: String,
        profile_name: String,
        mode: DnsMode,
        template: String,
        error: Option<String>,
    },
    MagnetForm {
        uri: String,
        error: Option<String>,
    },
    TorrentProxyForm {
        address: String,
        error: Option<String>,
    },
    PasswordForm {
        profile_id: String,
        entry_id: Option<String>,
        origin: String,
        username: String,
        password: String,
        error: Option<String>,
    },
    LockSetup {
        error: Option<String>,
    },
    LockChange {
        error: Option<String>,
    },
    LockDisable {
        error: Option<String>,
    },
    WhitelistAdd {
        domain: String,
        error: Option<String>,
    },
    MobileDeviceCustom {
        width: String,
        height: String,
        dpr: String,
        error: Option<String>,
    },
    MobileGeoCustom {
        lat: String,
        lon: String,
        accuracy: String,
        error: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatusView {
    pub current_version: &'static str,
    pub engine_version: String,
    pub available: bool,
    pub latest_version: Option<String>,
    pub status_text: String,
    pub progress_percent: Option<u8>,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub release_url: Option<String>,
    pub checking: bool,
    pub downloading: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreferencesView {
    pub app_mode: AppMode,
    pub language: Language,
    pub search_provider: SearchProvider,
    pub restore_session: bool,
    pub theme: ThemeMode,
    pub ui_density: UiDensity,
    pub sleep_idle_minutes: u32,
    pub save_history: bool,
    pub history_retention_days: u32,
    pub save_passwords: bool,
    pub cache_limit_mb: u32,
    pub adblock_enabled: bool,
    pub adblock_level: AdblockLevel,
    pub adblock_cosmetic: bool,
    pub adblock_whitelist: Vec<String>,
    pub downloads_dir_display: String,
    pub custom_downloads_dir: Option<String>,
    pub group_downloads_by_profile: bool,
    pub segmented_downloads_enabled: bool,
    pub download_threads: u8,
    pub open_downloaded_media_in_tab: bool,
    pub torrent_enabled: bool,
    pub torrent_auto_stop_seed: bool,
    pub torrent_enable_dht: bool,
    pub torrent_max_download_kbps: u32,
    pub torrent_max_upload_kbps: u32,
    pub torrent_socks5_proxy: Option<String>,
    pub sound_muted: bool,
    pub sound_volume: u8,
    pub auto_lock_minutes: u32,
    pub external_link_target: ExternalLinkTarget,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellSnapshot {
    pub tabs: Vec<ShellTab>,
    pub active_tab_id: Option<u64>,
    pub profiles: Vec<ProfileViewRow>,
    pub color_presets: Vec<&'static str>,
    pub left_drawer_open: bool,
    pub right_drawer: Option<RightDrawerTab>,
    pub monitor_sub_tab: MonitorSubTab,
    pub bookmarks: Vec<BookmarkEntry>,
    pub bookmark_folders: Vec<String>,
    pub bookmark_query: String,
    pub bookmark_filter: BookmarkScopeFilter,
    pub bookmark_notice: Option<String>,
    pub is_current_bookmarked: bool,
    pub history: Vec<HistoryViewRow>,
    pub history_query: String,
    pub profile_query: String,
    pub profile_error: Option<String>,
    pub profile_notice: Option<String>,
    pub downloads: Vec<DownloadViewRow>,
    pub download_filter: DownloadFilter,
    pub download_query: String,
    pub active_downloads_count: usize,
    pub torrent_runtime_active: bool,
    pub workspaces: Vec<WorkspaceViewRow>,
    pub workspace_notice: Option<String>,
    pub selected_network_profile_id: String,
    pub passwords: Vec<PasswordViewRow>,
    pub password_never_count: usize,
    pub password_vault_unavailable: bool,
    pub password_notice: Option<String>,
    pub pending_password_prompt: Option<PendingPasswordPromptView>,
    pub active_site_whitelisted: bool,
    pub active_tab_ad_stats: AdblockTabStats,
    pub suggestions: Vec<Suggestion>,
    pub omnibox_open: bool,
    pub prefs: PreferencesView,
    pub lock_status: BrowserLockStatus,
    pub lock_error: Option<String>,
    pub update: UpdateStatusView,
    pub modal: Option<ModalView>,
    pub dev_tools: Vec<DevToolDescriptor>,
    pub dev_query: String,
    pub dev_active_config_tab: DevToolId,
    pub mobile_devices: Vec<MobileDeviceRow>,
    pub effective_theme: &'static str,
    pub topbar_height_dip: i32,
    pub is_maximized: bool,
    pub is_macos: bool,
    pub version: &'static str,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DragRegionInput {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub draggable: bool,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ShellCommand {
    SystemThemeChanged {
        dark: bool,
    },
    WindowMinimize,
    WindowToggleMaximize,
    WindowClose,
    DragTitlebarDoubleClick,
    SetDraggableRegions {
        regions: Vec<DragRegionInput>,
    },
    SetOmniboxBounds {
        x: i32,
        y: i32,
        width: i32,
    },
    NewTab {
        profile_id: Option<String>,
        #[serde(default)]
        is_ephemeral: bool,
        url: Option<String>,
    },
    SelectTab {
        id: u64,
    },
    CloseTab {
        id: u64,
    },
    CloseOtherTabs {
        id: u64,
    },
    OpenTabContextMenu {
        id: u64,
        x: i32,
        y: i32,
    },
    DuplicateTab {
        id: u64,
    },
    TogglePinTab {
        id: u64,
    },
    ToggleTabMute {
        id: u64,
    },
    SleepTab {
        id: u64,
    },
    ReloadTab {
        id: u64,
    },
    MoveTab {
        from_idx: usize,
        to_idx: usize,
    },
    ReopenClosedTab,
    Navigate {
        text: String,
    },
    Back,
    Forward,
    Reload,
    Stop,
    Home,
    ZoomStep {
        delta: i8,
    },
    ZoomReset,
    OmniboxFocus,
    OmniboxInput {
        text: String,
    },
    OmniboxDismiss,
    ToggleLeftDrawer,
    ToggleRightDrawer {
        tab: RightDrawerTab,
    },
    SetMonitorSubTab {
        sub: MonitorSubTab,
    },
    CloseDrawers,
    DismissModal,
    ConfirmModalSubmit,
    OpenConfirmModal {
        title: String,
        message: String,
        confirm_label: String,
        is_warning: bool,
        pending: PendingConfirmAction,
    },
    OpenProfileModal {
        id: Option<String>,
    },
    OpenProfileContextMenu {
        id: String,
        x: i32,
        y: i32,
    },
    SubmitProfileModal {
        id: Option<String>,
        name: String,
        color: String,
        default_url: String,
    },
    SetDefaultProfile {
        id: String,
    },
    ClearProfileCache {
        id: String,
    },
    PickExportProfileZip {
        id: String,
    },
    PickImportProfileZip,
    DeleteProfile {
        id: String,
    },
    ToggleBookmarkCurrent,
    OpenBookmarkModal {
        id: Option<String>,
    },
    SubmitBookmarkModal {
        id: Option<String>,
        title: String,
        url: String,
        folder: String,
        target_profile_id: Option<String>,
        #[serde(default)]
        profile_only: bool,
    },
    BookmarkSetFilter {
        filter: BookmarkScopeFilter,
    },
    BookmarkSearch {
        query: String,
    },
    BookmarkOpen {
        url: String,
        target_profile_id: Option<String>,
    },
    BookmarkDelete {
        id: String,
    },
    PickImportBookmarksHtml,
    PickExportBookmarksHtml,
    HistorySearch {
        query: String,
    },
    HistoryOpen {
        url: String,
    },
    HistoryDelete {
        url: String,
    },
    HistoryClear,
    ProfileSearch {
        query: String,
    },
    DownloadSetFilter {
        filter: DownloadFilter,
    },
    DownloadSearch {
        query: String,
    },
    DownloadPause {
        id: String,
        is_torrent: bool,
    },
    DownloadResume {
        id: String,
        is_torrent: bool,
    },
    DownloadCancel {
        id: String,
    },
    DownloadRemove {
        id: String,
        is_torrent: bool,
        delete_from_disk: bool,
    },
    DownloadOpen {
        path: String,
        force_os: bool,
    },
    DownloadOpenTorrentMedia {
        id: String,
    },
    DownloadReveal {
        path: String,
    },
    DownloadOpenFolder,
    OpenMagnetModal,
    SubmitMagnetModal {
        uri: String,
    },
    PickTorrentFile,
    DownloadClearFinished,
    WorkspaceSave {
        name: String,
    },
    WorkspaceLaunch {
        id: String,
    },
    WorkspaceDelete {
        id: String,
    },
    SelectNetworkProfile {
        id: String,
    },
    OpenProxyModal {
        profile_id: String,
    },
    SubmitProxyModal {
        profile_id: String,
        mode: ProxyMode,
        address: String,
    },
    OpenDnsModal {
        profile_id: String,
    },
    SubmitDnsModal {
        profile_id: String,
        mode: DnsMode,
        template: String,
    },
    OpenTorrentProxyModal,
    SubmitTorrentProxyModal {
        address: String,
    },
    AdblockToggleGlobal,
    AdblockToggleWhitelistCurrent,
    AdblockSetLevel {
        level: AdblockLevel,
    },
    AdblockToggleCosmetic,
    OpenWhitelistModal,
    SubmitWhitelistModal {
        domain: String,
    },
    AdblockRemoveWhitelist {
        domain: String,
    },
    SetPref {
        key: String,
        value: serde_json::Value,
    },
    PickDownloadsDir,
    ResetDownloadsDir,
    ToggleUniversalMute,
    OpenPasswordModal {
        profile_id: String,
        entry_id: Option<String>,
    },
    SubmitPasswordModal {
        profile_id: String,
        entry_id: Option<String>,
        origin: String,
        username: String,
        password: String,
    },
    PasswordToggleReveal {
        id: String,
    },
    PasswordDelete {
        profile_id: String,
        entry_id: String,
    },
    PasswordClearNever {
        profile_id: String,
    },
    PasswordPromptAccept,
    PasswordPromptNever,
    PasswordPromptDismiss,
    OpenLockModal {
        kind: String,
    },
    SubmitLockSetup {
        password: String,
        confirm: String,
    },
    SubmitLockChange {
        current: String,
        password: String,
        confirm: String,
    },
    SubmitLockDisable {
        current: String,
    },
    LockNow,
    UnlockAttempt {
        password: String,
    },
    CheckUpdate,
    InstallUpdate,
    OpenProfilePicker {
        #[serde(default)]
        x: Option<i32>,
        #[serde(default)]
        y: Option<i32>,
    },
    SwitchTabRole {
        profile_id: Option<String>,
        #[serde(default)]
        is_ephemeral: bool,
    },
    DevToggleTool {
        tool: DevToolId,
    },
    DevSelectConfigTab {
        tool: DevToolId,
        #[serde(default)]
        open_drawer: bool,
    },
    DevSearch {
        query: String,
    },
    DevOpenDevTools {
        #[serde(default)]
        target: Option<String>,
    },
    DualSetDesktopPreset {
        preset: DesktopTargetPreset,
    },
    DualSetMobilePreset {
        preset: MobilePreset,
    },
    DualToggleFlag {
        flag: String,
    },
    MobileSetPreset {
        preset: DevicePresetId,
    },
    MobileRotate,
    MobileToggleKeyboard,
    MobileSetColorScheme {
        scheme: ColorSchemeMode,
    },
    MobileSetZoom {
        zoom: ZoomMode,
    },
    MobileSetUaPlatform {
        mode: UaPlatformMode,
    },
    MobileSetGeoPreset {
        preset: GeoPresetId,
    },
    MobileRandomizeGeo {
        radius: GeoRandomRadius,
    },
    MobileResetGeo,
    MobileOpenCustomDeviceModal,
    MobileSubmitCustomDevice {
        width: String,
        height: String,
        dpr: String,
    },
    MobileOpenCustomGeoModal,
    MobileSubmitCustomGeo {
        lat: String,
        lon: String,
        accuracy: Option<String>,
    },
    MobileReload,
    DiagSetNetwork {
        preset: String,
    },
    DiagSetScope {
        scope: String,
    },
    DiagMeasureTiming,
    DiagClose,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileDeviceRow {
    pub id: DevicePresetId,
    pub label: &'static str,
    pub width: u32,
    pub height: u32,
    pub dpr: f32,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn now_secs() -> u64 {
    now_ms() / 1000
}

pub fn is_allowed_site_url(raw: &str) -> bool {
    if raw == "about:blank" {
        return true;
    }
    if raw.len() > 16_384 {
        return false;
    }
    let Ok(parsed) = url::Url::parse(raw) else {
        return false;
    };
    match parsed.scheme() {
        "http" | "https" => parsed.has_host(),
        "file" => classify_local_media_url(raw).is_some(),
        _ => false,
    }
}

fn load_and_prune_profiles(profiles_path: &Path) -> Result<Vec<ProfileRecord>, String> {
    let data_root = profiles_path.parent().ok_or("Lokasi profil tidak valid.")?;
    let raw = std::fs::read(profiles_path).map_err(|e| format!("Gagal membaca profiles.json: {e}"))?;
    let loaded: Vec<ProfileRecord> = serde_json::from_slice(&raw)
        .map_err(|e| format!("Format profiles.json tidak valid: {e}"))?;
    let before = loaded.len();
    let cleaned: Vec<ProfileRecord> = loaded
        .into_iter()
        .filter(|p| !is_chromium_internal_dir_id(&p.id))
        .collect();
    let mut ids = HashSet::new();
    for profile in &cleaned {
        cef_profile_dir_under(data_root, &profile.id)?;
        if !ids.insert(&profile.id) {
            return Err("ID profil ganda di profiles.json.".to_owned());
        }
    }
    if cleaned.len() != before {
        save_profiles_store(profiles_path, &cleaned)?;
    }
    Ok(cleaned)
}

pub fn is_chromium_internal_dir_id(id: &str) -> bool {
    matches!(
        id,
        "default"
            | "actorsafetylists"
            | "amountextractionheuristicregexes"
            | "browsermetrics"
            | "captchaproviders"
            | "certificaterevocation"
            | "component_crx_cache"
            | "crowd_deny"
            | "dictionaries"
            | "extensions_crx_cache"
            | "filetypepolicies"
            | "gpupersistentcache"
            | "grshadercache"
            | "hyphen_data"
            | "hyphen-data"
            | "meipreload"
            | "ondeviceheadsuggestmodel"
            | "optguidepredictionmodels"
            | "optimizationguidemodelsmanifest"
            | "optimizationhints"
            | "origintrials"
            | "pkimetadata"
            | "privacysandboxattestationspreloaded"
            | "safe_browsing"
            | "safetytips"
            | "segmentation_platform"
            | "shadercache"
            | "sslerrorassistant"
            | "subresource_filter"
            | "trusttokenkeycommitments"
            | "wasmttsengine"
            | "widevinecdm"
            | "zxcvbndata"
    )
}

pub fn shell_media_kind_label(kind: LocalMediaKind) -> &'static str {
    match kind {
        LocalMediaKind::Pdf => "pdf",
        LocalMediaKind::Image => "image",
        LocalMediaKind::Video => "video",
        LocalMediaKind::Audio => "audio",
        LocalMediaKind::Html => "html",
    }
}

pub struct ShellState {
    pub data_root: PathBuf,
    pub profiles_dir: PathBuf,
    pub profiles_path: PathBuf,
    pub names_path: PathBuf,
    pub prefs_path: PathBuf,
    pub session_path: PathBuf,
    pub workspaces_path: PathBuf,
    pub profiles: Vec<ProfileRecord>,
    pub prefs: AppPreferences,
    system_dark: bool,
    pub bookmarks: BookmarkManager,
    pub history: HistoryManager,
    pub downloads: DownloadManager,
    pub torrents: TorrentManager,
    pub adblock: Arc<AdblockManager>,
    pub lock: BrowserLockManager,
    pub vault: Option<PasswordVaultManager>,
    pub workspaces: Vec<WorkspacePreset>,
    pub tabs: Vec<ShellTab>,
    pub active_tab_id: Option<u64>,
    pub closed_tabs: Vec<ClosedTabSpec>,
    pub next_tab_id: u64,
    pub left_drawer_open: bool,
    pub right_drawer: Option<RightDrawerTab>,
    pub monitor_sub_tab: MonitorSubTab,
    pub bookmark_query: String,
    pub bookmark_filter: BookmarkScopeFilter,
    pub bookmark_notice: Option<String>,
    pub history_query: String,
    pub profile_query: String,
    pub profile_error: Option<String>,
    pub profile_notice: Option<String>,
    pub download_filter: DownloadFilter,
    pub download_query: String,
    pub workspace_notice: Option<String>,
    pub selected_network_profile_id: String,
    pub revealed_password_id: Option<String>,
    pub password_notice: Option<String>,
    pub pending_password_prompt: Option<PendingPasswordSave>,
    pub omnibox_query: String,
    pub omnibox_open: bool,
    pub profile_sizes: HashMap<String, u64>,
    pub modal: Option<ModalView>,
    pub lock_error: Option<String>,
    pub is_maximized: bool,
    pub last_user_activity_secs: u64,
    pub engine_version: String,
    pub update_checking: bool,
    pub update_downloading: bool,
    pub update_progress: Option<u8>,
    pub update_status_text: String,
    pub update_result: Option<UpdateCheckResult>,
    pub dev_query: String,
    pub dev_active_config_tab: DevToolId,
}

impl ShellState {
    pub fn load(data_root: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&data_root).map_err(|e| e.to_string())?;
        let profiles_dir = data_root.join("profiles");
        std::fs::create_dir_all(&profiles_dir).map_err(|e| e.to_string())?;
        let profiles_path = data_root.join("profiles.json");
        let names_path = data_root.join("profile_names.json");
        let prefs_path = data_root.join("preferences.json");
        let session_path = data_root.join("session.json");
        let history_dir = data_root.join("history");
        let bookmarks_path = data_root.join("bookmarks.json");
        let downloads_path = data_root.join("downloads.json");
        let torrents_path = data_root.join("torrents.json");
        let adblock_cache_path = data_root.join("adblock_cache.bin");
        let lock_path = data_root.join("lock.json");
        let workspaces_path = data_root.join("workspaces.json");
        let vault_dir = data_root.join("vault");

        if profiles_dir.is_symlink() || profiles_path.is_symlink() {
            return Err("Penyimpanan profil berupa tautan simbolis.".to_owned());
        }
        let mut profiles = if profiles_path.try_exists().map_err(|e| e.to_string())? {
            load_and_prune_profiles(&profiles_path)?
        } else {
            Vec::new()
        };
        if profiles.is_empty() {
            let now = now_secs();
            let def = ProfileRecord {
                // Gunakan UUID agar folder profil tidak bertabrakan dengan direktori internal "Default" milik Chromium.
                id: uuid::Uuid::new_v4().simple().to_string(),
                name: "Default".to_owned(),
                color: default_color_for_name("Default"),
                is_default: true,
                last_used_at: now,
                created_at: now,
                proxy_mode: ProxyMode::Direct,
                proxy_address: None,
                default_url: None,
                dns_mode: DnsMode::System,
                dns_template: None,
            };
            std::fs::create_dir_all(profiles_dir.join(&def.id)).map_err(|e| e.to_string())?;
            profiles.push(def);
            save_profiles_store(&profiles_path, &profiles)?;
        } else if !profiles.iter().any(|p| p.is_default) {
            profiles[0].is_default = true;
            save_profiles_store(&profiles_path, &profiles)?;
        }

        let prefs = roletab_core::state::load_preferences(&prefs_path);
        let bookmarks = BookmarkManager::new(bookmarks_path);
        let history = HistoryManager::new(history_dir);
        let downloads = DownloadManager::new(downloads_path);
        let torrents = TorrentManager::new(torrents_path);
        torrents.apply_preferences(prefs.torrent.clone());
        let adblock = Arc::new(AdblockManager::new(Some(adblock_cache_path)));
        let lock = BrowserLockManager::new(lock_path);
        let vault = if lock.is_locked() {
            None
        } else {
            Some(platform::build_password_vault_manager(vault_dir))
        };
        let workspaces = load_workspaces(&workspaces_path);
        let selected_pid = profiles
            .iter()
            .find(|p| p.is_default)
            .unwrap_or(&profiles[0])
            .id
            .clone();

        let mut state = Self {
            data_root,
            profiles_dir,
            profiles_path,
            names_path,
            prefs_path,
            session_path,
            workspaces_path,
            profiles,
            prefs,
            #[cfg(windows)]
            system_dark: platform::initial_dark_mode(),
            #[cfg(not(windows))]
            system_dark: false,
            bookmarks,
            history,
            downloads,
            torrents,
            adblock,
            lock,
            vault,
            workspaces,
            tabs: Vec::new(),
            active_tab_id: None,
            closed_tabs: Vec::new(),
            next_tab_id: 1,
            left_drawer_open: false,
            right_drawer: None,
            monitor_sub_tab: MonitorSubTab::Info,
            bookmark_query: String::new(),
            bookmark_filter: BookmarkScopeFilter::ActiveProfile,
            bookmark_notice: None,
            history_query: String::new(),
            profile_query: String::new(),
            profile_error: None,
            profile_notice: None,
            download_filter: DownloadFilter::All,
            download_query: String::new(),
            workspace_notice: None,
            selected_network_profile_id: selected_pid,
            revealed_password_id: None,
            password_notice: None,
            pending_password_prompt: None,
            omnibox_query: String::new(),
            omnibox_open: false,
            profile_sizes: HashMap::new(),
            modal: None,
            lock_error: None,
            is_maximized: false,
            last_user_activity_secs: now_secs(),
            engine_version: String::new(),
            update_checking: false,
            update_downloading: false,
            update_progress: None,
            update_status_text: "Siap diperiksa".to_owned(),
            update_result: None,
            dev_query: String::new(),
            dev_active_config_tab: DevToolId::DualView,
        };
        state.refresh_profile_sizes();
        Ok(state)
    }

    pub fn record_command_activity(&mut self, command: &ShellCommand) {
        // The shell reports these on startup and repaint, even when nobody is present.
        if matches!(
            command,
            ShellCommand::SystemThemeChanged { .. }
                | ShellCommand::SetDraggableRegions { .. }
                | ShellCommand::SetOmniboxBounds { .. }
        ) {
            return;
        }
        self.touch_activity();
    }

    fn touch_activity(&mut self) {
        let secs = now_secs();
        self.last_user_activity_secs = secs;
        self.lock.touch_activity(secs);
    }

    pub fn ensure_vault_loaded(&mut self) {
        if self.vault.is_none() && !self.lock.is_locked() {
            self.vault = Some(platform::build_password_vault_manager(
                self.data_root.join("vault"),
            ));
        }
    }

    pub fn drop_vault_cache_when_locked(&mut self) {
        if let Some(v) = &self.vault {
            v.clear_memory_cache();
        }
        self.vault = None;
        self.revealed_password_id = None;
        self.pending_password_prompt = None;
    }

    pub fn default_profile(&self) -> &ProfileRecord {
        self.profiles
            .iter()
            .find(|p| p.is_default)
            .unwrap_or(&self.profiles[0])
    }

    pub fn find_profile(&self, id: &str) -> Option<&ProfileRecord> {
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn active_tab(&self) -> Option<&ShellTab> {
        let active_id = self.active_tab_id?;
        self.tabs.iter().find(|t| t.id == active_id)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut ShellTab> {
        let active_id = self.active_tab_id?;
        self.tabs.iter_mut().find(|t| t.id == active_id)
    }

    pub fn is_dev_mode(&self) -> bool {
        feature_allowed_in_mode(self.prefs.app_mode, DevFeature::DeveloperToolbox)
    }

    pub fn apply_mobile_preset(&mut self, preset: DevicePresetId) -> bool {
        let Some(tab) = self.active_tab_mut() else {
            return false;
        };
        tab.mobile_sim.preset = preset;
        if let Some(p) = profile_for_preset(preset) {
            tab.mobile_sim.custom_width = p.width;
            tab.mobile_sim.custom_height = p.height;
            tab.mobile_sim.custom_dpr = p.dpr;
        }
        true
    }

    pub fn apply_mobile_custom_device(
        &mut self,
        width: &str,
        height: &str,
        dpr: &str,
    ) -> Result<(), String> {
        let (w, h, d) = parse_custom_device_inputs(width, height, dpr)?;
        if let Some(tab) = self.active_tab_mut() {
            tab.mobile_sim.preset = DevicePresetId::Custom;
            tab.mobile_sim.custom_width = w;
            tab.mobile_sim.custom_height = h;
            tab.mobile_sim.custom_dpr = d;
        }
        self.modal = None;
        Ok(())
    }

    pub fn apply_mobile_geo_preset(&mut self, preset: GeoPresetId) {
        if let Some(tab) = self.active_tab_mut() {
            tab.mobile_sim.geo.apply_preset(preset);
        }
    }

    pub fn apply_mobile_randomize_geo(&mut self, radius: GeoRandomRadius) {
        if let Some(tab) = self.active_tab_mut() {
            tab.mobile_sim.geo.random_radius = radius;
            tab.mobile_sim.geo.randomize_within_radius();
        }
    }

    pub fn apply_mobile_custom_geo(
        &mut self,
        lat_s: &str,
        lon_s: &str,
        acc_s: &str,
    ) -> Result<(), String> {
        let (lat, lon, acc) = parse_custom_coords_inputs(lat_s, lon_s, acc_s)?;
        if let Some(tab) = self.active_tab_mut() {
            tab.mobile_sim.geo.set_custom_coords(lat, lon, acc);
        }
        self.modal = None;
        Ok(())
    }

    pub fn set_system_dark(&mut self, dark: bool) -> bool {
        let previous = std::mem::replace(&mut self.system_dark, dark);
        self.prefs.theme == ThemeMode::System && previous != dark
    }

    pub fn effective_theme(&self) -> &'static str {
        match self.prefs.theme {
            ThemeMode::Dark => "dark",
            ThemeMode::System if self.system_dark => "dark",
            ThemeMode::Light | ThemeMode::System => "light",
        }
    }

    pub fn topbar_height_dip(&self) -> i32 {
        match self.prefs.ui_density {
            UiDensity::Compact => 70,
            UiDensity::Comfortable => 78,
        }
    }

    pub fn downloads_dir_path(&self) -> PathBuf {
        platform::default_downloads_dir(self.prefs.downloads_dir.as_deref())
    }

    pub fn download_target_for_active_profile(&self) -> PathBuf {
        let base = self.downloads_dir_path();
        let pname = self
            .active_tab()
            .filter(|t| !t.is_ephemeral)
            .map(|t| t.profile_name.as_str())
            .unwrap_or(&self.default_profile().name);
        resolve_download_target_dir(&base, pname, self.prefs.group_downloads_by_profile)
    }

    pub fn resolve_tab_role(
        &self,
        profile_id: Option<&str>,
        is_ephemeral: bool,
    ) -> (String, String, String, bool) {
        if is_ephemeral {
            return (
                format!("ephemeral-{}", uuid::Uuid::new_v4()),
                "Ephemeral".to_owned(),
                EPHEMERAL_BADGE_COLOR.to_owned(),
                true,
            );
        }
        if let Some(pid) = profile_id {
            if let Some(prof) = self.find_profile(pid) {
                return (prof.id.clone(), prof.name.clone(), prof.color.clone(), false);
            }
        }
        if let Some(active) = self.active_tab() {
            if !active.is_ephemeral {
                if let Some(prof) = self.find_profile(&active.profile_id) {
                    return (prof.id.clone(), prof.name.clone(), prof.color.clone(), false);
                }
            }
        }
        let def = self.default_profile();
        (def.id.clone(), def.name.clone(), def.color.clone(), false)
    }

    pub fn open_tab_entry(
        &mut self,
        profile_id: Option<&str>,
        is_ephemeral: bool,
        url: Option<&str>,
    ) -> ShellTab {
        let (pid, pname, pcolor, eph) = self.resolve_tab_role(profile_id, is_ephemeral);
        let id = self.next_tab_id;
        self.next_tab_id += 1;

        let target_url = url
            .filter(|u| is_allowed_site_url(u))
            .or_else(|| {
                if !eph {
                    self.find_profile(&pid)
                        .and_then(|p| p.default_url.as_deref())
                        .filter(|u| is_allowed_site_url(u))
                } else {
                    None
                }
            })
            .unwrap_or("about:blank")
            .to_owned();

        let media_kind = classify_local_media_url(&target_url);
        let hide_role_badge = media_kind.is_some() && eph;
        let title = if media_kind.is_some() {
            extract_local_media_display_title(&target_url).unwrap_or_else(|| "Media".to_owned())
        } else if eph {
            "Tab Ephemeral".to_owned()
        } else {
            "Tab Baru".to_owned()
        };

        let tab = ShellTab {
            id,
            profile_id: pid.clone(),
            profile_name: pname,
            profile_color: pcolor,
            is_ephemeral: eph,
            hide_role_badge,
            local_media_kind: media_kind.map(|k| shell_media_kind_label(k).to_owned()),
            url: target_url.clone(),
            title,
            favicon_url: None,
            loading: false,
            can_back: false,
            can_fwd: false,
            is_sleeping: false,
            is_pinned: false,
            is_playing_audio: false,
            is_muted: false,
            zoom_percent: 100,
            has_cert_warning: false,
            crash_kind: None,
            blocked_ads: 0,
            dual_view_active: false,
            split_config: ResponsiveSplitConfig::default(),
            desktop_zoom_pct: 100,
            mobile_sim: MobileSimConfig::default(),
            diagnostics_open: false,
            net_preset_key: "normal",
            net_scope_key: "desktop",
            net_pending: false,
            net_failed: false,
            diag_timing_text: None,
            diag_timing_pending: false,
            net_preset: NetworkPreset::Normal,
            net_scope: NetworkScope::Desktop,
            diag_timing: None,
            last_active_ms: now_ms(),
        };
        self.adblock
            .set_tab_context(&id.to_string(), &target_url, &self.prefs.adblock);
        self.tabs.push(tab.clone());
        self.active_tab_id = Some(id);
        self.touch_activity();
        self.save_session_if_enabled();
        tab
    }

    pub fn select_tab(&mut self, id: u64) -> bool {
        let now = now_ms();
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.last_active_ms = now;
            self.active_tab_id = Some(id);
            self.omnibox_open = false;
            self.touch_activity();
            self.save_session_if_enabled();
            true
        } else {
            false
        }
    }

    pub fn close_tab(&mut self, id: u64) -> Option<ShellTab> {
        let idx = self.tabs.iter().position(|t| t.id == id)?;
        if self.tabs[idx].is_pinned {
            return None;
        }
        let removed = self.tabs.remove(idx);
        let tab_key = id.to_string();
        self.adblock.remove_tab_stats(&tab_key);

        if !removed.is_ephemeral
            && self.find_profile(&removed.profile_id).is_some()
            && (removed.url.starts_with("https://") || removed.url.starts_with("http://"))
        {
            self.closed_tabs.push(ClosedTabSpec {
                profile_id: removed.profile_id.clone(),
                url: removed.url.clone(),
            });
            if self.closed_tabs.len() > 20 {
                self.closed_tabs.remove(0);
            }
        }
        if self.active_tab_id == Some(id) {
            self.active_tab_id = if self.tabs.is_empty() {
                None
            } else {
                let next_idx = idx.min(self.tabs.len() - 1);
                Some(self.tabs[next_idx].id)
            };
        }
        self.save_session_if_enabled();
        Some(removed)
    }

    pub fn close_other_tabs(&mut self, keep_id: u64) -> Vec<u64> {
        let targets: Vec<u64> = self
            .tabs
            .iter()
            .filter(|t| t.id != keep_id && !t.is_pinned)
            .map(|t| t.id)
            .collect();
        let mut closed_ids = Vec::new();
        for tid in targets {
            if let Some(removed) = self.close_tab(tid) {
                closed_ids.push(removed.id);
            }
        }
        if !closed_ids.is_empty() && self.tabs.iter().any(|t| t.id == keep_id) {
            self.select_tab(keep_id);
        }
        closed_ids
    }

    pub fn adjacent_tab_id(&self, delta: isize) -> Option<u64> {
        if self.tabs.len() <= 1 {
            return None;
        }
        let len = self.tabs.len() as isize;
        let cur = self
            .active_tab_id
            .and_then(|id| self.tabs.iter().position(|t| t.id == id))
            .unwrap_or(0) as isize;
        let next = ((cur + delta) % len + len) % len;
        self.tabs.get(next as usize).map(|t| t.id)
    }

    pub fn toggle_pin_tab(&mut self, id: u64) -> bool {
        let Some(idx) = self.tabs.iter().position(|t| t.id == id) else {
            return false;
        };
        let next_pinned = !self.tabs[idx].is_pinned;
        self.tabs[idx].is_pinned = next_pinned;
        if next_pinned {
            self.tabs[idx].is_sleeping = false;
        }
        let target_idx = if next_pinned {
            self.tabs
                .iter()
                .enumerate()
                .position(|(i, t)| i != idx && !t.is_pinned)
                .unwrap_or(self.tabs.len() - 1)
                .min(idx)
        } else {
            self.tabs
                .iter()
                .enumerate()
                .rposition(|(i, t)| i != idx && t.is_pinned)
                .map(|p| p + 1)
                .unwrap_or(idx)
                .min(self.tabs.len() - 1)
        };
        if target_idx != idx {
            let item = self.tabs.remove(idx);
            self.tabs.insert(target_idx, item);
        }
        self.save_session_if_enabled();
        true
    }

    pub fn move_tab(&mut self, from_idx: usize, to_idx: usize) -> bool {
        if from_idx >= self.tabs.len() || to_idx >= self.tabs.len() || from_idx == to_idx {
            return false;
        }
        let active_id = self.active_tab_id;
        let item = self.tabs.remove(from_idx);
        self.tabs.insert(to_idx, item);
        self.active_tab_id = active_id;
        self.save_session_if_enabled();
        true
    }

    pub fn pop_reopen_closed_tab(&mut self) -> Option<ClosedTabSpec> {
        while let Some(spec) = self.closed_tabs.pop() {
            if self.find_profile(&spec.profile_id).is_some() {
                return Some(spec);
            }
        }
        None
    }

    pub fn idle_sleep_tab_ids(&self, now_ms_val: u64) -> Vec<u64> {
        if self.prefs.sleep_idle_minutes == 0 {
            return Vec::new();
        }
        let now_s = now_ms_val / 1000;
        let entries: Vec<TabEntry> = self
            .tabs
            .iter()
            .filter(|t| t.local_media_kind.is_none() && t.url != "about:blank")
            .map(|t| TabEntry {
                id: t.id.to_string(),
                window_label: "main".to_owned(),
                profile_id: t.profile_id.clone(),
                profile_key: t.profile_name.clone(),
                profile_color: t.profile_color.clone(),
                is_ephemeral: t.is_ephemeral,
                is_sleeping: t.is_sleeping,
                is_pinned: t.is_pinned,
                is_playing_audio: t.is_playing_audio,
                browser_pid: None,
                memory_mb: None,
                zoom_factor: (t.zoom_percent as f64) / 100.0,
                crash_kind: t.crash_kind.clone(),
                last_active_at: t.last_active_ms / 1000,
                can_go_back: t.can_back,
                can_go_forward: t.can_fwd,
                is_loading: t.loading,
                has_cert_warning: t.has_cert_warning,
                favicon_url: t.favicon_url.clone(),
                title: t.title.clone(),
                url: t.url.clone(),
            })
            .collect();
        let active_ids: Vec<String> = self
            .active_tab_id
            .map(|id| vec![id.to_string()])
            .unwrap_or_default();
        let downloads = self.downloads.list();
        let threshold_secs = Some((self.prefs.sleep_idle_minutes as u64) * 60);
        compute_idle_sleep_candidates(&entries, &active_ids, &downloads, now_s, threshold_secs)
            .into_iter()
            .filter_map(|s| s.parse::<u64>().ok())
            .collect()
    }

    pub fn save_profile_from_modal(
        &mut self,
        id: Option<&str>,
        name: &str,
        color: &str,
        default_url: &str,
    ) -> Result<ProfileRecord, String> {
        let def_url_opt = if default_url.trim().is_empty() {
            None
        } else {
            Some(default_url.trim())
        };
        let rec = if let Some(pid) = id {
            let existing = self
                .find_profile(pid)
                .ok_or_else(|| "Profil tidak ditemukan.".to_owned())?
                .clone();
            let updated = update_profile_record(
                &self.profiles_dir,
                &self.profiles_path,
                &self.names_path,
                pid,
                name,
                Some(color),
                Some(def_url_opt),
                Some(existing.proxy_mode),
                existing.proxy_address,
            )?;
            for tab in &mut self.tabs {
                if !tab.is_ephemeral && tab.profile_id == pid {
                    tab.profile_name = updated.name.clone();
                    tab.profile_color = updated.color.clone();
                }
            }
            updated
        } else {
            create_profile_record(
                &self.profiles_dir,
                &self.profiles_path,
                &self.names_path,
                name,
                Some(color),
                def_url_opt,
            )?
        };
        self.profiles = load_and_prune_profiles(&self.profiles_path)?;
        self.refresh_profile_sizes();
        self.profile_error = None;
        self.modal = None;
        Ok(rec)
    }

    pub fn update_profile_proxy(
        &mut self,
        id: &str,
        mode: ProxyMode,
        address: &str,
    ) -> Result<ProfileRecord, String> {
        let addr_opt = if address.trim().is_empty() {
            None
        } else {
            Some(address.trim().to_owned())
        };
        let _ = build_profile_proxy_url(&mode, addr_opt.as_deref())?;
        let existing = self
            .find_profile(id)
            .ok_or_else(|| "Profil tidak ditemukan.".to_owned())?
            .clone();
        let updated = update_profile_record(
            &self.profiles_dir,
            &self.profiles_path,
            &self.names_path,
            id,
            &existing.name,
            Some(&existing.color),
            Some(existing.default_url.as_deref()),
            Some(mode),
            addr_opt,
        )?;
        self.profiles = load_and_prune_profiles(&self.profiles_path)?;
        self.modal = None;
        Ok(updated)
    }

    pub fn update_profile_dns(
        &mut self,
        id: &str,
        mode: DnsMode,
        template: &str,
    ) -> Result<ProfileRecord, String> {
        let tpl_opt = if template.trim().is_empty() {
            None
        } else {
            Some(template.trim().to_owned())
        };
        let _ = resolve_profile_dns_template(&mode, tpl_opt.as_deref())?;
        let updated = update_profile_dns_record(
            &self.profiles_dir,
            &self.profiles_path,
            &self.names_path,
            id,
            mode,
            tpl_opt.as_deref(),
        )?;
        self.profiles = load_and_prune_profiles(&self.profiles_path)?;
        self.modal = None;
        Ok(updated)
    }

    pub fn set_default_profile(&mut self, id: &str) -> Result<(), String> {
        set_default_profile_record(
            &self.profiles_dir,
            &self.profiles_path,
            &self.names_path,
            Some(id),
        )?;
        self.profiles = load_and_prune_profiles(&self.profiles_path)?;
        self.prefs.default_profile = Some(id.to_owned());
        self.persist_prefs();
        Ok(())
    }

    pub fn clear_profile_cache(&mut self, id: &str) -> Result<String, String> {
        let p = self
            .find_profile(id)
            .ok_or_else(|| "Profil tidak ditemukan.".to_owned())?
            .clone();
        let dir = cef_profile_dir_under(&self.data_root, id)?;
        let stats = clear_profile_cache_dirs(&dir);
        self.refresh_profile_sizes();
        let msg = format!(
            "Cache {} dibersihkan ({}).",
            p.name,
            format_bytes_human(stats.freed_bytes)
        );
        self.profile_notice = Some(msg.clone());
        Ok(msg)
    }

    pub fn clear_all_profile_caches(&mut self) -> String {
        let mut freed = 0_u64;
        for prof in &self.profiles {
            let Ok(dir) = cef_profile_dir_under(&self.data_root, &prof.id) else {
                continue;
            };
            freed = freed.saturating_add(clear_profile_cache_dirs(&dir).freed_bytes);
        }
        self.refresh_profile_sizes();
        let msg = format!("Seluruh cache profil dibersihkan ({}).", format_bytes_human(freed));
        self.profile_notice = Some(msg.clone());
        msg
    }

    pub fn export_profile_zip(&self, id: &str, dest_zip: &Path) -> Result<(), String> {
        let rec = self
            .find_profile(id)
            .ok_or_else(|| "Profil tidak ditemukan.".to_owned())?;
        let dir = cef_profile_dir_under(&self.data_root, id)?;
        export_profile_dir_to_zip(rec, &dir, dest_zip)
    }

    pub fn import_profile_zip(&mut self, src_zip: &Path) -> Result<ProfileRecord, String> {
        let imported = import_profile_zip_to_dir(
            &self.profiles_dir,
            &self.profiles_path,
            &self.names_path,
            src_zip,
        )?;
        self.profiles = load_and_prune_profiles(&self.profiles_path)?;
        self.refresh_profile_sizes();
        self.profile_notice = Some(format!("Profil \"{}\" berhasil diimpor.", imported.name));
        Ok(imported)
    }

    pub fn delete_profile(&mut self, id: &str) -> Result<Vec<u64>, String> {
        let dir = cef_profile_dir_under(&self.data_root, id)?;
        let mut profiles = load_and_prune_profiles(&self.profiles_path)?;
        if self.find_profile(id).is_none() || !profiles.iter().any(|p| p.id == id) {
            return Err("Profil tidak ditemukan.".to_owned());
        }
        if self.profiles.len() <= 1 || profiles.len() <= 1 {
            return Err("Minimal harus tersisa satu profil aktif.".to_owned());
        }
        profiles.retain(|p| p.id != id);
        if !profiles.iter().any(|p| p.is_default) {
            profiles[0].is_default = true;
        }
        save_profiles_store(&self.profiles_path, &profiles)?;
        self.profiles = profiles;
        if self.prefs.default_profile.as_deref() == Some(id) {
            self.prefs.default_profile = Some(self.default_profile().id.clone());
            self.persist_prefs();
        }
        let _ = self.bookmarks.clear_deleted_profile_bindings(id);
        self.torrents.remove_profile_tasks(id);
        if let Some(v) = &self.vault {
            v.remove_profile(id);
        }
        if self.selected_network_profile_id == id {
            self.selected_network_profile_id = self.default_profile().id.clone();
        }
        self.closed_tabs.retain(|tab| tab.profile_id != id);
        let closed_ids: Vec<u64> = self
            .tabs
            .iter_mut()
            .filter(|t| !t.is_ephemeral && t.profile_id == id)
            .map(|t| {
                t.is_pinned = false;
                t.id
            })
            .collect();
        for tid in &closed_ids {
            self.close_tab(*tid);
        }
        if let Err(error) = delete_dir_with_retry(&dir, 4, Duration::from_millis(80)) {
            self.profile_notice = Some(format!("Direktori profil belum terhapus: {error}"));
        }
        self.refresh_profile_sizes();
        Ok(closed_ids)
    }

    pub fn refresh_profile_sizes(&mut self) {
        self.profile_sizes.clear();
        for p in &self.profiles {
            if let Ok(dir) = cef_profile_dir_under(&self.data_root, &p.id) {
                self.profile_sizes.insert(p.id.clone(), dir_size_bytes(&dir));
            }
        }
    }

    pub fn record_visit(&mut self, tab_id: u64, raw_url: &str, title: &str) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
            tab.url = raw_url.to_owned();
            let media_kind = classify_local_media_url(raw_url);
            tab.local_media_kind = media_kind.map(|k| shell_media_kind_label(k).to_owned());
            if media_kind.is_some() {
                tab.hide_role_badge = tab.is_ephemeral;
                if let Some(fname) = extract_local_media_display_title(raw_url) {
                    tab.title = fname;
                }
            }
            if !title.is_empty() && media_kind.is_none() {
                tab.title = title.to_owned();
            }
        }
        self.adblock
            .set_tab_context(&tab_id.to_string(), raw_url, &self.prefs.adblock);

        let Some(tab) = self.tabs.iter().find(|t| t.id == tab_id).cloned() else {
            return;
        };
        if self.prefs.save_history
            && !tab.is_ephemeral
            && (raw_url.starts_with("http://") || raw_url.starts_with("https://"))
        {
            self.history
                .record_visit(&tab.profile_id, raw_url, &tab.title, now_ms());
            self.history.flush_dirty();
        }
        self.save_session_if_enabled();
    }

    pub fn toggle_bookmark_current(&mut self) {
        let Some(tab) = self.active_tab().cloned() else {
            return;
        };
        if !(tab.url.starts_with("http://") || tab.url.starts_with("https://")) {
            return;
        }
        if let Some(existing) = self.bookmarks.find_by_url(&tab.url) {
            let _ = self.bookmarks.remove_bookmark(&existing.id);
        } else {
            let target = (!tab.is_ephemeral).then_some(tab.profile_id.as_str());
            let title = if tab.title.trim().is_empty() {
                &tab.url
            } else {
                &tab.title
            };
            let _ = self.bookmarks.upsert_bookmark(
                None,
                title,
                &tab.url,
                DEFAULT_BOOKMARK_FOLDER,
                target.map(str::to_owned),
                false,
                None,
                now_secs(),
            );
        }
    }

    pub fn save_bookmark_modal(
        &mut self,
        id: Option<&str>,
        title: &str,
        url: &str,
        folder: &str,
        target_profile_id: Option<&str>,
        profile_only: bool,
    ) -> Result<(), String> {
        let norm_url = normalize_bookmark_url(url)?;
        let clean_target = target_profile_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let bound_only = profile_only && clean_target.is_some();
        self.bookmarks.upsert_bookmark(
            id,
            title,
            &norm_url,
            folder,
            clean_target,
            bound_only,
            None,
            now_secs(),
        )?;
        self.modal = None;
        Ok(())
    }

    pub fn persist_prefs(&self) {
        let _ = save_preferences(&self.prefs_path, &self.prefs);
    }

    pub fn set_restore_session(&mut self, enabled: bool) {
        self.prefs.restore_session = enabled;
        self.persist_prefs();
        if enabled {
            self.save_session_if_enabled();
        } else {
            let _ = std::fs::remove_file(&self.session_path);
        }
    }

    pub fn save_session_if_enabled(&self) {
        if !self.prefs.restore_session {
            return;
        }
        let regular_tabs: Vec<SessionTab> = self
            .tabs
            .iter()
            .filter(|t| !t.is_ephemeral && t.url.starts_with("http"))
            .map(|t| SessionTab {
                profile_id: t.profile_id.clone(),
                url: t.url.clone(),
            })
            .collect();
        let active_idx = self
            .active_tab_id
            .and_then(|aid| self.tabs.iter().position(|t| t.id == aid))
            .unwrap_or(0)
            .min(regular_tabs.len().saturating_sub(1));
        let win = SessionWindow {
            tabs: regular_tabs,
            active: active_idx,
        };
        let _ = save_session(&self.session_path, vec![win]);
    }

    pub fn load_restored_session(&self) -> Option<SessionWindow> {
        if !self.prefs.restore_session || self.lock.is_locked() {
            return None;
        }
        let mut window = load_session(&self.session_path).into_iter().next()?;
        window.retain_profiles(|id| self.profiles.iter().any(|p| p.id == id));
        (!window.tabs.is_empty()).then_some(window)
    }

    pub fn normalize_omnibox_target(&self, raw: &str) -> Result<String, String> {
        let trimmed = raw.trim();
        if let Some(path_url) = self.try_parse_local_media_input(trimmed) {
            return Ok(path_url);
        }
        let parsed = normalize_address_input_with_provider(trimmed, self.prefs.search_provider)?;
        let out = parsed.to_string();
        if !is_allowed_site_url(&out) {
            return Err("Alamat tidak diizinkan.".to_owned());
        }
        Ok(out)
    }

    fn try_parse_local_media_input(&self, trimmed: &str) -> Option<String> {
        if trimmed.to_ascii_lowercase().starts_with("file://")
            && classify_local_media_url(trimmed).is_some()
        {
            return Some(trimmed.to_owned());
        }
        let p = Path::new(trimmed.trim_matches('"'));
        if p.is_absolute() && p.exists() && is_browser_viewable_file(p) {
            return roletab_core::media_viewer::local_path_to_file_url(p).ok();
        }
        None
    }

    pub fn current_suggestions(&self) -> Vec<Suggestion> {
        if !self.omnibox_open || self.omnibox_query.trim().is_empty() || self.lock.is_locked() {
            return Vec::new();
        }
        let active_tab = self.active_tab();
        let active_pid = active_tab
            .filter(|t| !t.is_ephemeral)
            .map(|t| t.profile_id.as_str());
        let is_eph = active_tab.is_some_and(|t| t.is_ephemeral);
        let now = now_ms();
        let hist_hits = active_pid
            .map(|pid| self.history.search(pid, &self.omnibox_query, 5, now))
            .unwrap_or_default();
        let bm_hits =
            self.bookmarks
                .search_suggestions(active_pid, is_eph, &self.omnibox_query, 3);
        build_suggestions_with_bookmarks(&self.omnibox_query, bm_hits, hist_hits)
    }

    pub fn clear_active_history(&mut self) {
        let Some(pid) = self
            .active_tab()
            .filter(|t| !t.is_ephemeral)
            .map(|t| t.profile_id.clone())
        else {
            return;
        };
        self.history.clear(&pid, ClearRange::All, now_ms());
        self.history.flush_dirty();
    }

    pub fn delete_active_history_url(&mut self, url: &str) {
        let Some(pid) = self
            .active_tab()
            .filter(|t| !t.is_ephemeral)
            .map(|t| t.profile_id.clone())
        else {
            return;
        };
        self.history.delete(&pid, url, now_ms());
        self.history.flush_dirty();
    }

    pub fn build_download_rows(&self) -> (Vec<DownloadViewRow>, usize) {
        let mut rows = Vec::new();
        let q = self.download_query.trim().to_ascii_lowercase();
        let mut active_count = 0usize;

        for dl in self.downloads.list() {
            if matches!(dl.status, DownloadStatus::InProgress | DownloadStatus::Paused) {
                active_count += 1;
            }
            let matches_filter = match self.download_filter {
                DownloadFilter::All => true,
                DownloadFilter::Active => {
                    matches!(dl.status, DownloadStatus::InProgress | DownloadStatus::Paused)
                }
                DownloadFilter::Completed => matches!(
                    dl.status,
                    DownloadStatus::Completed | DownloadStatus::Failed | DownloadStatus::Cancelled
                ),
            };
            if !matches_filter {
                continue;
            }
            if !q.is_empty()
                && !dl.file_name.to_ascii_lowercase().contains(&q)
                && !dl.profile_name.to_ascii_lowercase().contains(&q)
            {
                continue;
            }
            let (status_s, line, progress_ratio, can_pause, can_resume, can_cancel, can_open) =
                match dl.status {
                    DownloadStatus::InProgress => {
                        let rec = format_bytes_human(dl.received_bytes);
                        let spd = if dl.speed_bps > 0 {
                            format!(" | {}", format_speed_human(dl.speed_bps))
                        } else {
                            String::new()
                        };
                        let line = match dl.total_bytes.filter(|&t| t > 0) {
                            Some(tot) => {
                                let pct = ((dl.received_bytes.min(tot) * 100) / tot).min(100);
                                let eta = compute_eta_secs(
                                    dl.received_bytes,
                                    Some(tot),
                                    dl.speed_bps,
                                )
                                .map(|s| format!(" | {}", format_eta_human(s)))
                                .unwrap_or_default();
                                format!(
                                    "{} | {} / {} ({}%){}{}",
                                    dl.profile_name,
                                    rec,
                                    format_bytes_human(tot),
                                    pct,
                                    spd,
                                    eta
                                )
                            }
                            None => format!("{} | {}{}", dl.profile_name, rec, spd),
                        };
                        let ratio = dl
                            .total_bytes
                            .filter(|&t| t > 0)
                            .map(|t| (dl.received_bytes as f32 / t as f32).clamp(0.0, 1.0));
                        ("in_progress", line, ratio, true, false, true, false)
                    }
                    DownloadStatus::Paused => {
                        let rec = format_bytes_human(dl.received_bytes);
                        let line = format!(
                            "{} | {} | {}",
                            dl.profile_name,
                            rec,
                            self.prefs.language.text("Dijeda", "Paused")
                        );
                        let ratio = dl
                            .total_bytes
                            .filter(|&t| t > 0)
                            .map(|t| (dl.received_bytes as f32 / t as f32).clamp(0.0, 1.0));
                        (
                            "paused",
                            line,
                            ratio,
                            false,
                            dl.engine == DownloadEngineKind::Segmented,
                            true,
                            false,
                        )
                    }
                    DownloadStatus::Completed => {
                        let sz = dl.total_bytes.unwrap_or(dl.received_bytes);
                        let line = format!(
                            "{} | {} | {}",
                            dl.profile_name,
                            format_bytes_human(sz),
                            self.prefs.language.text("Selesai", "Completed")
                        );
                        ("completed", line, None, false, false, false, true)
                    }
                    DownloadStatus::Failed => {
                        let err = dl
                            .error
                            .as_deref()
                            .unwrap_or_else(|| self.prefs.language.text("Gagal", "Failed"));
                        let line = format!("{} | {err}", dl.profile_name);
                        (
                            "failed",
                            line,
                            None,
                            false,
                            dl.engine == DownloadEngineKind::Segmented,
                            false,
                            false,
                        )
                    }
                    DownloadStatus::Cancelled => (
                        "cancelled",
                        format!(
                            "{} | {}",
                            dl.profile_name,
                            self.prefs.language.text("Dibatalkan", "Cancelled")
                        ),
                        None,
                        false,
                        dl.engine == DownloadEngineKind::Segmented,
                        false,
                        false,
                    ),
                };
            let is_media = is_browser_viewable_file(Path::new(&dl.path));
            rows.push(DownloadViewRow {
                kind: "http",
                id: dl.id,
                file_name: dl.file_name,
                path: dl.path,
                url: dl.url,
                profile_id: dl.profile_id,
                profile_name: dl.profile_name,
                profile_color: dl.profile_color,
                status: status_s,
                progress_ratio,
                status_line: line,
                can_pause,
                can_resume,
                can_cancel,
                can_open,
                can_media_tab: can_open && is_media,
                can_reveal: can_open,
                error: dl.error,
            });
        }

        for tor in self.torrents.snapshot_tasks() {
            if matches!(
                tor.state,
                TorrentState::Initializing | TorrentState::Downloading | TorrentState::Paused
            ) {
                active_count += 1;
            }
            let matches_filter = match self.download_filter {
                DownloadFilter::All => true,
                DownloadFilter::Active => matches!(
                    tor.state,
                    TorrentState::Initializing | TorrentState::Downloading | TorrentState::Paused
                ),
                DownloadFilter::Completed => matches!(
                    tor.state,
                    TorrentState::Seeding | TorrentState::Completed | TorrentState::Error
                ),
            };
            if !matches_filter {
                continue;
            }
            if !q.is_empty()
                && !tor.name.to_ascii_lowercase().contains(&q)
                && !tor.profile_name.to_ascii_lowercase().contains(&q)
            {
                continue;
            }
            let ratio = if tor.total_bytes > 0 {
                Some((tor.downloaded_bytes as f32 / tor.total_bytes as f32).clamp(0.0, 1.0))
            } else {
                None
            };
            let (status_s, line, can_pause, can_resume, can_open) = match tor.state {
                TorrentState::Initializing => (
                    "initializing",
                    format!(
                        "{} | {} | {} peer",
                        tor.profile_name,
                        self.prefs.language.text("Memuat metadata", "Loading metadata"),
                        tor.peers
                    ),
                    true,
                    false,
                    false,
                ),
                TorrentState::Downloading => {
                    let pct = ((tor.downloaded_bytes.min(tor.total_bytes) * 100)
                        .checked_div(tor.total_bytes)
                        .unwrap_or(0))
                    .min(100);
                    (
                        "in_progress",
                        format!(
                            "{} | {} / {} ({}%) | {} | {} peer",
                            tor.profile_name,
                            format_bytes_human(tor.downloaded_bytes),
                            format_bytes_human(tor.total_bytes),
                            pct,
                            format_speed_human(tor.download_bps),
                            tor.peers
                        ),
                        true,
                        false,
                        false,
                    )
                }
                TorrentState::Seeding => (
                    "seeding",
                    format!(
                        "{} | {} | Seeding {}",
                        tor.profile_name,
                        format_bytes_human(tor.total_bytes.max(tor.downloaded_bytes)),
                        format_speed_human(tor.upload_bps)
                    ),
                    true,
                    false,
                    true,
                ),
                TorrentState::Paused => (
                    "paused",
                    format!(
                        "{} | {} | {}",
                        tor.profile_name,
                        format_bytes_human(tor.downloaded_bytes),
                        self.prefs.language.text("Dijeda", "Paused")
                    ),
                    false,
                    true,
                    false,
                ),
                TorrentState::Completed => (
                    "completed",
                    format!(
                        "{} | {} | {}",
                        tor.profile_name,
                        format_bytes_human(tor.total_bytes.max(tor.downloaded_bytes)),
                        self.prefs.language.text("Selesai", "Completed")
                    ),
                    false,
                    false,
                    true,
                ),
                TorrentState::Error => (
                    "error",
                    format!(
                        "{} | {}",
                        tor.profile_name,
                        tor.error
                            .as_deref()
                            .unwrap_or_else(|| self.prefs.language.text("Gagal", "Failed"))
                    ),
                    false,
                    true,
                    false,
                ),
            };
            let open_path = resolve_torrent_open_path(&tor);
            let open_str = open_path.to_string_lossy().into_owned();
            let has_media = !roletab_core::media_viewer::resolve_torrent_media_targets(&open_path).is_empty();
            rows.push(DownloadViewRow {
                kind: "torrent",
                id: tor.id,
                file_name: tor.name,
                path: open_str,
                url: tor.source_uri,
                profile_id: tor.profile_id,
                profile_name: tor.profile_name,
                profile_color: tor.profile_color,
                status: status_s,
                progress_ratio: ratio,
                status_line: line,
                can_pause,
                can_resume,
                can_cancel: false,
                can_open,
                can_media_tab: can_open && has_media,
                can_reveal: can_open,
                error: tor.error,
            });
        }

        (rows, active_count)
    }

    pub fn remove_download_or_torrent(
        &mut self,
        id: &str,
        is_torrent: bool,
        delete_from_disk: bool,
    ) -> Result<(), String> {
        if is_torrent {
            if delete_from_disk {
                if let Some(tor) = self.torrents.snapshot_tasks().into_iter().find(|t| t.id == id) {
                    let p = resolve_torrent_open_path(&tor);
                    if p.exists() {
                        platform::move_to_os_trash(&p)?;
                    }
                }
            }
            self.torrents.remove_task(id, false);
            return Ok(());
        }
        if delete_from_disk {
            if let Some(entry) = self.downloads.list().into_iter().find(|d| d.id == id) {
                let p = PathBuf::from(&entry.path);
                if p.exists() {
                    platform::move_to_os_trash(&p)?;
                }
            }
        }
        self.downloads.remove_entry_with_disk(id, false);
        Ok(())
    }

    pub fn add_magnet_download(&mut self, uri: &str) -> Result<(), String> {
        let trimmed = uri.trim();
        if !is_magnet_uri(trimmed) {
            return Err("Tautan magnet harus diawali dengan magnet:?".to_owned());
        }
        let _ = parse_magnet_info(trimmed)?;
        let target_dir = self.download_target_for_active_profile();
        let (pid, pname, pcolor) = self
            .active_tab()
            .filter(|t| !t.is_ephemeral)
            .map(|t| (t.profile_id.clone(), t.profile_name.clone(), t.profile_color.clone()))
            .unwrap_or_else(|| {
                let def = self.default_profile();
                (def.id.clone(), def.name.clone(), def.color.clone())
            });
        self.torrents
            .add_magnet(trimmed, &pid, &pname, &pcolor, false, &target_dir)
            .map(|_| ())
    }

    pub fn save_workspace(&mut self, name: &str) -> Result<(), String> {
        let regular_specs: Vec<WorkspaceTabSpec> = self
            .tabs
            .iter()
            .filter(|t| !t.is_ephemeral && t.url.starts_with("http"))
            .map(|t| WorkspaceTabSpec {
                profile_id: t.profile_id.clone(),
                profile_name: t.profile_name.clone(),
                profile_color: t.profile_color.clone(),
                is_ephemeral: false,
                url: t.url.clone(),
            })
            .collect();
        if regular_specs.is_empty() {
            return Err("Buka minimal satu tab reguler untuk disimpan sebagai Workspace.".to_owned());
        }
        create_workspace_preset(&self.workspaces_path, name, regular_specs, None)?;
        self.workspaces = load_workspaces(&self.workspaces_path);
        self.workspace_notice = Some(format!("Workspace \"{}\" tersimpan.", name.trim()));
        Ok(())
    }

    pub fn delete_workspace(&mut self, id: &str) -> Result<(), String> {
        delete_workspace_preset(&self.workspaces_path, id)?;
        self.workspaces = load_workspaces(&self.workspaces_path);
        Ok(())
    }

    pub fn apply_pref(&mut self, key: &str, value: serde_json::Value) {
        match key {
            "app_mode" => {
                if let Ok(m) = serde_json::from_value::<AppMode>(value) {
                    self.prefs.app_mode = m;
                    if !feature_allowed_in_mode(m, DevFeature::DeveloperToolbox) {
                        if self.right_drawer == Some(RightDrawerTab::Toolbox) {
                            self.right_drawer = None;
                        }
                        for t in &mut self.tabs {
                            t.dual_view_active = false;
                            t.desktop_zoom_pct = t.zoom_percent;
                            t.mobile_sim.enabled = false;
                            t.close_diagnostics();
                        }
                    }
                }
            }
            "language" => {
                if let Ok(l) = serde_json::from_value::<Language>(value) {
                    self.prefs.language = l;
                }
            }
            "search_provider" => {
                if let Ok(sp) = serde_json::from_value::<SearchProvider>(value) {
                    self.prefs.search_provider = sp;
                }
            }
            "restore_session" => {
                if let Some(b) = value.as_bool() {
                    self.set_restore_session(b);
                    return;
                }
            }
            "theme" => {
                if let Ok(t) = serde_json::from_value::<ThemeMode>(value) {
                    self.prefs.theme = t;
                }
            }
            "ui_density" => {
                if let Ok(d) = serde_json::from_value::<UiDensity>(value) {
                    self.prefs.ui_density = d;
                }
            }
            "sleep_idle_minutes" => {
                if let Some(m) = value.as_u64() {
                    self.prefs.sleep_idle_minutes = (m as u32).min(1440);
                }
            }
            "save_history" => {
                if let Some(b) = value.as_bool() {
                    self.prefs.save_history = b;
                }
            }
            "history_retention_days" => {
                if let Some(d) = value.as_u64() {
                    self.prefs.history_retention_days = d as u32;
                }
            }
            "save_passwords" => {
                if let Some(b) = value.as_bool() {
                    self.prefs.save_passwords = b;
                }
            }
            "cache_limit_mb" => {
                if let Some(mb) = value.as_u64() {
                    self.prefs.cache_limit_mb = normalize_cache_limit_mb(mb as u32);
                }
            }
            "group_downloads_by_profile" => {
                if let Some(b) = value.as_bool() {
                    self.prefs.group_downloads_by_profile = b;
                }
            }
            "segmented_downloads_enabled" => {
                if let Some(b) = value.as_bool() {
                    self.prefs.segmented_downloads_enabled = b;
                }
            }
            "download_threads" => {
                if let Some(n) = value.as_u64() {
                    self.prefs.download_threads = (n as u8).clamp(1, 8);
                }
            }
            "open_downloaded_media_in_tab" => {
                if let Some(b) = value.as_bool() {
                    self.prefs.open_downloaded_media_in_tab = b;
                }
            }
            "torrent_enabled" => {
                if let Some(b) = value.as_bool() {
                    self.prefs.torrent.enabled = b;
                    self.torrents.apply_preferences(self.prefs.torrent.clone());
                }
            }
            "torrent_auto_stop_seed" => {
                if let Some(b) = value.as_bool() {
                    self.prefs.torrent.auto_stop_seed = b;
                    self.torrents.apply_preferences(self.prefs.torrent.clone());
                }
            }
            "torrent_enable_dht" => {
                if let Some(b) = value.as_bool() {
                    self.prefs.torrent.enable_dht = b;
                    self.torrents.apply_preferences(self.prefs.torrent.clone());
                }
            }
            "torrent_max_download_kbps" => {
                if let Some(v) = value.as_u64() {
                    self.prefs.torrent.max_download_kbps = v as u32;
                    self.torrents.apply_preferences(self.prefs.torrent.clone());
                }
            }
            "torrent_max_upload_kbps" => {
                if let Some(v) = value.as_u64() {
                    self.prefs.torrent.max_upload_kbps = v as u32;
                    self.torrents.apply_preferences(self.prefs.torrent.clone());
                }
            }
            "sound_muted" => {
                if let Some(b) = value.as_bool() {
                    self.prefs.sound_muted = b;
                }
            }
            "sound_volume" => {
                if let Some(v) = value.as_u64() {
                    self.prefs.sound_volume = (v as u8).clamp(0, 100);
                }
            }
            "auto_lock_minutes" => {
                if let Some(v) = value.as_u64() {
                    self.prefs.auto_lock_minutes = (v as u32).min(1440);
                }
            }
            "external_link_target" => {
                if let Ok(t) = serde_json::from_value::<ExternalLinkTarget>(value) {
                    self.prefs.external_link_target = t;
                }
            }
            _ => return,
        }
        self.persist_prefs();
    }

    pub fn set_torrent_proxy(&mut self, raw: &str) -> Result<(), String> {
        let normalized = normalize_torrent_socks5_proxy(Some(raw))?;
        self.prefs.torrent.socks5_proxy = normalized;
        if self.prefs.torrent.socks5_proxy.is_some() {
            self.prefs.torrent.enable_dht = false;
        }
        self.torrents.apply_preferences(self.prefs.torrent.clone());
        self.persist_prefs();
        self.modal = None;
        Ok(())
    }

    pub fn resolve_bookmark_open_pid(&self, requested: Option<&str>) -> String {
        let valid: Vec<String> = self.profiles.iter().map(|p| p.id.clone()).collect();
        let active_tab = self.active_tab();
        let active_pid = active_tab
            .filter(|t| !t.is_ephemeral)
            .map(|t| t.profile_id.as_str());
        let is_eph = active_tab.is_some_and(|t| t.is_ephemeral);
        let (target_opt, _) = resolve_bookmark_open_profile(requested, &valid, active_pid, is_eph);
        target_opt
            .or_else(|| active_pid.map(str::to_owned))
            .unwrap_or_else(|| self.default_profile().id.clone())
    }

    pub fn toggle_current_site_adblock_whitelist(&mut self) {
        if let Some(tab) = self.active_tab() {
            if let Some(host) = extract_http_host(&tab.url) {
                let _ = toggle_site_whitelist(&mut self.prefs.adblock.whitelist, &host);
                self.persist_prefs();
            }
        }
    }

    pub fn add_adblock_whitelist_domain(&mut self, domain: &str) -> Result<(), String> {
        add_whitelist(&mut self.prefs.adblock.whitelist, domain)?;
        self.persist_prefs();
        self.modal = None;
        Ok(())
    }

    pub fn remove_adblock_whitelist_domain(&mut self, domain: &str) {
        remove_whitelist(&mut self.prefs.adblock.whitelist, domain);
        self.persist_prefs();
    }

    pub fn step_active_zoom(&mut self, delta: i8) -> Option<(u64, i32)> {
        let tab = self.tabs.iter_mut().find(|t| Some(t.id) == self.active_tab_id)?;
        let next_f = compute_next_zoom((tab.zoom_percent as f64) / 100.0, Some((delta as f64) * 0.1));
        tab.zoom_percent = (next_f * 100.0).round() as i32;
        Some((tab.id, tab.zoom_percent))
    }

    pub fn reset_active_zoom(&mut self) -> Option<(u64, i32)> {
        let tab = self.tabs.iter_mut().find(|t| Some(t.id) == self.active_tab_id)?;
        tab.zoom_percent = 100;
        Some((tab.id, 100))
    }

    pub fn open_media_viewer_tab(&mut self, path: &Path) -> Result<ShellTab, String> {
        if !is_browser_viewable_file(path) {
            return Err("Format file ini dibuka melalui aplikasi bawaan sistem.".to_owned());
        }
        let file_url = roletab_core::media_viewer::local_path_to_file_url(path)?;
        Ok(self.open_tab_entry(None, true, Some(&file_url)))
    }

    pub fn set_downloads_notify(&self, cb: Arc<dyn Fn() + Send + Sync>) {
        self.torrents.set_notify(cb);
    }

    pub fn apply_update_check_result(&mut self, res: UpdateCheckResult) {
        self.update_checking = false;
        if let Some(err) = &res.error {
            self.update_status_text = format!("Gagal cek update: {err}");
        } else if res.available {
            let latest = res.latest_version.as_deref().unwrap_or("-");
            self.update_status_text = format!("Tersedia versi baru v{latest}");
        } else {
            self.update_status_text = format!("Sudah versi terbaru (v{})", res.current_version);
        }
        self.update_result = Some(res);
    }

    #[cfg(any(windows, test))]
    pub fn apply_update_download_progress(&mut self, downloaded: u64, total: Option<u64>) {
        self.update_downloading = true;
        self.update_progress = compute_download_percent(downloaded, total);
        let pct_str = self
            .update_progress
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| format_bytes_human(downloaded));
        self.update_status_text = format!("Mengunduh pembaruan... {pct_str}");
    }

    pub fn build_snapshot(&self) -> ShellSnapshot {
        let now_s = now_secs();
        let lock_status = self.lock.status(now_s);
        let locked = lock_status.locked;

        let active_tab = if locked { None } else { self.active_tab() };
        let active_pid = active_tab
            .filter(|t| !t.is_ephemeral)
            .map(|t| t.profile_id.as_str());

        let q_prof = self.profile_query.trim().to_ascii_lowercase();
        let profiles = if locked {
            Vec::new()
        } else {
            self.profiles
                .iter()
                .filter(|p| {
                    q_prof.is_empty()
                        || p.name.to_ascii_lowercase().contains(&q_prof)
                        || p.default_url
                            .as_deref()
                            .unwrap_or("")
                            .to_ascii_lowercase()
                            .contains(&q_prof)
                })
                .map(|p| ProfileViewRow {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    color: p.color.clone(),
                    is_default: p.is_default,
                    default_url: p.default_url.clone(),
                    proxy_mode: p.proxy_mode.clone(),
                    proxy_address: p.proxy_address.clone(),
                    dns_mode: p.dns_mode.clone(),
                    dns_template: p.dns_template.clone(),
                    size_bytes: self.profile_sizes.get(&p.id).copied().unwrap_or(0),
                    open_tabs: self
                        .tabs
                        .iter()
                        .filter(|t| !t.is_ephemeral && t.profile_id == p.id)
                        .count(),
                })
                .collect()
        };

        let bookmarks = if locked {
            Vec::new()
        } else {
            match self.bookmark_filter {
                BookmarkScopeFilter::All => self.bookmarks.list(None, &self.bookmark_query),
                BookmarkScopeFilter::ActiveProfile => {
                    self.bookmarks.list(active_pid, &self.bookmark_query)
                }
            }
        };

        let is_current_bookmarked = !locked
            && active_tab
                .filter(|t| t.url.starts_with("http"))
                .is_some_and(|t| self.bookmarks.find_by_url(&t.url).is_some());

        let now = now_ms();
        let history = if locked {
            Vec::new()
        } else {
            let hist_slice = active_pid
                .map(|pid| self.history.search(pid, &self.history_query, 120, now))
                .unwrap_or_default();
            let lang = &self.prefs.language;
            group_history_entries(&hist_slice, now, 0)
                .into_iter()
                .flat_map(|(grp, rows)| {
                    let glabel = match grp.label() {
                        "Hari Ini" => lang.text("Hari Ini", "Today"),
                        "Kemarin" => lang.text("Kemarin", "Yesterday"),
                        "7 Hari Terakhir" => lang.text("7 Hari Terakhir", "Last 7 Days"),
                        _ => lang.text("Lebih Lama", "Older"),
                    }
                    .to_owned();
                    rows.into_iter().map(move |(entry, time_label)| HistoryViewRow {
                        id: entry.url.clone(),
                        url: entry.url.clone(),
                        title: entry.title.clone(),
                        group_label: glabel.clone(),
                        time_label,
                    })
                })
                .collect()
        };

        let (downloads, active_downloads_count) = if locked {
            (Vec::new(), 0)
        } else {
            self.build_download_rows()
        };

        let workspaces = if locked {
            Vec::new()
        } else {
            self.workspaces
                .iter()
                .map(|w| {
                    let summary = w
                        .tabs
                        .iter()
                        .take(3)
                        .map(|t| {
                            self.find_profile(&t.profile_id)
                                .map(|p| p.name.as_str())
                                .unwrap_or("Profil")
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    WorkspaceViewRow {
                        id: w.id.clone(),
                        name: w.name.clone(),
                        tab_count: w.tabs.len(),
                        tabs_summary: summary,
                    }
                })
                .collect()
        };

        let net_pid = if self.find_profile(&self.selected_network_profile_id).is_some() {
            self.selected_network_profile_id.clone()
        } else {
            self.default_profile().id.clone()
        };

        let (passwords, password_never_count, password_vault_unavailable) = if locked {
            (Vec::new(), 0, false)
        } else if let Some(v) = &self.vault {
            match v.inspect_profile(&net_pid, None) {
                Ok((entries, never_count)) => {
                    let rows = entries
                        .into_iter()
                        .map(|e| {
                            let revealed =
                                self.revealed_password_id.as_deref() == Some(e.id.as_str());
                            PasswordViewRow {
                                id: e.id,
                                origin: e.origin,
                                username: e.username,
                                password: if revealed {
                                    e.password
                                } else {
                                    "••••••••".to_owned()
                                },
                                revealed,
                            }
                        })
                        .collect();
                    (rows, never_count, false)
                }
                Err(_) => (Vec::new(), 0, true),
            }
        } else {
            (Vec::new(), 0, true)
        };

        let active_tab_ad_stats = if locked {
            AdblockTabStats {
                tab_id: String::new(),
                host: String::new(),
                blocked_count: 0,
                whitelisted: false,
            }
        } else {
            active_tab
                .map(|t| self.adblock.tab_stats(&t.id.to_string(), &t.url, &self.prefs.adblock))
                .unwrap_or_else(|| AdblockTabStats {
                    tab_id: String::new(),
                    host: String::new(),
                    blocked_count: 0,
                    whitelisted: false,
                })
        };

        let active_site_whitelisted = active_tab_ad_stats.whitelisted;

        let tabs_out = if locked {
            Vec::new()
        } else {
            self.tabs
                .iter()
                .map(|t| {
                    let mut c = t.clone();
                    c.blocked_ads = self
                        .adblock
                        .tab_stats(&t.id.to_string(), &t.url, &self.prefs.adblock)
                        .blocked_count;
                    c
                })
                .collect()
        };

        let pending_password_prompt = if locked {
            None
        } else {
            self.pending_password_prompt.as_ref().map(|p| PendingPasswordPromptView {
                profile_id: p.profile_id.clone(),
                profile_name: p.profile_name.clone(),
                origin: p.origin.clone(),
                username: p.username.clone(),
            })
        };

        ShellSnapshot {
            tabs: tabs_out,
            active_tab_id: if locked { None } else { self.active_tab_id },
            profiles,
            color_presets: PROFILE_COLOR_PRESETS.to_vec(),
            left_drawer_open: !locked && self.left_drawer_open,
            right_drawer: if locked { None } else { self.right_drawer },
            monitor_sub_tab: self.monitor_sub_tab,
            bookmarks: bookmarks.clone(),
            bookmark_folders: self.bookmarks.folders(),
            bookmark_query: self.bookmark_query.clone(),
            bookmark_filter: self.bookmark_filter,
            bookmark_notice: self.bookmark_notice.clone(),
            is_current_bookmarked,
            history,
            history_query: self.history_query.clone(),
            profile_query: self.profile_query.clone(),
            profile_error: self.profile_error.clone(),
            profile_notice: self.profile_notice.clone(),
            downloads,
            download_filter: self.download_filter,
            download_query: self.download_query.clone(),
            active_downloads_count,
            torrent_runtime_active: !locked && self.torrents.has_active_tasks(),
            workspaces,
            workspace_notice: self.workspace_notice.clone(),
            selected_network_profile_id: net_pid,
            passwords,
            password_never_count,
            password_vault_unavailable,
            password_notice: self.password_notice.clone(),
            pending_password_prompt,
            active_site_whitelisted,
            active_tab_ad_stats,
            suggestions: self.current_suggestions(),
            omnibox_open: !locked && self.omnibox_open,
            prefs: PreferencesView {
                app_mode: self.prefs.app_mode,
                language: self.prefs.language.clone(),
                search_provider: self.prefs.search_provider,
                restore_session: self.prefs.restore_session,
                theme: self.prefs.theme.clone(),
                ui_density: self.prefs.ui_density,
                sleep_idle_minutes: self.prefs.sleep_idle_minutes,
                save_history: self.prefs.save_history,
                history_retention_days: self.prefs.history_retention_days,
                save_passwords: self.prefs.save_passwords,
                cache_limit_mb: self.prefs.cache_limit_mb,
                adblock_enabled: self.prefs.adblock.enabled,
                adblock_level: self.prefs.adblock.level,
                adblock_cosmetic: self.prefs.adblock.cosmetic_enabled,
                adblock_whitelist: self.prefs.adblock.whitelist.clone(),
                downloads_dir_display: self.downloads_dir_path().to_string_lossy().into_owned(),
                custom_downloads_dir: self.prefs.downloads_dir.clone(),
                group_downloads_by_profile: self.prefs.group_downloads_by_profile,
                segmented_downloads_enabled: self.prefs.segmented_downloads_enabled,
                download_threads: self.prefs.download_threads,
                open_downloaded_media_in_tab: self.prefs.open_downloaded_media_in_tab,
                torrent_enabled: self.prefs.torrent.enabled,
                torrent_auto_stop_seed: self.prefs.torrent.auto_stop_seed,
                torrent_enable_dht: self.prefs.torrent.enable_dht,
                torrent_max_download_kbps: self.prefs.torrent.max_download_kbps,
                torrent_max_upload_kbps: self.prefs.torrent.max_upload_kbps,
                torrent_socks5_proxy: self.prefs.torrent.socks5_proxy.clone(),
                sound_muted: self.prefs.sound_muted,
                sound_volume: self.prefs.sound_volume,
                auto_lock_minutes: self.prefs.auto_lock_minutes,
                external_link_target: self.prefs.external_link_target,
            },
            lock_status,
            lock_error: self.lock_error.clone(),
            update: UpdateStatusView {
                current_version: crate::config::BUILD_VERSION,
                engine_version: self.engine_version.clone(),
                available: self.update_result.as_ref().is_some_and(|r| r.available),
                latest_version: self
                    .update_result
                    .as_ref()
                    .and_then(|r| r.latest_version.clone()),
                status_text: if self.update_status_text == "Siap diperiksa"
                    || self.update_status_text == "Ready to check"
                {
                    self.prefs
                        .language
                        .text("Siap diperiksa", "Ready to check")
                        .to_owned()
                } else {
                    self.update_status_text.clone()
                },
                progress_percent: self.update_progress,
                download_url: self
                    .update_result
                    .as_ref()
                    .and_then(|r| r.download_url.clone()),
                asset_name: self
                    .update_result
                    .as_ref()
                    .and_then(|r| r.asset_name.clone()),
                release_url: self
                    .update_result
                    .as_ref()
                    .and_then(|r| r.release_url.clone()),
                checking: self.update_checking,
                downloading: self.update_downloading,
            },
            modal: if locked { None } else { self.modal.clone() },
            dev_tools: if self.is_dev_mode() {
                filter_dev_tools(&self.dev_query)
            } else {
                Vec::new()
            },
            dev_query: self.dev_query.clone(),
            dev_active_config_tab: self.dev_active_config_tab,
            mobile_devices: MOBILE_DEVICE_CATALOG
                .iter()
                .map(|d| MobileDeviceRow {
                    id: d.id,
                    label: d.label,
                    width: d.width,
                    height: d.height,
                    dpr: d.dpr,
                })
                .collect(),
            effective_theme: self.effective_theme(),
            topbar_height_dip: self.topbar_height_dip(),
            is_maximized: self.is_maximized,
            is_macos: cfg!(target_os = "macos"),
            version: crate::config::BUILD_VERSION,
        }
    }

    pub fn build_snapshot_json(&self) -> String {
        serde_json::to_string(&self.build_snapshot()).unwrap_or_else(|_| "{}".to_owned())
    }

    pub fn save_manual_password(
        &mut self,
        profile_id: &str,
        _entry_id: Option<&str>,
        origin: &str,
        username: &str,
        password: &str,
    ) -> Result<(), String> {
        let norm_origin = normalize_manual_password_origin(origin)?;
        let Some(v) = &self.vault else {
            return Err("Brankas kata sandi tidak tersedia saat terkunci.".to_owned());
        };
        v.upsert_credential(profile_id, &norm_origin, username, password, now_secs())?;
        self.modal = None;
        Ok(())
    }

    pub fn autofill_origin_for_tab(&self, tab_id: u64) -> Option<String> {
        if self.lock.is_locked() {
            return None;
        }
        let tab = self.tabs.iter().find(|t| t.id == tab_id)?;
        if tab.is_ephemeral {
            return None;
        }
        normalize_password_origin(&tab.url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root() -> PathBuf {
        let base = std::env::temp_dir().join(format!("browserin-cef-state-{}", uuid::Uuid::new_v4()));
        base.join(crate::config::DATA_DIR_ID)
    }

    #[test]
    fn damaged_or_ambiguous_profile_store_is_not_overwritten() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let path = root.join("profiles.json");
        for input in [
            r#"[{"id":"broken""#,
            r#"[{"id":"../admin","name":"QA","color":"red"}]"#,
            r#"[{"id":"qa","name":"A","color":"red"},{"id":"qa","name":"B","color":"blue"}]"#,
        ] {
            std::fs::write(&path, input).unwrap();
            assert!(ShellState::load(root.to_owned()).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), input);
        }
    }

    #[test]
    fn deleting_a_profile_removes_pins_and_history_of_closed_tabs_only_for_that_profile() {
        let temp = tempfile::tempdir().unwrap();
        let mut state = ShellState::load(temp.path().to_owned()).unwrap();
        let keep = state.default_profile().id.clone();
        let other = state.save_profile_from_modal(None, "QA", "#2563EB", "").unwrap();
        let id = &other.id;
        let old = state.open_tab_entry(Some(&keep), false, Some("https://keep.test/"));
        state.close_tab(old.id);
        let recent = state.open_tab_entry(Some(id), false, Some("https://closed.test/"));
        state.close_tab(recent.id);
        let pin = state.open_tab_entry(Some(id), false, Some("https://pin.test/"));
        assert!(state.toggle_pin_tab(pin.id));
        assert!(state.close_tab(pin.id).is_none());
        let dir = state.profiles_dir.join(id);
        assert!(state.delete_profile(&format!("_{id}")).is_err());
        assert!(dir.is_dir());
        assert_eq!(state.delete_profile(id).unwrap(), vec![pin.id]);
        assert!(state.tabs.is_empty());
        assert!(!dir.exists());
        assert_eq!(state.pop_reopen_closed_tab().unwrap().profile_id, keep);
        assert!(state.pop_reopen_closed_tab().is_none());
        assert!(state.delete_profile(&keep).is_err());
    }

    #[test]
    fn reopen_retains_twenty_regular_http_tabs_in_reverse_order() {
        let temp = tempfile::tempdir().unwrap();
        let mut state = ShellState::load(temp.path().to_owned()).unwrap();
        for index in 0..22 {
            let url = format!("https://qa.test/{index}");
            let tab = state.open_tab_entry(None, false, Some(&url));
            state.close_tab(tab.id);
        }
        let private = state.open_tab_entry(None, true, Some("https://private.test/"));
        state.close_tab(private.id);
        for index in (2..22).rev() {
            assert_eq!(state.pop_reopen_closed_tab().unwrap().url, format!("https://qa.test/{index}"));
        }
        assert!(state.pop_reopen_closed_tab().is_none());
    }

    #[test]
    fn automatic_shell_reports_never_extend_the_app_lock_timer() {
        let temp = tempfile::tempdir().unwrap();
        let mut state = ShellState::load(temp.path().join(crate::config::DATA_DIR_ID)).unwrap();
        state.last_user_activity_secs = 1;
        for json in [
            r#"{"action":"system_theme_changed","dark":true}"#,
            r#"{"action":"set_draggable_regions","regions":[]}"#,
            r#"{"action":"set_omnibox_bounds","x":1,"y":2,"width":300}"#,
        ] {
            state.record_command_activity(&serde_json::from_str(json).unwrap());
            assert_eq!(state.last_user_activity_secs, 1);
        }
        state.record_command_activity(&ShellCommand::Back);
        assert!(state.last_user_activity_secs > 1);
    }

    #[test]
    fn system_theme_events_respect_manual_overrides_and_skip_repeated_updates() {
        let temp = tempfile::tempdir().unwrap();
        let mut state = ShellState::load(temp.path().join(crate::config::DATA_DIR_ID)).unwrap();
        state.prefs.theme = ThemeMode::System;
        state.set_system_dark(false);
        assert!(state.set_system_dark(true));
        assert!(!state.set_system_dark(true));
        assert_eq!(state.build_snapshot().effective_theme, "dark");
        state.prefs.theme = ThemeMode::Dark;
        assert!(!state.set_system_dark(false));
        assert_eq!(state.effective_theme(), "dark");
        state.prefs.theme = ThemeMode::Light;
        assert!(!state.set_system_dark(true));
        assert_eq!(state.effective_theme(), "light");
        state.prefs.theme = ThemeMode::System;
        assert_eq!(state.effective_theme(), "dark");
        assert!(state.set_system_dark(false));
        assert_eq!(state.effective_theme(), "light");
    }

    #[test]
    fn manages_profiles_tabs_reorder_bookmarks_and_closed_recovery() {
        let root = temp_root();
        // Simulasikan direktori bawaan Chromium sudah ada sebelum ShellState::load.
        let _ = std::fs::create_dir_all(root.join("profiles").join("Default"));
        let _ = std::fs::create_dir_all(root.join("profiles").join("ActorSafetyLists"));
        let mut st = ShellState::load(root.clone()).unwrap();
        assert_eq!(st.profiles.len(), 1);
        assert_eq!(st.profiles[0].name, "Default");
        let p_admin = st
            .save_profile_from_modal(None, "Admin", "#DC2626", "")
            .unwrap();
        let p_user = st
            .save_profile_from_modal(None, "User", "#2563EB", "")
            .unwrap();

        let t1 = st.open_tab_entry(Some(&p_admin.id), false, Some("https://admin.test/"));
        let t2 = st.open_tab_entry(Some(&p_user.id), false, Some("https://user.test/"));
        let t3 = st.open_tab_entry(None, true, Some("https://ephemeral.test/"));
        assert_eq!(st.tabs.len(), 3);
        assert!(t3.is_ephemeral);

        assert!(st.move_tab(0, 2));
        assert_eq!(st.tabs[2].id, t1.id);
        assert!(!st.move_tab(0, 99));

        st.select_tab(t1.id);
        st.toggle_bookmark_current();
        assert!(st.build_snapshot().is_current_bookmarked);

        st.record_visit(t1.id, "https://admin.test/dashboard", "Dashboard");
        st.record_visit(t3.id, "https://ephemeral.test/secret", "Secret");
        let now = now_ms();
        assert_eq!(st.history.search(&p_admin.id, "", 20, now).len(), 1);
        assert!(st.history.search(&t3.profile_id, "", 20, now).is_empty());

        st.close_tab(t2.id);
        let reopened = st.pop_reopen_closed_tab().unwrap();
        assert_eq!(reopened.profile_id, p_user.id);
        assert_eq!(reopened.url, "https://user.test/");

        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn persists_opt_in_session_excluding_ephemeral_and_validates_urls() {
        let root = temp_root();
        let mut st = ShellState::load(root.clone()).unwrap();
        st.set_restore_session(true);

        let def_id = st.default_profile().id.clone();
        st.open_tab_entry(Some(&def_id), false, Some("https://app.test/a"));
        st.open_tab_entry(None, true, Some("https://eph.test/b"));

        let restored = st.load_restored_session().unwrap();
        assert_eq!(restored.tabs.len(), 1);
        assert_eq!(restored.tabs[0].url, "https://app.test/a");

        assert!(is_allowed_site_url("https://example.test/path"));
        assert!(is_allowed_site_url("about:blank"));
        assert!(!is_allowed_site_url("browserin://shell/index.html"));
        assert!(!is_allowed_site_url("javascript:alert(1)"));
        assert!(!is_allowed_site_url("file:///C:/Windows/System32/cmd.exe"));

        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn guards_pinned_tabs_sleep_and_local_media_viewer_tabs() {
        let root = temp_root();
        let mut st = ShellState::load(root.clone()).unwrap();
        let t1 = st.open_tab_entry(None, false, Some("https://a.test/"));
        let _t2 = st.open_tab_entry(None, false, Some("https://b.test/"));
        assert!(st.toggle_pin_tab(t1.id));
        assert!(st.tabs[0].is_pinned);
        // Pinned tab tidak bisa ditutup dan tidak ikut sleep otomatis.
        assert!(st.close_tab(t1.id).is_none());

        let old_ms = now_ms().saturating_sub(30 * 60 * 1000);
        st.tabs[0].last_active_ms = old_ms;
        assert!(!st.idle_sleep_tab_ids(now_ms()).contains(&t1.id));

        let sample_pdf = root.join("laporan.pdf");
        std::fs::write(&sample_pdf, b"%PDF-1.4").unwrap();
        let media_tab = st.open_media_viewer_tab(&sample_pdf).unwrap();
        assert!(media_tab.is_ephemeral);
        assert!(media_tab.hide_role_badge);
        assert_eq!(media_tab.local_media_kind.as_deref(), Some("pdf"));
        assert_eq!(media_tab.title, "laporan.pdf");

        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn enforces_lock_redaction_and_adblock_whitelist_and_workspaces() {
        let root = temp_root();
        let mut st = ShellState::load(root.clone()).unwrap();
        st.open_tab_entry(None, false, Some("https://ads.example/page"));

        // Simpan workspace dari tab terbuka.
        st.save_workspace("Kerja").unwrap();
        assert_eq!(st.workspaces.len(), 1);
        assert_eq!(st.workspaces[0].name, "Kerja");

        // Adblock whitelist & zoom step.
        st.toggle_current_site_adblock_whitelist();
        assert!(st.build_snapshot().active_site_whitelisted);
        let (_, z) = st.step_active_zoom(1).unwrap();
        assert!(z > 100);

        // Lock browser wajib mengosongkan data sensitif di snapshot dan menghapus cache vault.
        st.lock
            .setup_password("SandiKuat123", "SandiKuat123", now_secs())
            .unwrap();
        assert!(st.lock.lock());
        st.drop_vault_cache_when_locked();
        let locked_snap = st.build_snapshot();
        assert!(locked_snap.lock_status.locked);
        assert!(locked_snap.tabs.is_empty());
        assert!(locked_snap.bookmarks.is_empty());
        assert!(locked_snap.history.is_empty());
        assert!(locked_snap.passwords.is_empty());
        assert!(locked_snap.workspaces.is_empty());

        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn shell_cannot_supply_a_click_sync_confirmation_action() {
        let forged = r#"{"kind":"enable_sync_click","tab_id":42}"#;
        assert!(serde_json::from_str::<PendingConfirmAction>(forged).is_err());
    }

    #[test]
    fn leaving_dual_view_never_moves_a_mobile_only_limit_to_desktop() {
        let root = tempfile::tempdir().unwrap();
        let mut st = ShellState::load(root.path().join(crate::config::DATA_DIR_ID)).unwrap();
        let mut tab = st.open_tab_entry(None, false, Some("https://qa.test/"));
        for scope in [NetworkScope::Both, NetworkScope::Desktop, NetworkScope::Mobile] {
            tab.net_scope = scope;
            tab.net_scope_key = net_scope_to_key(scope);
            tab.net_preset = NetworkPreset::StrictOffline;
            tab.net_preset_key = "strict";
            tab.split_config.sync_click = true;
            tab.leave_dual_view();
            assert!(!tab.split_config.sync_click);
            assert_eq!(tab.net_scope, NetworkScope::Desktop);
            assert_eq!(tab.net_scope_key, "desktop");
            assert_eq!(tab.net_preset, scope.pane_preset(NetworkPreset::StrictOffline, false));
            assert_eq!(tab.net_preset_key, net_preset_to_key(tab.net_preset));
        }
    }

    #[test]
    fn exiting_dev_mode_to_casual_resets_mobile_sim_dual_view_and_desktop_zoom() {
        let root = temp_root();
        let mut st = ShellState::load(root.clone()).unwrap();
        st.apply_pref("app_mode", serde_json::json!("developer"));
        assert!(st.is_dev_mode());

        let t1 = st.open_tab_entry(None, false, Some("https://a.test/"));
        let t2 = st.open_tab_entry(None, false, Some("https://b.test/"));
        for tab in &mut st.tabs {
            if tab.id == t1.id {
                tab.dual_view_active = true;
                tab.desktop_zoom_pct = 82;
                tab.diagnostics_open = true;
                tab.net_scope = NetworkScope::Both;
                tab.net_preset = NetworkPreset::StrictOffline;
                tab.diag_timing_pending = true;
            } else if tab.id == t2.id {
                tab.mobile_sim.enabled = true;
            }
        }

        st.apply_pref("app_mode", serde_json::json!("casual"));
        assert!(!st.is_dev_mode());
        for tab in &st.tabs {
            assert!(!tab.dual_view_active);
            assert!(!tab.mobile_sim.enabled);
            assert_eq!(tab.desktop_zoom_pct, tab.zoom_percent);
            assert_eq!(tab.net_preset, NetworkPreset::Normal);
            assert_eq!(tab.net_scope, NetworkScope::Desktop);
            assert!(!tab.diagnostics_open && !tab.diag_timing_pending);
        }

        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn language_preference_switches_history_group_and_update_status_labels() {
        let root = temp_root();
        let mut st = ShellState::load(root.clone()).unwrap();
        let def_id = st.default_profile().id.clone();
        let t1 = st.open_tab_entry(Some(&def_id), false, Some("https://lang.test/"));
        st.select_tab(t1.id);
        st.record_visit(t1.id, "https://lang.test/docs", "Docs");

        st.apply_pref("language", serde_json::json!("id"));
        let snap_id = st.build_snapshot();
        assert_eq!(snap_id.history[0].group_label, "Hari Ini");
        assert_eq!(snap_id.update.status_text, "Siap diperiksa");

        st.apply_pref("language", serde_json::json!("en"));
        let snap_en = st.build_snapshot();
        assert_eq!(snap_en.history[0].group_label, "Today");
        assert_eq!(snap_en.update.status_text, "Ready to check");

        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn bookmark_edit_scope_switches_between_active_profile_and_all_profiles() {
        let root = temp_root();
        let mut st = ShellState::load(root.clone()).unwrap();
        let p_admin = st
            .save_profile_from_modal(None, "Admin", "#DC2626", "")
            .unwrap();
        let p_user = st
            .save_profile_from_modal(None, "User", "#2563EB", "")
            .unwrap();

        st.save_bookmark_modal(
            None,
            "Portal",
            "https://portal.test/",
            "Umum",
            Some(&p_admin.id),
            true,
        )
        .unwrap();

        assert!(st.bookmarks.list(None, "").is_empty());
        let bm_id = st.bookmarks.list(Some(&p_admin.id), "")[0].id.clone();
        assert_eq!(st.bookmarks.list(Some(&p_admin.id), "").len(), 1);
        assert!(st
            .bookmarks
            .search_suggestions(Some(&p_user.id), false, "Portal", 5)
            .is_empty());

        st.save_bookmark_modal(
            Some(&bm_id),
            "Portal",
            "https://portal.test/",
            "Umum",
            None,
            false,
        )
        .unwrap();
        assert_eq!(st.bookmarks.list(None, "").len(), 1);
        assert!(st.bookmarks.list(Some(&p_admin.id), "").is_empty());
        assert_eq!(
            st.bookmarks
                .search_suggestions(Some(&p_user.id), false, "Portal", 5)
                .len(),
            1
        );

        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn password_save_and_autofill_respect_ephemeral_and_lock_state() {
        let root = temp_root();
        let mut st = ShellState::load(root.clone()).unwrap();
        let def_id = st.default_profile().id.clone();

        let reg_tab = st.open_tab_entry(Some(&def_id), false, Some("https://app.test/login"));
        let eph_tab = st.open_tab_entry(None, true, Some("https://app.test/login"));
        assert_eq!(
            st.autofill_origin_for_tab(reg_tab.id).as_deref(),
            Some("https://app.test")
        );
        assert!(st.autofill_origin_for_tab(eph_tab.id).is_none());

        st.save_manual_password(&def_id, None, "https://app.test", "qa.user", "Sandi123")
            .unwrap();
        let snap = st.build_snapshot();
        assert_eq!(snap.passwords.len(), 1);
        assert_eq!(snap.passwords[0].username, "qa.user");
        assert!(!snap.passwords[0].revealed);

        st.lock
            .setup_password("Master123", "Master123", now_secs())
            .unwrap();
        assert!(st.lock.lock());
        st.drop_vault_cache_when_locked();
        assert!(st.autofill_origin_for_tab(reg_tab.id).is_none());

        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn apply_update_download_progress_formats_percentage_and_bytes() {
        let root = temp_root();
        let mut st = ShellState::load(root.clone()).unwrap();

        st.apply_update_download_progress(50, Some(200));
        assert!(st.update_downloading);
        assert_eq!(st.update_progress, Some(25));
        assert!(st.update_status_text.contains("25%"));

        st.apply_update_download_progress(2048, None);
        assert_eq!(st.update_progress, None);
        assert!(st.update_status_text.contains("KB"));

        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }
}
