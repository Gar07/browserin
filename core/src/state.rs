use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

/// Supported UI Shell themes (`system` follows Windows/macOS preference).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
    /// Maximum-contrast palette: pure black/white surfaces with a strong
    /// accent, independent of the OS light/dark setting (audit item 14).
    HighContrast,
}

/// Supported UI Shell density presets (`comfortable` = 78px shell, `compact` = 66px shell).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum UiDensity {
    #[default]
    Comfortable,
    Compact,
}

/// Supported UI Shell languages.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Id,
    En,
}

/// Application operating mode separating daily multi-role browsing from developer/QA tooling.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AppMode {
    #[default]
    Casual,
    Developer,
}

/// Features gated to Developer mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DevFeature {
    DeveloperToolbox,
    DualView,
    MobileSimulator,
    DevTools,
}

/// Registered tool identifiers displayed in Developer Toolbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DevToolId {
    DualView,
    MobileSimulator,
    DevTools,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DevToolDescriptor {
    pub id: DevToolId,
    pub title: &'static str,
    pub tab_label: &'static str,
    pub summary: &'static str,
    pub has_config_space: bool,
}

pub const DEV_TOOL_CATALOG: [DevToolDescriptor; 3] = [
    DevToolDescriptor {
        id: DevToolId::DualView,
        title: "Dual-View",
        tab_label: "Dual-View",
        summary: "Split layar Desktop & Mobile responsif",
        has_config_space: true,
    },
    DevToolDescriptor {
        id: DevToolId::MobileSimulator,
        title: "Mobile Sim",
        tab_label: "Mobile Sim",
        summary: "Simulasi perangkat mobile & GPS",
        has_config_space: false,
    },
    DevToolDescriptor {
        id: DevToolId::DevTools,
        title: "DevTools",
        tab_label: "DevTools",
        summary: "Inspektor DOM, Console & Network tab aktif",
        has_config_space: false,
    },
];

pub fn feature_allowed_in_mode(mode: AppMode, _feature: DevFeature) -> bool {
    mode == AppMode::Developer
}

pub fn filter_dev_tools(query: &str) -> Vec<DevToolDescriptor> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return DEV_TOOL_CATALOG.to_vec();
    }
    DEV_TOOL_CATALOG
        .iter()
        .copied()
        .filter(|tool| {
            tool.title.to_ascii_lowercase().contains(&q)
                || tool.tab_label.to_ascii_lowercase().contains(&q)
                || tool.summary.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

fn default_true() -> bool {
    true
}

fn default_sleep_idle_minutes() -> u32 {
    15
}

fn default_history_retention_days() -> u32 {
    90
}

fn default_download_threads() -> u8 {
    4
}

fn default_one_u8() -> u8 {
    1
}

fn default_sound_volume() -> u8 {
    100
}

/// Target role profile used when opening external links (`http://`, `https://`, `.html`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExternalLinkTarget {
    #[default]
    DefaultProfile,
    ActiveProfile,
    Ephemeral,
}

impl ExternalLinkTarget {
    pub fn label(self) -> &'static str {
        match self {
            Self::DefaultProfile => "Profil Default",
            Self::ActiveProfile => "Profil Aktif",
            Self::Ephemeral => "Tab Ephemeral",
        }
    }
}

pub fn normalize_cache_limit_mb(mb: u32) -> u32 {
    match mb {
        64 | 128 | 256 | 512 => mb,
        _ => 0,
    }
}

pub fn format_cache_limit_label(mb: u32) -> String {
    match normalize_cache_limit_mb(mb) {
        0 => "Nonaktif".to_string(),
        v => format!("{v} MB"),
    }
}

/// Configurable preferences for the lazy-initialized built-in BitTorrent engine.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TorrentPreferences {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub auto_stop_seed: bool,
    #[serde(default)]
    pub max_download_kbps: u32,
    #[serde(default)]
    pub max_upload_kbps: u32,
    #[serde(default = "default_true")]
    pub enable_dht: bool,
    #[serde(default)]
    pub socks5_proxy: Option<String>,
}

impl Default for TorrentPreferences {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_stop_seed: true,
            max_download_kbps: 0,
            max_upload_kbps: 0,
            enable_dht: true,
            socks5_proxy: None,
        }
    }
}

impl TorrentPreferences {
    pub fn cycle_max_download_kbps(&mut self) -> u32 {
        self.max_download_kbps = match self.max_download_kbps {
            0 => 1024,
            1024 => 5120,
            5120 => 10240,
            10240 => 512,
            _ => 0,
        };
        self.max_download_kbps
    }

    pub fn cycle_max_upload_kbps(&mut self) -> u32 {
        self.max_upload_kbps = match self.max_upload_kbps {
            0 => 128,
            128 => 512,
            512 => 1024,
            _ => 0,
        };
        self.max_upload_kbps
    }
}

/// Persistent UI preferences stored locally.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppPreferences {
    pub theme: ThemeMode,
    pub language: Language,
    #[serde(default)]
    pub default_profile: Option<String>,
    #[serde(default)]
    pub group_downloads_by_profile: bool,
    #[serde(default)]
    pub downloads_dir: Option<String>,
    #[serde(default = "default_sleep_idle_minutes")]
    pub sleep_idle_minutes: u32,
    #[serde(default)]
    pub ui_density: UiDensity,
    #[serde(default)]
    pub accent_color: Option<String>,
    #[serde(default = "default_true")]
    pub save_history: bool,
    #[serde(default = "default_history_retention_days")]
    pub history_retention_days: u32,
    #[serde(default = "default_true")]
    pub save_passwords: bool,
    #[serde(default = "default_true")]
    pub segmented_downloads_enabled: bool,
    #[serde(default = "default_download_threads")]
    pub download_threads: u8,
    #[serde(default = "default_true")]
    pub open_downloaded_media_in_tab: bool,
    #[serde(default)]
    pub torrent: TorrentPreferences,
    #[serde(default = "default_sound_volume")]
    pub sound_volume: u8,
    #[serde(default)]
    pub sound_muted: bool,
    #[serde(default)]
    pub auto_lock_minutes: u32,
    #[serde(default)]
    pub app_mode: AppMode,
    #[serde(default)]
    pub external_link_target: ExternalLinkTarget,
    /// Batas ukuran profil (MB) sebelum Cache/Code Cache/GPUCache dibersihkan otomatis (0 = Nonaktif).
    #[serde(default)]
    pub cache_limit_mb: u32,
    #[serde(default)]
    pub adblock: crate::adblock::AdblockPreferences,
    /// Search engine for omnibox queries (audit item 16). Defaults to Google
    /// for backward compatibility; `None` disables outbound search entirely.
    #[serde(default)]
    pub search_engine: crate::omnibox::SearchEngine,
    /// Opt-in session restore (audit item 15): when enabled, regular tabs
    /// are persisted and offered for restore at startup. Default off —
    /// session URLs are never written to disk unless the user opts in.
    #[serde(default)]
    pub session_restore_enabled: bool,
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            theme: ThemeMode::default(),
            language: Language::default(),
            default_profile: None,
            group_downloads_by_profile: false,
            downloads_dir: None,
            sleep_idle_minutes: 15,
            ui_density: UiDensity::default(),
            accent_color: None,
            save_history: true,
            history_retention_days: 90,
            save_passwords: true,
            segmented_downloads_enabled: true,
            download_threads: 4,
            open_downloaded_media_in_tab: true,
            torrent: TorrentPreferences::default(),
            sound_volume: 100,
            sound_muted: false,
            auto_lock_minutes: 0,
            app_mode: AppMode::Casual,
            external_link_target: ExternalLinkTarget::DefaultProfile,
            cache_limit_mb: 0,
            adblock: crate::adblock::AdblockPreferences::default(),
            search_engine: crate::omnibox::SearchEngine::default(),
            session_restore_enabled: false,
        }
    }
}

impl AppPreferences {
    pub fn cycle_theme(&mut self) -> ThemeMode {
        self.theme = match self.theme {
            ThemeMode::System => ThemeMode::Dark,
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::HighContrast,
            ThemeMode::HighContrast => ThemeMode::System,
        };
        self.theme.clone()
    }

    pub fn cycle_density(&mut self) -> UiDensity {
        self.ui_density = match self.ui_density {
            UiDensity::Comfortable => UiDensity::Compact,
            UiDensity::Compact => UiDensity::Comfortable,
        };
        self.ui_density
    }

    pub fn cycle_sleep_idle_minutes(&mut self) -> u32 {
        self.sleep_idle_minutes = match self.sleep_idle_minutes {
            0 => 5,
            5 => 15,
            15 => 30,
            30 => 60,
            _ => 0,
        };
        self.sleep_idle_minutes
    }

    pub fn cycle_history_retention_days(&mut self) -> u32 {
        self.history_retention_days = match self.history_retention_days {
            7 => 30,
            30 => 90,
            90 => 0,
            _ => 7,
        };
        self.history_retention_days
    }

    pub fn cycle_download_threads(&mut self) -> u8 {
        self.download_threads = match self.download_threads {
            1 => 4,
            4 => 8,
            _ => 1,
        };
        self.download_threads
    }

    pub fn set_sound_volume(&mut self, volume: u8) -> u8 {
        self.sound_volume = volume.min(100);
        self.sound_volume
    }

    pub fn effective_audio_state(&self) -> (u8, bool) {
        let vol = self.sound_volume.min(100);
        (vol, self.sound_muted || vol == 0)
    }

    pub fn cycle_auto_lock_minutes(&mut self) -> u32 {
        self.auto_lock_minutes = match self.auto_lock_minutes {
            0 => 5,
            5 => 15,
            15 => 30,
            30 => 60,
            _ => 0,
        };
        self.auto_lock_minutes
    }
}

/// Validates and parses user-entered sound volume percentage (`0`..=`100`).
pub fn parse_sound_volume_input(raw: &str) -> Result<u8, String> {
    let trimmed = raw.trim().trim_end_matches('%').trim();
    if trimmed.is_empty() {
        return Err("Volume suara wajib diisi (0-100).".to_string());
    }
    let val = trimmed
        .parse::<u16>()
        .map_err(|_| "Masukkan angka bulat antara 0 sampai 100.".to_string())?;
    if val > 100 {
        return Err("Volume suara maksimal 100%.".to_string());
    }
    Ok(val as u8)
}

/// Classification of a child WebView process failure reported by WebView2 `ProcessFailed`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TabCrashKind {
    RenderProcessExited,
    RenderProcessUnresponsive,
    BrowserProcessExited,
}

/// Runtime metadata for a single browser tab backed by an isolated WebView.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabEntry {
    pub id: String,
    pub window_label: String,
    pub profile_id: String,
    pub profile_key: String,
    pub profile_color: String,
    pub is_ephemeral: bool,
    pub is_sleeping: bool,
    pub is_pinned: bool,
    pub is_playing_audio: bool,
    pub browser_pid: Option<u32>,
    pub memory_mb: Option<u64>,
    pub zoom_factor: f64,
    pub crash_kind: Option<TabCrashKind>,
    pub last_active_at: u64,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub is_loading: bool,
    pub has_cert_warning: bool,
    pub favicon_url: Option<String>,
    pub title: String,
    pub url: String,
}

/// Lifecycle state for an intercepted or managed download.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DownloadStatus {
    InProgress,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

/// Engine powering a download item.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DownloadEngineKind {
    #[default]
    WebView,
    Segmented,
}

/// Metadata and live telemetry for a single download item.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadEntry {
    pub id: String,
    pub tab_id: String,
    #[serde(default)]
    pub profile_id: String,
    pub profile_name: String,
    pub profile_color: String,
    #[serde(default)]
    pub is_ephemeral: bool,
    pub url: String,
    pub file_name: String,
    pub path: String,
    pub status: DownloadStatus,
    #[serde(default)]
    pub received_bytes: u64,
    #[serde(default)]
    pub total_bytes: Option<u64>,
    #[serde(default)]
    pub speed_bps: u64,
    #[serde(default = "default_one_u8")]
    pub segments: u8,
    #[serde(default)]
    pub active_threads: u8,
    #[serde(default)]
    pub engine: DownloadEngineKind,
    #[serde(default)]
    pub supports_range: bool,
    #[serde(default)]
    pub error: Option<String>,
    pub started_at: u64,
    pub finished_at: Option<u64>,
}

/// Clamps and rounds per-tab zoom factor (`0.25..=3.0`).
pub fn compute_next_zoom(current: f64, delta: Option<f64>) -> f64 {
    match delta {
        None => 1.0,
        Some(d) => ((current + d).clamp(0.25, 3.0) * 100.0).round() / 100.0,
    }
}

/// Returns tab IDs eligible for background sleep given active tabs and in-progress downloads.
pub fn compute_idle_sleep_candidates(
    tabs: &[TabEntry],
    active_ids: &[String],
    downloads: &[DownloadEntry],
    now_secs: u64,
    idle_threshold_secs: Option<u64>,
) -> Vec<String> {
    let Some(threshold) = idle_threshold_secs else {
        return Vec::new();
    };
    let active: std::collections::HashSet<&str> = active_ids.iter().map(String::as_str).collect();
    let busy: std::collections::HashSet<&str> = downloads
        .iter()
        .filter(|d| d.status == DownloadStatus::InProgress)
        .map(|d| d.tab_id.as_str())
        .collect();

    tabs.iter()
        .filter(|tab| {
            !active.contains(tab.id.as_str())
                && !tab.is_sleeping
                && !tab.is_pinned
                && !tab.is_playing_audio
                && tab.crash_kind.is_none()
                && !busy.contains(tab.id.as_str())
                && now_secs.saturating_sub(tab.last_active_at) >= threshold
        })
        .map(|tab| tab.id.clone())
        .collect()
}

/// Shared application core context holding filesystem paths, preferences, and per-profile history.
pub struct CoreContext {
    pub profiles_dir: PathBuf,
    pub ephemeral_dir: PathBuf,
    pub downloads_dir: PathBuf,
    pub prefs_path: PathBuf,
    pub profiles_store_path: PathBuf,
    pub profile_names_path: PathBuf,
    pub workspaces_path: PathBuf,
    pub bookmarks_path: PathBuf,
    pub preferences: Mutex<AppPreferences>,
    pub history: crate::history::HistoryManager,
    pub bookmarks: crate::bookmarks::BookmarkManager,
    pub passwords: crate::passwords::PasswordVaultManager,
    pub lock: crate::security::BrowserLockManager,
    /// Set when lock.json was corrupt/unreadable at startup (the file is
    /// quarantined by the loader). The manager then starts disabled so the
    /// user can explicitly set a new browser password; the desktop shell
    /// surfaces this message at startup.
    pub lock_load_error: Option<String>,
    pub downloads: crate::downloads::DownloadManager,
    pub torrents: crate::torrent::TorrentManager,
    pub adblock: crate::adblock::AdblockManager,
    pub site_permissions:
        Mutex<HashMap<String, Arc<Mutex<crate::site_permissions::SitePermissionsStore>>>>,
}

impl CoreContext {
    pub fn new(
        profiles_dir: PathBuf,
        ephemeral_dir: PathBuf,
        downloads_dir: PathBuf,
        prefs_path: PathBuf,
        profiles_store_path: PathBuf,
        profile_names_path: PathBuf,
    ) -> Self {
        let loaded_prefs = load_preferences(&prefs_path);
        let workspaces_path = profiles_store_path.with_file_name("workspaces.json");
        let bookmarks_path = profiles_store_path.with_file_name("bookmarks.json");
        let history = crate::history::HistoryManager::new(profiles_store_path.with_file_name("history"));
        let bookmarks = crate::bookmarks::BookmarkManager::new(bookmarks_path.clone());
        let passwords = crate::passwords::PasswordVaultManager::new(
            profiles_store_path.with_file_name("passwords"),
        );
        let lock_path = profiles_store_path.with_file_name("lock.json");
        let (lock, lock_load_error) =
            match crate::security::BrowserLockManager::new(lock_path.clone()) {
                Ok(mgr) => (mgr, None),
                Err(e) => (
                    crate::security::BrowserLockManager::disabled(lock_path),
                    Some(e),
                ),
            };
        let downloads = crate::downloads::DownloadManager::new(
            profiles_store_path.with_file_name("downloads.json"),
        );
        let torrents = crate::torrent::TorrentManager::new(
            profiles_store_path.with_file_name("torrents.json"),
        );
        torrents.apply_preferences(loaded_prefs.torrent.clone());
        let adblock = crate::adblock::AdblockManager::new(Some(
            profiles_store_path.with_file_name("adblock_engine.dat"),
        ));
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        history.set_retention_days(u64::from(loaded_prefs.history_retention_days), now_ms);
        let _ = std::fs::create_dir_all(&profiles_dir);
        let _ = std::fs::create_dir_all(&ephemeral_dir);
        cleanup_stale_ephemeral_dirs(&ephemeral_dir);
        Self {
            profiles_dir,
            ephemeral_dir,
            downloads_dir,
            prefs_path,
            profiles_store_path,
            profile_names_path,
            workspaces_path,
            bookmarks_path,
            preferences: Mutex::new(loaded_prefs),
            history,
            bookmarks,
            passwords,
            lock,
            lock_load_error,
            downloads,
            torrents,
            adblock,
            site_permissions: Mutex::new(HashMap::new()),
        }
    }

    /// Returns the effective download directory (user-configured override or OS default).
    pub fn effective_downloads_dir(&self) -> PathBuf {
        let custom = self
            .preferences
            .lock()
            .unwrap()
            .downloads_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        custom.unwrap_or_else(|| self.downloads_dir.clone())
    }

    /// Returns the cached per-profile site-permissions store, loading it
    /// from disk on first use. A corrupt store file is surfaced on stderr
    /// and replaced with an empty (prompt-again) store; decisions are
    /// never silently treated as allowed.
    pub fn site_permissions_for(
        &self,
        profile_id: &str,
    ) -> Arc<Mutex<crate::site_permissions::SitePermissionsStore>> {
        let mut cache = self.site_permissions.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(store) = cache.get(profile_id) {
            return store.clone();
        }
        let path = crate::profile::profile_data_dir(&self.profiles_dir, profile_id)
            .join("site_permissions.json");
        let store = match crate::site_permissions::SitePermissionsStore::load(&path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("ERROR memuat izin situs: {e}");
                crate::site_permissions::SitePermissionsStore::empty(path)
            }
        };
        let store = Arc::new(Mutex::new(store));
        cache.insert(profile_id.to_string(), store.clone());
        store
    }
}

/// Removes leftover per-tab Ephemeral temp directories from prior crashes.
pub fn cleanup_stale_ephemeral_dirs(ephemeral_dir: &std::path::Path) {
    if let Ok(entries) = std::fs::read_dir(ephemeral_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let _ = std::fs::remove_dir_all(p);
            }
        }
    }
}

/// Sums working-set RAM across tabs without double-counting shared `browser_pid` processes.
pub fn compute_dedup_memory_mb(tabs: &[TabEntry]) -> u64 {
    let mut seen_pids = std::collections::HashSet::new();
    let mut total = 0_u64;
    for tab in tabs {
        if let (Some(pid), Some(mb)) = (tab.browser_pid, tab.memory_mb) {
            if seen_pids.insert(pid) {
                total = total.saturating_add(mb);
            }
        }
    }
    total
}

/// Loads saved preferences from disk, falling back to defaults only when
/// the file is missing. A corrupt file is quarantined and the last-good
/// backup restored when available (see crate::persist).
pub fn load_preferences(path: &Path) -> AppPreferences {
    match crate::persist::load_json_with_recovery(path) {
        Ok(Some(prefs)) => prefs,
        Ok(None) => AppPreferences::default(),
        Err(e) => {
            eprintln!("ERROR memuat preferensi: {e}");
            AppPreferences::default()
        }
    }
}

/// Persists preferences to disk.
pub fn save_preferences(path: &Path, prefs: &AppPreferences) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    crate::persist::write_atomic_with_backup(path, json.as_bytes())
        .map_err(|e| format!("Gagal menyimpan preferensi: {e}"))
}

/// Extracts the first `http://` or `https://` URL argument passed on launch.
pub fn extract_cli_url(argv: &[String]) -> Option<String> {
    argv.iter().skip(1).find_map(|arg| {
        let trimmed = arg.trim();
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            url::Url::parse(trimmed).ok().map(|u| u.to_string())
        } else {
            None
        }
    })
}

/// Extracts the first navigable external launch target (`http://`, `https://`, `file:///`,
/// or a local `.html`/`.htm` path) passed via CLI arguments, skipping argv[0] and flags.
pub fn extract_cli_launch_target(argv: &[String]) -> Option<String> {
    argv.iter().skip(1).find_map(|arg| parse_cli_launch_arg(arg))
}

fn parse_cli_launch_arg(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() || trimmed.starts_with('-') {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("file:///") {
        let parsed = url::Url::parse(trimmed).ok()?;
        return Some(parsed.to_string());
    }
    if lower.contains("://") || lower.starts_with("javascript:") || lower.starts_with("data:") {
        return None;
    }
    let p = std::path::Path::new(trimmed);
    if !crate::media_viewer::is_browser_viewable_file(p) {
        return None;
    }
    if p.is_absolute() {
        url::Url::from_file_path(p).ok().map(|u| u.to_string())
    } else if p.exists() {
        std::fs::canonicalize(p)
            .ok()
            .and_then(|abs| url::Url::from_file_path(abs).ok())
            .map(|u| u.to_string())
    } else {
        None
    }
}

/// Resolves the `(profile_id, is_ephemeral)` destination for opening an external link
/// according to the user's configured `ExternalLinkTarget`.
pub fn resolve_external_link_profile(
    target: ExternalLinkTarget,
    default_profile: (String, bool),
    active_profile: Option<(String, bool)>,
) -> (String, bool) {
    match target {
        ExternalLinkTarget::DefaultProfile => default_profile,
        ExternalLinkTarget::ActiveProfile => active_profile.unwrap_or(default_profile),
        ExternalLinkTarget::Ephemeral => ("ephemeral".to_string(), true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn saves_and_loads_preferences_cleanly() {
        let path = std::env::temp_dir()
            .join(format!("roletab_prefs_{}", Uuid::new_v4().simple()))
            .join("prefs.json");
        assert_eq!(load_preferences(&path), AppPreferences::default());

        let updated = AppPreferences {
            theme: ThemeMode::Light,
            language: Language::En,
            default_profile: Some("admin".to_string()),
            group_downloads_by_profile: false,
            downloads_dir: Some("D:\\Downloads".to_string()),
            sleep_idle_minutes: 30,
            ui_density: UiDensity::Compact,
            accent_color: Some("#6d28d9".to_string()),
            save_history: false,
            history_retention_days: 30,
            save_passwords: false,
            segmented_downloads_enabled: true,
            download_threads: 8,
            open_downloaded_media_in_tab: false,
            torrent: TorrentPreferences::default(),
            sound_volume: 65,
            sound_muted: true,
            auto_lock_minutes: 15,
            app_mode: AppMode::Developer,
            external_link_target: ExternalLinkTarget::Ephemeral,
            cache_limit_mb: 128,
            adblock: crate::adblock::AdblockPreferences {
                enabled: false,
                cosmetic_enabled: false,
                level: crate::adblock::AdblockLevel::Standard,
                whitelist: vec!["example.com".to_string()],
            },
            search_engine: crate::omnibox::SearchEngine::DuckDuckGo,
            session_restore_enabled: true,
        };
        save_preferences(&path, &updated).unwrap();
        assert_eq!(load_preferences(&path), updated);
        assert!(AppPreferences::default().adblock.enabled);
        assert!(AppPreferences::default().adblock.cosmetic_enabled);
        assert!(!AppPreferences::default().group_downloads_by_profile);
        assert_eq!(AppPreferences::default().downloads_dir, None);
        assert_eq!(AppPreferences::default().sound_volume, 100);
        assert!(!AppPreferences::default().sound_muted);
        assert_eq!(AppPreferences::default().auto_lock_minutes, 0);
        assert_eq!(AppPreferences::default().app_mode, AppMode::Casual);
        assert_eq!(AppPreferences::default().cache_limit_mb, 0);
        assert_eq!(
            AppPreferences::default().search_engine,
            crate::omnibox::SearchEngine::Google
        );
        assert!(!AppPreferences::default().session_restore_enabled);

        // Backward-compatibility: legacy preferences.json without appMode defaults to Casual
        std::fs::write(&path, r#"{"theme":"dark","language":"id"}"#).unwrap();
        let legacy = load_preferences(&path);
        assert_eq!(legacy.theme, ThemeMode::Dark);
        assert_eq!(legacy.app_mode, AppMode::Casual);
        assert_eq!(legacy.cache_limit_mb, 0);

        assert_eq!(format_cache_limit_label(0), "Nonaktif");
        assert_eq!(format_cache_limit_label(64), "64 MB");
        assert_eq!(format_cache_limit_label(128), "128 MB");
        assert_eq!(format_cache_limit_label(256), "256 MB");
        assert_eq!(format_cache_limit_label(512), "512 MB");
        assert_eq!(normalize_cache_limit_mb(999), 0);

        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn preferences_cycles_follow_consistent_multi_os_rules() {
        let mut p = AppPreferences::default();
        assert_eq!(p.cycle_theme(), ThemeMode::Dark);
        assert_eq!(p.cycle_theme(), ThemeMode::Light);
        assert_eq!(p.cycle_theme(), ThemeMode::HighContrast);
        assert_eq!(p.cycle_theme(), ThemeMode::System);

        assert_eq!(p.cycle_density(), UiDensity::Compact);
        assert_eq!(p.cycle_density(), UiDensity::Comfortable);

        assert_eq!(p.sleep_idle_minutes, 15);
        assert_eq!(p.cycle_sleep_idle_minutes(), 30);
        assert_eq!(p.cycle_sleep_idle_minutes(), 60);
        assert_eq!(p.cycle_sleep_idle_minutes(), 0);
        assert_eq!(p.cycle_sleep_idle_minutes(), 5);
        assert_eq!(p.download_threads, 4);
        assert_eq!(p.cycle_download_threads(), 8);
        assert_eq!(p.cycle_download_threads(), 1);
        assert_eq!(p.cycle_download_threads(), 4);

        assert_eq!(p.history_retention_days, 90);
        assert_eq!(p.cycle_history_retention_days(), 0);
        assert_eq!(p.cycle_history_retention_days(), 7);
        assert_eq!(p.cycle_history_retention_days(), 30);

        assert_eq!(p.set_sound_volume(150), 100);
        assert_eq!(p.set_sound_volume(0), 0);
        assert_eq!(p.effective_audio_state(), (0, true));
        p.set_sound_volume(40);
        assert_eq!(p.effective_audio_state(), (40, false));
        p.sound_muted = true;
        assert_eq!(p.effective_audio_state(), (40, true));

        assert_eq!(p.auto_lock_minutes, 0);
        assert_eq!(p.cycle_auto_lock_minutes(), 5);
        assert_eq!(p.cycle_auto_lock_minutes(), 15);
        assert_eq!(p.cycle_auto_lock_minutes(), 30);
        assert_eq!(p.cycle_auto_lock_minutes(), 60);
        assert_eq!(p.cycle_auto_lock_minutes(), 0);
    }

    #[test]
    fn parses_custom_sound_volume_input_with_bounds() {
        assert_eq!(parse_sound_volume_input("0"), Ok(0));
        assert_eq!(parse_sound_volume_input(" 42% "), Ok(42));
        assert_eq!(parse_sound_volume_input("100"), Ok(100));
        assert!(parse_sound_volume_input("").is_err());
        assert!(parse_sound_volume_input("-5").is_err());
        assert!(parse_sound_volume_input("101").is_err());
        assert!(parse_sound_volume_input("abc").is_err());
    }

    #[test]
    fn compute_dedup_memory_mb_avoids_double_counting_shared_browser_pids() {
        let mk = |id: &str, pid: Option<u32>, mb: Option<u64>| TabEntry {
            id: id.into(),
            window_label: "main".into(),
            profile_id: "p1".into(),
            profile_key: "Admin".into(),
            profile_color: "#b91c1c".into(),
            is_ephemeral: false,
            is_sleeping: false,
            is_pinned: false,
            is_playing_audio: false,
            browser_pid: pid,
            memory_mb: mb,
            zoom_factor: 1.0,
            crash_kind: None,
            last_active_at: 0,
            can_go_back: false,
            can_go_forward: false,
            is_loading: false,
            has_cert_warning: false,
            favicon_url: None,
            title: id.into(),
            url: "https://example.com".into(),
        };
        let tabs = vec![
            mk("t1", Some(100), Some(150)),
            mk("t2", Some(100), Some(150)),
            mk("t3", Some(200), Some(90)),
        ];
        assert_eq!(compute_dedup_memory_mb(&tabs), 240);
    }

    #[test]
    fn extracts_valid_cli_url_and_ignores_exe_path_or_flags() {
        let argv = vec![
            "C:\\RoleTab\\roletab.exe".to_string(),
            "--flag".to_string(),
            "https://app.example.com/login?role=admin".to_string(),
        ];
        assert_eq!(
            extract_cli_url(&argv),
            Some("https://app.example.com/login?role=admin".to_string())
        );

        let no_url = vec!["C:\\RoleTab\\roletab.exe".to_string(), "not-a-url".to_string()];
        assert_eq!(extract_cli_url(&no_url), None);

        let html_args = vec![
            "C:\\Program Files\\Browserin\\browserin.exe".to_string(),
            "--flag".to_string(),
            "C:\\Users\\QA\\Documents\\report test.html".to_string(),
        ];
        assert_eq!(
            extract_cli_launch_target(&html_args),
            Some("file:///C:/Users/QA/Documents/report%20test.html".to_string())
        );

        let blocked_args = vec![
            "browserin.exe".to_string(),
            "javascript:alert(1)".to_string(),
            "C:\\Users\\QA\\script.exe".to_string(),
            "C:\\Users\\QA\\run.ps1".to_string(),
        ];
        assert_eq!(extract_cli_launch_target(&blocked_args), None);

        let pdf_args = vec![
            "browserin.exe".to_string(),
            "C:\\Users\\QA\\Documents\\Dokumen Uji.pdf".to_string(),
        ];
        assert_eq!(
            extract_cli_launch_target(&pdf_args),
            Some("file:///C:/Users/QA/Documents/Dokumen%20Uji.pdf".to_string())
        );

        let vid_args = vec![
            "browserin.exe".to_string(),
            "C:\\Videos\\clip.mp4".to_string(),
        ];
        assert_eq!(
            extract_cli_launch_target(&vid_args),
            Some("file:///C:/Videos/clip.mp4".to_string())
        );

        // Backward compatibility for legacy preferences JSON without openDownloadedMediaInTab
        let legacy: AppPreferences = serde_json::from_str(
            r#"{"theme":"dark","language":"id"}"#,
        )
        .unwrap();
        assert!(legacy.open_downloaded_media_in_tab);
    }

    #[test]
    fn resolves_external_link_profile_across_targets() {
        let def = ("prof-default".to_string(), false);
        let active = ("prof-admin".to_string(), false);
        assert_eq!(
            resolve_external_link_profile(ExternalLinkTarget::DefaultProfile, def.clone(), Some(active.clone())),
            def
        );
        assert_eq!(
            resolve_external_link_profile(ExternalLinkTarget::ActiveProfile, def.clone(), Some(active.clone())),
            active
        );
        assert_eq!(
            resolve_external_link_profile(ExternalLinkTarget::ActiveProfile, def.clone(), None),
            def
        );
        assert_eq!(
            resolve_external_link_profile(ExternalLinkTarget::Ephemeral, def, Some(active)),
            ("ephemeral".to_string(), true)
        );
    }

    #[test]
    fn filters_dev_tools_and_gates_features_by_app_mode() {
        assert!(!feature_allowed_in_mode(AppMode::Casual, DevFeature::DeveloperToolbox));
        assert!(!feature_allowed_in_mode(AppMode::Casual, DevFeature::DualView));
        assert!(!feature_allowed_in_mode(AppMode::Casual, DevFeature::MobileSimulator));
        assert!(!feature_allowed_in_mode(AppMode::Casual, DevFeature::DevTools));
        assert!(feature_allowed_in_mode(AppMode::Developer, DevFeature::DeveloperToolbox));
        assert!(feature_allowed_in_mode(AppMode::Developer, DevFeature::DualView));
        assert!(feature_allowed_in_mode(AppMode::Developer, DevFeature::MobileSimulator));
        assert!(feature_allowed_in_mode(AppMode::Developer, DevFeature::DevTools));

        assert_eq!(filter_dev_tools("").len(), DEV_TOOL_CATALOG.len());
        let dv = filter_dev_tools("dual");
        assert_eq!(dv.len(), 1);
        assert_eq!(dv[0].id, DevToolId::DualView);
        let ms = filter_dev_tools("gps");
        assert_eq!(ms.len(), 1);
        assert_eq!(ms[0].id, DevToolId::MobileSimulator);
        let dt = filter_dev_tools("INSPEKTOR");
        assert_eq!(dt.len(), 1);
        assert_eq!(dt[0].id, DevToolId::DevTools);
        assert!(filter_dev_tools("tidak-ada-tool-ini").is_empty());
    }
}

