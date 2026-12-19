//! Main Chrome-styled Win32 + Direct2D browser window hosting isolated WebView2 tabs,
//! borderless `EDIT` omnibox, `WS_EX_NOACTIVATE` suggestion popup, and side drawer views.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use roletab_core::adblock::{
    add_whitelist, extract_http_host, is_local_bypass_host, is_whitelisted, remove_whitelist,
    toggle_site_whitelist, AdblockLevel,
};
use roletab_core::bookmarks::{
    normalize_bookmark_url, resolve_bookmark_open_profile, BookmarkEntry, DEFAULT_BOOKMARK_FOLDER,
};
use roletab_core::downloads::{
    format_bytes_human, infer_torrent_save_filename, resolve_download_target_dir,
    resolve_unique_download_path, SegmentedDownloadRequest,
};
use roletab_core::history::{ClearRange, HistoryEntry};
use roletab_core::media_viewer::{
    classify_local_media_file, classify_local_media_url, extract_local_media_display_title,
    local_path_to_file_url, resolve_torrent_media_targets, LocalMediaKind,
};
use roletab_core::mobile_sim::{
    compute_stage_layout, ColorSchemeMode, DevicePresetId, GeoPresetId, GeoRandomRadius,
    MobileOrientation, MobileSimConfig, MobileStageLayout, StageRect, UaPlatformMode, ZoomMode,
};
use roletab_core::omnibox::{
    build_suggestions_with_bookmarks, normalize_address_input_with_engine, SearchEngine, Suggestion,
};
use roletab_core::passwords::{normalize_password_origin, should_prompt_password_save};
use roletab_core::profile::{
    build_profile_proxy_url, clear_closed_profile_disk_data, clear_profile_cache_dirs,
    create_profile_record, delete_dir_with_retry, dir_size_bytes, find_profile_record,
    profile_cache_size_bytes, profile_data_dir, remove_profile_record,
    resolve_profile_dns_template, set_default_profile_record, should_auto_clear_profile_cache,
    sync_profiles_store, touch_profile_last_used, update_profile_dns_record,
    update_profile_record, write_profile_local_state_dns, DnsMode, ProxyMode,
    EPHEMERAL_BADGE_COLOR, PROFILE_COLOR_PRESETS,
};
use roletab_core::profile_transfer::{
    export_profile_dir_to_zip, import_profile_archive_to_dir, is_encrypted_profile_archive,
};
use roletab_core::responsive::{
    compute_split_layout, DesktopTargetPreset, MobilePreset, PaneRole, ResponsiveSplitConfig,
    SplitLayout, SplitRect, UrlSyncGuard,
};
use roletab_core::session::{
    build_saved_session, clear_session_files, load_session, save_session, session_path_for,
    SavedSession, SessionTabInput,
};
use roletab_core::state::{
    compute_dedup_memory_mb, compute_idle_sleep_candidates, compute_next_zoom,
    feature_allowed_in_mode, format_cache_limit_label, normalize_cache_limit_mb,
    parse_sound_volume_input, resolve_external_link_profile, save_preferences, AppMode,
    CoreContext, DevFeature, DevToolId, DownloadEngineKind, DownloadEntry, DownloadStatus,
    ExternalLinkTarget, TabCrashKind, TabEntry, ThemeMode, UiDensity,
};
use roletab_core::profile::ProfileRecord;
use roletab_core::torrent::{
    is_magnet_uri, normalize_torrent_socks5_proxy, parse_magnet_info, parse_torrent_file_info,
    resolve_torrent_open_path, TorrentState, TorrentTaskEntry,
};
use roletab_core::updater::UpdateCheckResult;
use roletab_core::workspace::{
    create_workspace_preset, delete_workspace_preset, load_workspaces, specs_from_open_tabs,
};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1HwndRenderTarget};
use windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, GetDC,
    GetMonitorInfoW, GetTextMetricsW, InvalidateRect, MonitorFromWindow, ReleaseDC, ScreenToClient,
    SelectObject, SetBkColor, SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE, FONT_OUTPUT_PRECISION, HBRUSH, HFONT, HDC,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, TEXTMETRICW,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Controls::{EM_SETSEL, MARGINS};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL,
    VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetCursorPos,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW,
    IsIconic, IsZoomed, KillTimer, LoadImageW, MB_ICONQUESTION, MB_YESNO, MessageBoxW,
    PostQuitMessage, RegisterClassExW, SendMessageW,
    SetTimer, SetWindowLongPtrW, SetWindowPlacement, SetWindowPos, SetWindowTextW, ShowWindow,
    EN_CHANGE, ES_AUTOHSCROLL, ES_CENTER, ES_PASSWORD, GWLP_USERDATA, GWL_STYLE, HICON, HTCAPTION,
    HTCLIENT, HTTOP, HTTOPLEFT, HTTOPRIGHT, HWND_TOP, IDYES, IMAGE_ICON, LR_DEFAULTCOLOR, MINMAXINFO,
    NCCALCSIZE_PARAMS, SM_CXICON, SM_CXPADDEDBORDER, SM_CXSIZEFRAME, SM_CXSMICON, SM_CYICON,
    SM_CYSMICON, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW,
    SW_SHOWMAXIMIZED, SW_SHOWNORMAL, WINDOWPLACEMENT, WM_ACTIVATE, WM_APP, WM_CHAR, WM_COMMAND,
    WM_CTLCOLOREDIT, WM_DESTROY, WM_DPICHANGED, WM_GETMINMAXINFO, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_MOVE,
    WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT, WM_PARENTNOTIFY, WM_RBUTTONDOWN, WM_SETCURSOR,
    WM_SETFOCUS, WM_SETFONT, WM_SIZE, WM_TIMER, WNDCLASSEXW, WS_CAPTION, WS_CHILD,
    WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_VISIBLE,
};

const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
static APP_ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");

use crate::audio::apply_universal_audio;
use crate::default_browser::{
    open_windows_default_apps_settings, query_default_browser_status, unregister_default_browser,
    DefaultBrowserStatus,
};
use crate::icons::{draw_icon, IconKind};
use crate::d2d::{
    arrow_cursor, decode_png_bitmap, dip_to_px, draw_bitmap_rect, draw_line, draw_rounded,
    draw_tab_shape, draw_text, fill_rect, fill_rounded, fill_tab_shape, measure_text_width,
    px_to_dip, set_pointer_cursor, D2dFactorySet, LogicalRect, TextAlign,
};
use crate::dialog::{
    pick_folder, pick_open_html, pick_open_zip, pick_save_html, pick_save_zip,
    show_adblock_whitelist_modal, show_bookmark_modal, show_change_browser_lock_modal,
    show_confirm_modal, show_credential_modal, show_custom_sound_volume_modal,
    show_disable_browser_lock_modal, show_download_url_modal, show_export_profile_passphrase_modal,
    show_import_profile_passphrase_modal, show_mobile_custom_coords_modal,
    show_mobile_custom_device_modal, show_profile_dns_modal, show_profile_form_modal,
    show_profile_proxy_modal, show_setup_browser_lock_modal, show_torrent_confirm_modal,
    show_torrent_prompt_modal, show_torrent_proxy_modal, show_warning_confirm_modal,
    BookmarkModalOutcome, BookmarkTargetOption, TorrentConfirmChoice,
};
use crate::drawer::{
    AiChatEntry, AiImageEntry, AiSubTab, BookmarkScopeFilter, DownloadFilter, DrawerAction,
    DrawerSnapshot, DrawerTab, DropdownKind, MonitorSubTab,
};
use crate::drawer_win::FloatingDrawer;
use crate::popup::{FloatingPopup, MenuRow};
use crate::theme::{contrast_fg, d2d_rgb, palette_for, parse_hex_color, shell_metrics, ThemePalette};
use crate::updater_win::{
    check_github_release_async, download_update_async, launch_downloaded_update,
};
use crate::webview_host::{
    attach_webview_download_op, create_tab_webview, mobile_ctrl_key, post_event,
    read_process_memory_mb, spawn_fetch_torrent_with_cookies, split_ctrl_key, AppEvent,
    DownloadDispatchPrefs, EnvCache, TabSpawnParams, TabWebView, WM_APP_EVENT,
    AI_IMAGE_CTRL_ID, AI_TEXT_CTRL_ID,
};

mod events;
mod modal_dispatch;
mod paint;
use modal_dispatch::exec_pending_modal;

const TIMER_SUGGEST: usize = 101;
const TIMER_HISTORY_FLUSH: usize = 102;
const TIMER_SLEEP_TICK: usize = 103;
const TIMER_PASSWORD_REVEAL: usize = 104;
const TIMER_CLIPBOARD_CLEAR: usize = 105;
const TIMER_SESSION_SAVE: usize = 106;
const TIMER_AI_WATCHDOG: usize = 107;
const TIMER_AI_POLL: usize = 108;
/// How long a revealed vault password stays visible before auto-hiding.
const PASSWORD_REVEAL_SECS: u64 = 15;
/// How long a copied vault password stays on the clipboard before the
/// auto-clear (only if the clipboard still holds that exact text).
const CLIPBOARD_SECRET_SECS: u64 = 20;
const DRAWER_WIDTH_DIP: f32 = 390.0;

/// Perchance-hosted AI generators used by the built-in AI assistant.
/// Loaded via the `null.perchance.org` redirector so each generator is
/// the top-level frame (its DOM/JS API is then reachable from the shell
#[derive(Clone)]
enum HitAction {
    TabSelect(usize),
    TabClose(usize),
    NewTab,
    OverflowTabs,
    WinMin,
    WinMax,
    WinClose,
    NavBack,
    NavFwd,
    NavReload,
    NavHome,
    ActiveRolePill,
    OmniboxZoom,
    OmniboxAudioMute,
    OmniboxBookmark,
    OmniboxAdblock(LogicalRect),
    OmniboxGo,
    LockUnlockSubmit,
    UpdatePill,
    ToggleDrawer(DrawerTab),
    SplitDropdownDesktop(LogicalRect),
    SplitDropdownMobile(LogicalRect),
    SplitToggleSyncScroll,
    SplitToggleSyncInput,
    SplitToggleSyncClick,
    SplitToggleMobileUa,
    SplitClose,
    MobileSimDropdown(MobileSimDropdownKind, LogicalRect),
    MobileSimClose,
    MobileSimRotate,
    MobileSimToggleKeyboard,
    MobileSimOpenCustomDevice,
    MobileSimOpenCustomCoords,
    MobileSimRandomizeGeo,
    MobileSimResetGeo,
    MobileSimReload,
    DevTools,
    FindNext,
    FindClose,
    WakeTab,
    RecoverTab,
    FocusOmnibox,
    OpenTabInProfile { profile_id: String, is_ephemeral: bool },
    OpenCreateProfileModal,
}

#[derive(Clone)]
struct LocalTab {
    entry: TabEntry,
    data_dir: String,
    proxy_url: Option<String>,
    favicon: Option<ID2D1Bitmap>,
    split: ResponsiveSplitConfig,
    sync_guard: UrlSyncGuard,
    last_mobile_emulation: Option<(u32, u32, bool)>,
    mobile_sim: MobileSimConfig,
    last_mobile_sim_sig: Option<(MobileSimConfig, u32)>,
    adblock_blocked: u64,
}


struct PendingPasswordSave {
    profile_id: String,
    origin: String,
    username: String,
    password: String,
}

#[derive(Clone, Copy)]
struct FullscreenSavedWindow {
    style: isize,
    placement: WINDOWPLACEMENT,
}


static REG_MAIN: OnceLock<()> = OnceLock::new();

pub(crate) struct WindowBundle {
    pub hwnd: HWND,
    pub edit_colors: std::cell::Cell<(windows::Win32::Foundation::COLORREF, windows::Win32::Foundation::COLORREF, HBRUSH)>,
    pub state: Rc<RefCell<BrowserWindow>>,
}

pub(crate) struct BrowserWindow {
    hwnd: HWND,
    core: Arc<CoreContext>,
    webview2_version: String,
    factories: Rc<D2dFactorySet>,
    rt: RefCell<Option<ID2D1HwndRenderTarget>>,
    app_icon: RefCell<Option<ID2D1Bitmap>>,
    palette: ThemePalette,
    edit_brush: std::cell::Cell<HBRUSH>,
    edit_font: std::cell::Cell<HFONT>,
    url_edit: HWND,
    find_edit: HWND,
    lock_edit: HWND,
    lock_error: Option<String>,
    pending_startup_tab: Option<(String, bool, Option<String>)>,
    pub tx: Sender<AppEvent>,
    rx: Receiver<AppEvent>,
    env_cache: Rc<EnvCache>,
    controllers: Rc<RefCell<HashMap<String, TabWebView>>>,
    popup: Rc<FloatingPopup>,
    drawer_win: Rc<FloatingDrawer>,
    menu_ctx: Option<MenuContext>,

    tabs: Vec<LocalTab>,
    active_tab_id: Option<String>,
    downloads: Vec<DownloadEntry>,
    torrents: Vec<TorrentTaskEntry>,
    download_filter: DownloadFilter,
    hits: Vec<HitZone>,
    tab_rects: Vec<LogicalRect>,
    omnibox_rect: LogicalRect,
    viewport_rect_dip: LogicalRect,
    hover_pt: Option<(f32, f32)>,
    tooltips: Vec<TooltipZone>,
    tooltip_key: Option<String>,
    tab_scroll_x: f32,
    dragging_tab_idx: Option<usize>,
    drag_start_x: f32,
    is_dragging_tab: bool,

    url_dirty: bool,
    suppress_edit: bool,
    typed_query: String,
    suggestions: Vec<Suggestion>,
    suggest_sel: i32,

    find_open: bool,
    drawer: Option<DrawerTab>,
    monitor_subtab: MonitorSubTab,
    history_filter: String,
    history_rows: Vec<HistoryEntry>,
    bookmark_query: String,
    bookmark_filter: BookmarkScopeFilter,
    bookmark_notice: Option<String>,
    profile_query: String,
    download_query: String,
    dev_query: String,
    dev_active_config_tab: DevToolId,
    update_result: Option<UpdateCheckResult>,
    update_status: String,
    update_percent: Option<u8>,
    monitor_dns_profile_id: Option<String>,
    revealed_password_id: Option<String>,
    clipboard_secret: Option<String>,
    /// Recently closed regular tabs for Ctrl+Shift+T (audit item 15).
    /// Ephemeral tabs are never pushed here.
    closed_tabs: Vec<ClosedTab>,
    /// Session snapshot loaded at startup, waiting for the restore prompt
    /// (audit item 15); taken when the prompt is queued.
    pending_session_restore: Option<SavedSession>,
    /// Last drawer-action result shown in the drawer (audit item 19).
    action_notice: Option<String>,
    /// User-initiated AI page-context extraction awaiting the page's
    /// `roletab_ai_page_text` reply (shell-side match by tab id).
    pending_ai_context: Option<PendingAiContext>,
    /// AI sidebar state: transcript/results rendered by the drawer;
    /// generation itself runs in hidden headless controllers.
    ai_subtab: AiSubTab,
    ai_chat: Vec<AiChatEntry>,
    ai_chat_busy: bool,
    ai_chat_status: String,
    ai_images: Vec<AiImageEntry>,
    ai_image_busy: bool,
    ai_image_status: String,
    ai_last_image_prompt: String,
    /// Env key (`data_dir|proxy`) the hidden AI controllers were
    /// spawned with; recreated when it no longer matches the profile.
    ai_env_key: Option<String>,
    /// Chat prompt waiting to be sent once the text generator's AI
    /// plugin reports ready (shell-side send-on-ready poll).
    ai_pending_text_prompt: Option<String>,
    /// Whether the current chat prompt has been sent to the page.
    ai_text_sent: bool,
    /// Whether the current image prompt has been sent to the page.
    ai_image_sent: bool,
    /// Whether this request already retried on the generator's
    /// canonical `<publicId>.perchance.org` host.
    ai_text_redirected: bool,
    ai_image_redirected: bool,
    /// Whether the image controller currently has its temporary
    /// visible surface (see `set_ai_image_visible`).
    ai_image_visible: bool,
    pending_dns_profiles: HashSet<String>,
    pending_proxy_profiles: HashSet<String>,
    pending_dns_respawns: Vec<(String, String, String)>,
    pending_cache_clear_profiles: HashSet<String>,
    auto_cache_cleared_at: HashMap<String, u64>,
    pending_external_urls: Vec<String>,
    default_browser_status: DefaultBrowserStatus,
    default_browser_notice: Option<String>,
    pending_modal: Option<PendingModal>,
    pending_win_cmd: Option<PendingWinCmd>,
    manual_fullscreen: bool,
    html_fullscreen_ctrl: Option<String>,
    fullscreen_saved_win: Option<FullscreenSavedWindow>,
}

mod actions;
mod ai;
mod ai_const;
mod ai_handlers;
mod ai_methods;
mod create;
mod drawer_actions;
mod drawer_actions2;
mod dropdown_pick;
mod dropdown_pick2;
mod dropdowns;
mod edit_subclass;
mod geometry;
mod layout;
mod menus;
mod menus_ctx;
mod misc;
mod profile_ops;
mod session_lock;
mod stage;
mod system;
mod tabs;
mod tabs_open;
mod win_cmd;
mod wndproc;

#[cfg(test)]
mod tests;

pub(crate) use ai_const::{AI_IMAGE_GENERATOR_URL, AI_TEXT_GENERATOR_URL};
pub(crate) use create::create_browser_window;
pub(crate) use misc::compute_tab_width;
pub(crate) use misc::compute_centered_edit_box;

use ai::{
    ai_host_label, ai_image_generate_js, ai_image_visible_rect_px, ai_text_send_now_js,
    build_ai_image_url, build_ai_text_url, decode_image_data_url, is_ai_image_url,
    is_ai_text_url, is_ai_url, AiContextMode, PendingAiContext,
};
use ai_const::{
    AI_IMAGE_HIDDEN_URL, AI_IMAGE_POLLER_JS, AI_IMAGE_POLL_JS, AI_IMAGE_PUBLIC_ID,
    AI_IMAGE_VISIBLE_H_DIP, AI_IMAGE_VISIBLE_W_DIP, AI_TEXT_HIDDEN_URL, AI_TEXT_POLLER_JS,
    AI_TEXT_POLL_JS, AI_TEXT_PUBLIC_ID, AI_WEBDRIVER_SPOOF_JS,
};
use create::{create_ui_font, get_edit_text};
use geometry::{
    compute_mobile_sim_stage_container, compute_nav_layout, compute_omnibox_adblock_chip_w,
    compute_split_bar_rects, compute_tab_strip_layout, compute_viewport_rect_dip,
    draw_rect_outline, is_blank_url, logical_to_px_rect, palette_bg_rgb,
    resolve_split_fullscreen_visibility, split_rect_to_logical, stage_rect_to_logical, MobileSimDropdownKind,
};
use menus::MenuContext;
use modal_dispatch::PendingModal;
use misc::{
    clear_clipboard_if_matches, copy_text_to_clipboard, local_media_tab_kind, local_utc_offset_secs,
    media_tab_icon, measure_font_line_height_px, unix_now_ms, unix_now_secs,
};
use paint::{HitZone, TooltipZone};
#[cfg(test)]
use ai::{decode_base64, percent_encode_component};
use session_lock::ClosedTab;
use stage::{draw_mobile_sim_stage, draw_split_device_frames};
use edit_subclass::edit_subclass_proc;
use win_cmd::{exec_pending_win_cmd, PendingWinCmd};
use wndproc::main_wnd_proc;
