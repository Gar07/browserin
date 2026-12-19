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

mod prefs_impl;
mod entries;
mod context;
#[cfg(test)]
mod tests;
pub use entries::{compute_idle_sleep_candidates, compute_next_zoom, DownloadEngineKind, DownloadEntry, DownloadStatus, TabCrashKind, TabEntry};
pub use context::{CoreContext, cleanup_stale_ephemeral_dirs, compute_dedup_memory_mb, load_preferences, save_preferences, extract_cli_url, extract_cli_launch_target, resolve_external_link_profile};
pub use prefs_impl::parse_sound_volume_input;