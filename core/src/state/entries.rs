use super::*;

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