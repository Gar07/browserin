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

static REG_WEBPOPUP: OnceLock<()> = OnceLock::new();

struct WebPopupState {
    ctrl: RefCell<Option<ICoreWebView2Controller>>,
}

unsafe extern "system" fn webpopup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WebPopupState;
    match msg {
        WM_SIZE => {
            if !ptr.is_null() {
                let st = &*ptr;
                if let Some(ctrl) = st.ctrl.borrow().as_ref() {
                    let mut cr = RECT::default();
                    let _ = GetClientRect(hwnd, &mut cr);
                    let _ = ctrl.SetBounds(cr);
                    let _ = ctrl.NotifyParentWindowPositionChanged();
                }
            }
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_NCDESTROY => {
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let boxed = Box::from_raw(ptr as *mut WebPopupState);
                let taken = boxed.ctrl.borrow_mut().take();
                if let Some(ctrl) = taken {
                    let _ = ctrl.Close();
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn ensure_webpopup_class() {
    REG_WEBPOPUP.get_or_init(|| unsafe {
        let hinst: windows::Win32::Foundation::HINSTANCE =
            GetModuleHandleW(None).unwrap_or_default().into();
        let icon_big = LoadImageW(
            Some(hinst),
            PCWSTR(std::ptr::without_provenance::<u16>(1)),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
            LR_DEFAULTCOLOR,
        )
        .ok()
        .map(|h| HICON(h.0))
        .unwrap_or_default();
        let icon_sm = LoadImageW(
            Some(hinst),
            PCWSTR(std::ptr::without_provenance::<u16>(1)),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        )
        .ok()
        .map(|h| HICON(h.0))
        .unwrap_or(icon_big);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(webpopup_wnd_proc),
            hInstance: hinst,
            hIcon: icon_big,
            hIconSm: icon_sm,
            hCursor: crate::d2d::arrow_cursor(),
            lpszClassName: w!("BrowserinWebPopupClass"),
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

pub const WM_APP_EVENT: u32 = WM_APP + 42;

#[derive(Debug)]
pub enum AppEvent {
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

pub fn mobile_ctrl_key(tab_id: &str) -> String {
    format!("{tab_id}::mobile")
}

pub fn split_ctrl_key(raw: &str) -> (&str, PaneRole) {
    if let Some(base) = raw.strip_suffix("::mobile") {
        (base, PaneRole::Mobile)
    } else {
        (raw, PaneRole::Desktop)
    }
}

pub fn post_event(hwnd: HWND, tx: &Sender<AppEvent>, ev: AppEvent) {
    let _ = tx.send(ev);
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_APP_EVENT, WPARAM(0), LPARAM(0));
    }
}

fn read_webview_user_agent(wv: &ICoreWebView2) -> Option<String> {
    unsafe {
        let settings = wv.Settings().ok()?;
        let s2 = settings.cast::<ICoreWebView2Settings2>().ok()?;
        let mut raw_ua = PWSTR::null();
        if s2.UserAgent(&mut raw_ua).is_ok() && !raw_ua.is_null() {
            let s = take_pwstr(raw_ua);
            if !s.is_empty() { Some(s) } else { None }
        } else {
            None
        }
    }
}

fn cookie_header_from_list(list_opt: Option<ICoreWebView2CookieList>) -> Option<String> {
    let list = list_opt?;
    unsafe {
        let mut cnt = 0_u32;
        if list.Count(&mut cnt).is_err() || cnt == 0 {
            return None;
        }
        let mut pairs = Vec::with_capacity(cnt as usize);
        for i in 0..cnt {
            if let Ok(ck) = list.GetValueAtIndex(i) {
                let mut r_n = PWSTR::null();
                let mut r_v = PWSTR::null();
                if ck.Name(&mut r_n).is_ok() && ck.Value(&mut r_v).is_ok() {
                    let n = take_pwstr(r_n);
                    let v = take_pwstr(r_v);
                    if !n.is_empty() {
                        pairs.push(format!("{n}={v}"));
                    }
                }
            }
        }
        if pairs.is_empty() { None } else { Some(pairs.join("; ")) }
    }
}

pub fn check_webview2_runtime() -> Result<String, String> {
    let mut raw = PWSTR::null();
    let hr = unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut raw) };
    if hr.is_err() || raw.is_null() {
        return Err(
            "Microsoft Edge WebView2 Runtime tidak ditemukan.\nSilakan pasang WebView2 Runtime dari Microsoft."
                .to_string(),
        );
    }
    let ver = take_pwstr(raw);
    roletab_core::runtime_check::validate_webview2_version(
        &ver,
        roletab_core::runtime_check::MIN_WEBVIEW2_MAJOR,
    )?;
    Ok(ver)
}

pub fn read_process_memory_mb(pid: u32) -> Option<u64> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut pmc = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        let ok = GetProcessMemoryInfo(handle, &mut pmc, pmc.cb).is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        if ok {
            Some((pmc.WorkingSetSize as u64) / (1024 * 1024))
        } else {
            None
        }
    }
}

pub fn map_accelerator_key(vk: u32, ctrl: bool, shift: bool, alt: bool) -> Option<&'static str> {
    // Audit item 14 keyboard audit additions: Alt+Arrow navigation and
    // Ctrl+PageUp/PageDown tab switching (work from page focus too).
    if alt && !ctrl {
        return match vk {
            0x25 => Some("nav_back"),    // Alt+Left
            0x27 => Some("nav_forward"), // Alt+Right
            _ => None,
        };
    }
    if vk == 0x74 && !ctrl && !shift {
        return Some("reload_tab");
    }
    if vk == 0x7A && !ctrl && !shift {
        return Some("toggle_fullscreen");
    }
    if vk == 0x7B && !ctrl && !shift {
        return Some("toggle_devtools");
    }
    if !ctrl {
        return None;
    }
    match (vk, shift) {
        (0x54, false) => Some("new_tab"),
        (0x54, true) => Some("reopen_closed_tab"),
        (0x57, false) => Some("close_tab"),
        (0x4E, false) => Some("new_window"),
        (0x4E, true) => Some("new_ephemeral_tab"),
        (0x4C, false) => Some("focus_address_bar"),
        (0x4C, true) => Some("lock_browser"),
        (0x52, false) => Some("reload_tab"),
        (0x46, false) => Some("find_in_page"),
        (0x48, false) => Some("open_history"),
        (0x44, false) => Some("toggle_bookmark_modal"),
        (0x42, true) => Some("toggle_bookmarks_drawer"),
        (0x4D, true) => Some("toggle_mobile_sim"),
        (0x09, false) => Some("next_tab"),
        (0x09, true) => Some("prev_tab"),
        (0x21, _) => Some("prev_tab"), // Ctrl+PageUp
        (0x22, _) => Some("next_tab"), // Ctrl+PageDown
        (0xBB, _) | (0x6B, _) => Some("zoom_in"),
        (0xBD, _) | (0x6D, _) => Some("zoom_out"),
        (0x30, false) | (0x60, false) => Some("zoom_reset"),
        _ => None,
    }
}

fn classify_crash(code: i32) -> TabCrashKind {
    match code {
        0 => TabCrashKind::BrowserProcessExited,
        2 => TabCrashKind::RenderProcessUnresponsive,
        _ => TabCrashKind::RenderProcessExited,
    }
}

#[implement(ICoreWebView2GetFaviconCompletedHandler)]
struct FaviconBytesHandler {
    tab_id: String,
    uri: Option<String>,
    hwnd: HWND,
    tx: Sender<AppEvent>,
}

impl webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2GetFaviconCompletedHandler_Impl
    for FaviconBytesHandler_Impl
{
    fn Invoke(
        &self,
        error_code: windows::core::HRESULT,
        favicon_stream: windows::core::Ref<'_, IStream>,
    ) -> windows::core::Result<()> {
        if error_code.is_err() {
            return Ok(());
        }
        let Some(stream) = favicon_stream.as_ref() else {
            return Ok(());
        };
        let mut bytes = Vec::new();
        unsafe {
            let mut stat = STATSTG::default();
            if stream.Stat(&mut stat, STATFLAG_NONAME).is_ok() {
                let len = (stat.cbSize as usize).min(512 * 1024);
                bytes.resize(len, 0);
                let mut read = 0_u32;
                let _ = stream.Read(bytes.as_mut_ptr() as *mut _, len as u32, Some(&mut read)).ok();
                bytes.truncate(read as usize);
            }
        }
        if !bytes.is_empty() {
            post_event(
                self.hwnd,
                &self.tx,
                AppEvent::FaviconBytes {
                    tab_id: self.tab_id.clone(),
                    uri: self.uri.clone(),
                    png: bytes,
                },
            );
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct TabWebView {
    pub controller: ICoreWebView2Controller,
    pub core: ICoreWebView2,
    dev_hooks_installed: Rc<Cell<bool>>,
    dual_view_active: Rc<Cell<bool>>,
    user_nav_expected: Rc<RefCell<HashSet<String>>>,
    adblock_script_id: Rc<RefCell<Option<String>>>,
    geo_override_active: Rc<Cell<bool>>,
}

impl TabWebView {
    pub fn set_bounds(&self, rect: RECT, visible: bool) {
        unsafe {
            let _ = self.controller.SetBounds(rect);
            let _ = self.controller.SetIsVisible(visible);
            if visible {
                let _ = self.controller.NotifyParentWindowPositionChanged();
            }
        }
    }

    pub fn set_background_color(&self, r: u8, g: u8, b: u8) {
        if let Ok(c2) = self.controller.cast::<ICoreWebView2Controller2>() {
            let _ = unsafe {
                c2.SetDefaultBackgroundColor(webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_COLOR {
                    A: 255,
                    R: r,
                    G: g,
                    B: b,
                })
            };
        }
    }

    pub fn focus(&self) {
        unsafe {
            let _ = self.controller.MoveFocus(
                webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC,
            );
        }
    }

    pub fn navigate(&self, url: &str) {
        // `file:` navigations requested by Browserin's own UI (omnibox,
        // Open File menu, local media) are recorded so the NavigationStarting
        // policy can distinguish them from page-initiated `file:` loads
        // (audit item 8). Entries are consumed by that handler.
        if roletab_core::navigation_policy::scheme_of(url).as_deref() == Some("file") {
            self.user_nav_expected.borrow_mut().insert(url.to_string());
        }
        let w = windows::core::HSTRING::from(url);
        unsafe {
            let _ = self.core.Navigate(&w);
        }
    }

    pub fn set_dual_view_active(&self, active: bool) {
        self.dual_view_active.set(active);
    }

    pub fn go_back(&self) {
        unsafe {
            let _ = self.core.GoBack();
        }
    }

    pub fn go_forward(&self) {
        unsafe {
            let _ = self.core.GoForward();
        }
    }

    pub fn reload(&self) {
        unsafe {
            let _ = self.core.Reload();
        }
    }

    pub fn stop(&self) {
        unsafe {
            let _ = self.core.Stop();
        }
    }

    pub fn open_devtools(&self) {
        unsafe {
            let _ = self.core.OpenDevToolsWindow();
        }
    }

    pub fn exit_dom_fullscreen(&self) {
        let script = windows::core::HSTRING::from(
            "if (document.fullscreenElement && document.exitFullscreen) { document.exitFullscreen().catch(function(){}); }",
        );
        unsafe {
            let _ = self.core.ExecuteScript(&script, None);
        }
    }

    pub fn sync_adblock_shield(&self, prefs: &roletab_core::adblock::AdblockPreferences) {
        if let Some(old_id) = self.adblock_script_id.borrow_mut().take() {
            let old_w = windows::core::HSTRING::from(old_id);
            unsafe {
                let _ = self.core.RemoveScriptToExecuteOnDocumentCreated(&old_w);
            }
        }
        let shield_src = AdblockManager::build_popup_shield_script(prefs);
        let shield_w = windows::core::HSTRING::from(shield_src);
        let id_slot = self.adblock_script_id.clone();
        let done_h = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |hr, id| {
            if hr.is_ok() {
                let s = id.to_string();
                if !s.is_empty() {
                    *id_slot.borrow_mut() = Some(s);
                }
            }
            Ok(())
        }));
        let cfg_json = serde_json::json!({
            "enabled": prefs.enabled,
            "aggressive": prefs.level == roletab_core::adblock::AdblockLevel::Aggressive,
            "whitelist": prefs.whitelist,
        })
        .to_string();
        let update_w = windows::core::HSTRING::from(format!(
            "if (typeof window.__brAbUpdate === 'function') window.__brAbUpdate({cfg_json});"
        ));
        unsafe {
            let _ = self.core.AddScriptToExecuteOnDocumentCreated(&shield_w, &done_h);
            let _ = self.core.ExecuteScript(&update_w, None);
        }
    }

    pub fn ensure_dev_hooks(&self, pane_role: PaneRole) {
        if self.dev_hooks_installed.get() {
            return;
        }
        self.dev_hooks_installed.set(true);
        let post_js = "function(m){ if (window.chrome && window.chrome.webview) window.chrome.webview.postMessage(m); }";
        let scroll_src = build_scroll_hook_script(post_js, pane_role);
        let dom_src = build_dom_sync_hook_script(post_js, pane_role);
        let scroll_script = windows::core::HSTRING::from(scroll_src);
        let dom_script = windows::core::HSTRING::from(dom_src);
        unsafe {
            let _ = self.core.AddScriptToExecuteOnDocumentCreated(&scroll_script, None);
            let _ = self.core.AddScriptToExecuteOnDocumentCreated(&dom_script, None);
            let _ = self.core.ExecuteScript(&scroll_script, None);
            let _ = self.core.ExecuteScript(&dom_script, None);
        }
    }

    pub fn set_zoom(&self, factor: f64) {
        unsafe {
            let _ = self.controller.SetZoomFactor(factor);
        }
    }

    pub fn find_in_page(&self, query: &str) {
        if query.is_empty() {
            return;
        }
        let escaped = serde_json::to_string(query).unwrap_or_else(|_| "\"\"".into());
        let script = windows::core::HSTRING::from(format!("window.find({escaped}, false, false, true);"));
        unsafe {
            let _ = self.core.ExecuteScript(&script, None);
        }
    }

    /// Fire-and-forget script execution in the top frame (results, if
    /// needed, come back through the WebMessageReceived bridge).
    pub fn execute_script(&self, src: &str) {
        let script = windows::core::HSTRING::from(src);
        unsafe {
            let _ = self.core.ExecuteScript(&script, None);
        }
    }

    /// Registers `src` to run at document creation on every future
    /// navigation of this controller (before any page script).
    pub fn install_document_script(&self, src: &str) {
        let script = windows::core::HSTRING::from(src);
        unsafe {
            let _ = self.core.AddScriptToExecuteOnDocumentCreated(&script, None);
        }
    }

    /// Enables Chromium focus emulation on this controller: the
    /// page behaves as focused/visible for timer-throttling,
    /// requestAnimationFrame and IntersectionObserver purposes
    /// even though the controller is a hidden 1x1 surface. The
    /// hidden AI controllers need this — the text-to-image
    /// plugin polls its generation job with page timers, which
    /// Chromium otherwise throttles to near-stillness in an
    /// occluded 1x1 WebView2, leaving image generation stuck
    /// at "generating" forever.
    pub fn enable_focus_emulation(&self) {
        self.call_cdp(
            "Emulation.setFocusEmulationEnabled",
            r#"{"enabled":true}"#,
        );
    }

    /// Runs `src` and posts the parsed JSON result back as an
    /// `AiTextState`/`AiImageState` event (selected by the result's
    /// `kind` field). Used by the shell-side AI poller: driving the
    /// poll from the shell (Win32 timer) instead of an in-page
    /// `setInterval` keeps status flowing even when Chromium
    /// throttles timers in the hidden 1x1 AI controllers.
    pub fn execute_script_with_result(&self, src: &str, hwnd: HWND, tx: Sender<AppEvent>) {
        let script = windows::core::HSTRING::from(src);
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |_hr, result| {
            // webview2-com delivers the script result as a String
            // (already converted from the native PWSTR).
            let text = result;
            // ExecuteScript results are JSON: a returned string is a
            // quoted JSON string; a returned object is raw JSON text.
            let outer: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
            let inner = match outer.as_str() {
                Some(s) => serde_json::from_str::<serde_json::Value>(s).unwrap_or(serde_json::Value::Null),
                None => outer,
            };
            let cap = |s: &str, n: usize| -> String { s.chars().take(n).collect() };
            match inner["kind"].as_str() {
                Some("ai_text_poll") => {
                    post_event(
                        hwnd,
                        &tx,
                        AppEvent::AiTextState {
                            status: cap(inner["status"].as_str().unwrap_or(""), 32),
                            output: cap(inner["output"].as_str().unwrap_or(""), 100_000),
                            ready: inner["ready"].as_bool().unwrap_or(false),
                            plugin: inner["plugin"].as_bool().unwrap_or(false),
                            href: cap(inner["href"].as_str().unwrap_or(""), 300),
                            public_id: cap(inner["publicId"].as_str().unwrap_or(""), 64),
                            webdriver: inner["webdriver"].as_bool().unwrap_or(false),
                        },
                    );
                }
                Some("ai_image_poll") => {
                    let mut images: Vec<String> = Vec::new();
                    if let Some(arr) = inner["images"].as_array() {
                        for item in arr.iter().take(8) {
                            let s = item.as_str().unwrap_or("");
                            if !s.is_empty() {
                                images.push(cap(s, 3_000_000));
                            }
                        }
                    }
                    post_event(
                        hwnd,
                        &tx,
                        AppEvent::AiImageState {
                            status: cap(inner["status"].as_str().unwrap_or(""), 32),
                            ready: inner["ready"].as_bool().unwrap_or(false),
                            plugin: inner["plugin"].as_bool().unwrap_or(false),
                            images,
                            href: cap(inner["href"].as_str().unwrap_or(""), 300),
                            public_id: cap(inner["publicId"].as_str().unwrap_or(""), 64),
                            webdriver: inner["webdriver"].as_bool().unwrap_or(false),
                            note: cap(inner["note"].as_str().unwrap_or(""), 96),
                        },
                    );
                }
                _ => {}
            }
            Ok(())
        }));
        unsafe {
            let _ = self.core.ExecuteScript(&script, Some(&handler));
        }
    }

    /// Autofills saved credentials strictly when `location.origin` matches `expected_origin`.
    pub fn fill_credentials(&self, expected_origin: &str, username: &str, password: &str) {
        let script_src = roletab_core::passwords::build_autofill_script(
            expected_origin,
            username,
            password,
        );
        let script = windows::core::HSTRING::from(script_src);
        unsafe {
            let _ = self.core.ExecuteScript(&script, None);
        }
    }

    fn call_cdp(&self, method: &str, params_json: &str) {
        let m = windows::core::HSTRING::from(method);
        let p = windows::core::HSTRING::from(params_json);
        let _ = unsafe { self.core.CallDevToolsProtocolMethod(&m, &p, None) };
    }

    fn capture_default_desktop_ua(&self) -> Option<&'static str> {
        static DEFAULT_DESKTOP_UA: OnceLock<String> = OnceLock::new();
        if let Some(cached) = DEFAULT_DESKTOP_UA.get() {
            return Some(cached.as_str());
        }
        if let Ok(settings) = unsafe { self.core.Settings() } {
            if let Ok(s2) = settings.cast::<ICoreWebView2Settings2>() {
                let mut raw_ua = PWSTR::null();
                if unsafe { s2.UserAgent(&mut raw_ua) }.is_ok() && !raw_ua.is_null() {
                    let current = take_pwstr(raw_ua);
                    if !current.is_empty() && current != ANDROID_MOBILE_USER_AGENT {
                        let _ = DEFAULT_DESKTOP_UA.set(current);
                    }
                }
            }
        }
        DEFAULT_DESKTOP_UA.get().map(String::as_str)
    }

    fn set_settings_user_agent(&self, ua: &str) {
        if let Ok(settings) = unsafe { self.core.Settings() } {
            if let Ok(s2) = settings.cast::<ICoreWebView2Settings2>() {
                let w = windows::core::HSTRING::from(ua);
                let _ = unsafe { s2.SetUserAgent(&w) };
            }
        }
    }

    /// Configures responsive mobile device emulation (viewport metrics, touch, optional User-Agent)
    /// via CDP and `ICoreWebView2Settings2` so mobile layout renders 1:1 cleanly.
    pub fn set_mobile_emulation(&self, width: u32, height: u32, use_mobile_ua: bool) {
        let orig_ua = self.capture_default_desktop_ua();
        if use_mobile_ua {
            self.set_settings_user_agent(ANDROID_MOBILE_USER_AGENT);
        } else if let Some(orig) = orig_ua {
            self.set_settings_user_agent(orig);
        }

        let metrics_json = serde_json::json!({
            "width": width.max(240),
            "height": height.max(320),
            "deviceScaleFactor": 2.0,
            "mobile": true,
            "fitWindow": false
        })
        .to_string();
        self.call_cdp("Emulation.setDeviceMetricsOverride", &metrics_json);

        let touch_json = serde_json::json!({
            "enabled": true,
            "maxTouchPoints": 5
        })
        .to_string();
        self.call_cdp("Emulation.setTouchEmulationEnabled", &touch_json);
    }

    /// Applies standalone Complete Mobile Simulation overrides via WebView2 CDP:
    /// device metrics, orientation, touch + mouse-to-touch, User-Agent + Client Hints,
    /// CSS media features, and GPS geolocation coordinates.
    pub fn apply_mobile_simulation(&self, cfg: &MobileSimConfig, scale: f32) {
        let orig_ua = self.capture_default_desktop_ua();
        self.geo_override_active.set(cfg.geo.is_overriding());

        if let Some(ov) = build_user_agent_cdp_json(cfg) {
            self.set_settings_user_agent(&ov.user_agent);
            self.call_cdp("Emulation.setUserAgentOverride", &ov.cdp_json);
        } else if let Some(orig) = orig_ua {
            self.set_settings_user_agent(orig);
            let reset_ua = serde_json::json!({ "userAgent": orig }).to_string();
            self.call_cdp("Emulation.setUserAgentOverride", &reset_ua);
        }

        self.call_cdp("Emulation.resetPageScaleFactor", "{}");
        self.call_cdp(
            "Emulation.setDeviceMetricsOverride",
            &build_device_metrics_cdp_json(cfg, scale),
        );
        self.call_cdp(
            "Emulation.setTouchEmulationEnabled",
            &serde_json::json!({ "enabled": true, "maxTouchPoints": 5 }).to_string(),
        );
        self.call_cdp(
            "Emulation.setEmitTouchEventsForMouse",
            &serde_json::json!({ "enabled": true, "configuration": "mobile" }).to_string(),
        );
        self.call_cdp(
            "Emulation.setEmulatedMedia",
            &build_emulated_media_cdp_json(cfg.color_scheme, true),
        );
        if let Some(geo_json) = build_geolocation_cdp_json(&cfg.geo) {
            self.call_cdp("Emulation.setGeolocationOverride", &geo_json);
        } else {
            self.call_cdp("Emulation.clearGeolocationOverride", "{}");
        }
    }

    /// Ensures active Mobile Sim device metrics have finished committing via CDP before
    /// reloading the page, preventing scale/clipping races on toggle OFF -> ON.
    pub fn reload_after_mobile_simulation_sync(&self, cfg: &MobileSimConfig, scale: f32) {
        let m = windows::core::HSTRING::from("Emulation.setDeviceMetricsOverride");
        let p = windows::core::HSTRING::from(build_device_metrics_cdp_json(cfg, scale));
        let core_c = self.core.clone();
        let cb = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_hr, _res| {
            unsafe {
                let _ = core_c.Reload();
            }
            Ok(())
        }));
        if unsafe { self.core.CallDevToolsProtocolMethod(&m, &p, Some(&cb)) }.is_err() {
            self.reload();
        }
    }

    /// Clears standalone Mobile Simulation CDP overrides and restores Desktop defaults.
    pub fn clear_mobile_simulation(&self) {
        self.geo_override_active.set(false);
        self.call_cdp("Emulation.resetPageScaleFactor", "{}");
        self.call_cdp("Emulation.clearDeviceMetricsOverride", "{}");
        self.call_cdp(
            "Emulation.setTouchEmulationEnabled",
            &serde_json::json!({ "enabled": false, "maxTouchPoints": 0 }).to_string(),
        );
        self.call_cdp(
            "Emulation.setEmitTouchEventsForMouse",
            &serde_json::json!({ "enabled": false }).to_string(),
        );
        self.call_cdp(
            "Emulation.setEmulatedMedia",
            &serde_json::json!({ "media": "", "features": [] }).to_string(),
        );
        self.call_cdp("Emulation.clearGeolocationOverride", "{}");
        if let Some(orig) = self.capture_default_desktop_ua() {
            self.set_settings_user_agent(orig);
            let reset_ua = serde_json::json!({ "userAgent": orig }).to_string();
            self.call_cdp("Emulation.setUserAgentOverride", &reset_ua);
        }
    }

    pub fn apply_scroll_ratio(&self, ratio: f64) {
        let src = build_apply_scroll_script(ratio);
        let script = windows::core::HSTRING::from(src);
        unsafe {
            let _ = self.core.ExecuteScript(&script, None);
        }
    }

    pub fn apply_input_sync(&self, payload_json: &str) {
        let src = build_apply_input_script(payload_json);
        let script = windows::core::HSTRING::from(src);
        unsafe {
            let _ = self.core.ExecuteScript(&script, None);
        }
    }

    pub fn apply_click_sync(&self, payload_json: &str) {
        let src = build_apply_click_script(payload_json);
        let script = windows::core::HSTRING::from(src);
        unsafe {
            let _ = self.core.ExecuteScript(&script, None);
        }
    }

    pub fn clear_browsing_data(&self) {
        unsafe {
            if let Ok(wv13) = self.core.cast::<ICoreWebView2_13>() {
                if let Ok(profile) = wv13.Profile() {
                    if let Ok(p2) = profile.cast::<ICoreWebView2Profile2>() {
                        let _ = p2.ClearBrowsingDataAll(None);
                    }
                }
            }
        }
    }

    /// Membersihkan disk/code cache WebView2 (`COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE`) tanpa menyentuh cookies/login.
    pub fn clear_disk_cache(&self, parent_hwnd: HWND, tx: Sender<AppEvent>, profile_id: String) -> bool {
        unsafe {
            let Ok(wv13) = self.core.cast::<ICoreWebView2_13>() else {
                return false;
            };
            let Ok(profile) = wv13.Profile() else {
                return false;
            };
            let Ok(p2) = profile.cast::<ICoreWebView2Profile2>() else {
                return false;
            };
            let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |_| {
                post_event(
                    parent_hwnd,
                    &tx,
                    AppEvent::DiskCacheCleared {
                        profile_id: profile_id.clone(),
                    },
                );
                Ok(())
            }));
            p2.ClearBrowsingData(COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE, &handler)
                .is_ok()
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn request_manual_download_with_session(
        &self,
        parent_hwnd: HWND,
        tx: Sender<AppEvent>,
        tab_id: String,
        profile_id: String,
        profile_name: String,
        profile_color: String,
        is_ephemeral: bool,
        url: String,
        target_dir: PathBuf,
        file_name_override: Option<String>,
        threads: u8,
        proxy_url: Option<String>,
    ) {
        let user_agent = read_webview_user_agent(&self.core);
        let cookie_sent = self
            .core
            .cast::<ICoreWebView2_2>()
            .ok()
            .and_then(|wv2| unsafe { wv2.CookieManager().ok() })
            .is_some_and(|cm| {
                let tx_c = tx.clone();
                let tid_c = tab_id.clone();
                let pid_c = profile_id.clone();
                let pname_c = profile_name.clone();
                let pcol_c = profile_color.clone();
                let url_c = url.clone();
                let dir_c = target_dir.clone();
                let f_c = file_name_override.clone();
                let ua_c = user_agent.clone();
                let px_c = proxy_url.clone();
                let handler = GetCookiesCompletedHandler::create(Box::new(move |_, list_opt| {
                    let cookie_header = cookie_header_from_list(list_opt);
                    post_event(
                        parent_hwnd,
                        &tx_c,
                        AppEvent::ManualDownloadReady {
                            tab_id: tid_c.clone(),
                            profile_id: pid_c.clone(),
                            profile_name: pname_c.clone(),
                            profile_color: pcol_c.clone(),
                            is_ephemeral,
                            url: url_c.clone(),
                            target_dir: dir_c.clone(),
                            file_name_override: f_c.clone(),
                            threads,
                            cookie_header,
                            user_agent: ua_c.clone(),
                            proxy_url: px_c.clone(),
                        },
                    );
                    Ok(())
                }));
                let url_w = windows::core::HSTRING::from(url.as_str());
                unsafe { cm.GetCookies(&url_w, &handler).is_ok() }
            });
        if !cookie_sent {
            post_event(
                parent_hwnd,
                &tx,
                AppEvent::ManualDownloadReady {
                    tab_id,
                    profile_id,
                    profile_name,
                    profile_color,
                    is_ephemeral,
                    url,
                    target_dir,
                    file_name_override,
                    threads,
                    cookie_header: None,
                    user_agent,
                    proxy_url,
                },
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn request_manual_torrent_with_session(
        &self,
        parent_hwnd: HWND,
        tx: Sender<AppEvent>,
        tab_id: String,
        profile_id: String,
        profile_name: String,
        profile_color: String,
        is_ephemeral: bool,
        url: String,
        target_dir: PathBuf,
        proxy_url: Option<String>,
        confirm_before_start: bool,
    ) {
        spawn_fetch_torrent_with_cookies(
            Some(&self.core),
            parent_hwnd,
            tx,
            tab_id,
            profile_id,
            profile_name,
            profile_color,
            is_ephemeral,
            url,
            target_dir,
            proxy_url,
            confirm_before_start,
        );
    }

    pub fn try_suspend(&self) {
        unsafe {
            let _ = self.controller.SetIsVisible(false);
            if let Ok(wv3) = self.core.cast::<ICoreWebView2_3>() {
                let handler = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
                let _ = wv3.TrySuspend(&handler);
            }
        }
    }

    pub fn resume(&self) {
        unsafe {
            if let Ok(wv3) = self.core.cast::<ICoreWebView2_3>() {
                let _ = wv3.Resume();
            }
        }
    }

    pub fn set_muted(&self, muted: bool) {
        unsafe {
            if let Ok(wv8) = self.core.cast::<ICoreWebView2_8>() {
                let _ = wv8.SetIsMuted(muted);
            }
        }
    }

    pub fn close(&self) {
        unsafe {
            let _ = self.controller.Close();
        }
    }
}

#[derive(Clone)]
pub struct DownloadDispatchPrefs {
    pub target_dir: PathBuf,
    pub segmented_enabled: bool,
    pub threads: u8,
    pub torrent_enabled: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_fetch_torrent_with_cookies(
    core_opt: Option<&ICoreWebView2>,
    parent_hwnd: HWND,
    tx: Sender<AppEvent>,
    tab_id: String,
    profile_id: String,
    profile_name: String,
    profile_color: String,
    is_ephemeral: bool,
    url: String,
    target_dir: PathBuf,
    proxy_url: Option<String>,
    confirm_before_start: bool,
) {
    let ua_opt = core_opt.and_then(read_webview_user_agent);
    let hwnd_raw = parent_hwnd.0 as isize;
    let launch_bg = move |cookie_hdr: Option<String>,
                          tx_bg: Sender<AppEvent>,
                          _tid_bg: String,
                          pid_bg: String,
                          pname_bg: String,
                          pcol_bg: String,
                          url_bg: String,
                          dir_bg: PathBuf,
                          ua_bg: Option<String>,
                          px_bg: Option<String>| {
        std::thread::spawn(move || {
            let res = roletab_core::torrent::fetch_torrent_url_bytes(
                &url_bg,
                cookie_hdr.as_deref(),
                ua_bg.as_deref(),
                px_bg.as_deref(),
            );
            post_event(
                HWND(hwnd_raw as *mut _),
                &tx_bg,
                AppEvent::TorrentUrlFetched {
                    profile_id: pid_bg,
                    profile_name: pname_bg,
                    profile_color: pcol_bg,
                    is_ephemeral,
                    url: url_bg,
                    target_dir: dir_bg,
                    confirm_before_start,
                    proxy_url: px_bg,
                    result: res,
                },
            );
        });
    };

    let cookie_dispatched = core_opt
        .and_then(|wv| wv.cast::<ICoreWebView2_2>().ok())
        .and_then(|wv2| unsafe { wv2.CookieManager().ok() })
        .is_some_and(|cm| {
            let tx_c = tx.clone();
            let tid_c = tab_id.clone();
            let pid_c = profile_id.clone();
            let pname_c = profile_name.clone();
            let pcol_c = profile_color.clone();
            let url_c = url.clone();
            let dir_c = target_dir.clone();
            let ua_c = ua_opt.clone();
            let px_c = proxy_url.clone();
            let lb = launch_bg;
            let handler = GetCookiesCompletedHandler::create(Box::new(move |_, list_opt| {
                let cookie_hdr = cookie_header_from_list(list_opt);
                lb(
                    cookie_hdr,
                    tx_c.clone(),
                    tid_c.clone(),
                    pid_c.clone(),
                    pname_c.clone(),
                    pcol_c.clone(),
                    url_c.clone(),
                    dir_c.clone(),
                    ua_c.clone(),
                    px_c.clone(),
                );
                Ok(())
            }));
            let url_w = windows::core::HSTRING::from(url.as_str());
            unsafe { cm.GetCookies(&url_w, &handler).is_ok() }
        });

    if !cookie_dispatched {
        launch_bg(
            None,
            tx,
            tab_id,
            profile_id,
            profile_name,
            profile_color,
            url,
            target_dir,
            ua_opt,
            proxy_url,
        );
    }
}

pub struct PendingWebViewDownload {
    pub args: ICoreWebView2DownloadStartingEventArgs,
    pub def: ICoreWebView2Deferral,
    pub op: ICoreWebView2DownloadOperation,
    pub tab_id: String,
    pub profile_id: String,
    pub profile_name: String,
    pub profile_color: String,
    pub is_ephemeral: bool,
    pub proxy_url: Option<String>,
    pub dl_url: String,
    pub target_dir: PathBuf,
    pub raw_name: String,
    pub threads: u8,
    pub total_bytes: Option<u64>,
}

pub struct EnvCache {
    envs: RefCell<HashMap<String, ICoreWebView2Environment>>,
    live_dirs: RefCell<HashSet<String>>,
    closing_envs: RefCell<HashMap<String, (ICoreWebView2Environment, i64)>>,
    pub pending_downloads: RefCell<HashMap<String, PendingWebViewDownload>>,
    pub webview_dl_ops: RefCell<HashMap<String, ICoreWebView2DownloadOperation>>,
}

impl EnvCache {
    pub fn new() -> Self {
        Self {
            envs: RefCell::new(HashMap::new()),
            live_dirs: RefCell::new(HashSet::new()),
            closing_envs: RefCell::new(HashMap::new()),
            pending_downloads: RefCell::new(HashMap::new()),
            webview_dl_ops: RefCell::new(HashMap::new()),
        }
    }

    pub fn pause_webview_download(&self, dl_id: &str) -> bool {
        if let Some(op) = self.webview_dl_ops.borrow().get(dl_id) {
            return unsafe { op.Pause().is_ok() };
        }
        false
    }

    pub fn resume_webview_download(&self, dl_id: &str) -> bool {
        if let Some(op) = self.webview_dl_ops.borrow().get(dl_id) {
            return unsafe { op.Resume().is_ok() };
        }
        false
    }

    pub fn cancel_webview_download(&self, dl_id: &str) -> bool {
        if let Some(op) = self.webview_dl_ops.borrow_mut().remove(dl_id) {
            return unsafe { op.Cancel().is_ok() };
        }
        false
    }

    pub fn is_live(&self, data_dir: &str) -> bool {
        self.live_dirs.borrow().contains(data_dir)
    }

    pub fn mark_exited(&self, data_dir: &str) {
        self.live_dirs.borrow_mut().remove(data_dir);
        self.invalidate(data_dir);
        if let Some((env, token)) = self.closing_envs.borrow_mut().remove(data_dir) {
            unsafe {
                if let Ok(env5) = env.cast::<ICoreWebView2Environment5>() {
                    let _ = env5.remove_BrowserProcessExited(token);
                }
            }
        }
    }

    pub fn invalidate(&self, data_dir: &str) {
        let prefix = format!("{data_dir}|");
        self.envs
            .borrow_mut()
            .retain(|k, _| !k.starts_with(&prefix));
    }

    pub fn clear_all(&self) {
        self.pending_downloads.borrow_mut().clear();
        self.webview_dl_ops.borrow_mut().clear();
        self.envs.borrow_mut().clear();
        self.live_dirs.borrow_mut().clear();
        for (_, (env, token)) in self.closing_envs.borrow_mut().drain() {
            unsafe {
                if let Ok(env5) = env.cast::<ICoreWebView2Environment5>() {
                    let _ = env5.remove_BrowserProcessExited(token);
                }
            }
        }
    }
}

/// Controller keys for the hidden (headless) AI generator controllers.
/// They live in the same controllers map as tab controllers but are
/// never in `tabs`, never laid out by `layout_children`, and are kept
/// invisible with 1x1 bounds.
pub const AI_TEXT_CTRL_ID: &str = "ai-hidden-text";
pub const AI_IMAGE_CTRL_ID: &str = "ai-hidden-image";

#[derive(Clone)]
pub struct TabSpawnParams {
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

const TRANSPARENT_GIF: [u8; 43] = [
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0xff, 0xff,
    0xff, 0x00, 0x00, 0x00, 0x21, 0xf9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00,
    0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3b,
];

fn map_webview_resource_type(ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
        "document"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET {
        "stylesheet"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE {
        "image"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT {
        "script"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT {
        "font"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA {
        "media"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
        || ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH
    {
        "xmlhttprequest"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING {
        "ping"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET {
        "websocket"
    } else {
        "other"
    }
}

pub fn create_tab_webview(
    parent_hwnd: HWND,
    tx: Sender<AppEvent>,
    env_cache: Rc<EnvCache>,
    controllers: Rc<RefCell<HashMap<String, TabWebView>>>,
    profiles_provider: Rc<dyn Fn() -> Vec<(String, String, bool)>>,
    params: TabSpawnParams,
) {
    let key = format!("{}|{}", params.data_dir, params.proxy_url.as_deref().unwrap_or(""));
    let cached_env = env_cache.envs.borrow().get(&key).cloned();
    if let Some(env) = cached_env {
        create_controller_with_env(
            parent_hwnd,
            tx,
            env_cache,
            env,
            controllers,
            profiles_provider,
            params,
        );
        return;
    }

    let data_w = windows::core::HSTRING::from(params.data_dir.as_str());
    let opts: Option<ICoreWebView2EnvironmentOptions> = params.proxy_url.as_ref().map(|proxy| {
        let o = CoreWebView2EnvironmentOptions::default();
        unsafe {
            o.set_additional_browser_arguments(format!("--proxy-server={proxy}"));
        }
        o.into()
    });

    let env_cache_c = env_cache.clone();
    let tx_err = tx.clone();
    let tab_id_err = params.tab_id.clone();
    let tx_cb_err = tx_err.clone();
    let tab_cb_err = tab_id_err.clone();

    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env_opt| {
        if hr.is_err() || env_opt.is_none() {
            post_event(
                parent_hwnd,
                &tx_cb_err,
                AppEvent::WebViewInitFailed {
                    tab_id: tab_cb_err.clone(),
                    error: format!("Gagal membuat environment WebView2: {hr:?}"),
                },
            );
            return Ok(());
        }
        let env = env_opt.unwrap();
        let data_dir_exit = params.data_dir.clone();
        unsafe {
            if let Ok(env5) = env.cast::<ICoreWebView2Environment5>() {
                if !env_cache_c.closing_envs.borrow().contains_key(&data_dir_exit) {
                    let tx_exit = tx.clone();
                    let dd = data_dir_exit.clone();
                    let exit_h = BrowserProcessExitedEventHandler::create(Box::new(move |_, _| {
                        post_event(
                            parent_hwnd,
                            &tx_exit,
                            AppEvent::EnvProcessExited {
                                data_dir: dd.clone(),
                            },
                        );
                        Ok(())
                    }));
                    let mut token = 0_i64;
                    if env5.add_BrowserProcessExited(&exit_h, &mut token).is_ok() {
                        env_cache_c
                            .closing_envs
                            .borrow_mut()
                            .insert(data_dir_exit.clone(), (env.clone(), token));
                        env_cache_c.live_dirs.borrow_mut().insert(data_dir_exit);
                    }
                }
            }
        }
        env_cache_c.envs.borrow_mut().insert(key.clone(), env.clone());
        create_controller_with_env(
            parent_hwnd,
            tx.clone(),
            env_cache_c.clone(),
            env,
            controllers.clone(),
            profiles_provider.clone(),
            params.clone(),
        );
        Ok(())
    }));

    unsafe {
        if let Err(e) = CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &data_w,
            opts.as_ref(),
            &handler,
        ) {
            post_event(
                parent_hwnd,
                &tx_err,
                AppEvent::WebViewInitFailed {
                    tab_id: tab_id_err,
                    error: e.to_string(),
                },
            );
        }
    }
}

/// Creates a WebView2 controller, honouring ephemeral in-private mode.
///
/// In-private mode is a *controller* option (`SetIsInPrivateModeEnabled`
/// via `ICoreWebView2Environment10::CreateCoreWebView2ControllerOptions`),
/// not an environment option. When in-private is requested but the
/// environment10 cast fails we fail closed instead of silently falling
/// back to a persistent controller that would write session data to disk.
fn create_controller_with_options(
    env: &ICoreWebView2Environment,
    hwnd: HWND,
    handler: &ICoreWebView2CreateCoreWebView2ControllerCompletedHandler,
    in_private: bool,
) -> windows::core::Result<()> {
    unsafe {
        match env.cast::<ICoreWebView2Environment10>() {
            Ok(env10) => {
                let opts = env10.CreateCoreWebView2ControllerOptions()?;
                opts.SetIsInPrivateModeEnabled(in_private)?;
                env10.CreateCoreWebView2ControllerWithOptions(hwnd, &opts, handler)
            }
            Err(_) => {
                if in_private {
                    Err(windows::core::Error::from(E_FAIL))
                } else {
                    env.CreateCoreWebView2Controller(hwnd, handler)
                }
            }
        }
    }
}

fn create_controller_with_env(
    parent_hwnd: HWND,
    tx: Sender<AppEvent>,
    env_cache: Rc<EnvCache>,
    env: ICoreWebView2Environment,
    controllers: Rc<RefCell<HashMap<String, TabWebView>>>,
    profiles_provider: Rc<dyn Fn() -> Vec<(String, String, bool)>>,
    params: TabSpawnParams,
) {
    let env_for_popup = env.clone();
    let tx_done = tx.clone();
    let tab_done = params.tab_id.clone();
    let tab_err_id = params.tab_id.clone();
    let is_ephemeral = params.is_ephemeral;

    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, ctrl_opt| {
        if hr.is_err() || ctrl_opt.is_none() {
            post_event(
                parent_hwnd,
                &tx_done,
                AppEvent::WebViewInitFailed {
                    tab_id: tab_done.clone(),
                    error: format!("Gagal membuat controller WebView2: {hr:?}"),
                },
            );
            return Ok(());
        }
        let controller = ctrl_opt.unwrap();
        let Ok(core) = (unsafe { controller.CoreWebView2() }) else {
            return Ok(());
        };

        if let Ok(c2) = controller.cast::<ICoreWebView2Controller2>() {
            let (r, g, b) = params.bg_color;
            let _ = unsafe {
                c2.SetDefaultBackgroundColor(webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_COLOR {
                    A: 255,
                    R: r,
                    G: g,
                    B: b,
                })
            };
        }

        let geo_flag = Rc::new(Cell::new(
            params.mobile_sim.as_ref().is_some_and(|m| m.enabled && m.geo.is_overriding()),
        ));
        let twv = TabWebView {
            controller: controller.clone(),
            core: core.clone(),
            dev_hooks_installed: Rc::new(Cell::new(params.install_dev_hooks)),
            dual_view_active: Rc::new(Cell::new(false)),
            user_nav_expected: Rc::new(RefCell::new(HashSet::new())),
            adblock_script_id: Rc::new(RefCell::new(None)),
            geo_override_active: geo_flag.clone(),
        };
        twv.set_bounds(params.bounds, params.visible);
        if let Some((mw, mh, use_ua)) = params.mobile_emulation {
            twv.set_mobile_emulation(mw, mh, use_ua);
        }
        if let Some(ref msim) = params.mobile_sim {
            if msim.enabled {
                twv.apply_mobile_simulation(msim, 1.0);
            }
        }
        if (params.zoom_factor - 1.0).abs() > 0.001 {
            twv.set_zoom(params.zoom_factor);
        }
        controllers.borrow_mut().insert(tab_done.clone(), twv.clone());

        let mut pid = 0_u32;
        unsafe {
            let _ = core.BrowserProcessId(&mut pid);
        }
        post_event(
            parent_hwnd,
            &tx_done,
            AppEvent::WebViewCreated {
                tab_id: tab_done.clone(),
                pid,
            },
        );

        let init_ab_prefs = params.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
        // Hidden AI helper controllers only ever load Perchance
        // generator/embed origins; keep them entirely out of the
        // adblock paths (network interception + cosmetic shield)
        // so a filter rule can never break their generation flow.
        if params.tab_id != AI_TEXT_CTRL_ID && params.tab_id != AI_IMAGE_CTRL_ID {
            let init_ab_prefs = params.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
            twv.sync_adblock_shield(&init_ab_prefs);
        }

        let site_permissions = if params.is_ephemeral {
            Arc::new(Mutex::new(
                roletab_core::site_permissions::SitePermissionsStore::in_memory(),
            ))
        } else {
            params.core.site_permissions_for(&params.profile_id)
        };
        wire_events(
            parent_hwnd,
            &controller,
            &core,
            &env_for_popup,
            &env_cache,
            &tx_done,
            profiles_provider.clone(),
            &params,
            geo_flag,
            twv.dev_hooks_installed.clone(),
            twv.dual_view_active.clone(),
            twv.user_nav_expected.clone(),
            site_permissions,
        );

        if !params.initial_url.is_empty() && params.initial_url != "about:blank" {
            twv.navigate(&params.initial_url);
        }
        Ok(())
    }));

    if let Err(e) = create_controller_with_options(&env, parent_hwnd, &handler, is_ephemeral) {
        post_event(
            parent_hwnd,
            &tx,
            AppEvent::WebViewInitFailed {
                tab_id: tab_err_id,
                error: e.to_string(),
            },
        );
    }
}

fn emit_webview_download_state(
    parent_hwnd: HWND,
    tx: &Sender<AppEvent>,
    ec_weak: &std::rc::Weak<EnvCache>,
    dl_id: &str,
    op: &ICoreWebView2DownloadOperation,
) {
    let mut st = COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED;
    unsafe {
        let _ = op.State(&mut st);
    }
    if st == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
        post_event(
            parent_hwnd,
            tx,
            AppEvent::DownloadFinished {
                dl_id: dl_id.to_string(),
                status: DownloadStatus::InProgress,
                error: None,
            },
        );
    } else if st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
        let mut rec = 0_i64;
        let mut tot = 0_i64;
        unsafe {
            let _ = op.BytesReceived(&mut rec);
            let _ = op.TotalBytesToReceive(&mut tot);
        }
        if rec > 0 || tot > 0 {
            post_event(
                parent_hwnd,
                tx,
                AppEvent::DownloadProgress {
                    dl_id: dl_id.to_string(),
                    received: rec.max(0) as u64,
                    total: if tot > 0 { Some(tot as u64) } else { None },
                },
            );
        }
        if let Some(ec) = ec_weak.upgrade() {
            ec.webview_dl_ops.borrow_mut().remove(dl_id);
        }
        post_event(
            parent_hwnd,
            tx,
            AppEvent::DownloadFinished {
                dl_id: dl_id.to_string(),
                status: DownloadStatus::Completed,
                error: None,
            },
        );
    } else if st == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
        let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED;
        unsafe {
            let _ = op.InterruptReason(&mut reason);
        }
        if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED {
            post_event(
                parent_hwnd,
                tx,
                AppEvent::DownloadFinished {
                    dl_id: dl_id.to_string(),
                    status: DownloadStatus::Paused,
                    error: None,
                },
            );
        } else {
            if let Some(ec) = ec_weak.upgrade() {
                ec.webview_dl_ops.borrow_mut().remove(dl_id);
            }
            let (status, err) = if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                (DownloadStatus::Cancelled, None)
            } else {
                (DownloadStatus::Failed, Some("Koneksi terputus".into()))
            };
            post_event(
                parent_hwnd,
                tx,
                AppEvent::DownloadFinished {
                    dl_id: dl_id.to_string(),
                    status,
                    error: err,
                },
            );
        }
    }
}

pub fn attach_webview_download_op(
    parent_hwnd: HWND,
    tx: Sender<AppEvent>,
    env_cache: &Rc<EnvCache>,
    dl_id: String,
    op: ICoreWebView2DownloadOperation,
) {
    env_cache
        .webview_dl_ops
        .borrow_mut()
        .insert(dl_id.clone(), op.clone());

    let mut t2: i64 = 0;
    let tx_p = tx.clone();
    let id_p = dl_id.clone();
    let prog_h = BytesReceivedChangedEventHandler::create(Box::new(move |op_opt, _| {
        if let Some(op) = op_opt {
            let mut rec = 0_i64;
            let mut tot = 0_i64;
            unsafe {
                let _ = op.BytesReceived(&mut rec);
                let _ = op.TotalBytesToReceive(&mut tot);
            }
            post_event(
                parent_hwnd,
                &tx_p,
                AppEvent::DownloadProgress {
                    dl_id: id_p.clone(),
                    received: rec.max(0) as u64,
                    total: if tot > 0 { Some(tot as u64) } else { None },
                },
            );
        }
        Ok(())
    }));
    unsafe {
        let _ = op.add_BytesReceivedChanged(&prog_h, &mut t2);
    }

    let ec_weak = Rc::downgrade(env_cache);
    let tx_s = tx.clone();
    let id_s = dl_id.clone();
    let state_h = StateChangedEventHandler::create(Box::new(move |op_opt, _| {
        if let Some(op) = op_opt {
            emit_webview_download_state(parent_hwnd, &tx_s, &ec_weak, &id_s, &op);
        }
        Ok(())
    }));
    unsafe {
        let _ = op.add_StateChanged(&state_h, &mut t2);
    }

    // Check synchronous completion race if op already finished before handlers attached
    let mut init_st = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
    unsafe {
        let _ = op.State(&mut init_st);
    }
    if init_st != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
        let ec_now = Rc::downgrade(env_cache);
        emit_webview_download_state(parent_hwnd, &tx, &ec_now, &dl_id, &op);
    }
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

#[allow(clippy::too_many_arguments)]
fn wire_events(
    parent_hwnd: HWND,
    controller: &ICoreWebView2Controller,
    core: &ICoreWebView2,
    env: &ICoreWebView2Environment,
    env_cache: &Rc<EnvCache>,
    tx: &Sender<AppEvent>,
    profiles_provider: Rc<dyn Fn() -> Vec<(String, String, bool)>>,
    params: &TabSpawnParams,
    geo_override_active: Rc<Cell<bool>>,
    dev_hooks_installed: Rc<Cell<bool>>,
    dual_view_active: Rc<Cell<bool>>,
    user_nav_expected: Rc<RefCell<HashSet<String>>>,
    site_permissions: Arc<Mutex<roletab_core::site_permissions::SitePermissionsStore>>,
) {
    let mut token: i64 = 0;
    let current_top_url = Rc::new(RefCell::new(params.initial_url.clone()));

    // Accelerator keys
    let tx_key = tx.clone();
    let key_handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| unsafe {
        let Some(args) = args else { return Ok(()) };
        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
        args.KeyEventKind(&mut kind)?;
        if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
            && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
        {
            return Ok(());
        }
        let mut vk = 0_u32;
        args.VirtualKey(&mut vk)?;
        let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
        let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
        let alt = GetKeyState(VK_MENU.0 as i32) < 0;
        if let Some(action) = map_accelerator_key(vk, ctrl, shift, alt) {
            let _ = args.SetHandled(true);
            post_event(
                parent_hwnd,
                &tx_key,
                AppEvent::Accelerator {
                    action: action.to_string(),
                },
            );
        }
        Ok(())
    }));
    unsafe {
        let _ = controller.add_AcceleratorKeyPressed(&key_handler, &mut token);
    }

    // Dismiss floating menus when user clicks inside WebView2 content
    let tx_focus = tx.clone();
    let focus_h = FocusChangedEventHandler::create(Box::new(move |_, _| {
        post_event(parent_hwnd, &tx_focus, AppEvent::PopupDismissed);
        Ok(())
    }));
    unsafe {
        let _ = controller.add_GotFocus(&focus_h, &mut token);
    }

    // NavigationStarting
    let tx_start = tx.clone();
    let tid_start = params.tab_id.clone();
    let pname_start = params.profile_name.clone();
    let dp_nav = params.download_prefs_provider.clone();
    let core_nav = params.core.clone();
    let top_url_nav = current_top_url.clone();
    let user_nav_start = user_nav_expected.clone();
    let start_h = NavigationStartingEventHandler::create(Box::new(move |_, args| unsafe {
        if let Some(args) = args {
            let mut raw_uri = PWSTR::null();
            if args.Uri(&mut raw_uri).is_ok() {
                let uri = take_pwstr(raw_uri);
                if dp_nav(&pname_start).torrent_enabled
                    && roletab_core::torrent::is_magnet_uri(&uri)
                {
                    let _ = args.SetCancel(true);
                    post_event(
                        parent_hwnd,
                        &tx_start,
                        AppEvent::TorrentMagnetRequested {
                            tab_id: tid_start.clone(),
                            uri,
                        },
                    );
                    return Ok(());
                }
                // Scheme policy (audit item 8): web pages may only navigate
                // the top frame to http/https/about/blob. `file:` requires a
                // user gesture or a Browserin-UI-initiated navigation (recorded
                // in `TabWebView::navigate`); data:/javascript:/... are always
                // cancelled; other external schemes need user confirmation.
                let mut is_user_init = BOOL::default();
                let _ = args.IsUserInitiated(&mut is_user_init);
                let is_expected = user_nav_start.borrow_mut().remove(&uri);
                match roletab_core::navigation_policy::decide_top_frame_navigation(
                    &uri,
                    is_user_init.as_bool(),
                    is_expected,
                ) {
                    roletab_core::navigation_policy::TopFrameDecision::Allow => {}
                    roletab_core::navigation_policy::TopFrameDecision::Cancel => {
                        let _ = args.SetCancel(true);
                        return Ok(());
                    }
                    roletab_core::navigation_policy::TopFrameDecision::ExternalPrompt => {
                        let _ = args.SetCancel(true);
                        post_event(
                            parent_hwnd,
                            &tx_start,
                            AppEvent::ExternalSchemeRequested { url: uri },
                        );
                        return Ok(());
                    }
                }
                *top_url_nav.borrow_mut() = uri.clone();
                let mut is_redir = BOOL::default();
                let _ = args.IsRedirected(&mut is_redir);
                let (base_id, pane_role) = split_ctrl_key(&tid_start);
                if pane_role == PaneRole::Desktop && !is_redir.as_bool() {
                    let ab = core_nav.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
                    core_nav.adblock.set_tab_context(base_id, &uri, &ab);
                    post_event(
                        parent_hwnd,
                        &tx_start,
                        AppEvent::AdblockStatsChanged {
                            tab_id: base_id.to_string(),
                            blocked_count: 0,
                        },
                    );
                }
            }
        }
        post_event(parent_hwnd, &tx_start, AppEvent::NavStarting { tab_id: tid_start.clone() });
        Ok(())
    }));
    unsafe {
        let _ = core.add_NavigationStarting(&start_h, &mut token);
    }

    // Ad Blocker network request interception (`WebResourceRequested`)
    if unsafe { core.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL) }.is_ok() {
        let tx_ab = tx.clone();
        let tid_ab = params.tab_id.clone();
        let core_ab = params.core.clone();
        let env_ab = env.clone();
        let top_url_ab = current_top_url.clone();
        let last_emit = Rc::new(Cell::new(Instant::now()));
        let wr_h = WebResourceRequestedEventHandler::create(Box::new(move |wv, args| unsafe {
            let Some(args) = args else { return Ok(()) };
            if tid_ab == AI_TEXT_CTRL_ID || tid_ab == AI_IMAGE_CTRL_ID {
                return Ok(());
            }
            let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
            if args.ResourceContext(&mut ctx).is_err()
                || ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
            {
                return Ok(());
            }
            let Ok(req) = args.Request() else { return Ok(()) };
            let mut raw_uri = PWSTR::null();
            if req.Uri(&mut raw_uri).is_err() {
                return Ok(());
            }
            let req_url = take_pwstr(raw_uri);
            let src_url = wv
                .and_then(|w| {
                    let mut raw_src = PWSTR::null();
                    if w.Source(&mut raw_src).is_ok() {
                        Some(take_pwstr(raw_src))
                    } else {
                        None
                    }
                })
                .filter(|s| !s.is_empty() && s != "about:blank")
                .unwrap_or_else(|| top_url_ab.borrow().clone());

            let (base_id, _) = split_ctrl_key(&tid_ab);
            let ab_prefs = core_ab.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
            let rtype = map_webview_resource_type(ctx);
            let check = core_ab
                .adblock
                .should_block_request(&ab_prefs, base_id, &req_url, &src_url, rtype);
            if check.blocked {
                let resp = if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE {
                    let stream = SHCreateMemStream(Some(&TRANSPARENT_GIF));
                    env_ab.CreateWebResourceResponse(
                        stream.as_ref(),
                        200,
                        w!("OK"),
                        w!("Content-Type: image/gif\r\nCache-Control: no-store"),
                    )
                } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT {
                    let stream = SHCreateMemStream(Some(b"/* blocked */"));
                    env_ab.CreateWebResourceResponse(
                        stream.as_ref(),
                        200,
                        w!("OK"),
                        w!("Content-Type: application/javascript; charset=utf-8\r\nCache-Control: no-store"),
                    )
                } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET {
                    let stream = SHCreateMemStream(Some(b""));
                    env_ab.CreateWebResourceResponse(
                        stream.as_ref(),
                        200,
                        w!("OK"),
                        w!("Content-Type: text/css; charset=utf-8\r\nCache-Control: no-store"),
                    )
                } else {
                    env_ab.CreateWebResourceResponse(
                        None::<&IStream>,
                        204,
                        w!("No Content"),
                        w!("Cache-Control: no-store"),
                    )
                };
                if let Ok(resp) = resp {
                    let _ = args.SetResponse(&resp);
                }
                let cnt = core_ab.adblock.tab_stats(base_id, &src_url, &ab_prefs).blocked_count;
                let now = Instant::now();
                if cnt <= 1 || now.duration_since(last_emit.get()).as_millis() >= 120 {
                    last_emit.set(now);
                    post_event(
                        parent_hwnd,
                        &tx_ab,
                        AppEvent::AdblockStatsChanged {
                            tab_id: base_id.to_string(),
                            blocked_count: cnt,
                        },
                    );
                }
            }
            Ok(())
        }));
        unsafe {
            let _ = core.add_WebResourceRequested(&wr_h, &mut token);
        }
    }

    // SourceChanged (captures both standard navigations AND SPA pushState URL changes)
    let tx_src = tx.clone();
    let tid_src = params.tab_id.clone();
    let src_h = SourceChangedEventHandler::create(Box::new(move |wv, _| unsafe {
        if let Some(wv) = wv {
            let mut raw = PWSTR::null();
            let mut back = BOOL::default();
            let mut fwd = BOOL::default();
            let _ = wv.CanGoBack(&mut back);
            let _ = wv.CanGoForward(&mut fwd);
            if wv.Source(&mut raw).is_ok() {
                post_event(
                    parent_hwnd,
                    &tx_src,
                    AppEvent::SourceChanged {
                        tab_id: tid_src.clone(),
                        url: take_pwstr(raw),
                        can_back: back.as_bool(),
                        can_fwd: fwd.as_bool(),
                    },
                );
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = core.add_SourceChanged(&src_h, &mut token);
    }

    // HistoryChanged
    let tx_hist = tx.clone();
    let tid_hist = params.tab_id.clone();
    let hist_h = HistoryChangedEventHandler::create(Box::new(move |wv, _| unsafe {
        if let Some(wv) = wv {
            let mut back = BOOL::default();
            let mut fwd = BOOL::default();
            let _ = wv.CanGoBack(&mut back);
            let _ = wv.CanGoForward(&mut fwd);
            post_event(
                parent_hwnd,
                &tx_hist,
                AppEvent::HistoryChanged {
                    tab_id: tid_hist.clone(),
                    can_back: back.as_bool(),
                    can_fwd: fwd.as_bool(),
                },
            );
        }
        Ok(())
    }));
    unsafe {
        let _ = core.add_HistoryChanged(&hist_h, &mut token);
    }

    // ContainsFullScreenElementChanged (HTML5 video/DOM fullscreen)
    let tx_fs = tx.clone();
    let tid_fs = params.tab_id.clone();
    let fs_h = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |wv, _| unsafe {
        if let Some(wv) = wv {
            let mut is_fs = BOOL::default();
            if wv.ContainsFullScreenElement(&mut is_fs).is_ok() {
                post_event(
                    parent_hwnd,
                    &tx_fs,
                    AppEvent::FullScreenChanged {
                        ctrl_key: tid_fs.clone(),
                        is_fullscreen: is_fs.as_bool(),
                    },
                );
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = core.add_ContainsFullScreenElementChanged(&fs_h, &mut token);
    }

    // NavigationCompleted
    let tx_done = tx.clone();
    let tid_done = params.tab_id.clone();
    let core_done = params.core.clone();
    let done_h = NavigationCompletedEventHandler::create(Box::new(move |wv, args| unsafe {
        let mut url = String::new();
        let mut back = BOOL::default();
        let mut fwd = BOOL::default();
        let mut pid = 0_u32;
        let mut is_ok = true;
        let mut cert_warn = false;
        if let Some(args) = args {
            let mut s = BOOL::default();
            let mut ws = COREWEBVIEW2_WEB_ERROR_STATUS::default();
            let _ = args.IsSuccess(&mut s);
            let _ = args.WebErrorStatus(&mut ws);
            is_ok = s.as_bool();
            cert_warn = !is_ok && (1..=5).contains(&ws.0);
        }
        if let Some(wv) = wv {
            let mut raw = PWSTR::null();
            if wv.Source(&mut raw).is_ok() {
                url = take_pwstr(raw);
            }
            let _ = wv.CanGoBack(&mut back);
            let _ = wv.CanGoForward(&mut fwd);
            let _ = wv.BrowserProcessId(&mut pid);
            if is_ok {
                if url.starts_with("file:///") {
                    if let Some(mk) = roletab_core::media_viewer::classify_local_media_url(&url) {
                        let theme_mode = core_done.preferences.lock().unwrap_or_else(|e| e.into_inner()).theme.clone();
                        let is_dark = crate::theme::palette_for(&theme_mode, None).is_dark;
                        let viewer_js = match mk {
                            roletab_core::media_viewer::LocalMediaKind::Image => {
                                Some(roletab_core::media_viewer::build_local_image_viewer_script(is_dark))
                            }
                            roletab_core::media_viewer::LocalMediaKind::Video => {
                                Some(roletab_core::media_viewer::build_local_media_player_script(is_dark, true))
                            }
                            roletab_core::media_viewer::LocalMediaKind::Audio => {
                                Some(roletab_core::media_viewer::build_local_media_player_script(is_dark, false))
                            }
                            roletab_core::media_viewer::LocalMediaKind::Pdf
                            | roletab_core::media_viewer::LocalMediaKind::Html => None,
                        };
                        if let Some(js) = viewer_js {
                            let w_js = windows::core::HSTRING::from(js);
                            let _ = wv.ExecuteScript(&w_js, None);
                        }
                    }
                } else if url.starts_with("http://") || url.starts_with("https://") {
                    let ab_prefs = core_done.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
                    if ab_prefs.enabled {
                        let host = roletab_core::adblock::extract_http_host(&url).unwrap_or_default();
                        let local_bypass = roletab_core::adblock::is_local_bypass_host(&host);
                        let site_wl = !host.is_empty()
                            && roletab_core::adblock::is_whitelisted(&host, &ab_prefs.whitelist);
                        if !local_bypass && !site_wl {
                            let css_opt = core_done.adblock.cosmetic_css_for_url(&ab_prefs, &url);
                            if css_opt.is_some() || ab_prefs.cosmetic_enabled {
                                let js = AdblockManager::build_cosmetic_inject_script(
                                    css_opt.as_deref().unwrap_or(""),
                                );
                                let w_js = windows::core::HSTRING::from(js);
                                let _ = wv.ExecuteScript(&w_js, None);
                            }
                        }
                    }
                    let (base_id, _) = split_ctrl_key(&tid_done);
                    let final_cnt = core_done.adblock.tab_stats(base_id, &url, &ab_prefs).blocked_count;
                    post_event(
                        parent_hwnd,
                        &tx_done,
                        AppEvent::AdblockStatsChanged {
                            tab_id: base_id.to_string(),
                            blocked_count: final_cnt,
                        },
                    );
                }
            }
        }
        post_event(
            parent_hwnd,
            &tx_done,
            AppEvent::NavCompleted {
                tab_id: tid_done.clone(),
                url,
                can_back: back.as_bool(),
                can_fwd: fwd.as_bool(),
                pid,
                success: is_ok,
                cert_warning: cert_warn,
            },
        );
        Ok(())
    }));
    unsafe {
        let _ = core.add_NavigationCompleted(&done_h, &mut token);
    }

    // DocumentTitleChanged
    let tx_title = tx.clone();
    let tid_title = params.tab_id.clone();
    let title_h = DocumentTitleChangedEventHandler::create(Box::new(move |wv, _| unsafe {
        if let Some(wv) = wv {
            let mut raw = PWSTR::null();
            if wv.DocumentTitle(&mut raw).is_ok() {
                post_event(
                    parent_hwnd,
                    &tx_title,
                    AppEvent::TitleChanged {
                        tab_id: tid_title.clone(),
                        title: take_pwstr(raw),
                    },
                );
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = core.add_DocumentTitleChanged(&title_h, &mut token);
    }

    // ProcessFailed
    let tx_crash = tx.clone();
    let tid_crash = params.tab_id.clone();
    let crash_h = ProcessFailedEventHandler::create(Box::new(move |_, args| unsafe {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        if let Some(args) = args {
            let _ = args.ProcessFailedKind(&mut kind);
        }
        post_event(
            parent_hwnd,
            &tx_crash,
            AppEvent::ProcessFailed {
                tab_id: tid_crash.clone(),
                kind: classify_crash(kind.0),
            },
        );
        Ok(())
    }));
    unsafe {
        let _ = core.add_ProcessFailed(&crash_h, &mut token);
    }

    // Site permissions (audit item 9): prompt per request, remember the
    // choice per origin per profile. Allow-once is never persisted, and a
    // geolocation grant caused by the Mobile Sim GPS spoof is allowed
    // without being recorded as the origin's real permission.
    let geo_flag_perm = geo_override_active;
    let site_perm_store = site_permissions;
    let top_url_perm = current_top_url.clone();
    let perm_h = PermissionRequestedEventHandler::create(Box::new(move |_, args| unsafe {
        if let Some(args) = args {
            let mut pkind = COREWEBVIEW2_PERMISSION_KIND::default();
            if args.PermissionKind(&mut pkind).is_err() {
                let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                return Ok(());
            }
            let kind_key = if pkind == COREWEBVIEW2_PERMISSION_KIND_CAMERA {
                "camera"
            } else if pkind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE {
                "microphone"
            } else if pkind == COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION {
                "geolocation"
            } else if pkind == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS {
                "notifications"
            } else {
                let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                return Ok(());
            };
            if pkind == COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION && geo_flag_perm.get() {
                let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW);
                return Ok(());
            }
            let mut req_uri = String::new();
            if let Ok(args2) = args.cast::<ICoreWebView2PermissionRequestedEventArgs2>() {
                let mut raw_uri = PWSTR::null();
                if args2.Uri(&mut raw_uri).is_ok() {
                    req_uri = take_pwstr(raw_uri);
                }
            }
            if req_uri.trim().is_empty() {
                req_uri = top_url_perm.borrow().clone();
            }
            let origin = match roletab_core::passwords::normalize_password_origin(&req_uri) {
                Some(o) => o,
                None => {
                    let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                    return Ok(());
                }
            };
            let stored = site_perm_store.lock().unwrap_or_else(|e| e.into_inner()).decision(&origin, kind_key);
            match stored {
                Some(roletab_core::site_permissions::SitePermissionState::Allow) => {
                    let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW);
                    return Ok(());
                }
                Some(roletab_core::site_permissions::SitePermissionState::Block) => {
                    let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                    return Ok(());
                }
                None => {}
            }
            let label = roletab_core::site_permissions::site_permission_kind_label(kind_key);
            let body = windows::core::HSTRING::from(format!(
                "Situs {origin} meminta izin {label}.\n\nYa = selalu izinkan\nTidak = blokir situs ini\nBatal = izinkan sekali ini saja"
            ));
            let res = MessageBoxW(
                Some(parent_hwnd),
                &body,
                w!("Browserin - Izin Situs"),
                MB_YESNOCANCEL | MB_ICONQUESTION,
            );
            if res == IDYES {
                if let Err(e) = site_perm_store.lock().unwrap_or_else(|e| e.into_inner()).record(
                    &origin,
                    kind_key,
                    roletab_core::site_permissions::SitePermissionState::Allow,
                ) {
                    eprintln!("ERROR menyimpan izin situs: {e}");
                }
                let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW);
            } else if res == IDNO {
                if let Err(e) = site_perm_store.lock().unwrap_or_else(|e| e.into_inner()).record(
                    &origin,
                    kind_key,
                    roletab_core::site_permissions::SitePermissionState::Block,
                ) {
                    eprintln!("ERROR menyimpan izin situs: {e}");
                }
                let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
            } else {
                let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW);
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = core.add_PermissionRequested(&perm_h, &mut token);
    }

    // Audio indicator
    if let Ok(wv8) = core.cast::<ICoreWebView2_8>() {
        let tx_a = tx.clone();
        let tid_a = params.tab_id.clone();
        let audio_h = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |wv, _| unsafe {
            if let Some(wv) = wv {
                if let Ok(i8) = wv.cast::<ICoreWebView2_8>() {
                    let mut p = BOOL::default();
                    if i8.IsDocumentPlayingAudio(&mut p).is_ok() {
                        post_event(
                            parent_hwnd,
                            &tx_a,
                            AppEvent::AudioChanged {
                                tab_id: tid_a.clone(),
                                playing: p.as_bool(),
                            },
                        );
                    }
                }
            }
            Ok(())
        }));
        unsafe {
            let _ = wv8.add_IsDocumentPlayingAudioChanged(&audio_h, &mut token);
        }
    }

    // FaviconChanged -> GetFavicon PNG bytes
    if let Ok(wv15) = core.cast::<ICoreWebView2_15>() {
        let tx_fav = tx.clone();
        let tid_fav = params.tab_id.clone();
        let fav_h = FaviconChangedEventHandler::create(Box::new(move |wv, _| unsafe {
            if let Some(wv) = wv {
                if let Ok(i15) = wv.cast::<ICoreWebView2_15>() {
                    let mut raw = PWSTR::null();
                    let uri = if i15.FaviconUri(&mut raw).is_ok() {
                        let u = take_pwstr(raw);
                        if u.trim().is_empty() { None } else { Some(u) }
                    } else {
                        None
                    };
                    let cb: ICoreWebView2GetFaviconCompletedHandler = FaviconBytesHandler {
                        tab_id: tid_fav.clone(),
                        uri: uri.clone(),
                        hwnd: parent_hwnd,
                        tx: tx_fav.clone(),
                    }
                    .into();
                    let _ = i15.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &cb);
                }
            }
            Ok(())
        }));
        unsafe {
            let _ = wv15.add_FaviconChanged(&fav_h, &mut token);
        }
    }

    // DownloadStarting (smart probe: upgrades Range-capable HTTP/S files to Level 2 segmented engine)
    let tx_dl = tx.clone();
    let tid_dl = params.tab_id.clone();
    let pid_dl = params.profile_id.clone();
    let pname_dl = params.profile_name.clone();
    let pcol_dl = params.profile_color.clone();
    let eph_dl = params.is_ephemeral;
    let proxy_dl = params.proxy_url.clone();
    let dl_provider = params.download_prefs_provider.clone();
    let ec_dl = env_cache.clone();
    let dl_h = DownloadStartingEventHandler::create(Box::new(move |wv_opt, args| unsafe {
        let Some(args) = args else { return Ok(()) };
        let Ok(op) = args.DownloadOperation() else { return Ok(()) };

        let mut raw_path = PWSTR::null();
        let mut raw_uri = PWSTR::null();
        let orig_path = if args.ResultFilePath(&mut raw_path).is_ok() {
            take_pwstr(raw_path)
        } else {
            "download.bin".into()
        };
        let dl_url = if op.Uri(&mut raw_uri).is_ok() {
            take_pwstr(raw_uri)
        } else {
            String::new()
        };
        let raw_name = std::path::Path::new(&orig_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("download.bin")
            .to_string();
        let dp = dl_provider(&pname_dl);
        let mut raw_mime = PWSTR::null();
        let mime_opt = if op.MimeType(&mut raw_mime).is_ok() {
            let m = take_pwstr(raw_mime);
            if m.trim().is_empty() { None } else { Some(m) }
        } else {
            None
        };
        if dp.torrent_enabled
            && (dl_url.starts_with("http://") || dl_url.starts_with("https://"))
            && roletab_core::torrent::is_torrent_mime_or_path(&dl_url, mime_opt.as_deref())
        {
            let _ = args.SetCancel(true);
            let _ = args.SetHandled(true);
            spawn_fetch_torrent_with_cookies(
                wv_opt.as_ref(),
                parent_hwnd,
                tx_dl.clone(),
                tid_dl.clone(),
                pid_dl.clone(),
                pname_dl.clone(),
                pcol_dl.clone(),
                eph_dl,
                dl_url,
                dp.target_dir,
                proxy_dl.clone(),
                true,
            );
            return Ok(());
        }
        let mut total = 0_i64;
        let _ = op.TotalBytesToReceive(&mut total);
        let total_opt = if total > 0 { Some(total as u64) } else { None };
        let dl_id = format!("dl-{}", uuid::Uuid::new_v4().simple());

        let can_try_segmented = dp.segmented_enabled
            && (dl_url.starts_with("http://") || dl_url.starts_with("https://"));

        if can_try_segmented {
            if let Ok(def) = args.GetDeferral() {
                let ua_opt = wv_opt.as_ref().and_then(read_webview_user_agent);

                ec_dl.pending_downloads.borrow_mut().insert(
                    dl_id.clone(),
                    PendingWebViewDownload {
                        args,
                        def,
                        op,
                        tab_id: tid_dl.clone(),
                        profile_id: pid_dl.clone(),
                        profile_name: pname_dl.clone(),
                        profile_color: pcol_dl.clone(),
                        is_ephemeral: eph_dl,
                        proxy_url: proxy_dl.clone(),
                        dl_url: dl_url.clone(),
                        target_dir: dp.target_dir,
                        raw_name,
                        threads: dp.threads,
                        total_bytes: total_opt,
                    },
                );

                let hwnd_raw = parent_hwnd.0 as isize;
                let spawn_probe = move |cookie_hdr: Option<String>,
                                        tx_probe: Sender<AppEvent>,
                                        id_probe: String,
                                        url_probe: String,
                                        ua_probe: Option<String>,
                                        px_probe: Option<String>| {
                    std::thread::spawn(move || {
                        let probe = probe_http_download(
                            &url_probe,
                            cookie_hdr.as_deref(),
                            ua_probe.as_deref(),
                            px_probe.as_deref(),
                        );
                        post_event(
                            HWND(hwnd_raw as *mut _),
                            &tx_probe,
                            AppEvent::DownloadProbeFinished {
                                dl_id: id_probe,
                                probe,
                                cookie_header: cookie_hdr,
                                user_agent: ua_probe,
                            },
                        );
                    });
                };

                let cookie_dispatched = wv_opt
                    .as_ref()
                    .and_then(|wv| wv.cast::<ICoreWebView2_2>().ok())
                    .and_then(|wv2| wv2.CookieManager().ok())
                    .is_some_and(|cm| {
                        let tx_c = tx_dl.clone();
                        let id_c = dl_id.clone();
                        let url_c = dl_url.clone();
                        let ua_c = ua_opt.clone();
                        let px_c = proxy_dl.clone();
                        let sp = spawn_probe;
                        let handler = GetCookiesCompletedHandler::create(Box::new(move |_, list_opt| {
                            let cookie_hdr = cookie_header_from_list(list_opt);
                            sp(cookie_hdr, tx_c.clone(), id_c.clone(), url_c.clone(), ua_c.clone(), px_c.clone());
                            Ok(())
                        }));
                        let url_w = windows::core::HSTRING::from(dl_url.as_str());
                        cm.GetCookies(&url_w, &handler).is_ok()
                    });

                if !cookie_dispatched {
                    spawn_probe(None, tx_dl.clone(), dl_id, dl_url, ua_opt, proxy_dl.clone());
                }
                return Ok(());
            }
        }

        let _ = std::fs::create_dir_all(&dp.target_dir);
        let target = resolve_unique_download_path(&dp.target_dir, &raw_name);
        let target_str = target.display().to_string();
        let target_w = windows::core::HSTRING::from(target_str.as_str());
        let _ = args.SetResultFilePath(&target_w);
        let _ = args.SetHandled(true);

        post_event(
            parent_hwnd,
            &tx_dl,
            AppEvent::DownloadStarted {
                dl_id: dl_id.clone(),
                tab_id: tid_dl.clone(),
                profile_id: pid_dl.clone(),
                profile_name: pname_dl.clone(),
                profile_color: pcol_dl.clone(),
                is_ephemeral: eph_dl,
                url: dl_url,
                file_name: target
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("download.bin")
                    .to_string(),
                path: target_str,
                total_bytes: total_opt,
            },
        );
        attach_webview_download_op(parent_hwnd, tx_dl.clone(), &ec_dl, dl_id, op);
        Ok(())
    }));
    if let Ok(wv4) = core.cast::<ICoreWebView2_4>() {
        unsafe {
            let _ = wv4.add_DownloadStarting(&dl_h, &mut token);
        }
    }

    // NewWindowRequested (OAuth popup vs target="_blank" tab, gated by Ad Blocker)
    let tx_nw = tx.clone();
    let tid_nw = params.tab_id.clone();
    let pname_nw = params.profile_name.clone();
    let env_nw = env.clone();
    let core_nw = params.core.clone();
    let dp_nw = params.download_prefs_provider.clone();
    let in_private_nw = params.is_ephemeral;
    let top_url_nw = current_top_url.clone();
    let nw_h = NewWindowRequestedEventHandler::create(Box::new(move |wv, args| unsafe {
        let Some(args) = args else { return Ok(()) };
        let mut raw_uri = PWSTR::null();
        let uri = if args.Uri(&mut raw_uri).is_ok() {
            take_pwstr(raw_uri)
        } else {
            String::new()
        };

        let mut is_user_init = BOOL::default();
        let _ = args.IsUserInitiated(&mut is_user_init);

        let mut is_popup = false;
        let mut width = 540_u32;
        let mut height = 680_u32;
        if let Ok(feat) = args.WindowFeatures() {
            let mut has_sz = BOOL::default();
            let mut has_pos = BOOL::default();
            let _ = feat.HasSize(&mut has_sz);
            let _ = feat.HasPosition(&mut has_pos);
            is_popup = has_sz.as_bool() || has_pos.as_bool();
            if has_sz.as_bool() {
                let _ = feat.Width(&mut width);
                let _ = feat.Height(&mut height);
            }
        }

        let src_url = wv
            .and_then(|w| {
                let mut raw_src = PWSTR::null();
                if w.Source(&mut raw_src).is_ok() {
                    Some(take_pwstr(raw_src))
                } else {
                    None
                }
            })
            .filter(|s| !s.is_empty() && s != "about:blank")
            .unwrap_or_else(|| top_url_nw.borrow().clone());
        let (base_id, _) = split_ctrl_key(&tid_nw);
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let ab_prefs = core_nw.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
        if core_nw
            .adblock
            .should_block_popup(
                &ab_prefs,
                base_id,
                &uri,
                &src_url,
                is_user_init.as_bool(),
                is_popup,
                now_ms,
            )
            .blocked
        {
            let _ = args.SetHandled(true);
            let cnt = core_nw.adblock.tab_stats(base_id, &src_url, &ab_prefs).blocked_count;
            post_event(
                parent_hwnd,
                &tx_nw,
                AppEvent::AdblockStatsChanged {
                    tab_id: base_id.to_string(),
                    blocked_count: cnt,
                },
            );
            return Ok(());
        }

        // Scheme policy (audit item 8) also applies to new windows/popups:
        // magnet links keep their existing torrent hand-off, `file:` opened
        // from page content is always dropped (a window.open is never a
        // Browserin UI navigation), dangerous schemes are dropped, and
        // other external schemes need user confirmation before hand-off.
        if dp_nw(&pname_nw).torrent_enabled && roletab_core::torrent::is_magnet_uri(&uri) {
            let _ = args.SetHandled(true);
            post_event(
                parent_hwnd,
                &tx_nw,
                AppEvent::TorrentMagnetRequested {
                    tab_id: tid_nw.clone(),
                    uri,
                },
            );
            return Ok(());
        }
        match roletab_core::navigation_policy::decide_top_frame_navigation(&uri, false, false) {
            roletab_core::navigation_policy::TopFrameDecision::Allow => {}
            roletab_core::navigation_policy::TopFrameDecision::Cancel => {
                let _ = args.SetHandled(true);
                return Ok(());
            }
            roletab_core::navigation_policy::TopFrameDecision::ExternalPrompt => {
                let _ = args.SetHandled(true);
                post_event(
                    parent_hwnd,
                    &tx_nw,
                    AppEvent::ExternalSchemeRequested { url: uri },
                );
                return Ok(());
            }
        }

        if is_popup {
            let Ok(def) = args.GetDeferral() else {
                return Ok(());
            };
            ensure_webpopup_class();
            let hinst: windows::Win32::Foundation::HINSTANCE =
                GetModuleHandleW(None).unwrap_or_default().into();
            let title = windows::core::HSTRING::from(format!("Browserin - {pname_nw}"));
            let popup_hwnd = CreateWindowExW(
                Default::default(),
                w!("BrowserinWebPopupClass"),
                &title,
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                160,
                100,
                width.clamp(380, 1280) as i32,
                height.clamp(420, 920) as i32,
                Some(parent_hwnd),
                None,
                Some(hinst),
                None,
            )
            .unwrap_or_default();
            if popup_hwnd.is_invalid() {
                let _ = def.Complete();
                return Ok(());
            }
            let state_ptr = Box::into_raw(Box::new(WebPopupState {
                ctrl: RefCell::new(None),
            }));
            SetWindowLongPtrW(popup_hwnd, GWLP_USERDATA, state_ptr as isize);
            let _ = ShowWindow(popup_hwnd, SW_SHOW);
            let args_c = args.clone();
            let def_c = def.clone();
            let ch = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, c_opt| {
                if hr.is_ok() {
                    if let Some(ctrl) = c_opt {
                        if !IsWindow(Some(popup_hwnd)).as_bool() {
                            let _ = ctrl.Close();
                            let _ = def_c.Complete();
                            return Ok(());
                        }
                        let mut cr = RECT::default();
                        let _ = GetClientRect(popup_hwnd, &mut cr);
                        let _ = ctrl.SetBounds(cr);
                        let _ = ctrl.SetIsVisible(true);
                        if let Ok(core_p) = ctrl.CoreWebView2() {
                            let _ = args_c.SetNewWindow(&core_p);
                            let _ = args_c.SetHandled(true);
                            let mut wt = 0_i64;
                            let close_h = webview2_com::WindowCloseRequestedEventHandler::create(Box::new(
                                move |_, _| {
                                    let _ = PostMessageW(Some(popup_hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                                    Ok(())
                                },
                            ));
                            let _ = core_p.add_WindowCloseRequested(&close_h, &mut wt);
                        }
                        let ptr = GetWindowLongPtrW(popup_hwnd, GWLP_USERDATA) as *const WebPopupState;
                        if !ptr.is_null() {
                            *(*ptr).ctrl.borrow_mut() = Some(ctrl);
                        }
                    }
                }
                let _ = def_c.Complete();
                Ok(())
            }));
            if create_controller_with_options(&env_nw, popup_hwnd, &ch, in_private_nw).is_err() {
                let _ = DestroyWindow(popup_hwnd);
                let _ = def.Complete();
            }
            return Ok(());
        }

        let _ = args.SetHandled(true);
        post_event(
            parent_hwnd,
            &tx_nw,
            AppEvent::NewTabRequested {
                source_tab_id: tid_nw.clone(),
                url: uri,
            },
        );
        Ok(())
    }));
    unsafe {
        let _ = core.add_NewWindowRequested(&nw_h, &mut token);
    }

    // Right-click link -> "Buka Link di Profil"
    if let Ok(wv11) = core.cast::<ICoreWebView2_11>() {
        let tx_ctx = tx.clone();
        let ctx_h = ContextMenuRequestedEventHandler::create(Box::new(move |wv, args| unsafe {
            let (Some(wv), Some(args)) = (wv, args) else {
                return Ok(());
            };
            let Ok(target) = args.ContextMenuTarget() else {
                return Ok(());
            };
            let mut has_link = BOOL::default();
            let _ = target.HasLinkUri(&mut has_link);
            if !has_link.as_bool() {
                return Ok(());
            }
            let mut raw_link = PWSTR::null();
            if target.LinkUri(&mut raw_link).is_err() {
                return Ok(());
            }
            let link_url = take_pwstr(raw_link);
            if link_url.trim().is_empty() {
                return Ok(());
            }
            let Ok(wv2) = wv.cast::<ICoreWebView2_2>() else { return Ok(()) };
            let Ok(env) = wv2.Environment() else { return Ok(()) };
            let Ok(env9) = env.cast::<ICoreWebView2Environment9>() else { return Ok(()) };
            let Ok(items) = args.MenuItems() else { return Ok(()) };
            let Ok(submenu) = env9.CreateContextMenuItem(
                w!("Buka Link di Profil"),
                None,
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU,
            ) else {
                return Ok(());
            };
            let Ok(children) = submenu.Children() else { return Ok(()) };

            let mut list = profiles_provider();
            list.push(("ephemeral".to_string(), "Ephemeral".to_string(), true));

            for (idx, (pid, label, is_eph)) in list.into_iter().enumerate() {
                let mut wide: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
                if let Ok(item) = env9.CreateContextMenuItem(
                    PCWSTR(wide.as_mut_ptr()),
                    None,
                    COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                ) {
                    let tx_s = tx_ctx.clone();
                    let u = link_url.clone();
                    let sel_h = CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                        post_event(
                            parent_hwnd,
                            &tx_s,
                            AppEvent::OpenLinkInProfile {
                                profile_id: pid.clone(),
                                is_ephemeral: is_eph,
                                url: u.clone(),
                            },
                        );
                        Ok(())
                    }));
                    let mut tok = 0_i64;
                    let _ = item.add_CustomItemSelected(&sel_h, &mut tok);
                    let _ = children.InsertValueAtIndex(idx as u32, &item);
                }
            }
            if let Ok(sep) = env9.CreateContextMenuItem(
                w!(""),
                None,
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
            ) {
                let _ = items.InsertValueAtIndex(0, &submenu);
                let _ = items.InsertValueAtIndex(1, &sep);
            }
            Ok(())
        }));
        unsafe {
            let _ = wv11.add_ContextMenuRequested(&ctx_h, &mut token);
        }
    }

    unsafe {
        if let Ok(settings) = core.Settings() {
            let _ = settings.SetIsWebMessageEnabled(true);
            if let Ok(s4) = settings.cast::<ICoreWebView2Settings4>() {
                let _ = s4.SetIsPasswordAutosaveEnabled(false);
            }
        }
        let capture_src = roletab_core::passwords::build_login_capture_script(
            "function(m){ if (window.chrome && window.chrome.webview) window.chrome.webview.postMessage(m); }",
        );
        let capture_script = windows::core::HSTRING::from(capture_src);
        let _ = core.AddScriptToExecuteOnDocumentCreated(&capture_script, None);

        if params.install_dev_hooks {
            let (_, pane_role) = split_ctrl_key(&params.tab_id);
            let post_js = "function(m){ if (window.chrome && window.chrome.webview) window.chrome.webview.postMessage(m); }";
            let scroll_src = build_scroll_hook_script(post_js, pane_role);
            let scroll_script = windows::core::HSTRING::from(scroll_src);
            let _ = core.AddScriptToExecuteOnDocumentCreated(&scroll_script, None);

            let dom_src = build_dom_sync_hook_script(post_js, pane_role);
            let dom_script = windows::core::HSTRING::from(dom_src);
            let _ = core.AddScriptToExecuteOnDocumentCreated(&dom_script, None);
        }

        let tx_msg = tx.clone();
        let tid_msg = params.tab_id.clone();
        let core_msg = params.core.clone();
        let top_url_msg = current_top_url.clone();
        let dev_hooks_msg = dev_hooks_installed.clone();
        let dual_view_msg = dual_view_active.clone();
        let sync_bucket_msg = Rc::new(RefCell::new(BridgeTokenBucket::new(240.0, 120.0)));
        let login_bucket_msg = Rc::new(RefCell::new(BridgeTokenBucket::new(10.0, 1.0)));
        let adblock_bucket_msg = Rc::new(RefCell::new(BridgeTokenBucket::new(60.0, 20.0)));
        // Bridge threat model (audit item 6, see docs/WEBVIEW_BRIDGE.md):
        // every WebMessageReceived payload is untrusted input — any frame
        // (including ads/iframes) can post here, and claimed origins inside
        // the payload are assertions, not proof. Handlers below therefore
        // validate against shell-side state only: the current top-frame URL,
        // whether Browserin itself installed dev-hooks for this tab, whether
        // Dual-View is active for this tab, and per-kind rate limits.
        let msg_h = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut raw_msg = PWSTR::null();
            if args.TryGetWebMessageAsString(&mut raw_msg).is_err() {
                return Ok(());
            }
            let text = take_pwstr(raw_msg);
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                if val["kind"].as_str() == Some("roletab_adblock_link_intent") {
                    if adblock_bucket_msg.borrow_mut().allow(Instant::now()) {
                        let href = val["href"].as_str().unwrap_or("");
                        let now_ms = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .map(|d| d.as_millis() as u64)
                            .unwrap_or(0);
                        let (base_id, _) = split_ctrl_key(&tid_msg);
                        core_msg.adblock.record_link_intent(base_id, href, now_ms);
                    }
                } else if val["kind"].as_str() == Some("roletab_adblock_popup_blocked") {
                    if adblock_bucket_msg.borrow_mut().allow(Instant::now()) {
                        let blocked_url = val["url"].as_str().unwrap_or("");
                        let (base_id, _) = split_ctrl_key(&tid_msg);
                        let src_now = top_url_msg.borrow().clone();
                        let page_host = roletab_core::adblock::extract_http_host(&src_now).unwrap_or_default();
                        let cnt = core_msg
                            .adblock
                            .record_blocked_popup(base_id, blocked_url, &page_host);
                        post_event(
                            parent_hwnd,
                            &tx_msg,
                            AppEvent::AdblockStatsChanged {
                                tab_id: base_id.to_string(),
                                blocked_count: cnt,
                            },
                        );
                    }
                } else if val["kind"].as_str() == Some("roletab_login_capture") {
                    let origin = val["origin"].as_str().unwrap_or("").trim().to_string();
                    let username = val["username"].as_str().unwrap_or("").trim().to_string();
                    let password = val["password"].as_str().unwrap_or("").to_string();
                    if roletab_core::passwords::login_capture_matches_top_frame(
                        &origin,
                        &top_url_msg.borrow(),
                    ) && !username.is_empty()
                        && !password.is_empty()
                        && login_bucket_msg.borrow_mut().allow(Instant::now())
                    {
                        post_event(
                            parent_hwnd,
                            &tx_msg,
                            AppEvent::PasswordCaptured {
                                tab_id: split_ctrl_key(&tid_msg).0.to_string(),
                                origin,
                                username,
                                password,
                            },
                        );
                    }
                } else if val["kind"].as_str() == Some("roletab_scroll_sync") {
                    if dev_hooks_msg.get()
                        && dual_view_msg.get()
                        && sync_bucket_msg.borrow_mut().allow(Instant::now())
                    {
                        if let Some(ratio) = val["ratio"].as_f64() {
                            let (base_id, pane) = split_ctrl_key(&tid_msg);
                            post_event(
                                parent_hwnd,
                                &tx_msg,
                                AppEvent::ScrollSynced {
                                    tab_id: base_id.to_string(),
                                    pane,
                                    ratio,
                                },
                            );
                        }
                    }
                } else if val["kind"].as_str() == Some("roletab_input_sync") {
                    if dev_hooks_msg.get()
                        && dual_view_msg.get()
                        && sync_bucket_msg.borrow_mut().allow(Instant::now())
                        && !val["payload"].is_null()
                    {
                        let (base_id, pane) = split_ctrl_key(&tid_msg);
                        post_event(
                            parent_hwnd,
                            &tx_msg,
                            AppEvent::InputSynced {
                                tab_id: base_id.to_string(),
                                pane,
                                payload_json: val["payload"].to_string(),
                            },
                        );
                    }
                } else if val["kind"].as_str() == Some("roletab_click_sync")
                    && dev_hooks_msg.get()
                    && dual_view_msg.get()
                    && sync_bucket_msg.borrow_mut().allow(Instant::now())
                    && !val["payload"].is_null()
                {
                    let (base_id, pane) = split_ctrl_key(&tid_msg);
                    post_event(
                        parent_hwnd,
                        &tx_msg,
                        AppEvent::ClickSynced {
                            tab_id: base_id.to_string(),
                            pane,
                            payload_json: val["payload"].to_string(),
                        },
                    );
                } else if val["kind"].as_str() == Some("roletab_ai_page_text") {
                    // Shell-requested extraction for the AI assistant:
                    // the payload is untrusted page input, so lengths
                    // are capped here and the shell only consumes it
                    // against a pending user-initiated request that
                    // matches this tab.
                    let cap = |s: &str, n: usize| -> String { s.chars().take(n).collect() };
                    let text = cap(val["text"].as_str().unwrap_or(""), 30_000);
                    if !text.trim().is_empty() {
                        post_event(
                            parent_hwnd,
                            &tx_msg,
                            AppEvent::AiPageText {
                                tab_id: split_ctrl_key(&tid_msg).0.to_string(),
                                title: cap(val["title"].as_str().unwrap_or(""), 300),
                                url: cap(val["url"].as_str().unwrap_or(""), 1_000),
                                text,
                                has_selection: val["has_selection"].as_bool().unwrap_or(false),
                            },
                        );
                    }
                } else if val["kind"].as_str() == Some("roletab_ai_text_state") {
                    // Posted by the shell-injected poller inside the
                    // hidden text-generator controller only.
                    let cap = |s: &str, n: usize| -> String { s.chars().take(n).collect() };
                    post_event(
                        parent_hwnd,
                        &tx_msg,
                        AppEvent::AiTextState {
                            status: cap(val["status"].as_str().unwrap_or(""), 32),
                            output: cap(val["output"].as_str().unwrap_or(""), 100_000),
                            ready: val["ready"].as_bool().unwrap_or(false),
                            plugin: val["plugin"].as_bool().unwrap_or(false),
                            href: cap(val["href"].as_str().unwrap_or(""), 300),
                            public_id: cap(val["publicId"].as_str().unwrap_or(""), 64),
                            webdriver: val["webdriver"].as_bool().unwrap_or(false),
                        },
                    );
                } else if val["kind"].as_str() == Some("roletab_ai_image_state") {
                    let cap = |s: &str, n: usize| -> String { s.chars().take(n).collect() };
                    post_event(
                        parent_hwnd,
                        &tx_msg,
                        AppEvent::AiImageState {
                            status: cap(val["status"].as_str().unwrap_or(""), 32),
                            ready: val["ready"].as_bool().unwrap_or(false),
                            plugin: val["plugin"].as_bool().unwrap_or(false),
                            images: Vec::new(),
                            href: cap(val["href"].as_str().unwrap_or(""), 300),
                            public_id: cap(val["publicId"].as_str().unwrap_or(""), 64),
                            webdriver: val["webdriver"].as_bool().unwrap_or(false),
                            note: cap(val["note"].as_str().unwrap_or(""), 96),
                        },
                    );
                } else if val["kind"].as_str() == Some("roletab_ai_image_done") {
                    // Posted by the shell-injected poller after the
                    // image generator finished; data URLs are capped.
                    let cap = |s: &str, n: usize| -> String { s.chars().take(n).collect() };
                    let mut images: Vec<String> = Vec::new();
                    if let Some(arr) = val["images"].as_array() {
                        for item in arr.iter().take(8) {
                            let s = item.as_str().unwrap_or("");
                            if !s.is_empty() {
                                images.push(cap(s, 3_000_000));
                            }
                        }
                    }
                    post_event(
                        parent_hwnd,
                        &tx_msg,
                        AppEvent::AiImageDone {
                            status: cap(val["status"].as_str().unwrap_or(""), 32),
                            images,
                        },
                    );
                }
            }
            Ok(())
        }));
        let _ = core.add_WebMessageReceived(&msg_h, &mut token);
    }

    let _ = (E_FAIL, HWND_TOP, SetWindowPos, SWP_NOACTIVATE, SWP_SHOWWINDOW);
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
