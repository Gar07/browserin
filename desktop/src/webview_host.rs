//! Pure Rust `webview2-com` host for isolated per-profile & ephemeral WebView2 controllers,
//! navigation events, favicons, OAuth popups, downloads, memory metrics, and suspend/resume.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use roletab_core::adblock::AdblockManager;
use roletab_core::downloads::{probe_http_download, resolve_unique_download_path, HttpProbeInfo};
use roletab_core::mobile_sim::{
    build_device_metrics_cdp_json, build_emulated_media_cdp_json, build_geolocation_cdp_json,
    build_user_agent_cdp_json, MobileSimConfig,
};
use roletab_core::responsive::{
    build_apply_click_script, build_apply_input_script, build_apply_scroll_script,
    build_dom_sync_hook_script, build_scroll_hook_script, PaneRole, ANDROID_MOBILE_USER_AGENT,
};
use roletab_core::state::{CoreContext, DownloadStatus, TabCrashKind};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, GetAvailableCoreWebView2BrowserVersionString,
    ICoreWebView2, ICoreWebView2Controller, ICoreWebView2Controller2, ICoreWebView2CookieList,
    ICoreWebView2Deferral, ICoreWebView2DownloadOperation, ICoreWebView2DownloadStartingEventArgs,
    ICoreWebView2Environment, ICoreWebView2Environment10, ICoreWebView2Environment5, ICoreWebView2Environment9,
    ICoreWebView2CreateCoreWebView2ControllerCompletedHandler,
    ICoreWebView2EnvironmentOptions, ICoreWebView2GetFaviconCompletedHandler,
    ICoreWebView2PermissionRequestedEventArgs2,
    ICoreWebView2Profile2, ICoreWebView2Settings2, ICoreWebView2Settings4, ICoreWebView2_11,
    ICoreWebView2_13, ICoreWebView2_15, ICoreWebView2_2, ICoreWebView2_3, ICoreWebView2_4,
    ICoreWebView2_8, COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
    COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
    COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED, COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED,
    COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS, COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED,
    COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, COREWEBVIEW2_KEY_EVENT_KIND,
    COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
    COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION, COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
    COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PERMISSION_STATE_DENY,
    COREWEBVIEW2_PROCESS_FAILED_KIND,
    COREWEBVIEW2_WEB_ERROR_STATUS,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
};
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler,
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, BrowserProcessExitedEventHandler,
    BytesReceivedChangedEventHandler, CallDevToolsProtocolMethodCompletedHandler,
    ClearBrowsingDataCompletedHandler,
    ContainsFullScreenElementChangedEventHandler,
    ContextMenuRequestedEventHandler, CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, CustomItemSelectedEventHandler,
    DocumentTitleChangedEventHandler, DownloadStartingEventHandler, ExecuteScriptCompletedHandler,
    FaviconChangedEventHandler,
    FocusChangedEventHandler, GetCookiesCompletedHandler, HistoryChangedEventHandler,
    IsDocumentPlayingAudioChangedEventHandler, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    PermissionRequestedEventHandler, ProcessFailedEventHandler,
    SourceChangedEventHandler, StateChangedEventHandler, TrySuspendCompletedHandler,
    WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
};
use windows::core::{implement, w, Interface, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::{IStream, STATSTG, STATFLAG_NONAME};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetSystemMetrics,
    GetWindowLongPtrW, IDNO, IDYES, IsWindow, LoadImageW, MB_ICONQUESTION,
    MB_YESNOCANCEL, MessageBoxW, PostMessageW, RegisterClassExW, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, GWLP_USERDATA, HICON, HWND_TOP, IMAGE_ICON, LR_DEFAULTCOLOR,
    SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_SHOW,
    WM_APP, WM_CLOSE, WM_NCDESTROY, WM_SIZE, WNDCLASSEXW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

mod create;
mod download_ops;
mod env;
mod helpers;
mod popup;
mod tab;
mod tab_sim;
mod wire;
mod wire_adblock;
mod wire_bridge;
mod wire_downloads;
mod wire_popup;

pub(crate) use create::create_tab_webview;
pub(crate) use download_ops::{
    attach_webview_download_op, spawn_fetch_torrent_with_cookies, DownloadDispatchPrefs,
    PendingWebViewDownload,
};
pub(crate) use env::EnvCache;
pub(crate) use helpers::{check_webview2_runtime, map_accelerator_key, read_process_memory_mb};

pub(crate) const WM_APP_EVENT: u32 = WM_APP + 42;

#[derive(Debug)]
pub(crate) enum AppEvent {
    WebViewCreated {
        tab_id: String,
        pid: u32,
    },
    WebViewInitFailed {
        tab_id: String,
        error: String,
    },
    NavStarting {
        tab_id: String,
    },
    SourceChanged {
        tab_id: String,
        url: String,
        can_back: bool,
        can_fwd: bool,
    },
    HistoryChanged {
        tab_id: String,
        can_back: bool,
        can_fwd: bool,
    },
    NavCompleted {
        tab_id: String,
        url: String,
        can_back: bool,
        can_fwd: bool,
        pid: u32,
        success: bool,
        cert_warning: bool,
    },
    TitleChanged {
        tab_id: String,
        title: String,
    },
    FaviconBytes {
        tab_id: String,
        uri: Option<String>,
        png: Vec<u8>,
    },
    AudioChanged {
        tab_id: String,
        playing: bool,
    },
    ProcessFailed {
        tab_id: String,
        kind: TabCrashKind,
    },
    EnvProcessExited {
        data_dir: String,
    },
    PasswordCaptured {
        tab_id: String,
        origin: String,
        username: String,
        password: String,
    },
    /// Page text extracted by a shell-requested script for the AI
    /// assistant (untrusted page input; length-capped in the handler).
    AiPageText {
        tab_id: String,
        title: String,
        url: String,
        text: String,
        has_selection: bool,
    },
    /// Streaming state reported by the hidden AI text controller's
    /// poller script (generator `browserinText` API).
    AiTextState {
        status: String,
        output: String,
        /// Generator page API (`window.browserinText`) exists.
        ready: bool,
        /// Generator AI plugin (`root.generateText`) is callable.
        plugin: bool,
        /// `location.href` in the AI controller (diagnostics).
        href: String,
        /// `window.generatorPublicId` in the AI controller.
        public_id: String,
        /// `navigator.webdriver === true` in the AI controller (the
        /// Perchance shell's direct-view escape hatch diagnostic).
        webdriver: bool,
    },
    /// Image generation state reported by the hidden AI image
    /// controller's poller script (generator `#statusEl` data-state).
    AiImageState {
        status: String,
        /// Generator page API (`window.imgGen`) exists.
        ready: bool,
        /// Generator AI plugin (`root.generateImage`) is ready.
        plugin: bool,
        /// Finished data URLs, when the shell poll observed `done`.
        images: Vec<String>,
        /// `location.href` in the AI controller (diagnostics).
        href: String,
        /// `window.generatorPublicId` in the AI controller.
        public_id: String,
        /// `navigator.webdriver === true` in the AI controller.
        webdriver: bool,
        /// Generator status-line text + plugin iframe count
        /// (diagnostics for a generation stuck in `generating`).
        note: String,
    },
    /// Finished image generation: data URLs from the image generator
    /// page (`window.imgGen.getImages()`), length-capped in the handler.
    AiImageDone {
        status: String,
        images: Vec<String>,
    },
    NewTabRequested {
        source_tab_id: String,
        url: String,
    },
    OpenLinkInProfile {
        profile_id: String,
        is_ephemeral: bool,
        url: String,
    },
    ExternalLaunchTarget(String),
    DiskCacheCleared {
        profile_id: String,
    },
    DownloadStarted {
        dl_id: String,
        tab_id: String,
        profile_id: String,
        profile_name: String,
        profile_color: String,
        is_ephemeral: bool,
        url: String,
        file_name: String,
        path: String,
        total_bytes: Option<u64>,
    },
    DownloadProbeFinished {
        dl_id: String,
        probe: Result<HttpProbeInfo, String>,
        cookie_header: Option<String>,
        user_agent: Option<String>,
    },
    DownloadProgress {
        dl_id: String,
        received: u64,
        total: Option<u64>,
    },
    DownloadFinished {
        dl_id: String,
        status: DownloadStatus,
        error: Option<String>,
    },
    DownloadListChanged,
    Accelerator {
        action: String,
    },
    SuggestPicked {
        index: usize,
    },
    MenuPicked {
        id: String,
    },
    PopupDismissed,
    DrawerAction {
        action: crate::drawer::DrawerAction,
        anchor_x: i32,
        anchor_y: i32,
    },
    DrawerTooltipChanged {
        tooltip: Option<(String, String, i32, i32)>,
    },
    DrawerHistoryQuery(String),
    DrawerBookmarkQuery(String),
    DrawerProfileQuery(String),
    DrawerDownloadQuery(String),
    DrawerDevToolsQuery(String),
    AdblockStatsChanged {
        tab_id: String,
        blocked_count: u64,
    },
    AdblockQuickAction(String),
    ManualDownloadReady {
        tab_id: String,
        profile_id: String,
        profile_name: String,
        profile_color: String,
        is_ephemeral: bool,
        url: String,
        target_dir: PathBuf,
        file_name_override: Option<String>,
        threads: u8,
        cookie_header: Option<String>,
        user_agent: Option<String>,
        proxy_url: Option<String>,
    },
    TorrentMagnetRequested {
        tab_id: String,
        uri: String,
    },
    ExternalSchemeRequested {
        url: String,
    },
    TorrentUrlFetched {
        profile_id: String,
        profile_name: String,
        profile_color: String,
        is_ephemeral: bool,
        url: String,
        target_dir: PathBuf,
        confirm_before_start: bool,
        proxy_url: Option<String>,
        result: Result<Vec<u8>, String>,
    },
    UpdateChecked(roletab_core::updater::UpdateCheckResult),
    UpdateDownloadProgress {
        bytes: u64,
        total: Option<u64>,
        percent: Option<u8>,
    },
    UpdateReadyToInstall(PathBuf),
    UpdateError(String),
    ScrollSynced {
        tab_id: String,
        pane: PaneRole,
        ratio: f64,
    },
    InputSynced {
        tab_id: String,
        pane: PaneRole,
        payload_json: String,
    },
    ClickSynced {
        tab_id: String,
        pane: PaneRole,
        payload_json: String,
    },
    FullScreenChanged {
        ctrl_key: String,
        is_fullscreen: bool,
    },
}

pub(crate) fn mobile_ctrl_key(tab_id: &str) -> String {
    format!("{tab_id}::mobile")
}

pub(crate) fn split_ctrl_key(raw: &str) -> (&str, PaneRole) {
    if let Some(base) = raw.strip_suffix("::mobile") {
        (base, PaneRole::Mobile)
    } else {
        (raw, PaneRole::Desktop)
    }
}

pub(crate) fn post_event(hwnd: HWND, tx: &Sender<AppEvent>, ev: AppEvent) {
    let _ = tx.send(ev);
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_APP_EVENT, WPARAM(0), LPARAM(0));
    }
}


#[derive(Clone)]
pub(crate) struct TabWebView {
    pub controller: ICoreWebView2Controller,
    pub core: ICoreWebView2,
    dev_hooks_installed: Rc<Cell<bool>>,
    dual_view_active: Rc<Cell<bool>>,
    user_nav_expected: Rc<RefCell<HashSet<String>>>,
    adblock_script_id: Rc<RefCell<Option<String>>>,
    geo_override_active: Rc<Cell<bool>>,
}

/// Controller keys for the hidden (headless) AI generator controllers.
/// They live in the same controllers map as tab controllers but are
/// never in `tabs`, never laid out by `layout_children`, and are kept
/// invisible with 1x1 bounds.
pub(crate) const AI_TEXT_CTRL_ID: &str = "ai-hidden-text";
pub(crate) const AI_IMAGE_CTRL_ID: &str = "ai-hidden-image";

#[derive(Clone)]
pub(crate) struct TabSpawnParams {
    pub tab_id: String,
    pub profile_id: String,
    pub profile_name: String,
    pub profile_color: String,
    pub is_ephemeral: bool,
    pub data_dir: String,
    pub proxy_url: Option<String>,
    pub initial_url: String,
    pub download_prefs_provider: std::sync::Arc<dyn Fn(&str) -> DownloadDispatchPrefs>,
    pub bounds: RECT,
    pub visible: bool,
    pub zoom_factor: f64,
    pub bg_color: (u8, u8, u8),
    pub mobile_emulation: Option<(u32, u32, bool)>,
    pub mobile_sim: Option<MobileSimConfig>,
    pub install_dev_hooks: bool,
    pub core: Arc<CoreContext>,
}

/// Simple continuous-refill token bucket used to rate-limit messages
/// arriving from web pages via `postMessage`
/// (see `docs/WEBVIEW_BRIDGE.md`): every page message is untrusted input,
/// so a hostile page must not be able to flood the shell with events.
struct BridgeTokenBucket {
    tokens: f64,
    burst: f64,
    refill_per_sec: f64,
    last: Instant,
}

impl BridgeTokenBucket {
    fn new(burst: f64, refill_per_sec: f64) -> Self {
        Self {
            tokens: burst,
            burst,
            refill_per_sec,
            last: Instant::now(),
        }
    }

    fn allow(&mut self, now: Instant) -> bool {
        let elapsed = now.duration_since(self.last).as_secs_f64();
        self.last = now;
        self.tokens = (self.tokens + elapsed * self.refill_per_sec).min(self.burst);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{map_accelerator_key, BridgeTokenBucket};
    use std::time::{Duration, Instant};

    #[test]
    fn maps_f11_and_core_browser_accelerators() {
        assert_eq!(map_accelerator_key(0x7A, false, false, false), Some("toggle_fullscreen"));
        assert_eq!(map_accelerator_key(0x7A, true, false, false), None);
        assert_eq!(map_accelerator_key(0x74, false, false, false), Some("reload_tab"));
        assert_eq!(map_accelerator_key(0x7B, false, false, false), Some("toggle_devtools"));
        assert_eq!(map_accelerator_key(0x4C, true, true, false), Some("lock_browser"));
        assert_eq!(map_accelerator_key(0x4D, true, true, false), Some("toggle_mobile_sim"));
        assert_eq!(map_accelerator_key(0x44, true, false, false), Some("toggle_bookmark_modal"));
        assert_eq!(map_accelerator_key(0x42, true, true, false), Some("toggle_bookmarks_drawer"));
        // Audit item 14/15 additions.
        assert_eq!(map_accelerator_key(0x54, true, true, false), Some("reopen_closed_tab"));
        assert_eq!(map_accelerator_key(0x54, true, false, false), Some("new_tab"));
        assert_eq!(map_accelerator_key(0x25, false, false, true), Some("nav_back"));
        assert_eq!(map_accelerator_key(0x27, false, false, true), Some("nav_forward"));
        assert_eq!(map_accelerator_key(0x22, true, false, false), Some("next_tab"));
        assert_eq!(map_accelerator_key(0x21, true, false, false), Some("prev_tab"));
    }

    #[test]
    fn bridge_token_bucket_bursts_then_rate_limits_and_refills() {
        let now = Instant::now();
        let mut bucket = BridgeTokenBucket::new(2.0, 10.0);
        bucket.last = now;
        assert!(bucket.allow(now));
        assert!(bucket.allow(now));
        assert!(!bucket.allow(now), "burst exhausted");
        // 200ms at 10 tokens/sec refills 2 tokens, capped at burst.
        assert!(bucket.allow(now + Duration::from_millis(200)));
        assert!(bucket.allow(now + Duration::from_millis(200)));
        assert!(!bucket.allow(now + Duration::from_millis(200)));
    }
}

