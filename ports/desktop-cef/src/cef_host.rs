use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::os::raw::c_int;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use cef::*;
use roletab_core::adblock::{AdblockManager, AdblockPreferences};
use roletab_core::downloads::{infer_filename_from_url, resolve_unique_download_path};
use roletab_core::media_viewer::{
    build_local_image_viewer_script, build_local_media_player_script, classify_local_media_url,
    is_browser_viewable_file, LocalMediaKind,
};
use roletab_core::mobile_sim::{
    build_device_metrics_cdp_json, build_emulated_media_cdp_json, build_geolocation_cdp_json,
    build_user_agent_cdp_json, compute_stage_layout, StageRect,
};
use roletab_core::navigation_timing::{NavigationTiming, TIMING_SCRIPT};
use roletab_core::network_simulation::{NetworkPreset, NetworkScope};
use roletab_core::profile::{build_profile_proxy_url, resolve_profile_dns_template, DnsMode, ProxyMode};
use roletab_core::responsive::{
    build_apply_click_script, build_apply_input_script, build_apply_scroll_script,
    build_dom_sync_hook_script, build_scroll_hook_script, compute_split_layout, PaneRole,
    UrlSyncGuard,
};
use roletab_core::state::{
    DevToolId, DownloadEngineKind, DownloadEntry, DownloadStatus, Language, TabCrashKind, UiDensity,
};
use roletab_core::torrent::{is_magnet_uri, is_torrent_mime_or_path, parse_torrent_file_info};
#[cfg(windows)]
use roletab_core::updater::download_windows_update;
use roletab_core::updater::{check_latest_release, current_target_os, UpdateCheckResult};

use crate::config::{cef_profile_dir_under, default_window_size, APP_TITLE};
use crate::isolation_probe::{
    expected_verify_markers, expected_write_markers, extract_done_marker,
};
use crate::platform;
use crate::scheme::{
    clear_ui_command_dispatcher, register_ui_command_dispatcher, ShellSchemeFactory,
};
use crate::simulation::PaneSimulation;
use crate::state::{
    is_allowed_site_url, net_preset_from_key, net_preset_to_key, net_scope_from_key,
    net_scope_to_key, now_ms, now_secs, ModalView, PendingConfirmAction, PendingPasswordSave,
    RightDrawerTab, ShellCommand, ShellState,
};

const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/icon.png");
const RELEASE_REPO: &str = "Gar07/browserin";

const CMD_NEW_TAB: c_int = 1001;
const CMD_NEW_EPHEMERAL: c_int = 1002;
const CMD_CLOSE_TAB: c_int = 1003;
const CMD_REOPEN_TAB: c_int = 1004;
const CMD_TOGGLE_BOOKMARKS: c_int = 1005;
const CMD_TOGGLE_HISTORY: c_int = 1006;
const CMD_BOOKMARK_PAGE: c_int = 1007;
const CMD_RELOAD: c_int = 1008;
const CMD_FULLSCREEN: c_int = 1009;
const CMD_TOGGLE_DOWNLOADS: c_int = 1010;
const CMD_LOCK_NOW: c_int = 1011;
const CMD_ZOOM_IN: c_int = 1012;
const CMD_ZOOM_OUT: c_int = 1013;
const CMD_ZOOM_RESET: c_int = 1014;
const CMD_FOCUS_ADDRESS_BAR: c_int = 1015;
const CMD_NEXT_TAB: c_int = 1016;
const CMD_PREV_TAB: c_int = 1017;
const CMD_NAV_BACK: c_int = 1018;
const CMD_NAV_FORWARD: c_int = 1019;
const CMD_DEVTOOLS: c_int = 1020;
const CMD_DIAGNOSTICS: c_int = 1021;

const CTX_MENU_SUBMENU_ID: c_int = 26_500;
const CTX_MENU_EPHEMERAL_ID: c_int = 26_501;
const CTX_MENU_BOOKMARK_ID: c_int = 26_502;
const CTX_MENU_PROFILE_BASE: c_int = 26_600;

#[derive(Clone)]
pub enum LaunchConfig {
    Shell {
        initial_url: String,
        data_root: PathBuf,
        shell_smoke: bool,
    },
    SmokeTest {
        initial_url: String,
    },
    IsolationProbe {
        write_phase: bool,
        probe_dir: PathBuf,
        base_url: String,
    },
}

type TabProfileMap = HashMap<u64, (String, String, String, bool)>;

#[derive(Clone)]
struct SharedRuntime {
    adblock: Arc<AdblockManager>,
    adblock_prefs: Arc<RwLock<AdblockPreferences>>,
    tab_urls: Arc<RwLock<HashMap<u64, String>>>,
    tab_profiles: Arc<RwLock<TabProfileMap>>,
    profiles_snapshot: Arc<RwLock<Vec<(String, String)>>>,
    language: Arc<RwLock<Language>>,
    dom_fullscreen_active: Arc<AtomicBool>,
    omnibox_editing: Arc<AtomicBool>,
}

impl SharedRuntime {
    fn new(adblock: Arc<AdblockManager>, prefs: &AdblockPreferences) -> Self {
        Self {
            adblock,
            adblock_prefs: Arc::new(RwLock::new(prefs.clone())),
            tab_urls: Arc::new(RwLock::new(HashMap::new())),
            tab_profiles: Arc::new(RwLock::new(HashMap::new())),
            profiles_snapshot: Arc::new(RwLock::new(Vec::new())),
            language: Arc::new(RwLock::new(Language::default())),
            dom_fullscreen_active: Arc::new(AtomicBool::new(false)),
            omnibox_editing: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[derive(Clone, Copy)]
enum FileDialogPurpose {
    PickDownloadsDir,
    PickTorrentFile,
    ImportBookmarksHtml,
    ExportBookmarksHtml,
    ExportProfileZip,
    ImportProfileZip,
}

enum UiEvent {
    TabUrl {
        tab_id: u64,
        url: String,
    },
    TabTitle {
        tab_id: u64,
        title: String,
    },
    TabFavicon {
        tab_id: u64,
        favicon: String,
    },
    TabFullscreenChanged {
        tab_id: u64,
        is_mobile: bool,
        fullscreen: bool,
    },
    ExitDomFullscreen,
    TabLoadState {
        tab_id: u64,
        is_loading: bool,
        can_back: bool,
        can_forward: bool,
    },
    TabLoadEnded {
        tab_id: u64,
        url: String,
    },
    MobilePaneUrl {
        tab_id: u64,
        url: String,
    },
    MobilePaneLoadEnded {
        tab_id: u64,
        url: String,
    },
    CdpMethodResult {
        message_id: c_int,
        success: bool,
        json: String,
    },
    FinalizeDesktopRestore {
        tab_id: u64,
    },
    DualSyncMessage {
        tab_id: u64,
        from_mobile: bool,
        payload_json: String,
    },
    PasswordCaptured {
        tab_id: u64,
        origin: String,
        username: String,
        password: String,
    },
    TabCertWarning {
        tab_id: u64,
    },
    TabCrashed {
        tab_id: u64,
        kind: TabCrashKind,
    },
    AdblockBlocked,
    PopupBlocked,
    MagnetRequested {
        uri: String,
    },
    OpenLinkInProfile {
        profile_id: Option<String>,
        is_ephemeral: bool,
        url: String,
    },
    BookmarkPageFromContext {
        tab_id: u64,
        url: String,
    },
    DownloadRegister {
        cef_id: u32,
        entry: DownloadEntry,
    },
    DownloadUpdate {
        cef_id: u32,
        received: u64,
        total: Option<u64>,
        speed: i64,
        is_complete: bool,
        is_canceled: bool,
        is_paused: bool,
        full_path: String,
        mime: String,
        is_torrent_file: bool,
        callback: Option<DownloadItemCallback>,
    },
    UpdateChecked(Result<UpdateCheckResult, String>),
    #[cfg(windows)]
    UpdateDownloadProgress {
        downloaded: u64,
        total: Option<u64>,
    },
    #[cfg(windows)]
    UpdateDownloadFinished(Result<PathBuf, String>),
    FileDialogPicked {
        purpose: FileDialogPurpose,
        tag: Option<String>,
        path: PathBuf,
    },
    Tick,
    Accelerator(c_int),
    WindowResized(Size),
    WindowMoved,
    ShellPaneLoaded(Frame),
    ShellRendered(usize),
    ProfileContextReady {
        profile_id: String,
        ctx: RequestContext,
    },
    NativeMenuTriggered(NativeMenuAction),
    DismissModal,
}

static APP_CLOSING: AtomicBool = AtomicBool::new(false);

fn apply_app_window_icon(window: &Window) {
    if let Some(mut icon) = image_create() {
        if icon.add_png(1.0, Some(APP_ICON_PNG)) != 0 {
            window.set_window_icon(Some(&mut icon));
            window.set_window_app_icon(Some(&mut icon));
        }
    }
}

fn modal_dialog_title(modal: &ModalView, lang: &Language) -> String {
    match modal {
        ModalView::Confirm { title, .. } => title.clone(),
        ModalView::ProfileForm { id, .. } => if id.is_some() {
            lang.text("Edit Profil", "Edit Profile").to_owned()
        } else {
            lang.text("Buat Profil", "Create Profile").to_owned()
        },
        ModalView::BookmarkForm { id, .. } => if id.is_some() {
            lang.text("Edit Bookmark", "Edit Bookmark").to_owned()
        } else {
            lang.text("Tambah Bookmark", "Add Bookmark").to_owned()
        },
        ModalView::ProxyForm { profile_name, .. } => format!("Proxy: {profile_name}"),
        ModalView::DnsForm { profile_name, .. } => format!("DNS over HTTPS: {profile_name}"),
        ModalView::MagnetForm { .. } => {
            lang.text("Tambah Tautan Magnet", "Add Magnet Link").to_owned()
        }
        ModalView::TorrentProxyForm { .. } => {
            lang.text("Proxy Torrent (SOCKS5)", "Torrent Proxy (SOCKS5)").to_owned()
        }
        ModalView::WhitelistAdd { .. } => {
            lang.text("Tambah Pengecualian Iklan", "Add Ad Blocker Exception").to_owned()
        }
        ModalView::PasswordForm { entry_id, .. } => if entry_id.is_some() {
            lang.text("Edit Kata Sandi", "Edit Password").to_owned()
        } else {
            lang.text("Tambah Kata Sandi", "Add Password").to_owned()
        },
        ModalView::LockSetup { .. } => {
            lang.text("Aktifkan Kunci Browser", "Enable Browser Lock").to_owned()
        }
        ModalView::LockChange { .. } => {
            lang.text("Ubah Sandi Pengunci", "Change Lock Password").to_owned()
        }
        ModalView::LockDisable { .. } => {
            lang.text("Nonaktifkan Kunci Browser", "Disable Browser Lock").to_owned()
        }
        ModalView::MobileDeviceCustom { .. } => {
            lang.text("Perangkat Custom", "Custom Device").to_owned()
        }
        ModalView::MobileGeoCustom { .. } => {
            lang.text("Koordinat GPS Custom", "Custom GPS Coordinates").to_owned()
        }
    }
}

#[derive(Clone)]
enum NativeMenuAction {
    NewTab {
        profile_id: Option<String>,
        is_ephemeral: bool,
    },
    OpenProfilesDrawer,
    TogglePinTab(u64),
    DuplicateTab(u64),
    ToggleTabMute(u64),
    SleepTab(u64),
    CloseTab(u64),
    CloseOtherTabs(u64),
    SetDefaultProfile(String),
    ClearProfileCache(String),
    EditProfile(String),
    ExportProfileZip(String),
    ConfirmDeleteProfile {
        id: String,
        name: String,
    },
}

enum BgEvent {
    AdblockBlocked,
    UpdateChecked(Box<Result<UpdateCheckResult, String>>),
    #[cfg(windows)]
    UpdateDownloadProgress {
        downloaded: u64,
        total: Option<u64>,
    },
    #[cfg(windows)]
    UpdateDownloadFinished(Result<PathBuf, String>),
}

static BG_EVENTS: OnceLock<Mutex<VecDeque<BgEvent>>> = OnceLock::new();

fn push_bg_event(ev: BgEvent) {
    let q = BG_EVENTS.get_or_init(|| Mutex::new(VecDeque::new()));
    if let Ok(mut guard) = q.lock() {
        guard.push_back(ev);
    }
    crate::scheme::post_ui_drain_task();
}

thread_local! {
    static HOST_SLOT: RefCell<Option<ShellHost>> = const { RefCell::new(None) };
    static PENDING_EVENTS: RefCell<VecDeque<UiEvent>> = const { RefCell::new(VecDeque::new()) };
    static PROBE_SLOT: RefCell<Option<ProbeHost>> = const { RefCell::new(None) };
}

fn push_ui_event(ev: UiEvent) {
    let mut ev_opt = Some(ev);
    let executed = HOST_SLOT.with(|slot| {
        if let Ok(mut guard) = slot.try_borrow_mut() {
            if let Some(host) = guard.as_mut() {
                if let Some(event) = ev_opt.take() {
                    host.handle_event(event);
                }
                host.drain_command_channel();
                return true;
            }
        }
        false
    });
    if !executed {
        if let Some(event) = ev_opt.take() {
            PENDING_EVENTS.with(|q| q.borrow_mut().push_back(event));
            crate::scheme::post_ui_drain_task();
        }
    }
}

fn drain_all_ui_work() {
    let pending_batch = PENDING_EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut()));
    let bg_batch = BG_EVENTS
        .get_or_init(|| Mutex::new(VecDeque::new()))
        .lock()
        .map(|mut g| std::mem::take(&mut *g))
        .unwrap_or_default();
    let drained_cmds: Vec<ShellCommand> = HOST_SLOT.with(|slot| {
        let Ok(mut guard) = slot.try_borrow_mut() else {
            return Vec::new();
        };
        let Some(host) = guard.as_mut() else {
            return Vec::new();
        };
        for ev in pending_batch {
            host.handle_event(ev);
        }
        for bg in bg_batch {
            let ui_ev = match bg {
                BgEvent::AdblockBlocked => UiEvent::AdblockBlocked,
                BgEvent::UpdateChecked(r) => UiEvent::UpdateChecked(*r),
                #[cfg(windows)]
                BgEvent::UpdateDownloadProgress { downloaded, total } => {
                    UiEvent::UpdateDownloadProgress { downloaded, total }
                }
                #[cfg(windows)]
                BgEvent::UpdateDownloadFinished(r) => UiEvent::UpdateDownloadFinished(r),
            };
            host.handle_event(ui_ev);
        }
        host.collect_channel_commands()
    });
    if !drained_cmds.is_empty() {
        HOST_SLOT.with(|slot| {
            if let Ok(mut guard) = slot.try_borrow_mut() {
                if let Some(host) = guard.as_mut() {
                    for cmd in drained_cmds {
                        host.handle_command(cmd);
                    }
                }
            }
        });
    }
}

type PickerItemsMap = Rc<RefCell<HashMap<c_int, NativeMenuAction>>>;

fn read_cef_string_list(list: Option<&mut CefStringList>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(list) = list else {
        return out;
    };
    let list_ptr: *mut sys::_cef_string_list_t = list.into();
    if let Some(raw) = unsafe { list_ptr.as_mut() } {
        let count = unsafe { sys::cef_string_list_size(raw) };
        for i in 0..count {
            let mut val = unsafe { std::mem::zeroed() };
            if unsafe { sys::cef_string_list_value(raw, i, &mut val) } > 0 {
                let s = CefString::from(std::ptr::from_ref(&val)).to_string();
                if !s.is_empty() {
                    out.push(s);
                }
            }
        }
    }
    out
}

fn pct_to_cef_zoom(pct: i32) -> f64 {
    let clamped = pct.clamp(25, 400) as f64 / 100.0;
    clamped.ln() / 1.2_f64.ln()
}

fn apply_proxy_to_context(ctx: &RequestContext, mode: &ProxyMode, addr: Option<&str>) {
    let Ok(proxy_url) = build_profile_proxy_url(mode, addr) else {
        return;
    };
    let Some(dict) = dictionary_value_create() else {
        return;
    };
    match proxy_url {
        None => {
            dict.set_string(Some(&CefString::from("mode")), Some(&CefString::from("direct")));
        }
        Some(url) => {
            dict.set_string(
                Some(&CefString::from("mode")),
                Some(&CefString::from("fixed_servers")),
            );
            dict.set_string(
                Some(&CefString::from("server")),
                Some(&CefString::from(url.as_str())),
            );
        }
    }
    if let Some(mut val) = value_create() {
        let mut dict_mut = dict;
        val.set_dictionary(Some(&mut dict_mut));
        let mut err = CefString::default();
        ctx.set_preference(
            Some(&CefString::from("proxy")),
            Some(&mut val),
            Some(&mut err),
        );
    }
}

fn apply_doh_to_context(ctx: &RequestContext, mode: &DnsMode, tpl: Option<&str>) {
    let Ok(resolved) = resolve_profile_dns_template(mode, tpl) else {
        return;
    };
    if let Some(mut mode_val) = value_create() {
        let mode_s = if resolved.is_some() { "secure" } else { "off" };
        mode_val.set_string(Some(&CefString::from(mode_s)));
        let mut err = CefString::default();
        ctx.set_preference(
            Some(&CefString::from("dns_over_https.mode")),
            Some(&mut mode_val),
            Some(&mut err),
        );
    }
    if let Some(uri) = resolved {
        if let Some(mut tpl_val) = value_create() {
            tpl_val.set_string(Some(&CefString::from(uri.as_str())));
            let mut err = CefString::default();
            ctx.set_preference(
                Some(&CefString::from("dns_over_https.templates")),
                Some(&mut tpl_val),
                Some(&mut err),
            );
        }
    }
}

wrap_request_context_handler! {
    struct ShellProfileContextHandler {
        profile_id: String,
    }

    impl RequestContextHandler {
        fn on_request_context_initialized(&self, request_context: Option<&mut RequestContext>) {
            let Some(ctx) = request_context else {
                return;
            };
            push_ui_event(UiEvent::ProfileContextReady {
                profile_id: self.profile_id.clone(),
                ctx: ctx.clone(),
            });
        }
    }
}

fn make_ephemeral_request_context() -> RequestContext {
    let settings = RequestContextSettings::default();
    request_context_create_context(Some(&settings), None)
        .expect("gagal membuat RequestContext ephemeral CEF")
}

fn make_profile_request_context_async(
    data_root: &Path,
    profile_id: &str,
) -> Result<RequestContext, String> {
    let dir = cef_profile_dir_under(data_root, profile_id)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let settings = RequestContextSettings {
        cache_path: CefString::from(dir.to_string_lossy().as_ref()),
        persist_session_cookies: 1,
        ..Default::default()
    };
    let mut handler = ShellProfileContextHandler::new(profile_id.to_owned());
    request_context_create_context(Some(&settings), Some(&mut handler))
        .ok_or_else(|| "Gagal membuat konteks profil CEF.".to_owned())
}

wrap_task! {
    struct HostTickTask {}

    impl Task {
        fn execute(&self) {
            let keep_going = HOST_SLOT.with(|slot| slot.borrow().is_some());
            if !keep_going {
                return;
            }
            push_ui_event(UiEvent::Tick);
            let still_alive = HOST_SLOT.with(|slot| slot.borrow().is_some());
            if still_alive {
                let mut next = HostTickTask::new();
                let _ = post_delayed_task(ThreadId::UI, Some(&mut next), 1000);
            }
        }
    }
}

wrap_task! {
    struct FinalizeDesktopRestoreTask {
        tab_id: u64,
    }

    impl Task {
        fn execute(&self) {
            let alive = HOST_SLOT.with(|slot| slot.borrow().is_some());
            if alive {
                push_ui_event(UiEvent::FinalizeDesktopRestore {
                    tab_id: self.tab_id,
                });
            }
        }
    }
}

#[derive(Clone, Copy)]
enum CdpPendingKind {
    TimingMeasure { tab_id: u64 },
    NetworkSim { tab_id: u64, mobile: bool },
}

struct ShellHost {
    window: Window,
    state: ShellState,
    shared: Arc<SharedRuntime>,
    cmd_rx: Receiver<ShellCommand>,
    _shell_ctx: RequestContext,
    profile_contexts: HashMap<String, RequestContext>,
    initializing_contexts: HashMap<String, RequestContext>,
    pending_profile_tabs: HashMap<String, Vec<(u64, String)>>,
    tabs_bv: HashMap<u64, BrowserView>,
    tabs_mobile_bv: HashMap<u64, BrowserView>,
    url_sync_guards: HashMap<u64, UrlSyncGuard>,
    cdp_registrations: HashMap<(u64, bool), Registration>,
    pending_cdp: HashMap<c_int, CdpPendingKind>,
    next_cdp_msg_id: c_int,
    simulations: HashMap<(u64, bool), PaneSimulation>,
    shell_top_bv: BrowserView,
    top_height_cell: Rc<RefCell<c_int>>,
    left_drawer_bv: BrowserView,
    right_drawer_bv: BrowserView,
    suggest_bv: BrowserView,
    modal_bv: BrowserView,
    pw_bv: BrowserView,
    lock_bv: BrowserView,
    stage_bar_bv: BrowserView,
    stage_bar_size: Rc<RefCell<(c_int, c_int, bool, bool)>>,
    vk_bv: BrowserView,
    vk_h: Rc<RefCell<c_int>>,
    stage_row_panel: Panel,
    stage_main_panel: Panel,
    monitor_bezel_panel: Panel,
    monitor_mid_panel: Panel,
    monitor_inner_panel: Panel,
    mon_top_bv: BrowserView,
    mon_bot_bv: BrowserView,
    phone_bezel_panel: Panel,
    phone_mid_panel: Panel,
    phone_inner_panel: Panel,
    phone_top_bv: BrowserView,
    phone_bot_bv: BrowserView,
    phone_size_cell: Rc<RefCell<(c_int, c_int, bool, bool)>>,
    right_gutter_w: c_int,
    last_applied_mobile_scale: HashMap<u64, i32>,
    dom_fullscreen: Option<(u64, bool)>,
    f11_fullscreen: bool,
    last_stage_mode: u8,
    body_panel: Panel,
    body_layout: BoxLayout,
    root_panel: Panel,
    root_layout: BoxLayout,
    stage_panel: Panel,
    left_overlay: Option<OverlayController>,
    right_overlay: Option<OverlayController>,
    suggest_win: Option<Window>,
    modal_win: Option<Window>,
    pw_win: Option<Window>,
    last_modal_size: Option<(c_int, c_int)>,
    active_menu: Option<(MenuModel, MenuModelDelegate)>,
    cef_download_cbs: HashMap<u32, DownloadItemCallback>,
    cef_dl_map: HashMap<u32, String>,
    last_had_active_dl: bool,
    window_size: Size,
    omnibox_bounds: Option<(c_int, c_int, c_int)>,
    shell_smoke: bool,
    shell_rendered_tabs: Option<usize>,
    shell_theme_received: bool,
    last_sent_regions: Vec<(i32, i32, i32, i32, c_int)>,
}

impl ShellHost {
    fn sync_shared_runtime(&self) {
        *self.shared.adblock_prefs.write().unwrap() = self.state.prefs.adblock.clone();
        *self.shared.language.write().unwrap() = self.state.prefs.language.clone();
        {
            let mut urls = self.shared.tab_urls.write().unwrap();
            let mut profs = self.shared.tab_profiles.write().unwrap();
            urls.clear();
            profs.clear();
            for tab in &self.state.tabs {
                urls.insert(tab.id, tab.url.clone());
                profs.insert(
                    tab.id,
                    (
                        tab.profile_id.clone(),
                        tab.profile_name.clone(),
                        tab.profile_color.clone(),
                        tab.is_ephemeral,
                    ),
                );
            }
        }
        {
            let mut plist = self.shared.profiles_snapshot.write().unwrap();
            *plist = self
                .state
                .profiles
                .iter()
                .map(|p| (p.id.clone(), p.name.clone()))
                .collect();
        }
    }

    fn collect_channel_commands(&self) -> Vec<ShellCommand> {
        let mut cmds = Vec::new();
        while let Ok(cmd) = self.cmd_rx.try_recv() {
            cmds.push(cmd);
        }
        cmds
    }

    fn drain_command_channel(&mut self) {
        let cmds = self.collect_channel_commands();
        for cmd in cmds {
            self.handle_command(cmd);
        }
    }

    fn apply_context_network_prefs(&self, profile_id: &str, ctx: &RequestContext) {
        if let Some(prof) = self.state.find_profile(profile_id) {
            if prof.proxy_mode != ProxyMode::Direct {
                apply_proxy_to_context(ctx, &prof.proxy_mode, prof.proxy_address.as_deref());
            }
            if prof.dns_mode != DnsMode::System {
                apply_doh_to_context(ctx, &prof.dns_mode, prof.dns_template.as_deref());
            }
        }
    }

    fn apply_tab_audio_and_zoom(&self, tab_id: u64) {
        let Some(tab) = self.state.tabs.iter().find(|t| t.id == tab_id) else {
            return;
        };
        let Some(browser) = self.tabs_bv.get(&tab_id).and_then(|bv| bv.browser()) else {
            return;
        };
        let Some(host) = browser.host() else {
            return;
        };
        let muted = self.state.prefs.sound_muted || tab.is_muted;
        host.set_audio_muted(if muted { 1 } else { 0 });
        host.set_zoom_level(pct_to_cef_zoom(tab.zoom_percent));
        if self.state.prefs.sound_volume < 100 && !muted {
            if let Some(frame) = browser.main_frame() {
                let vol = (self.state.prefs.sound_volume as f32 / 100.0).clamp(0.0, 1.0);
                let js = format!(
                    "document.querySelectorAll('audio,video').forEach(function(m){{try{{m.volume={vol:.2};}}catch(e){{}}}});"
                );
                frame.execute_java_script(Some(&CefString::from(js.as_str())), None, 0);
            }
        }
    }

    fn apply_all_tabs_audio(&self) {
        for tab in &self.state.tabs {
            self.apply_tab_audio_and_zoom(tab.id);
        }
    }

    fn attach_tab_browser_view(&mut self, tab_id: u64, url: &str, mut ctx: RequestContext) {
        if !self.state.tabs.iter().any(|t| t.id == tab_id) {
            return;
        }
        let mut client = SiteClient::new(tab_id, false, Arc::clone(&self.shared));
        let mut bv_delegate = SiteBrowserViewDelegate::new();
        let settings = BrowserSettings::default();
        let defer = self.state.tabs.iter().any(|t| t.id == tab_id
            && t.net_scope.pane_preset(t.net_preset, false) != NetworkPreset::Normal);
        let cef_url = (!defer).then(|| CefString::from(url));
        if let Some(bv) = browser_view_create(
            Some(&mut client),
            cef_url.as_ref(),
            Some(&settings),
            None,
            Some(&mut ctx),
            Some(&mut bv_delegate),
        ) {
            let mut view = View::from(&bv);
            view.set_visible(if self.state.active_tab_id == Some(tab_id) {
                1
            } else {
                0
            });
            self.monitor_inner_panel.add_child_view(Some(&mut view));
            if let Some(b) = bv.browser() {
                self.ensure_cdp_observer(tab_id, false, &b);
            }
            self.tabs_bv.insert(tab_id, bv);
            if defer {
                self.simulations.entry((tab_id, false)).or_default().initial_url = Some(url.to_owned());
                self.apply_network_simulation_for_tab(tab_id);
            }
            self.apply_tab_audio_and_zoom(tab_id);
        }
    }

    fn call_cdp(&mut self, browser: &Browser, method: &str, params_json: &str) -> c_int {
        let Some(host) = browser.host() else {
            return 0;
        };
        self.next_cdp_msg_id = self.next_cdp_msg_id.saturating_add(1).max(1);
        let msg_id = self.next_cdp_msg_id;
        let mut dict_opt = if params_json.trim().is_empty() || params_json.trim() == "{}" {
            None
        } else {
            parse_json(
                Some(&CefString::from(params_json)),
                JsonParserOptions::RFC,
            )
            .and_then(|v| v.dictionary())
        };
        host.execute_dev_tools_method(msg_id, Some(&CefString::from(method)), dict_opt.as_mut())
    }

    fn ensure_cdp_observer(&mut self, tab_id: u64, is_mobile: bool, browser: &Browser) {
        if self.cdp_registrations.contains_key(&(tab_id, is_mobile)) {
            return;
        }
        if let Some(host) = browser.host() {
            let mut obs = TabDevToolsObserver::new(tab_id, is_mobile);
            if let Some(reg) = host.add_dev_tools_message_observer(Some(&mut obs)) {
                self.cdp_registrations.insert((tab_id, is_mobile), reg);
            }
        }
    }

    fn effective_stage_dimensions(&self) -> (c_int, c_int) {
        let top_h = if self.dom_fullscreen.is_some() {
            0
        } else {
            self.state.topbar_height_dip()
        };
        let win_w = self.window_size.width.max(760);
        let win_h = self.window_size.height.max(540);
        let avail_w = (win_w - self.right_gutter_w).max(400);
        let stage_b = View::from(&self.stage_panel).bounds();
        let w = if stage_b.width > 10 && (self.right_gutter_w == 0 || stage_b.width <= avail_w) {
            stage_b.width
        } else {
            avail_w
        };
        let h = stage_b.height.max((win_h - top_h).max(120));
        (w, h)
    }

    fn tab_stage_scale(&self, tab_id: u64) -> f32 {
        let Some(tab) = self.state.tabs.iter().find(|t| t.id == tab_id) else {
            return 1.0;
        };
        if !tab.mobile_sim.enabled {
            return 1.0;
        }
        let (w, h) = self.effective_stage_dimensions();
        compute_stage_layout(StageRect::new(0.0, 0.0, w as f32, h as f32), &tab.mobile_sim)
            .effective_scale
    }

    fn apply_mobile_simulation_for_tab(&mut self, tab_id: u64, reload_after: bool) {
        let Some(cfg) = self
            .state
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .map(|t| t.mobile_sim.clone())
        else {
            return;
        };
        let Some(browser) = self.tabs_bv.get(&tab_id).and_then(|bv| bv.browser()) else {
            return;
        };
        self.ensure_cdp_observer(tab_id, false, &browser);
        let scale = self.tab_stage_scale(tab_id);
        self.last_applied_mobile_scale
            .insert(tab_id, (scale * 1000.0).round() as i32);
        if let Some(ov) = build_user_agent_cdp_json(&cfg) {
            self.call_cdp(&browser, "Emulation.setUserAgentOverride", &ov.cdp_json);
        } else {
            self.call_cdp(&browser, "Emulation.setUserAgentOverride", r#"{"userAgent":""}"#);
        }
        self.call_cdp(&browser, "Emulation.resetPageScaleFactor", "{}");
        self.call_cdp(
            &browser,
            "Emulation.setDeviceMetricsOverride",
            &build_device_metrics_cdp_json(&cfg, scale),
        );
        self.call_cdp(
            &browser,
            "Emulation.setTouchEmulationEnabled",
            r#"{"enabled":true,"maxTouchPoints":5}"#,
        );
        self.call_cdp(
            &browser,
            "Emulation.setEmitTouchEventsForMouse",
            r#"{"enabled":true,"configuration":"mobile"}"#,
        );
        self.call_cdp(
            &browser,
            "Emulation.setEmulatedMedia",
            &build_emulated_media_cdp_json(cfg.color_scheme, true),
        );
        if let Some(geo_json) = build_geolocation_cdp_json(&cfg.geo) {
            self.call_cdp(&browser, "Emulation.setGeolocationOverride", &geo_json);
        } else {
            self.call_cdp(&browser, "Emulation.clearGeolocationOverride", "{}");
        }
        if reload_after {
            browser.reload();
        }
    }

    fn send_desktop_emulation_reset(&mut self, tab_id: u64, browser: &Browser) {
        self.ensure_cdp_observer(tab_id, false, browser);
        for (method, params) in roletab_core::mobile_sim::DESKTOP_EMULATION_RESET_CDP_CALLS {
            self.call_cdp(browser, method, params);
        }
        if let Some(host) = browser.host() {
            host.was_resized();
        }
    }

    fn clear_mobile_simulation_for_tab(&mut self, tab_id: u64, reload_after: bool) {
        self.last_applied_mobile_scale.remove(&tab_id);
        let Some(browser) = self.tabs_bv.get(&tab_id).and_then(|bv| bv.browser()) else {
            return;
        };
        self.send_desktop_emulation_reset(tab_id, &browser);
        if reload_after {
            let mut task = FinalizeDesktopRestoreTask::new(tab_id);
            let _ = post_delayed_task(ThreadId::UI, Some(&mut task), 80);
        }
    }

    fn ensure_dual_view_companion(&mut self, tab_id: u64) {
        if self.tabs_mobile_bv.contains_key(&tab_id) {
            return;
        }
        let Some(tab) = self.state.tabs.iter().find(|t| t.id == tab_id).cloned() else {
            return;
        };
        let mut ctx = if tab.is_ephemeral {
            make_ephemeral_request_context()
        } else if let Some(c) = self.profile_contexts.get(&tab.profile_id).cloned() {
            c
        } else {
            return;
        };
        let mut client = SiteClient::new(tab_id, true, Arc::clone(&self.shared));
        let mut bv_delegate = SiteBrowserViewDelegate::new();
        let settings = BrowserSettings::default();
        let defer = tab.net_scope.pane_preset(tab.net_preset, true) != NetworkPreset::Normal;
        let cef_url = (!defer).then(|| CefString::from(tab.url.as_str()));
        if let Some(bv) = browser_view_create(
            Some(&mut client),
            cef_url.as_ref(),
            Some(&settings),
            None,
            Some(&mut ctx),
            Some(&mut bv_delegate),
        ) {
            let mut view = View::from(&bv);
            view.set_visible(if self.state.active_tab_id == Some(tab_id) {
                1
            } else {
                0
            });
            self.phone_inner_panel.add_child_view(Some(&mut view));
            if let Some(b) = bv.browser() {
                self.ensure_cdp_observer(tab_id, true, &b);
            }
            self.tabs_mobile_bv.insert(tab_id, bv);
            self.url_sync_guards.insert(tab_id, UrlSyncGuard::default());
            if defer {
                self.simulations.entry((tab_id, true)).or_default().initial_url = Some(tab.url);
                self.apply_network_simulation_for_tab(tab_id);
            }
        }
    }

    fn close_dual_view_companion(&mut self, tab_id: u64) {
        self.url_sync_guards.remove(&tab_id);
        self.cdp_registrations.remove(&(tab_id, true));
        self.simulations.remove(&(tab_id, true));
        self.pending_cdp.retain(|_, op| !matches!(*op, CdpPendingKind::NetworkSim { tab_id: id, mobile: true } if id == tab_id));
        self.cancel_timing(tab_id);
        if let Some(tab) = self.state.tabs.iter_mut().find(|tab| tab.id == tab_id) {
            if !tab.dual_view_active {
                tab.leave_dual_view();
            }
        }
        self.sync_network_status(tab_id);
        if let Some(bv) = self.tabs_mobile_bv.remove(&tab_id) {
            let mut view = View::from(&bv);
            if let Some(parent) = view.parent_view().and_then(|pv| pv.as_panel()) {
                parent.remove_child_view(Some(&mut view));
            }
            if let Some(b) = bv.browser() {
                if let Some(h) = b.host() {
                    h.close_browser(1);
                }
            }
        }
    }

    fn apply_dual_view_cdp(&mut self, tab_id: u64, mob_h: i32) {
        let Some(cfg) = self
            .state
            .tabs
            .iter()
            .find(|t| t.id == tab_id && t.dual_view_active)
            .map(|t| t.split_config.clone())
        else {
            return;
        };
        let Some(browser) = self.tabs_mobile_bv.get(&tab_id).and_then(|bv| bv.browser()) else {
            return;
        };
        self.ensure_cdp_observer(tab_id, true, &browser);
        let metrics = serde_json::json!({
            "width": cfg.mobile_preset.width_dip() as i32,
            "height": mob_h.max(120),
            "deviceScaleFactor": 2.0,
            "mobile": true,
            "fitWindow": false
        })
        .to_string();
        self.call_cdp(&browser, "Emulation.setDeviceMetricsOverride", &metrics);
        self.call_cdp(
            &browser,
            "Emulation.setTouchEmulationEnabled",
            r#"{"enabled":true,"maxTouchPoints":5}"#,
        );
        let ua_json = if cfg.mobile_ua {
            serde_json::json!({ "userAgent": roletab_core::responsive::ANDROID_MOBILE_USER_AGENT }).to_string()
        } else {
            r#"{"userAgent":""}"#.to_owned()
        };
        self.call_cdp(&browser, "Emulation.setUserAgentOverride", &ua_json);
    }

    fn inject_dual_sync_hooks(&mut self, tab_id: u64) {
        let Some(dual) = self
            .state
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .map(|t| t.dual_view_active)
        else {
            return;
        };
        if !dual {
            return;
        }
        let targets = [
            (false, PaneRole::Desktop, self.tabs_bv.get(&tab_id).and_then(|bv| bv.browser())),
            (true, PaneRole::Mobile, self.tabs_mobile_bv.get(&tab_id).and_then(|bv| bv.browser())),
        ];
        for (is_mob, role, b_opt) in targets {
            let Some(browser) = b_opt else {
                continue;
            };
            self.ensure_cdp_observer(tab_id, is_mob, &browser);
            self.call_cdp(&browser, "Runtime.enable", "{}");
            self.call_cdp(&browser, "Runtime.addBinding", r#"{"name":"__rtDualSync"}"#);
            if let Some(frame) = browser.main_frame() {
                let s1 = build_scroll_hook_script("window.__rtDualSync", role);
                let s2 = build_dom_sync_hook_script("window.__rtDualSync", role);
                frame.execute_java_script(Some(&CefString::from(s1.as_str())), None, 0);
                frame.execute_java_script(Some(&CefString::from(s2.as_str())), None, 0);
            }
        }
    }

    fn sync_network_status(&mut self, tab_id: u64) {
        if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == tab_id) {
            let mut panes = [false, true].into_iter()
                .filter_map(|mobile| self.simulations.get(&(tab_id, mobile)));
            tab.net_pending = panes.clone().any(PaneSimulation::pending);
            tab.net_failed = panes.any(|p| p.failed);
        }
    }

    fn apply_network_simulation_for_tab(&mut self, tab_id: u64) {
        let Some(tab) = self.state.tabs.iter().find(|t| t.id == tab_id) else { return };
        let (dual, preset, scope) = (tab.dual_view_active, tab.net_preset, tab.net_scope);
        for mobile in [false, true] {
            if mobile && !dual {
                continue;
            }
            let target = scope.pane_preset(preset, mobile);
            let pane = (tab_id, mobile);
            if target == NetworkPreset::Normal && !self.simulations.contains_key(&pane) {
                continue;
            }
            let command = self.simulations.entry(pane).or_default().request(target);
            self.advance_network(pane, command);
        }
        self.sync_network_status(tab_id);
    }

    fn advance_network(&mut self, pane: (u64, bool), mut command: Option<(&str, &str)>) {
        let (tab_id, mobile) = pane;
        let views = if mobile { &self.tabs_mobile_bv } else { &self.tabs_bv };
        let browser = views.get(&tab_id).and_then(|view| view.browser());
        if let Some(b) = &browser {
            self.ensure_cdp_observer(tab_id, mobile, b);
        }
        while let Some((method, params)) = command {
            if let Some(b) = browser.as_ref().filter(|_| self.cdp_registrations.contains_key(&pane)) {
                let mid = self.call_cdp(b, method, params);
                if mid > 0 {
                    self.pending_cdp.insert(mid, CdpPendingKind::NetworkSim { tab_id, mobile });
                    return;
                }
            }
            // Treat immediate rejection exactly like an asynchronous failure.
            command = self.simulations.get_mut(&pane).and_then(|sim| sim.complete(false));
        }
        if let Some(sim) = self.simulations.get_mut(&pane) {
            if !sim.pending() && !sim.failed && sim.initial_url.is_some() {
                if let Some(frame) = browser.and_then(|b| b.main_frame()) {
                    if let Some(url) = sim.initial_url.take() {
                        frame.load_url(Some(&CefString::from(url.as_str())));
                    }
                } else {
                    sim.failed = true;
                }
            }
        }
    }

    fn cancel_timing(&mut self, tab_id: u64) {
        self.pending_cdp.retain(|_, op| !matches!(*op, CdpPendingKind::TimingMeasure { tab_id: id } if id == tab_id));
        if let Some(tab) = self.state.tabs.iter_mut().find(|tab| tab.id == tab_id) {
            tab.diag_timing_pending = false;
        }
    }

    fn measure_timing_for_tab(&mut self, tab_id: u64) {
        self.cancel_timing(tab_id);
        if !self.state.is_dev_mode() || self.state.active_tab_id != Some(tab_id)
            || !self.state.active_tab().is_some_and(|t| t.diagnostics_open)
        {
            return;
        }
        let Some((dual, scope)) = self
            .state
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .map(|t| (t.dual_view_active, t.net_scope))
        else {
            return;
        };
        let is_mob = dual && scope == NetworkScope::Mobile;
        let browser_opt = if is_mob {
            self.tabs_mobile_bv.get(&tab_id).and_then(|bv| bv.browser())
        } else {
            self.tabs_bv.get(&tab_id).and_then(|bv| bv.browser())
        };
        let Some(browser) = browser_opt else {
            return;
        };
        self.ensure_cdp_observer(tab_id, is_mob, &browser);
        let params = serde_json::json!({
            "expression": format!("JSON.stringify(({TIMING_SCRIPT}))"),
            "returnByValue": true
        })
        .to_string();
        let mid = self.call_cdp(&browser, "Runtime.evaluate", &params);
        if mid > 0 {
            self.pending_cdp
                .insert(mid, CdpPendingKind::TimingMeasure { tab_id });
            if let Some(t) = self.state.tabs.iter_mut().find(|x| x.id == tab_id) {
                t.diag_timing_pending = true;
            }
        }
    }

    fn open_devtools_for_tab(&mut self, tab_id: u64, target: Option<&str>) {
        if !self.state.is_dev_mode() {
            return;
        }
        let dual = self
            .state
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .is_some_and(|t| t.dual_view_active);
        let targets: Vec<bool> = match target {
            Some("mobile") if dual => vec![true],
            Some("desktop") => vec![false],
            _ if dual => vec![false, true],
            _ => vec![false],
        };
        for is_mob in targets {
            let b_opt = if is_mob {
                self.tabs_mobile_bv.get(&tab_id).and_then(|bv| bv.browser())
            } else {
                self.tabs_bv.get(&tab_id).and_then(|bv| bv.browser())
            };
            if let Some(b) = b_opt {
                if let Some(host) = b.host() {
                    let wi = WindowInfo::default();
                    let bs = BrowserSettings::default();
                    host.show_dev_tools(Some(&wi), None, Some(&bs), None);
                }
            }
        }
    }

    fn open_tab_with_context(
        &mut self,
        profile_id: Option<&str>,
        is_ephemeral: bool,
        url: Option<&str>,
        _make_active: bool,
    ) {
        let tab = self.state.open_tab_entry(profile_id, is_ephemeral, url);
        self.sync_shared_runtime();
        let tab_id = tab.id;
        let open_url = tab.url.clone();
        self.ensure_tab_attached(tab_id, &tab.profile_id, tab.is_ephemeral, &open_url);
        self.sync_active_tab_visibility();
        self.push_snapshot();
        self.state.save_session_if_enabled();
    }

    fn ensure_tab_attached(
        &mut self,
        tab_id: u64,
        profile_id: &str,
        is_ephemeral: bool,
        url: &str,
    ) {
        if self.tabs_bv.contains_key(&tab_id) {
            return;
        }
        if is_ephemeral {
            let ctx = make_ephemeral_request_context();
            self.attach_tab_browser_view(tab_id, url, ctx);
        } else if let Some(ctx) = self.profile_contexts.get(profile_id).cloned() {
            self.apply_context_network_prefs(profile_id, &ctx);
            self.attach_tab_browser_view(tab_id, url, ctx);
        } else {
            self.pending_profile_tabs
                .entry(profile_id.to_owned())
                .or_default()
                .push((tab_id, url.to_owned()));
            if !self.initializing_contexts.contains_key(profile_id) {
                match make_profile_request_context_async(&self.state.data_root, profile_id) {
                    Ok(ctx) => {
                        self.initializing_contexts.insert(profile_id.to_owned(), ctx);
                    }
                    Err(error) => {
                        self.pending_profile_tabs.remove(profile_id);
                        self.state.profile_error = Some(error);
                        self.push_snapshot();
                    }
                }
            }
        }
    }

    fn wake_tab_if_sleeping(&mut self, id: u64) {
        let Some((pid, eph, url, sleeping)) = self
            .state
            .tabs
            .iter()
            .find(|t| t.id == id)
            .map(|t| (t.profile_id.clone(), t.is_ephemeral, t.url.clone(), t.is_sleeping))
        else {
            return;
        };
        if !sleeping {
            return;
        }
        if let Some(t) = self.state.tabs.iter_mut().find(|t| t.id == id) {
            t.is_sleeping = false;
            t.last_active_ms = now_ms();
        }
        self.ensure_tab_attached(id, &pid, eph, &url);
    }

    fn sleep_tab(&mut self, id: u64) -> bool {
        let can_sleep = self.state.tabs.iter().find(|t| t.id == id).is_some_and(|t| {
            !t.is_sleeping
                && Some(t.id) != self.state.active_tab_id
                && !t.is_pinned
                && !t.is_playing_audio
                && t.local_media_kind.is_none()
        });
        if !can_sleep {
            return false;
        }
        if let Some(t) = self.state.tabs.iter_mut().find(|t| t.id == id) {
            t.is_sleeping = true;
        }
        self.close_tab_views(&[id]);
        true
    }

    fn exit_dom_fullscreen_if_active(&mut self) {
        self.shared
            .dom_fullscreen_active
            .store(false, Ordering::Relaxed);
        if let Some((tid, is_mob)) = self.dom_fullscreen.take() {
            let browser = if is_mob {
                self.tabs_mobile_bv.get(&tid).and_then(|bv| bv.browser())
            } else {
                self.tabs_bv.get(&tid).and_then(|bv| bv.browser())
            };
            if let Some(b) = browser {
                if let Some(h) = b.host() {
                    h.exit_fullscreen(0);
                }
            }
            if !self.f11_fullscreen {
                self.window.set_fullscreen(0);
            }
        }
    }

    fn sync_active_tab_visibility(&mut self) {
        let active_id = self.state.active_tab_id;
        self.pending_cdp.retain(|_, op| !matches!(*op, CdpPendingKind::TimingMeasure { tab_id } if Some(tab_id) != active_id));
        for tab in &mut self.state.tabs {
            if Some(tab.id) != active_id {
                tab.diag_timing_pending = false;
            }
        }
        let locked = self.state.lock.is_locked();
        let fs_info = if !locked { self.dom_fullscreen } else { None };
        for (&id, bv) in &self.tabs_bv {
            let visible = if let Some((fs_id, fs_mob)) = fs_info {
                id == fs_id && !fs_mob
            } else {
                Some(id) == active_id && !locked
            };
            let view = View::from(bv);
            view.set_visible(if visible { 1 } else { 0 });
            if let Some(b) = bv.browser() {
                if let Some(h) = b.host() {
                    h.was_hidden(if visible { 0 } else { 1 });
                }
            }
        }
        let dual_active = self
            .state
            .active_tab()
            .is_some_and(|t| t.dual_view_active && !locked);
        for (&id, mbv) in &self.tabs_mobile_bv {
            let visible = if let Some((fs_id, fs_mob)) = fs_info {
                id == fs_id && fs_mob
            } else {
                Some(id) == active_id && dual_active
            };
            View::from(mbv).set_visible(if visible { 1 } else { 0 });
            if let Some(b) = mbv.browser() {
                if let Some(h) = b.host() {
                    h.was_hidden(if visible { 0 } else { 1 });
                }
            }
        }
        self.body_panel.layout();
        self.root_panel.layout();
        self.window.layout();
        self.sync_stage_bounds();

        let title = match self.state.active_tab() {
            Some(tab) if !tab.title.is_empty() && tab.title != tab.url => {
                format!("{} - {}", tab.title, APP_TITLE)
            }
            _ => APP_TITLE.to_owned(),
        };
        self.window.set_title(Some(&CefString::from(title.as_str())));
    }

    fn sync_stage_bounds(&mut self) {
        self.sync_right_gutter();
        let locked = self.state.lock.is_locked();
        let (stage_w, stage_h) = self.effective_stage_dimensions();
        let is_dark = self.state.effective_theme() == "dark";
        let canvas_col = if is_dark { 0xFF16191E_u32 } else { 0xFFE9EDF3_u32 };
        let normal_bg = if is_dark { 0xFF1E1F22_u32 } else { 0xFFFFFFFF_u32 };
        let bezel_col = 0xFF21252E_u32;
        let rim_col = 0xFF424A5C_u32;

        fn reparent_into(target: &Panel, view: &mut View) {
            let target_id = View::from(target).id();
            if let Some(cur) = view.parent_view().and_then(|pv| pv.as_panel()) {
                if View::from(&cur).id() == target_id {
                    return;
                }
                cur.remove_child_view(Some(view));
            }
            target.add_child_view(Some(view));
        }

        let fs_active = if !locked { self.dom_fullscreen } else { None };
        let (aid_opt, dual, split_cfg, mob_cfg) = if fs_active.is_some() {
            (self.state.active_tab_id, false, Default::default(), Default::default())
        } else if !locked && self.state.is_dev_mode() {
            match self.state.active_tab() {
                Some(t) => (Some(t.id), t.dual_view_active, t.split_config.clone(), t.mobile_sim.clone()),
                None => (None, false, Default::default(), Default::default()),
            }
        } else {
            (self.state.active_tab_id, false, Default::default(), Default::default())
        };

        let mode: u8 = if fs_active.is_some_and(|(_, m)| m) {
            3
        } else if dual {
            1
        } else if mob_cfg.enabled {
            2
        } else {
            0
        };

        // Adding a BrowserView to a window starts a renderer. Keep simulation
        // controls detached until the first Dual-View or Mobile Sim session.
        if matches!(mode, 1 | 2) && View::from(&self.stage_bar_bv).parent_view().is_none() {
            self.stage_panel.add_child_view_at(Some(&mut View::from(&self.stage_bar_bv)), 0);
            for (panel, top, bottom) in [
                (&self.monitor_bezel_panel, &self.mon_top_bv, &self.mon_bot_bv),
                (&self.phone_bezel_panel, &self.phone_top_bv, &self.phone_bot_bv),
            ] {
                panel.add_child_view_at(Some(&mut View::from(top)), 0);
                panel.add_child_view(Some(&mut View::from(bottom)));
            }
            self.phone_inner_panel.add_child_view(Some(&mut View::from(&self.vk_bv)));
        }

        if let Some(aid) = aid_opt {
            let active_bv = if mode == 3 {
                self.tabs_mobile_bv.get(&aid).cloned()
            } else {
                self.tabs_bv.get(&aid).cloned()
            };
            if let Some(bv) = active_bv {
                let mut v = View::from(&bv);
                if mode == 2 {
                    reparent_into(&self.phone_inner_panel, &mut v);
                } else {
                    reparent_into(&self.monitor_inner_panel, &mut v);
                }
            }
        }

        match mode {
            1 => {
                let Some(aid) = aid_opt else { return; };
                self.ensure_dual_view_companion(aid);
                let split = compute_split_layout(0.0, 0.0, stage_w as f32, stage_h as f32, &split_cfg);

                self.stage_panel.set_background_color(canvas_col);
                self.stage_row_panel.set_background_color(canvas_col);
                self.stage_main_panel.set_background_color(canvas_col);
                self.monitor_bezel_panel.set_background_color(canvas_col);
                self.monitor_mid_panel.set_background_color(rim_col);
                self.monitor_inner_panel.set_background_color(bezel_col);
                self.phone_bezel_panel.set_background_color(canvas_col);
                self.phone_mid_panel.set_background_color(rim_col);
                self.phone_inner_panel.set_background_color(bezel_col);

                *self.stage_bar_size.borrow_mut() = (stage_w, 34, false, true);
                View::from(&self.stage_bar_bv).set_visible(1);
                View::from(&self.stage_bar_bv).invalidate_layout();
                View::from(&self.vk_bv).set_visible(0);
                View::from(&self.mon_top_bv).set_visible(1);
                View::from(&self.mon_bot_bv).set_visible(1);
                View::from(&self.phone_top_bv).set_visible(1);
                View::from(&self.phone_bot_bv).set_visible(1);

                *self.phone_size_cell.borrow_mut() = (
                    (split.phone.chassis.w.round() as c_int).clamp(240, (stage_w / 2).max(240)),
                    (split.phone.chassis.h.round() as c_int).max(320),
                    true,
                    false,
                );
                View::from(&self.monitor_bezel_panel).set_visible(1);
                View::from(&self.phone_bezel_panel).set_visible(1);

                if self.last_stage_mode != 1 {
                    let main_box = BoxLayoutSettings {
                        horizontal: 1,
                        inside_border_insets: Insets { top: 10, left: 10, bottom: 10, right: 10 },
                        between_child_spacing: 10,
                        cross_axis_alignment: AxisAlignment::STRETCH,
                        ..Default::default()
                    };
                    if let Some(ml) = self.stage_main_panel.set_to_box_layout(Some(&main_box)) {
                        ml.set_flex_for_view(Some(&mut View::from(&self.monitor_bezel_panel)), 1);
                        ml.set_flex_for_view(Some(&mut View::from(&self.phone_bezel_panel)), 0);
                    }
                    let _ = self.monitor_mid_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                        horizontal: 1,
                        inside_border_insets: Insets { top: 0, left: 2, bottom: 0, right: 2 },
                        cross_axis_alignment: AxisAlignment::STRETCH,
                        ..Default::default()
                    }));
                    if let Some(mml) = self.monitor_mid_panel.get_layout().and_then(|x| x.as_box_layout()) {
                        mml.set_flex_for_view(Some(&mut View::from(&self.monitor_inner_panel)), 1);
                    }
                    let _ = self.monitor_inner_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                        horizontal: 0,
                        inside_border_insets: Insets { top: 0, left: 8, bottom: 0, right: 8 },
                        cross_axis_alignment: AxisAlignment::STRETCH,
                        ..Default::default()
                    }));
                    let _ = self.phone_mid_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                        horizontal: 1,
                        inside_border_insets: Insets { top: 0, left: 2, bottom: 0, right: 2 },
                        cross_axis_alignment: AxisAlignment::STRETCH,
                        ..Default::default()
                    }));
                    if let Some(pml) = self.phone_mid_panel.get_layout().and_then(|x| x.as_box_layout()) {
                        pml.set_flex_for_view(Some(&mut View::from(&self.phone_inner_panel)), 1);
                    }
                    let _ = self.phone_inner_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                        horizontal: 0,
                        inside_border_insets: Insets { top: 0, left: 8, bottom: 0, right: 8 },
                        between_child_spacing: 6,
                        cross_axis_alignment: AxisAlignment::STRETCH,
                        ..Default::default()
                    }));
                    self.last_stage_mode = 1;
                }
                if let Some(l) = self.monitor_inner_panel.get_layout().and_then(|x| x.as_box_layout()) {
                    if let Some(bv) = self.tabs_bv.get(&aid) {
                        l.set_flex_for_view(Some(&mut View::from(bv)), 1);
                    }
                }
                if let Some(pl) = self.phone_inner_panel.get_layout().and_then(|x| x.as_box_layout()) {
                    if let Some(mbv) = self.tabs_mobile_bv.get(&aid) {
                        pl.set_flex_for_view(Some(&mut View::from(mbv)), 1);
                    }
                }

                if let Some(bv) = self.tabs_bv.get(&aid) {
                    View::from(bv).set_visible(1);
                    let zoom_pct = (split.desktop_zoom * 100.0).round() as i32;
                    if let Some(t) = self.state.tabs.iter_mut().find(|x| x.id == aid) {
                        t.desktop_zoom_pct = zoom_pct;
                    }
                    if let Some(b) = bv.browser() {
                        if let Some(h) = b.host() {
                            h.set_zoom_level(pct_to_cef_zoom(zoom_pct));
                        }
                    }
                }
                if let Some(mbv) = self.tabs_mobile_bv.get(&aid) {
                    View::from(mbv).set_visible(1);
                    if let Some(b) = mbv.browser() {
                        if let Some(h) = b.host() {
                            h.was_hidden(0);
                        }
                    }
                }
                self.monitor_inner_panel.invalidate_layout();
                self.monitor_mid_panel.invalidate_layout();
                self.monitor_bezel_panel.invalidate_layout();
                self.phone_inner_panel.invalidate_layout();
                self.phone_mid_panel.invalidate_layout();
                self.phone_bezel_panel.invalidate_layout();
                self.stage_main_panel.invalidate_layout();
                self.stage_row_panel.invalidate_layout();
                self.stage_panel.invalidate_layout();
                self.window.layout();

                if let Some(mbv) = self.tabs_mobile_bv.get(&aid) {
                    let mr = View::from(mbv).bounds();
                    self.apply_dual_view_cdp(aid, mr.height.max(320));
                }
            }
            2 => {
                let Some(aid) = aid_opt else { return; };
                let layout = compute_stage_layout(
                    StageRect::new(0.0, 0.0, stage_w as f32, stage_h as f32),
                    &mob_cfg,
                );
                self.stage_panel.set_background_color(canvas_col);
                self.stage_row_panel.set_background_color(canvas_col);
                self.stage_main_panel.set_background_color(canvas_col);
                self.phone_bezel_panel.set_background_color(canvas_col);
                self.phone_mid_panel.set_background_color(rim_col);
                self.phone_inner_panel.set_background_color(bezel_col);

                *self.stage_bar_size.borrow_mut() = (stage_w, 36, false, true);
                View::from(&self.stage_bar_bv).set_visible(1);
                View::from(&self.stage_bar_bv).invalidate_layout();

                let max_ch_w = (stage_w - 24).max(220);
                let max_ch_h = (stage_h - 56).max(260);
                *self.phone_size_cell.borrow_mut() = (
                    (layout.chassis.w.round() as c_int).clamp(220, max_ch_w),
                    (layout.chassis.h.round() as c_int).clamp(260, max_ch_h),
                    true,
                    true,
                );
                View::from(&self.monitor_bezel_panel).set_visible(0);
                View::from(&self.mon_top_bv).set_visible(0);
                View::from(&self.mon_bot_bv).set_visible(0);
                View::from(&self.phone_bezel_panel).set_visible(1);
                View::from(&self.phone_top_bv).set_visible(1);
                View::from(&self.phone_bot_bv).set_visible(1);

                if let Some(kb) = layout.keyboard {
                    *self.vk_h.borrow_mut() = (kb.h.round() as c_int).clamp(110, 260);
                    View::from(&self.vk_bv).set_visible(1);
                    View::from(&self.vk_bv).invalidate_layout();
                } else {
                    View::from(&self.vk_bv).set_visible(0);
                }

                if self.last_stage_mode != 2 {
                    let main_box = BoxLayoutSettings {
                        horizontal: 0,
                        inside_border_insets: Insets { top: 10, left: 10, bottom: 10, right: 10 },
                        main_axis_alignment: AxisAlignment::CENTER,
                        cross_axis_alignment: AxisAlignment::CENTER,
                        ..Default::default()
                    };
                    let _ = self.stage_main_panel.set_to_box_layout(Some(&main_box));
                    if let Some(pbl) = self.phone_bezel_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                        horizontal: 0,
                        cross_axis_alignment: AxisAlignment::STRETCH,
                        ..Default::default()
                    })) {
                        pbl.set_flex_for_view(Some(&mut View::from(&self.phone_top_bv)), 0);
                        pbl.set_flex_for_view(Some(&mut View::from(&self.phone_mid_panel)), 1);
                        pbl.set_flex_for_view(Some(&mut View::from(&self.phone_bot_bv)), 0);
                    }
                    if let Some(pml) = self.phone_mid_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                        horizontal: 1,
                        inside_border_insets: Insets { top: 0, left: 2, bottom: 0, right: 2 },
                        cross_axis_alignment: AxisAlignment::STRETCH,
                        ..Default::default()
                    })) {
                        pml.set_flex_for_view(Some(&mut View::from(&self.phone_inner_panel)), 1);
                    }
                    let _ = self.phone_inner_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                        horizontal: 0,
                        inside_border_insets: Insets { top: 0, left: 8, bottom: 0, right: 8 },
                        between_child_spacing: 6,
                        cross_axis_alignment: AxisAlignment::STRETCH,
                        ..Default::default()
                    }));
                    self.last_stage_mode = 2;
                }
                if let Some(pl) = self.phone_inner_panel.get_layout().and_then(|x| x.as_box_layout()) {
                    if let Some(bv) = self.tabs_bv.get(&aid) {
                        pl.set_flex_for_view(Some(&mut View::from(bv)), 1);
                    }
                    pl.set_flex_for_view(Some(&mut View::from(&self.vk_bv)), 0);
                }
                if let Some(bv) = self.tabs_bv.get(&aid) {
                    self.phone_inner_panel
                        .reorder_child_view(Some(&mut View::from(bv)), 0);
                    View::from(bv).set_visible(1);
                }

                self.phone_inner_panel.invalidate_layout();
                self.phone_mid_panel.invalidate_layout();
                self.phone_bezel_panel.invalidate_layout();
                self.stage_main_panel.invalidate_layout();
                self.stage_row_panel.invalidate_layout();
                self.stage_panel.invalidate_layout();
                self.window.layout();
            }
            _ => {
                self.stage_panel.set_background_color(normal_bg);
                self.stage_row_panel.set_background_color(normal_bg);
                self.stage_main_panel.set_background_color(normal_bg);
                self.monitor_bezel_panel.set_background_color(normal_bg);
                self.monitor_mid_panel.set_background_color(normal_bg);
                self.monitor_inner_panel.set_background_color(normal_bg);

                View::from(&self.stage_bar_bv).set_visible(0);
                View::from(&self.vk_bv).set_visible(0);
                View::from(&self.phone_bezel_panel).set_visible(0);
                View::from(&self.mon_top_bv).set_visible(0);
                View::from(&self.mon_bot_bv).set_visible(0);
                View::from(&self.phone_top_bv).set_visible(0);
                View::from(&self.phone_bot_bv).set_visible(0);

                if !locked {
                    View::from(&self.monitor_bezel_panel).set_visible(1);
                    if self.last_stage_mode != 0 && self.last_stage_mode != 3 {
                        let main_box = BoxLayoutSettings {
                            horizontal: 0,
                            cross_axis_alignment: AxisAlignment::STRETCH,
                            ..Default::default()
                        };
                        if let Some(ml) = self.stage_main_panel.set_to_box_layout(Some(&main_box)) {
                            ml.set_flex_for_view(Some(&mut View::from(&self.monitor_bezel_panel)), 1);
                        }
                        if let Some(mbl) = self.monitor_bezel_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                            horizontal: 0,
                            cross_axis_alignment: AxisAlignment::STRETCH,
                            ..Default::default()
                        })) {
                            mbl.set_flex_for_view(Some(&mut View::from(&self.monitor_mid_panel)), 1);
                        }
                        if let Some(mml) = self.monitor_mid_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                            horizontal: 1,
                            cross_axis_alignment: AxisAlignment::STRETCH,
                            ..Default::default()
                        })) {
                            mml.set_flex_for_view(Some(&mut View::from(&self.monitor_inner_panel)), 1);
                        }
                        let _ = self.monitor_inner_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                            horizontal: 0,
                            cross_axis_alignment: AxisAlignment::STRETCH,
                            ..Default::default()
                        }));
                    }
                    self.last_stage_mode = mode;
                    if let Some(aid) = aid_opt {
                        let active_bv = if mode == 3 {
                            self.tabs_mobile_bv.get(&aid)
                        } else {
                            self.tabs_bv.get(&aid)
                        };
                        if let Some(l) = self.monitor_inner_panel.get_layout().and_then(|x| x.as_box_layout()) {
                            if let Some(bv) = active_bv {
                                l.set_flex_for_view(Some(&mut View::from(bv)), 1);
                            }
                        }
                        if let Some(bv) = active_bv {
                            View::from(bv).set_visible(1);
                            if let Some(b) = bv.browser() {
                                if let Some(h) = b.host() {
                                    h.was_hidden(0);
                                }
                            }
                        }
                    }
                } else {
                    View::from(&self.monitor_bezel_panel).set_visible(0);
                }

                self.monitor_inner_panel.invalidate_layout();
                self.monitor_mid_panel.invalidate_layout();
                self.monitor_bezel_panel.invalidate_layout();
                self.stage_main_panel.invalidate_layout();
                self.stage_row_panel.invalidate_layout();
                self.stage_panel.invalidate_layout();
                self.window.layout();
                if let Some(aid) = aid_opt {
                    let active_bv = if mode == 3 {
                        self.tabs_mobile_bv.get(&aid)
                    } else {
                        self.tabs_bv.get(&aid)
                    };
                    if let Some(h) = active_bv.and_then(|bv| bv.browser()).and_then(|b| b.host()) {
                        h.was_resized();
                    }
                }
                self.stage_row_panel.invalidate_layout();
                self.stage_panel.invalidate_layout();
                self.window.layout();
            }
        }
    }

    fn sync_right_gutter(&mut self) {
        let locked = self.state.lock.is_locked();
        let dom_fs = !locked && self.dom_fullscreen.is_some();
        let win_w = self.window_size.width.max(760);
        let drawer_w = 390.min((win_w - 80).max(260));
        let reserve_right = if !locked
            && !dom_fs
            && self.state.right_drawer.is_some()
            && self.state.is_dev_mode()
            && self
                .state
                .active_tab()
                .is_some_and(|t| t.dual_view_active || t.mobile_sim.enabled)
        {
            drawer_w
        } else {
            0
        };
        if reserve_right != self.right_gutter_w {
            self.right_gutter_w = reserve_right;
            if let Some(new_layout) = self.body_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                horizontal: 1,
                inside_border_insets: Insets {
                    top: 0,
                    left: 0,
                    bottom: 0,
                    right: reserve_right,
                },
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            })) {
                self.body_layout = new_layout;
            }
            self.body_layout
                .set_flex_for_view(Some(&mut View::from(&self.stage_panel)), 1);
            View::from(&self.body_panel).invalidate_layout();
            self.body_panel.layout();
            self.root_panel.layout();
            self.window.layout();
        }
    }

    fn sync_layout_panes(&mut self) {
        let locked = self.state.lock.is_locked();
        let dom_fs = !locked && self.dom_fullscreen.is_some();
        let top_h = if dom_fs {
            0
        } else {
            self.state.topbar_height_dip()
        };
        *self.top_height_cell.borrow_mut() = top_h;
        View::from(&self.shell_top_bv).invalidate_layout();

        View::from(&self.shell_top_bv).set_visible(if locked || dom_fs { 0 } else { 1 });
        View::from(&self.body_panel).set_visible(if locked { 0 } else { 1 });
        if locked && View::from(&self.lock_bv).parent_view().is_none() {
            self.root_panel.add_child_view(Some(&mut View::from(&self.lock_bv)));
        }
        View::from(&self.lock_bv).set_visible(if locked { 1 } else { 0 });

        if locked {
            self.root_layout.set_flex_for_view(Some(&mut View::from(&self.lock_bv)), 1);
            self.root_layout.set_flex_for_view(Some(&mut View::from(&self.body_panel)), 0);
        } else {
            if View::from(&self.lock_bv).parent_view().is_some() {
                self.root_layout.set_flex_for_view(Some(&mut View::from(&self.lock_bv)), 0);
            }
            self.root_layout.set_flex_for_view(Some(&mut View::from(&self.body_panel)), 1);
        }

        let win_w = self.window_size.width.max(760);
        let win_h = self.window_size.height.max(540);
        let body_h = (win_h - top_h).max(120);

        self.sync_right_gutter();
        self.body_layout
            .set_flex_for_view(Some(&mut View::from(&self.stage_panel)), 1);
        View::from(&self.body_panel).invalidate_layout();
        self.body_panel.layout();
        self.root_panel.layout();
        self.window.layout();
        self.sync_stage_bounds();

        let left_bounds = compute_drawer_overlay_rect(DrawerSide::Left, win_w, body_h, top_h);
        let right_bounds = compute_drawer_overlay_rect(DrawerSide::Right, win_w, body_h, top_h);
        let left_activated = sync_drawer_overlay(
            &self.window, &self.left_drawer_bv, &mut self.left_overlay,
            !locked && !dom_fs && self.state.left_drawer_open,
            left_bounds,
        );
        let right_activated = sync_drawer_overlay(
            &self.window, &self.right_drawer_bv, &mut self.right_overlay,
            !locked && !dom_fs && self.state.right_drawer.is_some(),
            right_bounds,
        );

        // Window Dialog modal (titlebar OS native, draggable, tanpa backdrop gelap) vs Suggest overlay
        let modal_open = !locked && !dom_fs && self.state.modal.is_some();
        let minimized = self.window.is_minimized() != 0;
        let client_b = self.window.client_area_bounds_in_screen();
        let main_hwnd = cef_handle_to_isize(self.window.window_handle());
        if modal_open && !minimized && self.modal_win.is_none() {
            self.modal_win = self.create_popup(&self.modal_bv, false, 440, 300);
        }
        if let Some(mwin) = self.modal_win.as_ref() {
            let mwin_hwnd = cef_handle_to_isize(mwin.window_handle());
            if modal_open && !minimized {
                let title = self
                    .state
                    .modal
                    .as_ref()
                    .map(|m| modal_dialog_title(m, &self.state.prefs.language))
                    .unwrap_or_else(|| APP_TITLE.to_owned());
                mwin.set_title(Some(&CefString::from(title.as_str())));

                let win_w = client_b.width.max(self.window_size.width).max(760);
                let win_h = client_b.height.max(self.window_size.height).max(540);
                let mw = 456.min(win_w - 24);
                let mh = match self.state.modal.as_ref() {
                    Some(ModalView::Confirm { message, .. }) => {
                        let extra = ((message.len() / 46) as c_int) * 20;
                        (210 + extra).clamp(196, 320)
                    }
                    Some(ModalView::ProfileForm { .. }) => 355,
                    Some(ModalView::BookmarkForm { .. }) => 455,
                    Some(ModalView::ProxyForm { .. })
                    | Some(ModalView::DnsForm { .. }) => 300,
                    Some(ModalView::MobileDeviceCustom { .. })
                    | Some(ModalView::MobileGeoCustom { .. }) => 345,
                    Some(ModalView::PasswordForm { .. }) => 350,
                    Some(ModalView::LockChange { .. }) => 340,
                    Some(ModalView::LockSetup { .. }) => 290,
                    _ => 245,
                }
                .min(win_h - 36);
                let need_position = mwin.is_visible() == 0 || self.last_modal_size != Some((mw, mh));
                if need_position {
                    let bounds = Rect {
                        x: client_b.x + (win_w - mw) / 2,
                        y: client_b.y + (win_h - mh) / 2,
                        width: mw,
                        height: mh,
                    };
                    mwin.set_bounds(Some(&bounds));
                    self.last_modal_size = Some((mw, mh));
                }
                if mwin.is_visible() == 0 {
                    mwin.show();
                }
                platform::sync_modal_owner_lock(main_hwnd, mwin_hwnd, true);
            } else {
                self.last_modal_size = None;
                platform::sync_modal_owner_lock(main_hwnd, mwin_hwnd, false);
                if mwin.is_visible() != 0 {
                    mwin.hide();
                }
            }
        }

        self.sync_suggest_overlay();
        self.sync_pw_prompt_overlay();
        if should_reclaim_omnibox_focus(
            self.shared.omnibox_editing.load(Ordering::Relaxed),
            locked,
            modal_open,
            left_activated || right_activated,
        ) {
            View::from(&self.shell_top_bv).request_focus();
        }
    }

    fn create_popup(&self, view: &BrowserView, menu: bool, width: i32, height: i32) -> Option<Window> {
        let mut delegate = PopupOverlayWindowDelegate::new(
            self.window.clone(), view.clone(), menu, 8, width, height,
        );
        window_create_top_level(Some(&mut delegate))
    }

    fn sync_suggest_overlay(&mut self) {
        let locked = self.state.lock.is_locked();
        let modal_open = self.state.modal.is_some();
        let minimized = self.window.is_minimized() != 0;
        let suggestions = self.state.current_suggestions();
        let show_suggest = !locked
            && !modal_open
            && !minimized
            && self.state.omnibox_open
            && !suggestions.is_empty();
        if show_suggest && self.suggest_win.is_none() {
            self.suggest_win = self.create_popup(&self.suggest_bv, true, 560, 220);
        }
        if let Some(swin) = self.suggest_win.as_ref() {
            if show_suggest {
                let win_w = self.window_size.width.max(760);
                let top_h = if !locked && self.dom_fullscreen.is_some() {
                    0
                } else {
                    self.state.topbar_height_dip()
                };
                let (x, y, width) = match self.omnibox_bounds {
                    Some((ox, oy, ow)) if ow >= 140 => (
                        ox.clamp(0, (win_w - 140).max(0)),
                        oy.clamp((top_h - 6).max(0), top_h + 6),
                        ow.clamp(140, (win_w - ox.max(0)).max(140)),
                    ),
                    _ => {
                        let width = (win_w - 320).clamp(360, 740);
                        let x = ((win_w - width) / 2).max(150);
                        (x, top_h, width)
                    }
                };
                let height = ((suggestions.len() as c_int) * 32 + 14).clamp(46, 340);
                let top_b = View::from(&self.shell_top_bv).bounds_in_screen();
                let origin = if top_b.width > 0 {
                    top_b
                } else {
                    self.window.client_area_bounds_in_screen()
                };
                let bounds = Rect {
                    x: origin.x + x,
                    y: origin.y + y,
                    width,
                    height,
                };
                let cur_b = swin.bounds();
                let need_bounds = swin.is_visible() == 0
                    || (cur_b.x, cur_b.y, cur_b.width, cur_b.height)
                        != (bounds.x, bounds.y, bounds.width, bounds.height);
                if need_bounds {
                    swin.set_bounds(Some(&bounds));
                }
                let main_hwnd = cef_handle_to_isize(self.window.window_handle());
                let swin_hwnd = cef_handle_to_isize(swin.window_handle());
                if need_bounds {
                    platform::style_rounded_popup_window(swin_hwnd, 8, true);
                }
                if swin.is_visible() == 0 {
                    swin.show();
                    platform::keep_focus_on_owner_after_popup(main_hwnd, swin_hwnd);
                    View::from(&self.shell_top_bv).request_focus();
                }
            } else if swin.is_visible() != 0 {
                swin.hide();
            }
        }
    }

    fn sync_pw_prompt_overlay(&mut self) {
        let locked = self.state.lock.is_locked();
        let modal_open = self.state.modal.is_some();
        let minimized = self.window.is_minimized() != 0;
        let show_pw = !locked
            && !modal_open
            && !minimized
            && self.dom_fullscreen.is_none()
            && self.state.pending_password_prompt.is_some();
        if show_pw && self.pw_win.is_none() {
            self.pw_win = self.create_popup(&self.pw_bv, true, 344, 152);
        }
        if let Some(pwin) = self.pw_win.as_ref() {
            if show_pw {
                let top_h = self.state.topbar_height_dip();
                let top_b = View::from(&self.shell_top_bv).bounds_in_screen();
                let origin = if top_b.width > 0 {
                    top_b
                } else {
                    self.window.client_area_bounds_in_screen()
                };
                let win_w = origin.width.max(self.window_size.width).max(760);
                let avail_r = if self.state.right_drawer.is_some() {
                    (win_w - 388).max(380)
                } else {
                    win_w
                };
                let pw_w = 344.min(avail_r - 16);
                let pw_h = 152;
                let bounds = Rect {
                    x: origin.x + (avail_r - pw_w - 14).max(8),
                    y: origin.y + top_h + 6,
                    width: pw_w,
                    height: pw_h,
                };
                pwin.set_bounds(Some(&bounds));
                let main_hwnd = cef_handle_to_isize(self.window.window_handle());
                let pwin_hwnd = cef_handle_to_isize(pwin.window_handle());
                platform::style_rounded_popup_window(pwin_hwnd, 8, true);
                if pwin.is_visible() == 0 {
                    pwin.show();
                    pwin.set_bounds(Some(&bounds));
                    platform::keep_focus_on_owner_after_popup(main_hwnd, pwin_hwnd);
                }
            } else if pwin.is_visible() != 0 {
                pwin.hide();
            }
        }
    }

    fn snapshot_script(&self) -> CefString {
        let raw_json = self.state.build_snapshot_json();
        let safe_json = raw_json
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029");
        let script = format!(
            "if (window.__browserinUpdateState) {{ window.__browserinUpdateState({safe_json}); }}"
        );
        CefString::from(script.as_str())
    }

    fn push_snapshot(&self) {
        let code = self.snapshot_script();
        for bv in [
            &self.shell_top_bv,
            &self.left_drawer_bv,
            &self.right_drawer_bv,
            &self.suggest_bv,
            &self.modal_bv,
            &self.pw_bv,
            &self.lock_bv,
            &self.stage_bar_bv,
            &self.vk_bv,
            &self.mon_top_bv,
            &self.mon_bot_bv,
            &self.phone_top_bv,
            &self.phone_bot_bv,
        ] {
            if let Some(browser) = bv.browser() {
                if let Some(frame) = browser.main_frame() {
                    frame.execute_java_script(Some(&code), None, 0);
                }
            }
        }
    }

    fn active_browser(&self) -> Option<Browser> {
        let id = self.state.active_tab_id?;
        self.tabs_bv.get(&id).and_then(|bv| bv.browser())
    }

    fn close_tab_views(&mut self, ids: &[u64]) {
        for id in ids {
            self.close_dual_view_companion(*id);
            self.cdp_registrations.remove(&(*id, false));
            self.simulations.remove(&(*id, false));
            self.pending_cdp.retain(|_, op| !matches!(*op, CdpPendingKind::NetworkSim { tab_id, .. } if tab_id == *id));
            if let Some(bv) = self.tabs_bv.remove(id) {
                let mut view = View::from(&bv);
                if let Some(parent) = view.parent_view().and_then(|pv| pv.as_panel()) {
                    parent.remove_child_view(Some(&mut view));
                }
                if let Some(browser) = bv.browser() {
                    if let Some(host) = browser.host() {
                        host.close_browser(1);
                    }
                }
            }
        }
    }

    fn open_native_profile_picker(&mut self, x: Option<i32>, y: Option<i32>) {
        let items_map: PickerItemsMap = Rc::new(RefCell::new(HashMap::new()));
        let mut delegate = RolePickerMenuDelegate::new(Rc::clone(&items_map));
        let Some(menu) = menu_model_create(Some(&mut delegate)) else {
            return;
        };

        let lang = &self.state.prefs.language;
        let mut next_id: c_int = 2000;
        for p in &self.state.profiles {
            let label = format!("{}: {}", lang.text("Tab Baru", "New Tab"), p.name);
            menu.add_item(next_id, Some(&CefString::from(label.as_str())));
            items_map.borrow_mut().insert(
                next_id,
                NativeMenuAction::NewTab {
                    profile_id: Some(p.id.clone()),
                    is_ephemeral: false,
                },
            );
            next_id += 1;
        }
        menu.add_separator();
        menu.add_item(
            next_id,
            Some(&CefString::from(lang.text("Tab Ephemeral Baru", "New Ephemeral Tab"))),
        );
        items_map.borrow_mut().insert(
            next_id,
            NativeMenuAction::NewTab {
                profile_id: None,
                is_ephemeral: true,
            },
        );
        next_id += 1;

        menu.add_separator();
        menu.add_item(
            next_id,
            Some(&CefString::from(lang.text("Kelola Profil", "Manage Profiles"))),
        );
        items_map
            .borrow_mut()
            .insert(next_id, NativeMenuAction::OpenProfilesDrawer);

        let client_rect = self.window.client_area_bounds_in_screen();
        let anchor = Point {
            x: client_rect.x + x.unwrap_or(150).max(0),
            y: client_rect.y + y.unwrap_or_else(|| self.state.topbar_height_dip()).max(0),
        };
        let mut menu_clone = menu.clone();
        self.active_menu = Some((menu, delegate));
        self.window
            .show_menu(Some(&mut menu_clone), Some(&anchor), MenuAnchorPosition::TOPLEFT);
    }

    fn open_profile_context_menu(&mut self, id: &str, x: i32, y: i32) {
        let Some(prof) = self.state.find_profile(id).cloned() else {
            return;
        };
        let total_profiles = self.state.profiles.len();
        let items_map: PickerItemsMap = Rc::new(RefCell::new(HashMap::new()));
        let mut delegate = RolePickerMenuDelegate::new(Rc::clone(&items_map));
        let Some(menu) = menu_model_create(Some(&mut delegate)) else {
            return;
        };

        let lang = &self.state.prefs.language;
        menu.add_item(2200, Some(&CefString::from(lang.text("Tab Baru", "New Tab"))));
        items_map.borrow_mut().insert(
            2200,
            NativeMenuAction::NewTab {
                profile_id: Some(prof.id.clone()),
                is_ephemeral: false,
            },
        );
        if !prof.is_default {
            menu.add_item(
                2201,
                Some(&CefString::from(lang.text("Set Profil Default", "Set Default Profile"))),
            );
            items_map
                .borrow_mut()
                .insert(2201, NativeMenuAction::SetDefaultProfile(prof.id.clone()));
        }
        menu.add_item(2202, Some(&CefString::from(lang.text("Edit Profil", "Edit Profile"))));
        items_map
            .borrow_mut()
            .insert(2202, NativeMenuAction::EditProfile(prof.id.clone()));
        menu.add_item(2203, Some(&CefString::from(lang.text("Bersihkan Cache", "Clear Cache"))));
        items_map
            .borrow_mut()
            .insert(2203, NativeMenuAction::ClearProfileCache(prof.id.clone()));
        menu.add_item(
            2204,
            Some(&CefString::from(lang.text("Ekspor Profil (.zip)", "Export Profile (.zip)"))),
        );
        items_map
            .borrow_mut()
            .insert(2204, NativeMenuAction::ExportProfileZip(prof.id.clone()));

        if total_profiles > 1 {
            menu.add_separator();
            menu.add_item(2205, Some(&CefString::from(lang.text("Hapus Profil", "Delete Profile"))));
            items_map.borrow_mut().insert(
                2205,
                NativeMenuAction::ConfirmDeleteProfile {
                    id: prof.id,
                    name: prof.name,
                },
            );
        }

        let rd_b = View::from(&self.right_drawer_bv).bounds_in_screen();
        let anchor = Point {
            x: rd_b.x + x.max(0),
            y: rd_b.y + y.max(0),
        };
        let mut menu_clone = menu.clone();
        self.active_menu = Some((menu, delegate));
        self.window
            .show_menu(Some(&mut menu_clone), Some(&anchor), MenuAnchorPosition::TOPRIGHT);
    }

    fn open_tab_context_menu(&mut self, tab_id: u64, x: i32, y: i32) {
        let Some(tab) = self.state.tabs.iter().find(|t| t.id == tab_id).cloned() else {
            return;
        };
        let items_map: PickerItemsMap = Rc::new(RefCell::new(HashMap::new()));
        let mut delegate = RolePickerMenuDelegate::new(Rc::clone(&items_map));
        let Some(menu) = menu_model_create(Some(&mut delegate)) else {
            return;
        };

        let lang = &self.state.prefs.language;
        let pin_label = if tab.is_pinned {
            lang.text("Lepas Sematan", "Unpin Tab")
        } else {
            lang.text("Sematkan Tab", "Pin Tab")
        };
        menu.add_item(2100, Some(&CefString::from(pin_label)));
        items_map
            .borrow_mut()
            .insert(2100, NativeMenuAction::TogglePinTab(tab_id));

        menu.add_item(2101, Some(&CefString::from(lang.text("Duplikat Tab", "Duplicate Tab"))));
        items_map
            .borrow_mut()
            .insert(2101, NativeMenuAction::DuplicateTab(tab_id));

        let mute_label = if tab.is_muted {
            lang.text("Aktifkan Suara Tab", "Unmute Tab")
        } else {
            lang.text("Bisukan Tab", "Mute Tab")
        };
        menu.add_item(2102, Some(&CefString::from(mute_label)));
        items_map
            .borrow_mut()
            .insert(2102, NativeMenuAction::ToggleTabMute(tab_id));

        let can_sleep = !tab.is_sleeping
            && Some(tab.id) != self.state.active_tab_id
            && !tab.is_pinned
            && !tab.is_playing_audio
            && tab.local_media_kind.is_none();
        if can_sleep {
            menu.add_item(2103, Some(&CefString::from("Sleep Tab")));
            items_map
                .borrow_mut()
                .insert(2103, NativeMenuAction::SleepTab(tab_id));
        }

        let has_others = self
            .state
            .tabs
            .iter()
            .any(|t| t.id != tab_id && !t.is_pinned);
        if !tab.is_pinned || has_others {
            menu.add_separator();
            if !tab.is_pinned {
                menu.add_item(2104, Some(&CefString::from(lang.text("Tutup Tab", "Close Tab"))));
                items_map
                    .borrow_mut()
                    .insert(2104, NativeMenuAction::CloseTab(tab_id));
            }
            if has_others {
                menu.add_item(2105, Some(&CefString::from(lang.text("Tutup Lainnya", "Close Others"))));
                items_map
                    .borrow_mut()
                    .insert(2105, NativeMenuAction::CloseOtherTabs(tab_id));
            }
        }

        let client_rect = self.window.client_area_bounds_in_screen();
        let anchor = Point {
            x: client_rect.x + x.max(0),
            y: client_rect.y + y.max(0),
        };
        let mut menu_clone = menu.clone();
        self.active_menu = Some((menu, delegate));
        self.window
            .show_menu(Some(&mut menu_clone), Some(&anchor), MenuAnchorPosition::TOPLEFT);
    }

    fn launch_file_dialog(
        &self,
        purpose: FileDialogPurpose,
        tag: Option<String>,
        mode: FileDialogMode,
        title: &str,
        default_name: &str,
        filters: &[&str],
    ) {
        let kind = if mode == FileDialogMode::OPEN_FOLDER {
            platform::NativeDialogKind::OpenFolder
        } else if mode == FileDialogMode::SAVE {
            platform::NativeDialogKind::SaveFile
        } else {
            platform::NativeDialogKind::OpenFile
        };
        let title = title.to_owned();
        let default_name = default_name.to_owned();
        let pattern = filters
            .iter()
            .map(|f| {
                if f.starts_with("*.") {
                    (*f).to_owned()
                } else {
                    format!("*{f}")
                }
            })
            .collect::<Vec<_>>()
            .join(";");
        std::thread::spawn(move || {
            let filter_pair = if pattern.is_empty() {
                Vec::new()
            } else {
                vec![("Berkas Didukung", pattern.as_str())]
            };
            if let Some(path) = platform::pick_native_path(kind, &title, &default_name, &filter_pair)
            {
                push_ui_event(UiEvent::FileDialogPicked { purpose, tag, path });
            }
        });
    }

    fn run_update_check(&mut self) {
        if self.state.update_checking || self.state.update_downloading {
            return;
        }
        self.state.update_checking = true;
        self.state.update_result = None;
        self.state.update_progress = None;
        self.state.update_status_text = "Memeriksa pembaruan...".to_owned();
        self.push_snapshot();
        std::thread::spawn(move || {
            let res = check_latest_release(crate::config::BUILD_VERSION, RELEASE_REPO, current_target_os());
            push_bg_event(BgEvent::UpdateChecked(Box::new(res)));
        });
    }

    fn run_update_install(&mut self) {
        if self.state.update_downloading || self.state.update_checking {
            return;
        }
        let Some(res) = self.state.update_result.clone() else {
            return;
        };
        let Some(url) = res.download_url else {
            if let Some(rel) = res.release_url {
                self.open_tab_with_context(None, false, Some(&rel), true);
            }
            return;
        };
        let fname = res
            .asset_name
            .unwrap_or_else(|| "Browserin-update.zip".to_owned());
        let expected_sha = res.asset_sha256;
        let rel_fallback = res.release_url.clone();
        self.state.update_downloading = true;
        self.state.update_progress = Some(0);
        self.state.update_status_text = "Memulai unduhan pembaruan...".to_owned();
        self.push_snapshot();

        #[cfg(windows)]
        {
            std::thread::spawn(move || {
                let safe_name = Path::new(&fname)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Browserin-update.zip");
                let dest = std::env::temp_dir().join("browserin-updates").join(safe_name);
                let outcome = download_windows_update(
                    &url,
                    &dest,
                    expected_sha.as_deref(),
                    crate::config::BUILD_VERSION,
                    &|downloaded, total| {
                        push_bg_event(BgEvent::UpdateDownloadProgress { downloaded, total });
                    },
                );
                let _ = rel_fallback;
                push_bg_event(BgEvent::UpdateDownloadFinished(outcome.map(|_| dest)));
            });
        }
        #[cfg(not(windows))]
        {
            let _ = (fname, expected_sha);
            self.state.update_downloading = false;
            self.state.update_progress = None;
            let open_url = rel_fallback.unwrap_or(url);
            self.state.update_status_text = "Membuka halaman rilis pembaruan...".to_owned();
            self.open_tab_with_context(None, false, Some(&open_url), true);
            self.push_snapshot();
        }
    }

    fn handle_file_picked(&mut self, purpose: FileDialogPurpose, tag: Option<String>, path: PathBuf) {
        match purpose {
            FileDialogPurpose::PickDownloadsDir => {
                self.state.prefs.downloads_dir = Some(path.to_string_lossy().into_owned());
                self.state.persist_prefs();
            }
            FileDialogPurpose::PickTorrentFile => {
                match std::fs::read(&path) {
                    Ok(bytes) => {
                        let _ = parse_torrent_file_info(&bytes);
                        let target_dir = self.state.download_target_for_active_profile();
                        let (pid, pname, pcolor) = self
                            .state
                            .active_tab()
                            .filter(|t| !t.is_ephemeral)
                            .map(|t| (t.profile_id.clone(), t.profile_name.clone(), t.profile_color.clone()))
                            .unwrap_or_else(|| {
                                let d = self.state.default_profile();
                                (d.id.clone(), d.name.clone(), d.color.clone())
                            });
                        if let Err(e) = self.state.torrents.add_torrent_bytes(
                            bytes,
                            "",
                            &pid,
                            &pname,
                            &pcolor,
                            false,
                            &target_dir,
                        ) {
                            self.state.modal = Some(ModalView::Confirm {
                                title: "Torrent Gagal".to_owned(),
                                message: e,
                                confirm_label: "Tutup".to_owned(),
                                is_warning: true,
                                pending: PendingConfirmAction::ClearFinishedDownloads,
                            });
                        } else {
                            self.state.right_drawer = Some(RightDrawerTab::Downloads);
                            self.sync_layout_panes();
                        }
                    }
                    Err(e) => {
                        self.state.profile_error = Some(format!("Gagal membaca file torrent: {e}"));
                    }
                }
            }
            FileDialogPurpose::ImportBookmarksHtml => {
                match std::fs::read(&path) {
                    Ok(bytes) => {
                        let html = platform::decode_html_bytes(&bytes);
                        match self.state.bookmarks.import_html(&html, now_secs()) {
                            Ok(n) => {
                                self.state.bookmark_notice = Some(format!("{n} bookmark diimpor."));
                            }
                            Err(e) => {
                                self.state.bookmark_notice = Some(e);
                            }
                        }
                    }
                    Err(e) => {
                        self.state.bookmark_notice =
                            Some(format!("Gagal membaca berkas HTML: {e}"));
                    }
                }
            }
            FileDialogPurpose::ExportBookmarksHtml => {
                let html = self.state.bookmarks.export_html();
                if let Err(e) = std::fs::write(&path, html) {
                    self.state.bookmark_notice = Some(format!("Gagal ekspor: {e}"));
                } else {
                    self.state.bookmark_notice = Some("Bookmark berhasil diekspor.".to_owned());
                }
            }
            FileDialogPurpose::ExportProfileZip => {
                if let Some(pid) = tag {
                    match self.state.export_profile_zip(&pid, &path) {
                        Ok(()) => {
                            self.state.profile_notice = Some("Profil berhasil diekspor.".to_owned());
                        }
                        Err(e) => {
                            self.state.profile_error = Some(e);
                        }
                    }
                }
            }
            FileDialogPurpose::ImportProfileZip => {
                if let Err(e) = self.state.import_profile_zip(&path) {
                    self.state.profile_error = Some(e);
                }
            }
        }
        self.push_snapshot();
    }

    fn execute_confirm_action(&mut self, pending: PendingConfirmAction) {
        self.state.modal = None;
        match pending {
            PendingConfirmAction::EnableSyncClick { tab_id } => {
                if self.state.is_dev_mode() && !self.state.lock.is_locked() {
                    if let Some(tab) = self.state.active_tab_mut().filter(|t| t.id == tab_id && t.dual_view_active) {
                        tab.split_config.sync_click = true;
                    }
                }
            }
            PendingConfirmAction::DeleteProfile { id } => {
                match self.state.delete_profile(&id) {
                    Ok(closed_ids) => {
                        self.state.profile_error = None;
                        self.close_tab_views(&closed_ids);
                        self.profile_contexts.remove(&id);
                        self.initializing_contexts.remove(&id);
                        self.pending_profile_tabs.remove(&id);
                        self.sync_shared_runtime();
                        if self.state.tabs.is_empty() {
                            self.open_tab_with_context(None, false, None, true);
                            return;
                        }
                        self.sync_active_tab_visibility();
                    }
                    Err(e) => self.state.profile_error = Some(e),
                }
            }
            PendingConfirmAction::DeleteDownload {
                id,
                is_torrent,
                delete_from_disk,
            } => {
                if let Err(e) =
                    self.state
                        .remove_download_or_torrent(&id, is_torrent, delete_from_disk)
                {
                    self.state.profile_error = Some(e);
                }
            }
            PendingConfirmAction::ClearHistory => {
                self.state.clear_active_history();
            }
            PendingConfirmAction::ClearFinishedDownloads => {
                self.state.downloads.clear_finished();
                self.state.torrents.clear_finished();
            }
            PendingConfirmAction::ClearAllProfileCache => {
                let _ = self.state.clear_all_profile_caches();
            }
            PendingConfirmAction::ClearProfilePasswords { profile_id } => {
                if let Some(v) = &self.state.vault {
                    let _ = v.clear_profile(&profile_id);
                }
            }
            PendingConfirmAction::DeleteWorkspace { id } => {
                let _ = self.state.delete_workspace(&id);
            }
        }
        self.sync_layout_panes();
        self.push_snapshot();
    }

    fn maybe_open_smoke_drawer(&mut self) {
        if !self.shell_smoke || self.state.left_drawer_open {
            return;
        }
        if !self.shell_theme_received || self.shell_rendered_tabs != Some(1) || self.tabs_bv.is_empty() {
            return;
        }
        if self.left_overlay.is_some() || self.modal_win.is_some() || self.stage_bar_bv.browser().is_some() {
            eprintln!("SHELL_SMOKE_FAIL: hidden controls initialized before use");
            std::process::exit(1);
        }
        // Exercise the real CDP observer and cache/worker reset on the disposable tab.
        let Some(tab) = self.state.active_tab_mut() else { return };
        let id = tab.id;
        if tab.net_pending {
            return;
        }
        if tab.net_failed {
            eprintln!("SHELL_SMOKE_FAIL: network simulation or reset rejected");
            std::process::exit(1);
        }
        if !self.simulations.contains_key(&(id, false)) || tab.net_preset == NetworkPreset::StrictOffline {
            tab.net_preset = if tab.net_preset == NetworkPreset::StrictOffline {
                NetworkPreset::Normal
            } else {
                NetworkPreset::StrictOffline
            };
            tab.net_preset_key = net_preset_to_key(tab.net_preset);
            self.apply_network_simulation_for_tab(id);
            if self.state.active_tab().is_some_and(|t| t.net_failed) {
                eprintln!("SHELL_SMOKE_FAIL: network command unavailable");
                std::process::exit(1);
            }
            return;
        }
        println!("SHELL_SMOKE_NETWORK: strict_offline=true reset=true");
        self.handle_command(ShellCommand::ToggleLeftDrawer);
    }

    fn finish_shell_smoke(&self) {
        if !self.shell_smoke || !self.state.left_drawer_open {
            return;
        }
        let Some(rendered_tabs) = self.shell_rendered_tabs else {
            return;
        };
        if self.tabs_bv.is_empty() {
            return;
        }
        #[cfg(target_os = "linux")]
        if !platform::has_sandboxed_renderer() {
            eprintln!("SHELL_SMOKE_FAIL: no renderer with PID isolation, no_new_privs and seccomp");
            std::process::exit(1);
        }
        let expected_h = self.state.topbar_height_dip();
        let top_v = View::from(&self.shell_top_bv);
        let top_b = top_v.bounds();
        let stage_b = View::from(&self.stage_panel).bounds();
        if top_b.height != expected_h || top_b.width < 400 || stage_b.height < 200 {
            eprintln!(
                "SHELL_SMOKE_FAIL: invalid bounds top={}x{} expected_h={} stage={}x{}",
                top_b.width, top_b.height, expected_h, stage_b.width, stage_b.height
            );
            std::process::exit(1);
        }
        println!(
            "SHELL_SMOKE_OK: rendered_tabs={rendered_tabs} top={}x{} stage={}x{}",
            top_b.width, top_b.height, stage_b.width, stage_b.height
        );
        self.window.close();
    }

    fn handle_event(&mut self, ev: UiEvent) {
        match ev {
            UiEvent::TabUrl { tab_id, url } => {
                self.cancel_timing(tab_id);
                let mut changed = false;
                if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == tab_id) {
                    if tab.url != url {
                        tab.url = url.clone();
                        tab.has_cert_warning = false;
                        tab.crash_kind = None;
                        changed = true;
                    }
                }
                self.sync_shared_runtime();
                let title = self
                    .state
                    .tabs
                    .iter()
                    .find(|t| t.id == tab_id)
                    .map(|t| t.title.clone())
                    .unwrap_or_default();
                if is_allowed_site_url(&url) {
                    self.state.record_visit(tab_id, &url, &title);
                }
                if changed {
                    self.push_snapshot();
                    self.state.save_session_if_enabled();
                }
                if self.state.tabs.iter().any(|t| t.id == tab_id && t.dual_view_active) {
                    if let Some((PaneRole::Mobile, nav_url)) = self
                        .url_sync_guards
                        .get_mut(&tab_id)
                        .and_then(|g| g.on_source_changed(PaneRole::Desktop, &url, now_ms()))
                    {
                        if let Some(sim) = self.simulations.get_mut(&(tab_id, true)).filter(|s| s.initial_url.is_some()) {
                            sim.initial_url = Some(nav_url);
                        } else if let Some(mb) = self.tabs_mobile_bv.get(&tab_id).and_then(|bv| bv.browser()) {
                            if let Some(f) = mb.main_frame() {
                                f.load_url(Some(&CefString::from(nav_url.as_str())));
                            }
                        }
                    }
                }
            }
            UiEvent::TabTitle { tab_id, title } => {
                let mut changed = false;
                let mut url_for_history = String::new();
                if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == tab_id) {
                    let is_media = tab.local_media_kind.is_some();
                    if !is_media && !title.is_empty() && tab.title != title {
                        tab.title = title.clone();
                        url_for_history = tab.url.clone();
                        changed = true;
                    }
                }
                if changed {
                    if is_allowed_site_url(&url_for_history) {
                        self.state.record_visit(tab_id, &url_for_history, &title);
                    }
                    if self.state.active_tab_id == Some(tab_id) {
                        let win_title = format!("{title} - {APP_TITLE}");
                        self.window.set_title(Some(&CefString::from(win_title.as_str())));
                    }
                    self.push_snapshot();
                }
            }
            UiEvent::TabFavicon { tab_id, favicon } => {
                if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == tab_id) {
                    if tab.favicon_url.as_deref() != Some(favicon.as_str()) {
                        tab.favicon_url = Some(favicon);
                        self.push_snapshot();
                    }
                }
            }
            UiEvent::TabFullscreenChanged {
                tab_id,
                is_mobile,
                fullscreen,
            } => {
                if Some(tab_id) == self.state.active_tab_id {
                    if fullscreen {
                        self.dom_fullscreen = Some((tab_id, is_mobile));
                        self.shared
                            .dom_fullscreen_active
                            .store(true, Ordering::Relaxed);
                        self.window.set_fullscreen(1);
                    } else if self.dom_fullscreen.is_some() {
                        self.dom_fullscreen = None;
                        self.shared
                            .dom_fullscreen_active
                            .store(false, Ordering::Relaxed);
                        if !self.f11_fullscreen {
                            self.window.set_fullscreen(0);
                        }
                    }
                    self.sync_layout_panes();
                    self.sync_active_tab_visibility();
                    self.push_snapshot();
                }
            }
            UiEvent::ExitDomFullscreen => {
                if self.dom_fullscreen.is_some() {
                    self.exit_dom_fullscreen_if_active();
                    self.sync_layout_panes();
                    self.sync_active_tab_visibility();
                    self.push_snapshot();
                }
            }
            UiEvent::TabLoadState {
                tab_id,
                is_loading,
                can_back,
                can_forward,
            } => {
                if is_loading {
                    self.cancel_timing(tab_id);
                }
                if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == tab_id) {
                    tab.loading = is_loading;
                    tab.can_back = can_back;
                    tab.can_fwd = can_forward;
                    self.push_snapshot();
                }
            }
            UiEvent::TabLoadEnded { tab_id, url } => {
                let Some(tab) = self.state.tabs.iter().find(|t| t.id == tab_id).cloned() else {
                    return;
                };
                if let Some(browser) = self.tabs_bv.get(&tab_id).and_then(|bv| bv.browser()) {
                    if let Some(frame) = browser.main_frame() {
                        // Adblock cosmetic CSS
                        if let Some(css) = self
                            .state
                            .adblock
                            .cosmetic_css_for_url(&self.state.prefs.adblock, &url)
                        {
                            let escaped = serde_json::to_string(&css).unwrap_or_default();
                            let script = format!(
                                "(function(){{var s=document.createElement('style');s.textContent={escaped};(document.head||document.documentElement).appendChild(s);}})();"
                            );
                            frame.execute_java_script(Some(&CefString::from(script.as_str())), None, 0);
                        }
                        // Media viewer enhancement (Plan 38)
                        if let Some(mkind) = classify_local_media_url(&url) {
                            let is_dark = self.state.effective_theme() == "dark";
                            let script = match mkind {
                                LocalMediaKind::Image => Some(build_local_image_viewer_script(is_dark)),
                                LocalMediaKind::Video => Some(build_local_media_player_script(is_dark, true)),
                                LocalMediaKind::Audio => Some(build_local_media_player_script(is_dark, false)),
                                LocalMediaKind::Pdf | LocalMediaKind::Html => None,
                            };
                            if let Some(js) = script {
                                frame.execute_java_script(Some(&CefString::from(js.as_str())), None, 0);
                            }
                        }
                        // Auto-capture & autofill stored passwords (when unlocked & persistent profile)
                        if self.state.prefs.save_passwords && !tab.is_ephemeral {
                            if is_allowed_site_url(&url) {
                                self.ensure_cdp_observer(tab_id, false, &browser);
                                self.call_cdp(&browser, "Runtime.enable", "{}");
                                self.call_cdp(
                                    &browser,
                                    "Runtime.addBinding",
                                    r#"{"name":"__rtPwCap"}"#,
                                );
                                let cap_js = roletab_core::passwords::build_login_capture_script(
                                    "window.__rtPwCap",
                                );
                                frame.execute_java_script(
                                    Some(&CefString::from(cap_js.as_str())),
                                    None,
                                    0,
                                );
                            }
                            if let Some(origin) = self.state.autofill_origin_for_tab(tab_id) {
                                if let Some(vault) = &self.state.vault {
                                    if let Some(first) = vault
                                        .list_for_origin(&tab.profile_id, &origin)
                                        .into_iter()
                                        .next()
                                    {
                                        let js = roletab_core::passwords::build_autofill_script(
                                            &origin,
                                            &first.username,
                                            &first.password,
                                        );
                                        frame.execute_java_script(
                                            Some(&CefString::from(js.as_str())),
                                            None,
                                            0,
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                self.apply_tab_audio_and_zoom(tab_id);
                if tab.mobile_sim.enabled {
                    self.apply_mobile_simulation_for_tab(tab_id, false);
                }
                if tab.dual_view_active {
                    self.inject_dual_sync_hooks(tab_id);
                }
                if tab.diagnostics_open && (!tab.dual_view_active || tab.net_scope != NetworkScope::Mobile) {
                    self.measure_timing_for_tab(tab_id);
                }
            }
            UiEvent::MobilePaneUrl { tab_id, url } => {
                if self.state.tabs.iter().any(|t| t.id == tab_id && t.net_scope == NetworkScope::Mobile) {
                    self.cancel_timing(tab_id);
                }
                if self.state.tabs.iter().any(|t| t.id == tab_id && t.dual_view_active) {
                    if let Some((PaneRole::Desktop, nav_url)) = self
                        .url_sync_guards
                        .get_mut(&tab_id)
                        .and_then(|g| g.on_source_changed(PaneRole::Mobile, &url, now_ms()))
                    {
                        if let Some(b) = self.tabs_bv.get(&tab_id).and_then(|bv| bv.browser()) {
                            if let Some(f) = b.main_frame() {
                                f.load_url(Some(&CefString::from(nav_url.as_str())));
                            }
                        }
                    }
                }
            }
            UiEvent::MobilePaneLoadEnded { tab_id, url } => {
                let Some(tab) = self.state.tabs.iter().find(|t| t.id == tab_id).cloned() else {
                    return;
                };
                if let Some(mb) = self.tabs_mobile_bv.get(&tab_id).and_then(|bv| bv.browser()) {
                    if let Some(frame) = mb.main_frame() {
                        if let Some(css) = self
                            .state
                            .adblock
                            .cosmetic_css_for_url(&self.state.prefs.adblock, &url)
                        {
                            let escaped = serde_json::to_string(&css).unwrap_or_default();
                            let script = format!(
                                "(function(){{var s=document.createElement('style');s.textContent={escaped};(document.head||document.documentElement).appendChild(s);}})();"
                            );
                            frame.execute_java_script(Some(&CefString::from(script.as_str())), None, 0);
                        }
                    }
                }
                if tab.dual_view_active {
                    let mob_h = self
                        .tabs_mobile_bv
                        .get(&tab_id)
                        .map(|bv| View::from(bv).bounds().height)
                        .unwrap_or(500);
                    self.apply_dual_view_cdp(tab_id, mob_h);
                    self.inject_dual_sync_hooks(tab_id);
                    if tab.diagnostics_open && tab.net_scope == NetworkScope::Mobile {
                        self.measure_timing_for_tab(tab_id);
                    }
                }
            }
            UiEvent::CdpMethodResult {
                message_id,
                success,
                json,
            } => {
                if let Some(pending) = self.pending_cdp.remove(&message_id) {
                    match pending {
                        CdpPendingKind::TimingMeasure { tab_id } => {
                            let parsed = if success {
                                serde_json::from_str::<serde_json::Value>(&json)
                                    .ok()
                                    .and_then(|v| v["result"]["value"].as_str().map(ToOwned::to_owned))
                                    .and_then(|s| NavigationTiming::parse(&s))
                            } else {
                                None
                            };
                            if let Some(t) = self.state.tabs.iter_mut().find(|x| x.id == tab_id) {
                                t.diag_timing_pending = false;
                                t.diag_timing_text =
                                    parsed.as_ref().map(|m| m.display(&self.state.prefs.language));
                                t.diag_timing = parsed;
                            }
                            self.push_snapshot();
                        }
                        CdpPendingKind::NetworkSim { tab_id, mobile } => {
                            let pane = (tab_id, mobile);
                            if let Some(sim) = self.simulations.get_mut(&pane) {
                                let next = sim.complete(success);
                                self.advance_network(pane, next);
                                self.sync_network_status(tab_id);
                                if !self.state.tabs.iter().any(|tab| tab.id == tab_id && tab.net_pending) {
                                    self.maybe_open_smoke_drawer();
                                    self.push_snapshot();
                                }
                            }
                        }
                    }
                }
            }
            UiEvent::FinalizeDesktopRestore { tab_id } => {
                if self
                    .state
                    .tabs
                    .iter()
                    .any(|t| t.id == tab_id && !t.mobile_sim.enabled)
                {
                    self.apply_tab_audio_and_zoom(tab_id);
                    if let Some(browser) = self.tabs_bv.get(&tab_id).and_then(|bv| bv.browser()) {
                        self.send_desktop_emulation_reset(tab_id, &browser);
                        self.call_cdp(&browser, "Page.reload", r#"{"ignoreCache":true}"#);
                    }
                }
            }
            UiEvent::DualSyncMessage {
                tab_id,
                from_mobile,
                payload_json,
            } => {
                let Some(cfg) = self
                    .state
                    .tabs
                    .iter()
                    .find(|t| t.id == tab_id && t.dual_view_active)
                    .map(|t| t.split_config.clone())
                else {
                    return;
                };
                let Ok(val) = serde_json::from_str::<serde_json::Value>(&payload_json) else {
                    return;
                };
                let kind = val["kind"].as_str().unwrap_or("");
                let target_browser = if from_mobile {
                    self.tabs_bv.get(&tab_id).and_then(|bv| bv.browser())
                } else {
                    self.tabs_mobile_bv.get(&tab_id).and_then(|bv| bv.browser())
                };
                let Some(browser) = target_browser else {
                    return;
                };
                let Some(frame) = browser.main_frame() else {
                    return;
                };
                let script = match kind {
                    "roletab_scroll_sync" if cfg.sync_scroll => {
                        val["ratio"].as_f64().map(build_apply_scroll_script)
                    }
                    "roletab_input_sync" if cfg.sync_input => {
                        Some(build_apply_input_script(&payload_json))
                    }
                    "roletab_click_sync" if cfg.sync_click => {
                        Some(build_apply_click_script(&payload_json))
                    }
                    _ => None,
                };
                if let Some(js) = script {
                    frame.execute_java_script(Some(&CefString::from(js.as_str())), None, 0);
                }
            }
            UiEvent::PasswordCaptured {
                tab_id,
                origin,
                username,
                password,
            } => {
                if self.state.lock.is_locked() || self.state.active_tab_id != Some(tab_id) {
                    return;
                }
                let Some(tab) = self.state.tabs.iter().find(|t| t.id == tab_id).cloned() else {
                    return;
                };
                if roletab_core::passwords::normalize_password_origin(&tab.url).as_deref()
                    != Some(origin.as_str())
                {
                    return;
                }
                let Some(vault) = &self.state.vault else {
                    return;
                };
                let Some(norm_origin) = roletab_core::passwords::should_prompt_password_save(
                    vault,
                    self.state.prefs.save_passwords,
                    tab.is_ephemeral,
                    &tab.profile_id,
                    &origin,
                    &username,
                    &password,
                ) else {
                    return;
                };
                self.state.pending_password_prompt = Some(PendingPasswordSave {
                    profile_id: tab.profile_id,
                    profile_name: tab.profile_name,
                    origin: norm_origin,
                    username,
                    password,
                });
                self.sync_layout_panes();
                self.push_snapshot();
            }
            UiEvent::TabCertWarning { tab_id } => {
                if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == tab_id) {
                    tab.has_cert_warning = true;
                    self.push_snapshot();
                }
            }
            UiEvent::TabCrashed { tab_id, kind } => {
                if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == tab_id) {
                    tab.crash_kind = Some(kind);
                    self.push_snapshot();
                }
            }
            UiEvent::AdblockBlocked | UiEvent::PopupBlocked => {
                self.push_snapshot();
            }
            UiEvent::MagnetRequested { uri } => {
                match self.state.add_magnet_download(&uri) {
                    Ok(()) => {
                        self.state.right_drawer = Some(RightDrawerTab::Downloads);
                        self.sync_layout_panes();
                    }
                    Err(err) => {
                        self.state.modal = Some(ModalView::MagnetForm {
                            uri,
                            error: Some(err),
                        });
                        self.sync_layout_panes();
                    }
                }
                self.push_snapshot();
            }
            UiEvent::OpenLinkInProfile {
                profile_id,
                is_ephemeral,
                url,
            } => {
                self.open_tab_with_context(profile_id.as_deref(), is_ephemeral, Some(&url), true);
            }
            UiEvent::BookmarkPageFromContext { tab_id, url } => {
                if is_allowed_site_url(&url) {
                    let title = self
                        .state
                        .tabs
                        .iter()
                        .find(|t| t.id == tab_id)
                        .map(|t| t.title.clone())
                        .unwrap_or_default();
                    let target = self
                        .state
                        .tabs
                        .iter()
                        .find(|t| t.id == tab_id)
                        .or_else(|| self.state.active_tab())
                        .filter(|t| !t.is_ephemeral)
                        .map(|t| t.profile_id.clone());
                    let _ = self.state.bookmarks.upsert_bookmark(
                        None,
                        if title.trim().is_empty() { &url } else { &title },
                        &url,
                        roletab_core::bookmarks::DEFAULT_BOOKMARK_FOLDER,
                        target,
                        false,
                        None,
                        now_secs(),
                    );
                    self.push_snapshot();
                }
            }
            UiEvent::DownloadRegister { cef_id, entry } => {
                self.cef_dl_map.insert(cef_id, entry.id.clone());
                self.state.downloads.register_webview_download(entry);
                self.state.right_drawer = Some(RightDrawerTab::Downloads);
                self.sync_layout_panes();
                self.push_snapshot();
            }
            UiEvent::DownloadUpdate {
                cef_id,
                received,
                total,
                speed,
                is_complete,
                is_canceled,
                is_paused,
                full_path,
                mime,
                is_torrent_file,
                callback,
            } => {
                if let Some(cb) = callback {
                    if !is_complete && !is_canceled {
                        self.cef_download_cbs.insert(cef_id, cb);
                    } else {
                        self.cef_download_cbs.remove(&cef_id);
                    }
                }
                let Some(entry_id) = self.cef_dl_map.get(&cef_id).cloned() else {
                    return;
                };
                if is_canceled {
                    self.state
                        .downloads
                        .mark_webview_status(&entry_id, DownloadStatus::Cancelled, None);
                } else if is_complete {
                    if is_torrent_file && self.state.prefs.torrent.enabled {
                        if let Ok(bytes) = std::fs::read(&full_path) {
                            let target_dir = self.state.download_target_for_active_profile();
                            let (pid, pname, pcolor) = self
                                .state
                                .active_tab()
                                .filter(|t| !t.is_ephemeral)
                                .map(|t| {
                                    (t.profile_id.clone(), t.profile_name.clone(), t.profile_color.clone())
                                })
                                .unwrap_or_else(|| {
                                    let d = self.state.default_profile();
                                    (d.id.clone(), d.name.clone(), d.color.clone())
                                });
                            let _ = self.state.torrents.add_torrent_bytes(
                                bytes,
                                "",
                                &pid,
                                &pname,
                                &pcolor,
                                false,
                                &target_dir,
                            );
                            self.state.downloads.remove_entry_with_disk(&entry_id, false);
                            let _ = std::fs::remove_file(&full_path);
                        }
                    } else {
                        self.state.downloads.update_webview_progress(&entry_id, received, total);
                        self.state
                            .downloads
                            .mark_webview_status(&entry_id, DownloadStatus::Completed, None);
                        if self.state.prefs.open_downloaded_media_in_tab {
                            let p = PathBuf::from(&full_path);
                            if p.exists() && is_browser_viewable_file(&p) {
                                let _ = is_mime_check(&mime);
                                if let Ok(file_url) = roletab_core::media_viewer::local_path_to_file_url(&p) {
                                    self.open_tab_with_context(None, true, Some(&file_url), true);
                                }
                            }
                        }
                    }
                } else if is_paused {
                    self.state
                        .downloads
                        .mark_webview_status(&entry_id, DownloadStatus::Paused, None);
                } else {
                    let _ = speed;
                    self.state.downloads.update_webview_progress(&entry_id, received, total);
                }
                self.push_snapshot();
            }
            UiEvent::UpdateChecked(res) => {
                match res {
                    Ok(info) => self.state.apply_update_check_result(info),
                    Err(err) => {
                        self.state.update_checking = false;
                        self.state.update_status_text = format!("Gagal cek update: {err}");
                    }
                }
                self.push_snapshot();
            }
            #[cfg(windows)]
            UiEvent::UpdateDownloadProgress { downloaded, total } => {
                self.state.apply_update_download_progress(downloaded, total);
                self.push_snapshot();
            }
            #[cfg(windows)]
            UiEvent::UpdateDownloadFinished(outcome) => {
                self.state.update_downloading = false;
                self.state.update_progress = None;
                match outcome {
                    Ok(path) => {
                        // A release checksum does not authenticate the publisher.
                        self.state.update_status_text = format!(
                            "{}: {}",
                            self.state.prefs.language.text("SHA-256 cocok", "SHA-256 verified"),
                            path.display()
                        );
                        if let Some(url) = self.state.update_result.as_ref().and_then(|r| r.release_url.clone()) {
                            self.open_tab_with_context(None, false, Some(&url), true);
                        }
                    }
                    Err(e) => {
                        self.state.update_status_text = format!("Gagal mengunduh: {e}");
                    }
                }
                self.push_snapshot();
            }
            UiEvent::FileDialogPicked { purpose, tag, path } => {
                self.handle_file_picked(purpose, tag, path);
            }
            UiEvent::Tick => {
                // 1. Cek auto-lock browser
                if self
                    .state
                    .lock
                    .check_auto_lock(self.state.prefs.auto_lock_minutes, now_secs())
                {
                    self.state.drop_vault_cache_when_locked();
                    self.sync_layout_panes();
                    self.sync_active_tab_visibility();
                    self.push_snapshot();
                    return;
                }
                // 2. Auto-sleep background idle tabs
                let to_sleep = self.state.idle_sleep_tab_ids(now_ms());
                let mut slept_any = false;
                for tid in to_sleep {
                    if self.sleep_tab(tid) {
                        slept_any = true;
                    }
                }
                // 3. Refresh progress drawer unduhan / torrent aktif
                let active_now =
                    self.state.downloads.active_count() > 0 || self.state.torrents.has_active_tasks();
                if slept_any || active_now || self.last_had_active_dl {
                    self.last_had_active_dl = active_now;
                    self.push_snapshot();
                }
            }
            UiEvent::Accelerator(cmd_id) => match cmd_id {
                CMD_NEW_TAB => self.handle_command(ShellCommand::NewTab {
                    profile_id: None,
                    is_ephemeral: false,
                    url: None,
                }),
                CMD_NEW_EPHEMERAL => self.handle_command(ShellCommand::NewTab {
                    profile_id: None,
                    is_ephemeral: true,
                    url: None,
                }),
                CMD_CLOSE_TAB => {
                    if let Some(id) = self.state.active_tab_id {
                        self.handle_command(ShellCommand::CloseTab { id });
                    }
                }
                CMD_REOPEN_TAB => self.handle_command(ShellCommand::ReopenClosedTab),
                CMD_TOGGLE_BOOKMARKS => self.handle_command(ShellCommand::ToggleLeftDrawer),
                CMD_TOGGLE_HISTORY => self.handle_command(ShellCommand::ToggleRightDrawer {
                    tab: RightDrawerTab::History,
                }),
                CMD_TOGGLE_DOWNLOADS => self.handle_command(ShellCommand::ToggleRightDrawer {
                    tab: RightDrawerTab::Downloads,
                }),
                CMD_BOOKMARK_PAGE => self.handle_command(ShellCommand::ToggleBookmarkCurrent),
                CMD_RELOAD => self.handle_command(ShellCommand::Reload),
                CMD_FULLSCREEN => {
                    if self.dom_fullscreen.is_some() {
                        self.exit_dom_fullscreen_if_active();
                    } else {
                        self.f11_fullscreen = !self.f11_fullscreen;
                        self.window
                            .set_fullscreen(if self.f11_fullscreen { 1 } else { 0 });
                    }
                    self.sync_layout_panes();
                    self.sync_active_tab_visibility();
                }
                CMD_LOCK_NOW => self.handle_command(ShellCommand::LockNow),
                CMD_ZOOM_IN => self.handle_command(ShellCommand::ZoomStep { delta: 1 }),
                CMD_ZOOM_OUT => self.handle_command(ShellCommand::ZoomStep { delta: -1 }),
                CMD_ZOOM_RESET => self.handle_command(ShellCommand::ZoomReset),
                CMD_FOCUS_ADDRESS_BAR => {
                    if !self.state.lock.is_locked() {
                        self.shared.omnibox_editing.store(true, Ordering::Relaxed);
                        self.window.activate();
                        View::from(&self.shell_top_bv).request_focus();
                        if let Some(browser) = self.shell_top_bv.browser() {
                            if let Some(frame) = browser.main_frame() {
                                frame.execute_java_script(
                                    Some(&CefString::from(
                                        "var u=document.getElementById('urlInput');if(u){u.focus();u.select();}",
                                    )),
                                    None,
                                    0,
                                );
                            }
                        }
                    }
                }
                CMD_NEXT_TAB => {
                    if !self.state.lock.is_locked() {
                        if let Some(id) = self.state.adjacent_tab_id(1) {
                            self.handle_command(ShellCommand::SelectTab { id });
                        }
                    }
                }
                CMD_PREV_TAB => {
                    if !self.state.lock.is_locked() {
                        if let Some(id) = self.state.adjacent_tab_id(-1) {
                            self.handle_command(ShellCommand::SelectTab { id });
                        }
                    }
                }
                CMD_NAV_BACK => self.handle_command(ShellCommand::Back),
                CMD_NAV_FORWARD => self.handle_command(ShellCommand::Forward),
                CMD_DIAGNOSTICS if self.state.is_dev_mode() && !self.state.lock.is_locked()
                    && self.state.modal.is_none() && self.state.active_tab_id.is_some() => {
                    let tool = DevToolId::WebDiagnostics;
                    if !self.state.active_tab().is_some_and(|t| t.diagnostics_open) {
                        self.handle_command(ShellCommand::DevToggleTool { tool });
                    }
                    self.handle_command(ShellCommand::DevSelectConfigTab { tool, open_drawer: true });
                }
                CMD_DEVTOOLS if !self.state.lock.is_locked() && self.state.is_dev_mode() => {
                    if let Some(aid) = self.state.active_tab_id {
                        self.open_devtools_for_tab(aid, None);
                    }
                }
                _ => {}
            },
            UiEvent::WindowResized(size) => {
                if self.window_size.width == size.width && self.window_size.height == size.height {
                    return;
                }
                self.window_size = size;
                self.state.is_maximized = self.window.is_maximized() != 0;
                self.sync_layout_panes();
                self.push_snapshot();
            }
            UiEvent::DismissModal => {
                if self.state.modal.take().is_some() {
                    self.sync_layout_panes();
                    self.push_snapshot();
                }
            }
            UiEvent::WindowMoved => {
                if self.state.modal.is_some() || self.state.omnibox_open {
                    self.sync_layout_panes();
                }
            }
            UiEvent::ShellPaneLoaded(frame) => {
                // Initializing one pane must not re-render every other pane.
                if frame.is_valid() != 0 {
                    let url = CefString::from(&frame.url()).to_string();
                    if !url.starts_with("browserin://shell/") {
                        return;
                    }
                    frame.execute_java_script(Some(&self.snapshot_script()), None, 0);
                    if url == "browserin://shell/?pane=bookmarks" {
                        self.finish_shell_smoke();
                    }
                }
            }
            UiEvent::ShellRendered(count) => {
                self.shell_rendered_tabs = Some(count);
                self.maybe_open_smoke_drawer();
            }
            UiEvent::ProfileContextReady { profile_id, mut ctx } => {
                // A deleted profile or a newer initialization can outlive this callback.
                if !self.initializing_contexts.get(&profile_id)
                    .is_some_and(|current| current.is_same(Some(&mut ctx)) != 0)
                {
                    return;
                }
                self.initializing_contexts.remove(&profile_id);
                self.apply_context_network_prefs(&profile_id, &ctx);
                self.profile_contexts.insert(profile_id.clone(), ctx.clone());
                if let Some(queued) = self.pending_profile_tabs.remove(&profile_id) {
                    for (qid, qurl) in queued {
                        self.attach_tab_browser_view(qid, &qurl, ctx.clone());
                    }
                    self.sync_active_tab_visibility();
                    self.push_snapshot();
                }
                self.maybe_open_smoke_drawer();
            }
            UiEvent::NativeMenuTriggered(act) => {
                self.active_menu = None;
                match act {
                    NativeMenuAction::NewTab {
                        profile_id,
                        is_ephemeral,
                    } => {
                        self.open_tab_with_context(
                            profile_id.as_deref(),
                            is_ephemeral,
                            None,
                            true,
                        );
                    }
                    NativeMenuAction::OpenProfilesDrawer => {
                        self.state.right_drawer = Some(RightDrawerTab::Profiles);
                        self.state.refresh_profile_sizes();
                        self.sync_layout_panes();
                        self.push_snapshot();
                    }
                    NativeMenuAction::TogglePinTab(id) => {
                        self.handle_command(ShellCommand::TogglePinTab { id });
                    }
                    NativeMenuAction::DuplicateTab(id) => {
                        self.handle_command(ShellCommand::DuplicateTab { id });
                    }
                    NativeMenuAction::ToggleTabMute(id) => {
                        self.handle_command(ShellCommand::ToggleTabMute { id });
                    }
                    NativeMenuAction::SleepTab(id) => {
                        self.handle_command(ShellCommand::SleepTab { id });
                    }
                    NativeMenuAction::CloseTab(id) => {
                        self.handle_command(ShellCommand::CloseTab { id });
                    }
                    NativeMenuAction::CloseOtherTabs(id) => {
                        self.handle_command(ShellCommand::CloseOtherTabs { id });
                    }
                    NativeMenuAction::SetDefaultProfile(id) => {
                        self.handle_command(ShellCommand::SetDefaultProfile { id });
                    }
                    NativeMenuAction::ClearProfileCache(id) => {
                        self.handle_command(ShellCommand::ClearProfileCache { id });
                    }
                    NativeMenuAction::EditProfile(id) => {
                        self.handle_command(ShellCommand::OpenProfileModal { id: Some(id) });
                    }
                    NativeMenuAction::ExportProfileZip(id) => {
                        self.handle_command(ShellCommand::PickExportProfileZip { id });
                    }
                    NativeMenuAction::ConfirmDeleteProfile { id, name } => {
                        let lang = self.state.prefs.language.clone();
                        let title = lang.text("Hapus Profil", "Delete Profile").to_owned();
                        let message = match lang {
                            Language::Id => format!(
                                "Profil \"{name}\" serta sesi login dan cookies di dalamnya akan dihapus permanen."
                            ),
                            Language::En => format!(
                                "Profile \"{name}\" along with its login sessions and cookies will be permanently deleted."
                            ),
                        };
                        let confirm_label = lang.text("Hapus Profil", "Delete Profile").to_owned();
                        self.handle_command(ShellCommand::OpenConfirmModal {
                            title,
                            message,
                            confirm_label,
                            is_warning: true,
                            pending: PendingConfirmAction::DeleteProfile { id },
                        });
                    }
                }
            }
        }
    }

    fn handle_command(&mut self, cmd: ShellCommand) {
        self.state.record_command_activity(&cmd);
        match cmd {
            ShellCommand::SystemThemeChanged { dark } => {
                if self.state.set_system_dark(dark) {
                    self.sync_stage_bounds();
                    self.push_snapshot();
                }
                self.shell_theme_received = true;
                self.maybe_open_smoke_drawer();
            }
            ShellCommand::WindowMinimize => {
                self.window.minimize();
            }
            ShellCommand::WindowToggleMaximize | ShellCommand::DragTitlebarDoubleClick => {
                if self.window.is_maximized() != 0 {
                    self.window.restore();
                } else {
                    self.window.maximize();
                }
                self.state.is_maximized = self.window.is_maximized() != 0;
                self.push_snapshot();
            }
            ShellCommand::WindowClose => {
                self.window.close();
            }
            ShellCommand::SetDraggableRegions { regions } => {
                let sig: Vec<(i32, i32, i32, i32, c_int)> = regions
                    .iter()
                    .filter(|r| r.width > 0 && r.height > 0)
                    .map(|r| {
                        (
                            r.x,
                            r.y,
                            r.width,
                            r.height,
                            if r.draggable { 1 } else { 0 },
                        )
                    })
                    .collect();
                if sig != self.last_sent_regions {
                    self.last_sent_regions = sig.clone();
                    if sig.is_empty() {
                        self.window.set_draggable_regions(None);
                    } else {
                        let mapped: Vec<DraggableRegion> = sig
                            .into_iter()
                            .map(|(x, y, width, height, draggable)| DraggableRegion {
                                bounds: Rect {
                                    x,
                                    y,
                                    width,
                                    height,
                                },
                                draggable,
                            })
                            .collect();
                        self.window.set_draggable_regions(Some(&mapped));
                    }
                }
            }
            ShellCommand::NewTab {
                profile_id,
                is_ephemeral,
                url,
            } => {
                let target = url
                    .as_deref()
                    .map(str::trim)
                    .filter(|u| !u.is_empty())
                    .and_then(|u| self.state.normalize_omnibox_target(u).ok());
                self.open_tab_with_context(
                    profile_id.as_deref(),
                    is_ephemeral,
                    target.as_deref(),
                    true,
                );
            }
            ShellCommand::SelectTab { id } => {
                if self.state.active_tab_id != Some(id) {
                    self.exit_dom_fullscreen_if_active();
                }
                if self.state.select_tab(id) {
                    self.wake_tab_if_sleeping(id);
                    self.state.omnibox_open = false;
                    self.sync_layout_panes();
                    self.sync_active_tab_visibility();
                    self.push_snapshot();
                    self.state.save_session_if_enabled();
                }
            }
            ShellCommand::CloseTab { id } => {
                if self.dom_fullscreen.is_some_and(|(tid, _)| tid == id) {
                    self.exit_dom_fullscreen_if_active();
                }
                if let Some(_closed) = self.state.close_tab(id) {
                    self.close_tab_views(&[id]);
                    self.sync_shared_runtime();
                    if self.state.tabs.is_empty() {
                        self.state.save_session_if_enabled();
                        self.window.close();
                        return;
                    }
                    self.sync_active_tab_visibility();
                    self.push_snapshot();
                    self.state.save_session_if_enabled();
                }
            }
            ShellCommand::CloseOtherTabs { id } => {
                let closed_ids = self.state.close_other_tabs(id);
                if !closed_ids.is_empty() {
                    self.close_tab_views(&closed_ids);
                    self.sync_shared_runtime();
                    self.sync_active_tab_visibility();
                    self.push_snapshot();
                    self.state.save_session_if_enabled();
                }
            }
            ShellCommand::OpenTabContextMenu { id, x, y } => {
                self.open_tab_context_menu(id, x, y);
            }
            ShellCommand::DuplicateTab { id } => {
                if let Some(tab) = self.state.tabs.iter().find(|t| t.id == id).cloned() {
                    self.open_tab_with_context(
                        Some(&tab.profile_id),
                        tab.is_ephemeral,
                        Some(&tab.url),
                        true,
                    );
                }
            }
            ShellCommand::TogglePinTab { id } => {
                if self.state.toggle_pin_tab(id) {
                    self.push_snapshot();
                }
            }
            ShellCommand::ToggleTabMute { id } => {
                if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == id) {
                    tab.is_muted = !tab.is_muted;
                    self.apply_tab_audio_and_zoom(id);
                    self.push_snapshot();
                }
            }
            ShellCommand::SleepTab { id } => {
                if self.sleep_tab(id) {
                    self.push_snapshot();
                }
            }
            ShellCommand::ReloadTab { id } => {
                self.wake_tab_if_sleeping(id);
                if let Some(b) = self.tabs_bv.get(&id).and_then(|bv| bv.browser()) {
                    if let Some(t) = self.state.tabs.iter_mut().find(|t| t.id == id) {
                        t.crash_kind = None;
                    }
                    b.reload();
                }
                self.push_snapshot();
            }
            ShellCommand::MoveTab { from_idx, to_idx } => {
                if self.state.move_tab(from_idx, to_idx) {
                    self.push_snapshot();
                    self.state.save_session_if_enabled();
                }
            }
            ShellCommand::ReopenClosedTab => {
                if let Some(spec) = self.state.pop_reopen_closed_tab() {
                    self.open_tab_with_context(
                        Some(&spec.profile_id),
                        false,
                        Some(&spec.url),
                        true,
                    );
                }
            }
            ShellCommand::Navigate { text } => {
                self.shared.omnibox_editing.store(false, Ordering::Relaxed);
                self.state.omnibox_open = false;
                let trimmed = text.trim();
                if is_magnet_uri(trimmed) {
                    push_ui_event(UiEvent::MagnetRequested {
                        uri: trimmed.to_owned(),
                    });
                    return;
                }
                self.sync_layout_panes();
                if let Ok(target) = self.state.normalize_omnibox_target(&text) {
                    if classify_local_media_url(&target).is_some() {
                        // Local media dibuka di tab Ephemeral tanpa badge Eph (Plan 38)
                        let active_is_media_eph = self
                            .state
                            .active_tab()
                            .is_some_and(|t| t.is_ephemeral && t.hide_role_badge);
                        if active_is_media_eph {
                            if let Some(b) = self.active_browser() {
                                if let Some(f) = b.main_frame() {
                                    f.load_url(Some(&CefString::from(target.as_str())));
                                }
                            }
                        } else {
                            self.open_tab_with_context(None, true, Some(&target), true);
                        }
                    } else if let Some(browser) = self.active_browser() {
                        if let Some(tab) = self.state.active_tab_mut() {
                            tab.url = target.clone();
                        }
                        if let Some(frame) = browser.main_frame() {
                            frame.load_url(Some(&CefString::from(target.as_str())));
                        }
                    } else {
                        self.open_tab_with_context(None, false, Some(&target), true);
                    }
                }
                self.push_snapshot();
            }
            ShellCommand::Back => {
                if let Some(b) = self.active_browser() {
                    if b.can_go_back() != 0 {
                        b.go_back();
                    }
                }
            }
            ShellCommand::Forward => {
                if let Some(b) = self.active_browser() {
                    if b.can_go_forward() != 0 {
                        b.go_forward();
                    }
                }
            }
            ShellCommand::Reload => {
                if let Some(b) = self.active_browser() {
                    if b.is_loading() != 0 {
                        b.stop_load();
                    } else {
                        b.reload();
                    }
                }
            }
            ShellCommand::Stop => {
                if let Some(b) = self.active_browser() {
                    b.stop_load();
                }
            }
            ShellCommand::Home => {
                if let Some(b) = self.active_browser() {
                    let home = self
                        .state
                        .active_tab()
                        .and_then(|t| {
                            (!t.is_ephemeral)
                                .then(|| self.state.find_profile(&t.profile_id).and_then(|p| p.default_url.clone()))
                                .flatten()
                        })
                        .unwrap_or_else(|| "about:blank".to_owned());
                    if let Some(f) = b.main_frame() {
                        f.load_url(Some(&CefString::from(home.as_str())));
                    }
                }
            }
            ShellCommand::ZoomStep { delta } => {
                if let Some((tid, _)) = self.state.step_active_zoom(delta) {
                    self.apply_tab_audio_and_zoom(tid);
                    self.push_snapshot();
                }
            }
            ShellCommand::ZoomReset => {
                if let Some((tid, _)) = self.state.reset_active_zoom() {
                    self.apply_tab_audio_and_zoom(tid);
                    self.push_snapshot();
                }
            }
            ShellCommand::SetOmniboxBounds { x, y, width } => {
                let next = Some((x as c_int, y as c_int, width as c_int));
                if self.omnibox_bounds != next {
                    self.omnibox_bounds = next;
                    if self.state.omnibox_open {
                        self.sync_suggest_overlay();
                    }
                }
            }
            ShellCommand::OmniboxFocus => {
                self.shared.omnibox_editing.store(true, Ordering::Relaxed);
            }
            ShellCommand::OmniboxInput { text } => {
                self.shared.omnibox_editing.store(true, Ordering::Relaxed);
                self.state.omnibox_query = text;
                self.state.omnibox_open = !self.state.omnibox_query.trim().is_empty();
                self.sync_suggest_overlay();
                self.push_snapshot();
            }
            ShellCommand::OmniboxDismiss => {
                self.shared.omnibox_editing.store(false, Ordering::Relaxed);
                self.state.omnibox_open = false;
                self.sync_suggest_overlay();
                self.push_snapshot();
            }
            ShellCommand::ToggleLeftDrawer => {
                self.state.left_drawer_open = !self.state.left_drawer_open;
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::ToggleRightDrawer { tab } => {
                if self.state.right_drawer == Some(tab) {
                    self.state.right_drawer = None;
                } else {
                    self.state.right_drawer = Some(tab);
                    self.state.refresh_profile_sizes();
                }
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::SetMonitorSubTab { sub } => {
                self.state.monitor_sub_tab = sub;
                self.state.right_drawer = Some(RightDrawerTab::Monitor);
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::CloseDrawers => {
                self.state.left_drawer_open = false;
                self.state.right_drawer = None;
                self.state.omnibox_open = false;
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::DismissModal => {
                self.state.modal = None;
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::ConfirmModalSubmit => {
                if let Some(ModalView::Confirm { pending, .. }) = self.state.modal.clone() {
                    self.execute_confirm_action(pending);
                }
            }
            ShellCommand::OpenConfirmModal {
                title,
                message,
                confirm_label,
                is_warning,
                pending,
            } => {
                self.state.modal = Some(ModalView::Confirm {
                    title,
                    message,
                    confirm_label,
                    is_warning,
                    pending,
                });
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::OpenProfileContextMenu { id, x, y } => {
                self.open_profile_context_menu(&id, x, y);
            }
            ShellCommand::OpenProfileModal { id } => {
                let (name, color, default_url) = if let Some(pid) = &id {
                    self.state
                        .find_profile(pid)
                        .map(|p| {
                            (
                                p.name.clone(),
                                p.color.clone(),
                                p.default_url.clone().unwrap_or_default(),
                            )
                        })
                        .unwrap_or_else(|| (String::new(), "#2563EB".to_owned(), String::new()))
                } else {
                    (String::new(), "#2563EB".to_owned(), String::new())
                };
                self.state.modal = Some(ModalView::ProfileForm {
                    id,
                    name,
                    color,
                    default_url,
                    error: None,
                });
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::SubmitProfileModal {
                id,
                name,
                color,
                default_url,
            } => {
                match self
                    .state
                    .save_profile_from_modal(id.as_deref(), &name, &color, &default_url)
                {
                    Ok(rec) => {
                        self.sync_shared_runtime();
                        self.sync_layout_panes();
                        if id.is_none() {
                            self.open_tab_with_context(Some(&rec.id), false, None, true);
                        }
                    }
                    Err(err) => {
                        self.state.modal = Some(ModalView::ProfileForm {
                            id,
                            name,
                            color,
                            default_url,
                            error: Some(err),
                        });
                        self.sync_layout_panes();
                    }
                }
                self.push_snapshot();
            }
            ShellCommand::SetDefaultProfile { id } => {
                self.state.profile_error = self.state.set_default_profile(&id).err();
                self.push_snapshot();
            }
            ShellCommand::ClearProfileCache { id } => {
                if let Err(e) = self.state.clear_profile_cache(&id) {
                    self.state.profile_error = Some(e);
                }
                self.push_snapshot();
            }
            ShellCommand::PickExportProfileZip { id } => {
                let name = self
                    .state
                    .find_profile(&id)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| "profil".to_owned());
                self.launch_file_dialog(
                    FileDialogPurpose::ExportProfileZip,
                    Some(id),
                    FileDialogMode::SAVE,
                    "Ekspor Profil (.zip)",
                    &format!("{name}.zip"),
                    &[".zip"],
                );
            }
            ShellCommand::PickImportProfileZip => {
                self.launch_file_dialog(
                    FileDialogPurpose::ImportProfileZip,
                    None,
                    FileDialogMode::OPEN,
                    "Impor Profil (.zip)",
                    "",
                    &[".zip"],
                );
            }
            ShellCommand::DeleteProfile { id } => {
                self.execute_confirm_action(PendingConfirmAction::DeleteProfile { id });
            }
            ShellCommand::ToggleBookmarkCurrent => {
                self.state.toggle_bookmark_current();
                self.push_snapshot();
            }
            ShellCommand::OpenBookmarkModal { id } => {
                let (title, url, folder, target_pid, prof_only) = if let Some(bid) = &id {
                    self.state
                        .bookmarks
                        .find_by_id(bid)
                        .map(|b| (b.title, b.url, b.folder, b.target_profile_id, b.profile_only))
                        .unwrap_or_else(|| {
                            (String::new(), String::new(), "Umum".to_owned(), None, false)
                        })
                } else if let Some(tab) = self.state.active_tab() {
                    (
                        tab.title.clone(),
                        if tab.url.starts_with("http") {
                            tab.url.clone()
                        } else {
                            String::new()
                        },
                        "Umum".to_owned(),
                        (!tab.is_ephemeral).then(|| tab.profile_id.clone()),
                        false,
                    )
                } else {
                    (String::new(), String::new(), "Umum".to_owned(), None, false)
                };
                self.state.modal = Some(ModalView::BookmarkForm {
                    id,
                    title,
                    url,
                    folder,
                    target_profile_id: target_pid,
                    profile_only: prof_only,
                    error: None,
                });
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::SubmitBookmarkModal {
                id,
                title,
                url,
                folder,
                target_profile_id,
                profile_only,
            } => {
                if let Err(err) = self.state.save_bookmark_modal(
                    id.as_deref(),
                    &title,
                    &url,
                    &folder,
                    target_profile_id.as_deref(),
                    profile_only,
                ) {
                    self.state.modal = Some(ModalView::BookmarkForm {
                        id,
                        title,
                        url,
                        folder,
                        target_profile_id,
                        profile_only,
                        error: Some(err),
                    });
                }
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::BookmarkSetFilter { filter } => {
                self.state.bookmark_filter = filter;
                self.push_snapshot();
            }
            ShellCommand::BookmarkSearch { query } => {
                self.state.bookmark_query = query;
                self.push_snapshot();
            }
            ShellCommand::BookmarkOpen {
                url,
                target_profile_id,
            } => {
                let pid = self
                    .state
                    .resolve_bookmark_open_pid(target_profile_id.as_deref());
                self.open_tab_with_context(Some(&pid), false, Some(&url), true);
            }
            ShellCommand::BookmarkDelete { id } => {
                let _ = self.state.bookmarks.remove_bookmark(&id);
                self.push_snapshot();
            }
            ShellCommand::PickImportBookmarksHtml => {
                self.launch_file_dialog(
                    FileDialogPurpose::ImportBookmarksHtml,
                    None,
                    FileDialogMode::OPEN,
                    "Impor Bookmark HTML",
                    "",
                    &[".html", ".htm"],
                );
            }
            ShellCommand::PickExportBookmarksHtml => {
                self.launch_file_dialog(
                    FileDialogPurpose::ExportBookmarksHtml,
                    None,
                    FileDialogMode::SAVE,
                    "Ekspor Bookmark HTML",
                    "browserin-bookmarks.html",
                    &[".html"],
                );
            }
            ShellCommand::HistorySearch { query } => {
                self.state.history_query = query;
                self.push_snapshot();
            }
            ShellCommand::HistoryOpen { url } => {
                self.open_tab_with_context(None, false, Some(&url), true);
            }
            ShellCommand::HistoryDelete { url } => {
                self.state.delete_active_history_url(&url);
                self.push_snapshot();
            }
            ShellCommand::HistoryClear => {
                self.state.clear_active_history();
                self.push_snapshot();
            }
            ShellCommand::ProfileSearch { query } => {
                self.state.profile_query = query;
                self.push_snapshot();
            }
            ShellCommand::DownloadSetFilter { filter } => {
                self.state.download_filter = filter;
                self.push_snapshot();
            }
            ShellCommand::DownloadSearch { query } => {
                self.state.download_query = query;
                self.push_snapshot();
            }
            ShellCommand::DownloadPause { id, is_torrent } => {
                if is_torrent {
                    self.state.torrents.pause_task(&id);
                } else if !self.state.downloads.pause_segmented(&id) {
                    if let Some((&cid, _)) = self.cef_dl_map.iter().find(|(_, eid)| *eid == &id) {
                        if let Some(cb) = self.cef_download_cbs.get(&cid) {
                            cb.pause();
                        }
                    }
                }
                self.push_snapshot();
            }
            ShellCommand::DownloadResume { id, is_torrent } => {
                if is_torrent {
                    let _ = self.state.torrents.resume_task(&id);
                } else if let Some((&cid, _)) = self.cef_dl_map.iter().find(|(_, eid)| *eid == &id)
                {
                    if let Some(cb) = self.cef_download_cbs.get(&cid) {
                        cb.resume();
                    }
                } else {
                    let _ = self.state.downloads.resume_segmented(
                        &id,
                        self.state.prefs.download_threads,
                        None,
                        None,
                        None,
                        Arc::new(crate::scheme::post_ui_drain_task),
                    );
                }
                self.push_snapshot();
            }
            ShellCommand::DownloadCancel { id } => {
                if !self.state.downloads.cancel_segmented(&id) {
                    if let Some((&cid, _)) = self.cef_dl_map.iter().find(|(_, eid)| *eid == &id) {
                        if let Some(cb) = self.cef_download_cbs.remove(&cid) {
                            cb.cancel();
                        }
                    }
                    self.state
                        .downloads
                        .mark_webview_status(&id, DownloadStatus::Cancelled, None);
                }
                self.push_snapshot();
            }
            ShellCommand::DownloadRemove {
                id,
                is_torrent,
                delete_from_disk,
            } => {
                if delete_from_disk {
                    self.state.modal = Some(ModalView::Confirm {
                        title: "Hapus Berkas Unduhan".to_owned(),
                        message: "Berkas akan dipindahkan ke Tempat Sampah dan entri dihapus dari daftar unduhan.".to_owned(),
                        confirm_label: "Hapus Berkas".to_owned(),
                        is_warning: true,
                        pending: PendingConfirmAction::DeleteDownload {
                            id,
                            is_torrent,
                            delete_from_disk: true,
                        },
                    });
                    self.sync_layout_panes();
                } else {
                    let _ = self.state.remove_download_or_torrent(&id, is_torrent, false);
                }
                self.push_snapshot();
            }
            ShellCommand::DownloadOpen { path, force_os } => {
                let p = PathBuf::from(&path);
                if !force_os && p.exists() {
                    if let Ok(tab) = self.state.open_media_viewer_tab(&p) {
                        self.sync_shared_runtime();
                        let u = tab.url.clone();
                        self.ensure_tab_attached(tab.id, &tab.profile_id, tab.is_ephemeral, &u);
                        self.sync_active_tab_visibility();
                        self.push_snapshot();
                        return;
                    }
                }
                let _ = platform::open_path_with_os(&p);
            }
            ShellCommand::DownloadOpenTorrentMedia { id } => {
                if let Some(tor) = self
                    .state
                    .torrents
                    .snapshot_tasks()
                    .into_iter()
                    .find(|t| t.id == id)
                {
                    let root = roletab_core::torrent::resolve_torrent_open_path(&tor);
                    let targets = roletab_core::media_viewer::resolve_torrent_media_targets(&root);
                    if let Some(first) = targets.first() {
                        if let Ok(file_url) = roletab_core::media_viewer::local_path_to_file_url(first)
                        {
                            self.open_tab_with_context(None, true, Some(&file_url), true);
                        }
                    }
                }
            }
            ShellCommand::DownloadReveal { path } => {
                let _ = platform::reveal_path_in_os(Path::new(&path));
            }
            ShellCommand::DownloadOpenFolder => {
                let dir = self.state.downloads_dir_path();
                let _ = std::fs::create_dir_all(&dir);
                let _ = platform::open_path_with_os(&dir);
            }
            ShellCommand::OpenMagnetModal => {
                self.state.modal = Some(ModalView::MagnetForm {
                    uri: String::new(),
                    error: None,
                });
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::SubmitMagnetModal { uri } => {
                match self.state.add_magnet_download(&uri) {
                    Ok(()) => {
                        self.state.modal = None;
                        self.state.right_drawer = Some(RightDrawerTab::Downloads);
                    }
                    Err(e) => {
                        self.state.modal = Some(ModalView::MagnetForm {
                            uri,
                            error: Some(e),
                        });
                    }
                }
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::PickTorrentFile => {
                self.launch_file_dialog(
                    FileDialogPurpose::PickTorrentFile,
                    None,
                    FileDialogMode::OPEN,
                    "Pilih Berkas Torrent",
                    "",
                    &[".torrent"],
                );
            }
            ShellCommand::DownloadClearFinished => {
                self.state.downloads.clear_finished();
                self.state.torrents.clear_finished();
                self.push_snapshot();
            }
            ShellCommand::WorkspaceSave { name } => {
                if let Err(e) = self.state.save_workspace(&name) {
                    self.state.workspace_notice = Some(e);
                }
                self.push_snapshot();
            }
            ShellCommand::WorkspaceLaunch { id } => {
                if let Some(preset) = self
                    .state
                    .workspaces
                    .iter()
                    .find(|w| w.id == id)
                    .cloned()
                {
                    for spec in preset.tabs {
                        let pid = self
                            .state
                            .find_profile(&spec.profile_id)
                            .map(|p| p.id.clone());
                        if let Some(p) = pid {
                            self.open_tab_with_context(Some(&p), false, Some(&spec.url), true);
                        } else if spec.is_ephemeral {
                            self.open_tab_with_context(None, true, Some(&spec.url), true);
                        }
                    }
                }
            }
            ShellCommand::WorkspaceDelete { id } => {
                let _ = self.state.delete_workspace(&id);
                self.push_snapshot();
            }
            ShellCommand::SelectNetworkProfile { id } => {
                if self.state.find_profile(&id).is_some() {
                    self.state.selected_network_profile_id = id;
                    self.push_snapshot();
                }
            }
            ShellCommand::OpenProxyModal { profile_id } => {
                if let Some(p) = self.state.find_profile(&profile_id) {
                    self.state.modal = Some(ModalView::ProxyForm {
                        profile_id: p.id.clone(),
                        profile_name: p.name.clone(),
                        mode: p.proxy_mode.clone(),
                        address: p.proxy_address.clone().unwrap_or_default(),
                        error: None,
                    });
                    self.sync_layout_panes();
                    self.push_snapshot();
                }
            }
            ShellCommand::SubmitProxyModal {
                profile_id,
                mode,
                address,
            } => {
                let pname = self
                    .state
                    .find_profile(&profile_id)
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                match self.state.update_profile_proxy(&profile_id, mode.clone(), &address) {
                    Ok(updated) => {
                        if let Some(ctx) = self.profile_contexts.get(&profile_id) {
                            apply_proxy_to_context(
                                ctx,
                                &updated.proxy_mode,
                                updated.proxy_address.as_deref(),
                            );
                        }
                    }
                    Err(e) => {
                        self.state.modal = Some(ModalView::ProxyForm {
                            profile_id,
                            profile_name: pname,
                            mode,
                            address,
                            error: Some(e),
                        });
                    }
                }
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::OpenDnsModal { profile_id } => {
                if let Some(p) = self.state.find_profile(&profile_id) {
                    self.state.modal = Some(ModalView::DnsForm {
                        profile_id: p.id.clone(),
                        profile_name: p.name.clone(),
                        mode: p.dns_mode.clone(),
                        template: p.dns_template.clone().unwrap_or_default(),
                        error: None,
                    });
                    self.sync_layout_panes();
                    self.push_snapshot();
                }
            }
            ShellCommand::SubmitDnsModal {
                profile_id,
                mode,
                template,
            } => {
                let pname = self
                    .state
                    .find_profile(&profile_id)
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                match self.state.update_profile_dns(&profile_id, mode.clone(), &template) {
                    Ok(updated) => {
                        if let Some(ctx) = self.profile_contexts.get(&profile_id) {
                            apply_doh_to_context(
                                ctx,
                                &updated.dns_mode,
                                updated.dns_template.as_deref(),
                            );
                        }
                    }
                    Err(e) => {
                        self.state.modal = Some(ModalView::DnsForm {
                            profile_id,
                            profile_name: pname,
                            mode,
                            template,
                            error: Some(e),
                        });
                    }
                }
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::OpenTorrentProxyModal => {
                self.state.modal = Some(ModalView::TorrentProxyForm {
                    address: self
                        .state
                        .prefs
                        .torrent
                        .socks5_proxy
                        .clone()
                        .unwrap_or_default(),
                    error: None,
                });
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::SubmitTorrentProxyModal { address } => {
                if let Err(e) = self.state.set_torrent_proxy(&address) {
                    self.state.modal = Some(ModalView::TorrentProxyForm {
                        address,
                        error: Some(e),
                    });
                }
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::AdblockToggleGlobal => {
                self.state.prefs.adblock.enabled = !self.state.prefs.adblock.enabled;
                self.state.persist_prefs();
                self.sync_shared_runtime();
                self.push_snapshot();
            }
            ShellCommand::AdblockToggleWhitelistCurrent => {
                self.state.toggle_current_site_adblock_whitelist();
                self.sync_shared_runtime();
                self.push_snapshot();
            }
            ShellCommand::AdblockSetLevel { level } => {
                self.state.prefs.adblock.level = level;
                self.state.persist_prefs();
                self.sync_shared_runtime();
                self.push_snapshot();
            }
            ShellCommand::AdblockToggleCosmetic => {
                self.state.prefs.adblock.cosmetic_enabled =
                    !self.state.prefs.adblock.cosmetic_enabled;
                self.state.persist_prefs();
                self.sync_shared_runtime();
                self.push_snapshot();
            }
            ShellCommand::OpenWhitelistModal => {
                self.state.modal = Some(ModalView::WhitelistAdd {
                    domain: String::new(),
                    error: None,
                });
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::SubmitWhitelistModal { domain } => {
                if let Err(e) = self.state.add_adblock_whitelist_domain(&domain) {
                    self.state.modal = Some(ModalView::WhitelistAdd {
                        domain,
                        error: Some(e),
                    });
                }
                self.sync_shared_runtime();
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::AdblockRemoveWhitelist { domain } => {
                self.state.remove_adblock_whitelist_domain(&domain);
                self.sync_shared_runtime();
                self.push_snapshot();
            }
            ShellCommand::SetPref { key, value } => {
                let was_density = self.state.prefs.ui_density;
                let was_mobile_tabs: HashSet<u64> = self
                    .state
                    .tabs
                    .iter()
                    .filter(|t| t.mobile_sim.enabled)
                    .map(|t| t.id)
                    .collect();
                self.state.apply_pref(&key, value);
                if key == "app_mode" && !self.state.is_dev_mode() {
                    let tab_ids: Vec<u64> = self.state.tabs.iter().map(|t| t.id).collect();
                    for tid in &tab_ids {
                        self.close_dual_view_companion(*tid);
                    }
                    self.sync_layout_panes();
                    self.sync_active_tab_visibility();
                    for tid in tab_ids {
                        if was_mobile_tabs.contains(&tid) {
                            self.clear_mobile_simulation_for_tab(tid, true);
                        }
                        self.apply_tab_audio_and_zoom(tid);
                        self.apply_network_simulation_for_tab(tid);
                    }
                }
                if self.state.prefs.ui_density != was_density
                    && matches!(
                        (was_density, self.state.prefs.ui_density),
                        (UiDensity::Compact, UiDensity::Comfortable)
                            | (UiDensity::Comfortable, UiDensity::Compact)
                    )
                {
                    self.sync_layout_panes();
                }
                if key == "language" {
                    self.sync_shared_runtime();
                }
                if key == "sound_muted" || key == "sound_volume" {
                    self.apply_all_tabs_audio();
                }
                self.push_snapshot();
            }
            ShellCommand::PickDownloadsDir => {
                self.launch_file_dialog(
                    FileDialogPurpose::PickDownloadsDir,
                    None,
                    FileDialogMode::OPEN_FOLDER,
                    "Pilih Folder Unduhan",
                    "",
                    &[],
                );
            }
            ShellCommand::ResetDownloadsDir => {
                self.state.prefs.downloads_dir = None;
                self.state.persist_prefs();
                self.push_snapshot();
            }
            ShellCommand::ToggleUniversalMute => {
                self.state.prefs.sound_muted = !self.state.prefs.sound_muted;
                self.state.persist_prefs();
                self.apply_all_tabs_audio();
                self.push_snapshot();
            }
            ShellCommand::OpenPasswordModal {
                profile_id,
                entry_id,
            } => {
                let (origin, username, password) = if let (Some(eid), Some(v)) =
                    (&entry_id, &self.state.vault)
                {
                    v.list_for_profile(&profile_id)
                        .into_iter()
                        .find(|e| e.id == *eid)
                        .map(|e| (e.origin, e.username, e.password))
                        .unwrap_or_default()
                } else {
                    (
                        self.state
                            .active_tab()
                            .filter(|t| t.url.starts_with("http"))
                            .and_then(|t| roletab_core::passwords::normalize_password_origin(&t.url))
                            .unwrap_or_default(),
                        String::new(),
                        String::new(),
                    )
                };
                self.state.modal = Some(ModalView::PasswordForm {
                    profile_id,
                    entry_id,
                    origin,
                    username,
                    password,
                    error: None,
                });
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::SubmitPasswordModal {
                profile_id,
                entry_id,
                origin,
                username,
                password,
            } => {
                if let Err(e) = self.state.save_manual_password(
                    &profile_id,
                    entry_id.as_deref(),
                    &origin,
                    &username,
                    &password,
                ) {
                    self.state.modal = Some(ModalView::PasswordForm {
                        profile_id,
                        entry_id,
                        origin,
                        username,
                        password,
                        error: Some(e),
                    });
                }
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::PasswordToggleReveal { id } => {
                if self.state.revealed_password_id.as_deref() == Some(id.as_str()) {
                    self.state.revealed_password_id = None;
                } else {
                    self.state.revealed_password_id = Some(id);
                }
                self.push_snapshot();
            }
            ShellCommand::PasswordDelete {
                profile_id,
                entry_id,
            } => {
                if let Some(v) = &self.state.vault {
                    let _ = v.delete_entry(&profile_id, &entry_id);
                }
                self.push_snapshot();
            }
            ShellCommand::PasswordClearNever { profile_id } => {
                if let Some(v) = &self.state.vault {
                    let _ = v.clear_never_origins(&profile_id);
                }
                self.push_snapshot();
            }
            ShellCommand::PasswordPromptAccept => {
                if let Some(p) = self.state.pending_password_prompt.take() {
                    if let Some(v) = &self.state.vault {
                        if v.upsert_credential(
                            &p.profile_id,
                            &p.origin,
                            &p.username,
                            &p.password,
                            now_secs(),
                        )
                        .is_ok()
                        {
                            self.state.password_notice = Some(
                                self.state
                                    .prefs
                                    .language
                                    .text("Kata sandi tersimpan.", "Password saved.")
                                    .to_owned(),
                            );
                        }
                    }
                }
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::PasswordPromptNever => {
                if let Some(p) = self.state.pending_password_prompt.take() {
                    if let Some(v) = &self.state.vault {
                        let _ = v.mark_origin_never_save(&p.profile_id, &p.origin);
                    }
                }
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::PasswordPromptDismiss => {
                self.state.pending_password_prompt = None;
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::OpenLockModal { kind } => {
                self.state.modal = Some(match kind.as_str() {
                    "change" => ModalView::LockChange { error: None },
                    "disable" => ModalView::LockDisable { error: None },
                    _ => ModalView::LockSetup { error: None },
                });
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::SubmitLockSetup { password, confirm } => {
                match self
                    .state
                    .lock
                    .setup_password(&password, &confirm, now_secs())
                {
                    Ok(()) => self.state.modal = None,
                    Err(e) => self.state.modal = Some(ModalView::LockSetup { error: Some(e) }),
                }
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::SubmitLockChange {
                current,
                password,
                confirm,
            } => {
                match self
                    .state
                    .lock
                    .change_password(&current, &password, &confirm, now_secs())
                {
                    Ok(()) => self.state.modal = None,
                    Err(e) => self.state.modal = Some(ModalView::LockChange { error: Some(e) }),
                }
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::SubmitLockDisable { current } => {
                match self.state.lock.disable_password(&current, now_secs()) {
                    Ok(()) => self.state.modal = None,
                    Err(e) => self.state.modal = Some(ModalView::LockDisable { error: Some(e) }),
                }
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::LockNow => {
                if self.state.lock.lock() {
                    self.state.drop_vault_cache_when_locked();
                    self.sync_layout_panes();
                    self.sync_active_tab_visibility();
                    self.push_snapshot();
                }
            }
            ShellCommand::UnlockAttempt { password } => {
                match self.state.lock.verify_and_unlock(&password, now_secs()) {
                    Ok(()) => {
                        self.state.lock_error = None;
                        self.state.ensure_vault_loaded();
                        self.sync_layout_panes();
                        self.sync_active_tab_visibility();
                    }
                    Err(e) => {
                        self.state.lock_error = Some(e);
                    }
                }
                self.push_snapshot();
            }
            ShellCommand::CheckUpdate => {
                self.run_update_check();
            }
            ShellCommand::InstallUpdate => {
                self.run_update_install();
            }
            ShellCommand::OpenProfilePicker { x, y } => {
                self.open_native_profile_picker(x, y);
            }
            ShellCommand::SwitchTabRole {
                profile_id,
                is_ephemeral,
            } => {
                let current_url = self
                    .state
                    .active_tab()
                    .map(|t| t.url.clone())
                    .unwrap_or_default();
                let url_opt = (!current_url.is_empty() && current_url != "about:blank")
                    .then_some(current_url.as_str());
                self.open_tab_with_context(profile_id.as_deref(), is_ephemeral, url_opt, true);
            }
            ShellCommand::DevToggleTool { tool } => {
                if !self.state.is_dev_mode() {
                    return;
                }
                let Some(aid) = self.state.active_tab_id else {
                    return;
                };
                match tool {
                    DevToolId::DualView => {
                        let next = !self.state.active_tab().is_some_and(|t| t.dual_view_active);
                        if next {
                            if self.state.active_tab().is_some_and(|t| t.mobile_sim.enabled) {
                                if let Some(t) = self.state.active_tab_mut() {
                                    t.mobile_sim.enabled = false;
                                }
                                if let Some(t) = self.state.active_tab_mut() {
                                    t.dual_view_active = true;
                                }
                                self.ensure_dual_view_companion(aid);
                                self.state.dev_active_config_tab = DevToolId::DualView;
                                self.sync_active_tab_visibility();
                                self.clear_mobile_simulation_for_tab(aid, true);
                            } else {
                                if let Some(t) = self.state.active_tab_mut() {
                                    t.dual_view_active = true;
                                }
                                self.state.dev_active_config_tab = DevToolId::DualView;
                                self.ensure_dual_view_companion(aid);
                                self.sync_active_tab_visibility();
                            }
                        } else {
                            if let Some(t) = self.state.active_tab_mut() {
                                t.dual_view_active = false;
                                t.desktop_zoom_pct = t.zoom_percent;
                            }
                            self.close_dual_view_companion(aid);
                            self.sync_active_tab_visibility();
                            self.clear_mobile_simulation_for_tab(aid, false);
                            self.apply_tab_audio_and_zoom(aid);
                        }
                    }
                    DevToolId::MobileSimulator => {
                        let next = !self.state.active_tab().is_some_and(|t| t.mobile_sim.enabled);
                        if next {
                            if self.state.active_tab().is_some_and(|t| t.dual_view_active) {
                                if let Some(t) = self.state.active_tab_mut() {
                                    t.dual_view_active = false;
                                    t.desktop_zoom_pct = t.zoom_percent;
                                }
                                self.close_dual_view_companion(aid);
                                self.apply_tab_audio_and_zoom(aid);
                            }
                            if let Some(t) = self.state.active_tab_mut() {
                                t.mobile_sim.enabled = true;
                            }
                            self.state.dev_active_config_tab = DevToolId::MobileSimulator;
                            self.sync_active_tab_visibility();
                            self.apply_mobile_simulation_for_tab(aid, true);
                        } else {
                            if let Some(t) = self.state.active_tab_mut() {
                                t.mobile_sim.enabled = false;
                            }
                            self.sync_active_tab_visibility();
                            self.clear_mobile_simulation_for_tab(aid, true);
                            self.apply_tab_audio_and_zoom(aid);
                        }
                    }
                    DevToolId::DevTools => self.open_devtools_for_tab(aid, None),
                    DevToolId::WebDiagnostics => {
                        let next = !self.state.active_tab().is_some_and(|t| t.diagnostics_open);
                        if let Some(t) = self.state.active_tab_mut() {
                            t.diagnostics_open = next;
                        }
                        if next {
                            self.state.dev_active_config_tab = DevToolId::WebDiagnostics;
                            self.measure_timing_for_tab(aid);
                        } else {
                            if let Some(t) = self.state.active_tab_mut() {
                                t.close_diagnostics();
                            }
                            self.cancel_timing(aid);
                            self.apply_network_simulation_for_tab(aid);
                        }
                    }
                }
                self.push_snapshot();
            }
            ShellCommand::DevSelectConfigTab { tool, open_drawer } => {
                if self.state.is_dev_mode() {
                    self.state.dev_active_config_tab = tool;
                    if open_drawer {
                        self.state.right_drawer = Some(RightDrawerTab::Toolbox);
                        self.sync_layout_panes();
                    }
                    self.push_snapshot();
                }
            }
            ShellCommand::DevSearch { query } => {
                self.state.dev_query = query;
                self.push_snapshot();
            }
            ShellCommand::DevOpenDevTools { target } => {
                if let Some(aid) = self.state.active_tab_id {
                    self.open_devtools_for_tab(aid, target.as_deref());
                }
            }
            ShellCommand::DualSetDesktopPreset { preset } => {
                if let Some(t) = self.state.active_tab_mut() {
                    t.split_config.desktop_preset = preset;
                }
                self.sync_stage_bounds();
                self.push_snapshot();
            }
            ShellCommand::DualSetMobilePreset { preset } => {
                if let Some(t) = self.state.active_tab_mut() {
                    t.split_config.mobile_preset = preset;
                }
                self.sync_stage_bounds();
                self.push_snapshot();
            }
            ShellCommand::DualToggleFlag { flag } => {
                let Some(aid) = self.state.active_tab_id else {
                    return;
                };
                if !self.state.is_dev_mode() || self.state.lock.is_locked()
                    || !self.state.active_tab().is_some_and(|tab| tab.dual_view_active)
                {
                    return;
                }
                if flag == "sync_click" && self.state.active_tab().is_some_and(|tab| !tab.split_config.sync_click) {
                    let lang = &self.state.prefs.language;
                    self.state.modal = Some(ModalView::Confirm {
                        title: lang.text("Aktifkan sinkronisasi klik?", "Enable click sync?").to_owned(),
                        message: lang.text(
                            "Klik akan diteruskan ke panel lain. Formulir atau transaksi bisa terkirim dua kali. Gunakan hanya pada halaman uji.",
                            "Clicks will be repeated in the other pane. Forms or transactions may be submitted twice. Use only on test pages.",
                        ).to_owned(),
                        confirm_label: lang.text("Aktifkan", "Enable").to_owned(),
                        is_warning: true,
                        pending: PendingConfirmAction::EnableSyncClick { tab_id: aid },
                    });
                    self.sync_layout_panes();
                    self.push_snapshot();
                    return;
                }
                let mut toggled_ua = false;
                if let Some(t) = self.state.active_tab_mut() {
                    match flag.as_str() {
                        "mobile_ua" => {
                            t.split_config.mobile_ua = !t.split_config.mobile_ua;
                            toggled_ua = true;
                        }
                        "sync_scroll" => t.split_config.sync_scroll = !t.split_config.sync_scroll,
                        "sync_input" => t.split_config.sync_input = !t.split_config.sync_input,
                        "sync_click" => t.split_config.sync_click = false,
                        _ => {}
                    }
                }
                if toggled_ua {
                    self.sync_stage_bounds();
                    if let Some(mb) = self.tabs_mobile_bv.get(&aid).and_then(|bv| bv.browser()) {
                        mb.reload();
                    }
                }
                self.push_snapshot();
            }
            ShellCommand::MobileSetPreset { preset } => {
                if self.state.apply_mobile_preset(preset) {
                    if let Some(aid) = self.state.active_tab_id {
                        self.sync_stage_bounds();
                        self.apply_mobile_simulation_for_tab(aid, true);
                    }
                    self.push_snapshot();
                }
            }
            ShellCommand::MobileRotate => {
                if let Some(t) = self.state.active_tab_mut() {
                    t.mobile_sim.orientation = t.mobile_sim.orientation.toggled();
                }
                if let Some(aid) = self.state.active_tab_id {
                    self.sync_stage_bounds();
                    self.apply_mobile_simulation_for_tab(aid, false);
                }
                self.push_snapshot();
            }
            ShellCommand::MobileToggleKeyboard => {
                if let Some(t) = self.state.active_tab_mut() {
                    t.mobile_sim.virtual_keyboard = !t.mobile_sim.virtual_keyboard;
                }
                if let Some(aid) = self.state.active_tab_id {
                    self.sync_stage_bounds();
                    self.apply_mobile_simulation_for_tab(aid, false);
                }
                self.push_snapshot();
            }
            ShellCommand::MobileSetColorScheme { scheme } => {
                if let Some(t) = self.state.active_tab_mut() {
                    t.mobile_sim.color_scheme = scheme;
                }
                if let Some(aid) = self.state.active_tab_id {
                    self.apply_mobile_simulation_for_tab(aid, false);
                }
                self.push_snapshot();
            }
            ShellCommand::MobileSetZoom { zoom } => {
                if let Some(t) = self.state.active_tab_mut() {
                    t.mobile_sim.zoom_mode = zoom;
                }
                if let Some(aid) = self.state.active_tab_id {
                    self.sync_stage_bounds();
                    self.apply_mobile_simulation_for_tab(aid, false);
                }
                self.push_snapshot();
            }
            ShellCommand::MobileSetUaPlatform { mode } => {
                if let Some(t) = self.state.active_tab_mut() {
                    t.mobile_sim.ua_mode = mode;
                }
                if let Some(aid) = self.state.active_tab_id {
                    self.apply_mobile_simulation_for_tab(aid, true);
                }
                self.push_snapshot();
            }
            ShellCommand::MobileSetGeoPreset { preset } => {
                self.state.apply_mobile_geo_preset(preset);
                if let Some(aid) = self.state.active_tab_id {
                    self.apply_mobile_simulation_for_tab(aid, false);
                }
                self.push_snapshot();
            }
            ShellCommand::MobileRandomizeGeo { radius } => {
                self.state.apply_mobile_randomize_geo(radius);
                if let Some(aid) = self.state.active_tab_id {
                    self.apply_mobile_simulation_for_tab(aid, false);
                }
                self.push_snapshot();
            }
            ShellCommand::MobileResetGeo => {
                self.state
                    .apply_mobile_geo_preset(roletab_core::mobile_sim::GeoPresetId::System);
                if let Some(aid) = self.state.active_tab_id {
                    self.apply_mobile_simulation_for_tab(aid, false);
                }
                self.push_snapshot();
            }
            ShellCommand::MobileOpenCustomDeviceModal => {
                if let Some(t) = self.state.active_tab() {
                    self.state.modal = Some(ModalView::MobileDeviceCustom {
                        width: t.mobile_sim.custom_width.to_string(),
                        height: t.mobile_sim.custom_height.to_string(),
                        dpr: format!("{:.2}", t.mobile_sim.custom_dpr),
                        error: None,
                    });
                    self.sync_layout_panes();
                    self.push_snapshot();
                }
            }
            ShellCommand::MobileSubmitCustomDevice { width, height, dpr } => {
                match self.state.apply_mobile_custom_device(&width, &height, &dpr) {
                    Ok(()) => {
                        if let Some(aid) = self.state.active_tab_id {
                            self.sync_stage_bounds();
                            self.apply_mobile_simulation_for_tab(aid, true);
                        }
                    }
                    Err(e) => {
                        self.state.modal = Some(ModalView::MobileDeviceCustom {
                            width,
                            height,
                            dpr,
                            error: Some(e),
                        });
                    }
                }
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::MobileOpenCustomGeoModal => {
                if let Some(t) = self.state.active_tab() {
                    self.state.modal = Some(ModalView::MobileGeoCustom {
                        lat: format!("{:.6}", t.mobile_sim.geo.latitude),
                        lon: format!("{:.6}", t.mobile_sim.geo.longitude),
                        accuracy: format!("{:.0}", t.mobile_sim.geo.accuracy),
                        error: None,
                    });
                    self.sync_layout_panes();
                    self.push_snapshot();
                }
            }
            ShellCommand::MobileSubmitCustomGeo { lat, lon, accuracy } => {
                let acc_str = accuracy.unwrap_or_else(|| "15".to_string());
                match self.state.apply_mobile_custom_geo(&lat, &lon, &acc_str) {
                    Ok(()) => {
                        if let Some(aid) = self.state.active_tab_id {
                            self.apply_mobile_simulation_for_tab(aid, false);
                        }
                    }
                    Err(e) => {
                        self.state.modal = Some(ModalView::MobileGeoCustom {
                            lat,
                            lon,
                            accuracy: acc_str,
                            error: Some(e),
                        });
                    }
                }
                self.sync_layout_panes();
                self.push_snapshot();
            }
            ShellCommand::MobileReload => {
                if let Some(aid) = self.state.active_tab_id {
                    self.apply_mobile_simulation_for_tab(aid, true);
                }
            }
            ShellCommand::DiagSetNetwork { preset } => {
                if !self.state.is_dev_mode() || !self.state.active_tab().is_some_and(|t| t.diagnostics_open) {
                    return;
                }
                let np = net_preset_from_key(&preset);
                if let Some(t) = self.state.active_tab_mut() {
                    t.net_preset = np;
                    t.net_preset_key = net_preset_to_key(np);
                }
                if let Some(aid) = self.state.active_tab_id {
                    self.apply_network_simulation_for_tab(aid);
                }
                self.push_snapshot();
            }
            ShellCommand::DiagSetScope { scope } => {
                if !self.state.is_dev_mode() || !self.state.active_tab().is_some_and(|t| t.diagnostics_open && t.dual_view_active) {
                    return;
                }
                let ns = net_scope_from_key(&scope);
                if let Some(t) = self.state.active_tab_mut() {
                    t.net_scope = ns;
                    t.net_scope_key = net_scope_to_key(ns);
                    t.diag_timing = None;
                    t.diag_timing_text = None;
                }
                if let Some(aid) = self.state.active_tab_id {
                    self.cancel_timing(aid);
                    self.apply_network_simulation_for_tab(aid);
                }
                self.push_snapshot();
            }
            ShellCommand::DiagMeasureTiming => {
                if let Some(aid) = self.state.active_tab_id {
                    self.measure_timing_for_tab(aid);
                }
                self.push_snapshot();
            }
            ShellCommand::DiagClose => {
                if let Some(t) = self.state.active_tab_mut() {
                    t.close_diagnostics();
                }
                if let Some(aid) = self.state.active_tab_id {
                    self.cancel_timing(aid);
                    self.apply_network_simulation_for_tab(aid);
                }
                self.push_snapshot();
            }
        }
    }
}

fn is_mime_check(mime: &str) -> bool {
    !mime.is_empty()
}

wrap_app! {
    pub struct BrowserinApp {
        launch: LaunchConfig,
    }

    impl App {
        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            crate::registration::register_browserin(registrar);
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(BrowserinBrowserProcessHandler::new(self.launch.clone()))
        }
    }
}

wrap_browser_process_handler! {
    struct BrowserinBrowserProcessHandler {
        launch: LaunchConfig,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            match &self.launch {
                LaunchConfig::SmokeTest { initial_url } => {
                    let smoke_win: Rc<RefCell<Option<Window>>> = Rc::new(RefCell::new(None));
                    let mut client = SmokeClient::new(Rc::clone(&smoke_win));
                    let mut bv_del = SiteBrowserViewDelegate::new();
                    let settings = BrowserSettings::default();
                    let cef_url = CefString::from(initial_url.as_str());
                    let bv = browser_view_create(
                        Some(&mut client),
                        Some(&cef_url),
                        Some(&settings),
                        None,
                        None,
                        Some(&mut bv_del),
                    );
                    let mut win_delegate = SmokeWindowDelegate::new(smoke_win, bv);
                    let _ = window_create_top_level(Some(&mut win_delegate));
                }
                LaunchConfig::Shell {
                    initial_url,
                    data_root,
                    shell_smoke,
                } => {
                    start_shell_window(data_root.clone(), initial_url.clone(), *shell_smoke);
                }
                LaunchConfig::IsolationProbe {
                    write_phase,
                    probe_dir,
                    base_url,
                } => {
                    start_probe_window(*write_phase, probe_dir.clone(), base_url.clone());
                }
            }
        }
    }
}

fn start_shell_window(data_root: PathBuf, initial_url: String, shell_smoke: bool) {
    let mut state = match ShellState::load(data_root) {
        Ok(state) => state,
        Err(error) => {
            eprintln!("Browserin: gagal memuat data aplikasi: {error}");
            std::process::exit(1);
        }
    };
    state.engine_version = format!("CEF {}", cef_version_label());
    let (cmd_tx, cmd_rx) = mpsc::channel::<ShellCommand>();

    let shell_ctx = make_ephemeral_request_context();
    let mut factory = ShellSchemeFactory::new(cmd_tx);
    let scheme = CefString::from("browserin");
    let domain = CefString::from("shell");
    shell_ctx.register_scheme_handler_factory(Some(&scheme), Some(&domain), Some(&mut factory));

    register_ui_command_dispatcher(Box::new(drain_all_ui_work));

    let mut win_delegate = ShellWindowDelegate::new(
        Rc::new(RefCell::new(Some(state))),
        Rc::new(RefCell::new(Some(cmd_rx))),
        shell_ctx,
        initial_url,
        shell_smoke,
    );
    let _ = window_create_top_level(Some(&mut win_delegate));
}

fn cef_handle_to_isize(h: cef::sys::cef_window_handle_t) -> isize {
    #[cfg(windows)]
    {
        h.0 as isize
    }
    #[cfg(not(windows))]
    {
        h as isize
    }
}

fn cef_version_label() -> String {
    let major = sys::CHROME_VERSION_MAJOR;
    let minor = sys::CHROME_VERSION_MINOR;
    let build = sys::CHROME_VERSION_BUILD;
    format!("{major}.{minor}.{build}")
}

wrap_panel_delegate! {
    struct SimplePanelDelegate {}

    impl ViewDelegate {}

    impl PanelDelegate {}
}

wrap_panel_delegate! {
    struct FixedPanelDelegate {
        size_spec: Rc<RefCell<(c_int, c_int, bool, bool)>>,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            let (w, h, _, _) = *self.size_spec.borrow();
            Size {
                width: w.max(1),
                height: h.max(1),
            }
        }

        fn minimum_size(&self, _view: Option<&mut View>) -> Size {
            let (w, h, lw, lh) = *self.size_spec.borrow();
            Size {
                width: if lw { w.max(1) } else { 1 },
                height: if lh { h.max(1) } else { 1 },
            }
        }

        fn maximum_size(&self, _view: Option<&mut View>) -> Size {
            let (w, h, lw, lh) = *self.size_spec.borrow();
            Size {
                width: if lw { w.max(1) } else { 16_384 },
                height: if lh { h.max(1) } else { 16_384 },
            }
        }
    }

    impl PanelDelegate {}
}

wrap_browser_view_delegate! {
    struct StageChildBrowserViewDelegate {
        size_spec: Rc<RefCell<(c_int, c_int, bool, bool)>>,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            let (w, h, _, _) = *self.size_spec.borrow();
            Size {
                width: w.max(1),
                height: h.max(1),
            }
        }

        fn minimum_size(&self, _view: Option<&mut View>) -> Size {
            let (w, h, lw, lh) = *self.size_spec.borrow();
            Size {
                width: if lw { w.max(1) } else { 1 },
                height: if lh { h.max(1) } else { 1 },
            }
        }

        fn maximum_size(&self, _view: Option<&mut View>) -> Size {
            let (w, h, lw, lh) = *self.size_spec.borrow();
            Size {
                width: if lw { w.max(1) } else { 16_384 },
                height: if lh { h.max(1) } else { 16_384 },
            }
        }

        fn height_for_width(&self, _view: Option<&mut View>, _width: c_int) -> c_int {
            let (_, h, _, lh) = *self.size_spec.borrow();
            if lh { h.max(1) } else { 0 }
        }
    }

    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}

wrap_browser_view_delegate! {
    struct FixedBrowserViewDelegate {
        pref_width: Rc<RefCell<c_int>>,
        pref_height: Rc<RefCell<c_int>>,
        lock_width: bool,
        lock_height: bool,
        _focusable: bool,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size {
                width: (*self.pref_width.borrow()).max(1),
                height: (*self.pref_height.borrow()).max(1),
            }
        }

        fn minimum_size(&self, _view: Option<&mut View>) -> Size {
            Size {
                width: if self.lock_width { *self.pref_width.borrow() } else { 1 },
                height: if self.lock_height { *self.pref_height.borrow() } else { 1 },
            }
        }

        fn maximum_size(&self, _view: Option<&mut View>) -> Size {
            Size {
                width: if self.lock_width { *self.pref_width.borrow() } else { 16_384 },
                height: if self.lock_height { *self.pref_height.borrow() } else { 16_384 },
            }
        }

        fn height_for_width(&self, _view: Option<&mut View>, _width: c_int) -> c_int {
            if self.lock_height {
                *self.pref_height.borrow()
            } else {
                0
            }
        }
    }

    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}

wrap_window_delegate! {
    struct PopupOverlayWindowDelegate {
        parent: Window,
        bv: BrowserView,
        is_menu: bool,
        radius_dip: i32,
        init_width: c_int,
        init_height: c_int,
    }

    impl ViewDelegate {}

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            if let Some(win) = window {
                let mut v = View::from(&self.bv);
                win.add_child_view(Some(&mut v));
                win.hide();
                if self.is_menu {
                    platform::style_rounded_popup_window(
                        cef_handle_to_isize(win.window_handle()),
                        self.radius_dip,
                        true,
                    );
                } else {
                    apply_app_window_icon(win);
                }
            }
        }

        fn parent_window(
            &self,
            _window: Option<&mut Window>,
            is_menu: Option<&mut c_int>,
            can_activate_menu: Option<&mut c_int>,
        ) -> Option<Window> {
            if let Some(m) = is_menu {
                *m = if self.is_menu { 1 } else { 0 };
            }
            if let Some(ca) = can_activate_menu {
                *ca = if self.is_menu { 0 } else { 1 };
            }
            Some(self.parent.clone())
        }

        fn is_frameless(&self, _window: Option<&mut Window>) -> c_int {
            if self.is_menu { 1 } else { 0 }
        }

        fn can_resize(&self, _window: Option<&mut Window>) -> c_int {
            0
        }

        fn can_maximize(&self, _window: Option<&mut Window>) -> c_int {
            0
        }

        fn can_minimize(&self, _window: Option<&mut Window>) -> c_int {
            0
        }

        fn can_close(&self, _window: Option<&mut Window>) -> c_int {
            if !self.is_menu && !APP_CLOSING.load(Ordering::Relaxed) {
                push_ui_event(UiEvent::DismissModal);
                return 0;
            }
            1
        }

        fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect {
            Rect {
                x: 80,
                y: 80,
                width: self.init_width,
                height: self.init_height,
            }
        }

        fn on_window_bounds_changed(&self, window: Option<&mut Window>, _new_bounds: Option<&Rect>) {
            if self.is_menu {
                if let Some(win) = window {
                    platform::style_rounded_popup_window(
                        cef_handle_to_isize(win.window_handle()),
                        self.radius_dip,
                        true,
                    );
                }
            }
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}

wrap_browser_view_delegate! {
    struct SiteBrowserViewDelegate {}

    impl ViewDelegate {}

    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }

        fn on_popup_browser_view_created(
            &self,
            _browser_view: Option<&mut BrowserView>,
            popup_browser_view: Option<&mut BrowserView>,
            _is_devtools: c_int,
        ) -> c_int {
            if let Some(pbv) = popup_browser_view {
                let mut popup_win_del = PopupWindowDelegate::new(Some(pbv.clone()));
                let _ = window_create_top_level(Some(&mut popup_win_del));
                return 1;
            }
            0
        }
    }
}

wrap_window_delegate! {
    struct ShellWindowDelegate {
        initial_state: Rc<RefCell<Option<ShellState>>>,
        initial_rx: Rc<RefCell<Option<Receiver<ShellCommand>>>>,
        _shell_ctx: RequestContext,
        initial_url: String,
        shell_smoke: bool,
    }

    impl ViewDelegate {
        fn on_layout_changed(&self, view: Option<&mut View>, _new_bounds: Option<&Rect>) {
            if let Some(v) = view {
                let b = v.bounds();
                push_ui_event(UiEvent::WindowResized(Size {
                    width: b.width,
                    height: b.height,
                }));
            }
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let Some(window) = window else {
                return;
            };
            let Some(mut state) = self.initial_state.borrow_mut().take() else {
                return;
            };
            let Some(cmd_rx) = self.initial_rx.borrow_mut().take() else {
                return;
            };

            window.set_title(Some(&CefString::from(APP_TITLE)));
            apply_app_window_icon(window);

            let root_panel = panel_create(Some(&mut SimplePanelDelegate::new()))
                .expect("gagal membuat root panel");
            let root_box = BoxLayoutSettings {
                horizontal: 0,
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            };
            let root_layout = root_panel
                .set_to_box_layout(Some(&root_box))
                .expect("gagal set root box layout");

            let mut shell_ctx = self._shell_ctx.clone();
            let bsettings = BrowserSettings::default();
            let top_h_cell = Rc::new(RefCell::new(state.topbar_height_dip()));

            let top_bv = browser_view_create(
                Some(&mut ShellClient::new()),
                Some(&CefString::from("browserin://shell/?pane=topbar")),
                Some(&bsettings),
                None,
                Some(&mut shell_ctx),
                Some(&mut FixedBrowserViewDelegate::new(
                    Rc::new(RefCell::new(800)),
                    Rc::clone(&top_h_cell),
                    false,
                    true,
                    true,
                )),
            )
            .expect("gagal membuat topbar view");

            let left_bv = browser_view_create(
                Some(&mut ShellClient::new()),
                Some(&CefString::from("browserin://shell/?pane=bookmarks")),
                Some(&bsettings),
                None,
                Some(&mut shell_ctx),
                Some(&mut FixedBrowserViewDelegate::new(
                    Rc::new(RefCell::new(390)),
                    Rc::new(RefCell::new(400)),
                    true,
                    false,
                    true,
                )),
            )
            .expect("gagal membuat left drawer view");

            let right_bv = browser_view_create(
                Some(&mut ShellClient::new()),
                Some(&CefString::from("browserin://shell/?pane=drawer")),
                Some(&bsettings),
                None,
                Some(&mut shell_ctx),
                Some(&mut FixedBrowserViewDelegate::new(
                    Rc::new(RefCell::new(390)),
                    Rc::new(RefCell::new(400)),
                    true,
                    false,
                    true,
                )),
            )
            .expect("gagal membuat right drawer view");

            let lock_bv = browser_view_create(
                Some(&mut ShellClient::new()),
                Some(&CefString::from("browserin://shell/?pane=lock")),
                Some(&bsettings),
                None,
                Some(&mut shell_ctx),
                Some(&mut FixedBrowserViewDelegate::new(
                    Rc::new(RefCell::new(800)),
                    Rc::new(RefCell::new(540)),
                    false,
                    false,
                    true,
                )),
            )
            .expect("gagal membuat lock view");

            let suggest_bv = browser_view_create(
                Some(&mut ShellClient::new()),
                Some(&CefString::from("browserin://shell/?pane=suggest")),
                Some(&bsettings),
                None,
                Some(&mut shell_ctx),
                Some(&mut FixedBrowserViewDelegate::new(
                    Rc::new(RefCell::new(560)),
                    Rc::new(RefCell::new(220)),
                    false,
                    false,
                    false,
                )),
            )
            .expect("gagal membuat suggest overlay view");

            let modal_bv = browser_view_create(
                Some(&mut ShellClient::new()),
                Some(&CefString::from("browserin://shell/?pane=modal")),
                Some(&bsettings),
                None,
                Some(&mut shell_ctx),
                Some(&mut FixedBrowserViewDelegate::new(
                    Rc::new(RefCell::new(440)),
                    Rc::new(RefCell::new(300)),
                    false,
                    false,
                    true,
                )),
            )
            .expect("gagal membuat modal overlay view");

            let pw_bv = browser_view_create(
                Some(&mut ShellClient::new()),
                Some(&CefString::from("browserin://shell/?pane=pw_prompt")),
                Some(&bsettings),
                None,
                Some(&mut shell_ctx),
                Some(&mut FixedBrowserViewDelegate::new(
                    Rc::new(RefCell::new(344)),
                    Rc::new(RefCell::new(152)),
                    false,
                    false,
                    false,
                )),
            )
            .expect("gagal membuat password prompt view");

            let body_panel = panel_create(Some(&mut SimplePanelDelegate::new()))
                .expect("gagal membuat body panel");
            let body_layout_settings = BoxLayoutSettings {
                horizontal: 1,
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            };
            let body_layout = body_panel
                .set_to_box_layout(Some(&body_layout_settings))
                .expect("gagal set box layout pada body panel");

            let stage_panel = panel_create(Some(&mut SimplePanelDelegate::new()))
                .expect("gagal membuat stage panel");
            View::from(&stage_panel).set_id(101);
            let _ = stage_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                horizontal: 0,
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            }));

            let stage_row_panel = panel_create(Some(&mut SimplePanelDelegate::new()))
                .expect("gagal membuat stage row panel");
            View::from(&stage_row_panel).set_id(102);
            let _ = stage_row_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                horizontal: 1,
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            }));

            let stage_main_panel = panel_create(Some(&mut SimplePanelDelegate::new()))
                .expect("gagal membuat stage main panel");
            View::from(&stage_main_panel).set_id(103);
            let _ = stage_main_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                horizontal: 0,
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            }));

            let monitor_bezel_panel = panel_create(Some(&mut SimplePanelDelegate::new()))
                .expect("gagal membuat monitor bezel panel");
            View::from(&monitor_bezel_panel).set_id(104);
            let _ = monitor_bezel_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                horizontal: 0,
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            }));

            let monitor_mid_panel = panel_create(Some(&mut SimplePanelDelegate::new()))
                .expect("gagal membuat monitor mid panel");
            View::from(&monitor_mid_panel).set_id(106);
            let _ = monitor_mid_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                horizontal: 1,
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            }));

            let monitor_inner_panel = panel_create(Some(&mut SimplePanelDelegate::new()))
                .expect("gagal membuat monitor inner panel");
            View::from(&monitor_inner_panel).set_id(107);
            let _ = monitor_inner_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                horizontal: 0,
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            }));

            let phone_size_cell = Rc::new(RefCell::new((390, 680, true, false)));
            let phone_bezel_panel =
                panel_create(Some(&mut FixedPanelDelegate::new(Rc::clone(&phone_size_cell))))
                    .expect("gagal membuat phone bezel panel");
            View::from(&phone_bezel_panel).set_id(105);
            let _ = phone_bezel_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                horizontal: 0,
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            }));
            View::from(&phone_bezel_panel).set_visible(0);

            let phone_mid_panel = panel_create(Some(&mut SimplePanelDelegate::new()))
                .expect("gagal membuat phone mid panel");
            View::from(&phone_mid_panel).set_id(108);
            let _ = phone_mid_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                horizontal: 1,
                inside_border_insets: Insets { top: 0, left: 2, bottom: 0, right: 2 },
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            }));

            let phone_inner_panel = panel_create(Some(&mut SimplePanelDelegate::new()))
                .expect("gagal membuat phone inner panel");
            View::from(&phone_inner_panel).set_id(109);
            let _ = phone_inner_panel.set_to_box_layout(Some(&BoxLayoutSettings {
                horizontal: 0,
                inside_border_insets: Insets { top: 0, left: 8, bottom: 0, right: 8 },
                between_child_spacing: 6,
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            }));

            let mut create_bezel_bv = |part: &str, height: c_int| {
                let url = format!("browserin://shell/?pane=bezel&part={part}");
                let bv = browser_view_create(
                    Some(&mut ShellClient::new()),
                    Some(&CefString::from(url.as_str())),
                    Some(&bsettings),
                    None,
                    Some(&mut shell_ctx),
                    Some(&mut FixedBrowserViewDelegate::new(
                        Rc::new(RefCell::new(360)),
                        Rc::new(RefCell::new(height)),
                        false,
                        true,
                        false,
                    )),
                )
                .expect("gagal membuat bezel view");
                View::from(&bv).set_visible(0);
                bv
            };

            let mon_top_bv = create_bezel_bv("mon_top", 14);
            let mon_bot_bv = create_bezel_bv("mon_bot", 24);
            let phone_top_bv = create_bezel_bv("phone_top", 28);
            let phone_bot_bv = create_bezel_bv("phone_bot", 24);

            let stage_bar_size = Rc::new(RefCell::new((800, 34, false, true)));
            let stage_bar_bv = browser_view_create(
                Some(&mut ShellClient::new()),
                Some(&CefString::from("browserin://shell/?pane=stage_bar")),
                Some(&bsettings),
                None,
                Some(&mut shell_ctx),
                Some(&mut StageChildBrowserViewDelegate::new(Rc::clone(&stage_bar_size))),
            )
            .expect("gagal membuat stage bar view");
            View::from(&stage_bar_bv).set_visible(0);

            let vk_h = Rc::new(RefCell::new(150));
            let vk_bv = browser_view_create(
                Some(&mut ShellClient::new()),
                Some(&CefString::from("browserin://shell/?pane=vk")),
                Some(&bsettings),
                None,
                Some(&mut shell_ctx),
                Some(&mut FixedBrowserViewDelegate::new(
                    Rc::new(RefCell::new(360)),
                    Rc::clone(&vk_h),
                    false,
                    true,
                    false,
                )),
            )
            .expect("gagal membuat virtual keyboard view");
            View::from(&vk_bv).set_visible(0);

            monitor_mid_panel.add_child_view(Some(&mut View::from(&monitor_inner_panel)));
            if let Some(mml) = monitor_mid_panel.get_layout().and_then(|x| x.as_box_layout()) {
                mml.set_flex_for_view(Some(&mut View::from(&monitor_inner_panel)), 1);
            }
            monitor_bezel_panel.add_child_view(Some(&mut View::from(&monitor_mid_panel)));
            if let Some(ml) = monitor_bezel_panel.get_layout().and_then(|x| x.as_box_layout()) {
                ml.set_flex_for_view(Some(&mut View::from(&monitor_mid_panel)), 1);
            }

            phone_mid_panel.add_child_view(Some(&mut View::from(&phone_inner_panel)));
            if let Some(pml) = phone_mid_panel.get_layout().and_then(|x| x.as_box_layout()) {
                pml.set_flex_for_view(Some(&mut View::from(&phone_inner_panel)), 1);
            }
            phone_bezel_panel.add_child_view(Some(&mut View::from(&phone_mid_panel)));
            if let Some(pl) = phone_bezel_panel.get_layout().and_then(|x| x.as_box_layout()) {
                pl.set_flex_for_view(Some(&mut View::from(&phone_mid_panel)), 1);
            }

            stage_main_panel.add_child_view(Some(&mut View::from(&monitor_bezel_panel)));
            stage_main_panel.add_child_view(Some(&mut View::from(&phone_bezel_panel)));
            if let Some(ml) = stage_main_panel.get_layout().and_then(|x| x.as_box_layout()) {
                ml.set_flex_for_view(Some(&mut View::from(&monitor_bezel_panel)), 1);
            }

            stage_row_panel.add_child_view(Some(&mut View::from(&stage_main_panel)));
            if let Some(rl) = stage_row_panel.get_layout().and_then(|x| x.as_box_layout()) {
                rl.set_flex_for_view(Some(&mut View::from(&stage_main_panel)), 1);
            }

            stage_panel.add_child_view(Some(&mut View::from(&stage_row_panel)));
            if let Some(sl) = stage_panel.get_layout().and_then(|x| x.as_box_layout()) {
                sl.set_flex_for_view(Some(&mut View::from(&stage_row_panel)), 1);
            }

            let mut stage_v = View::from(&stage_panel);
            body_panel.add_child_view(Some(&mut stage_v));
            body_layout.set_flex_for_view(Some(&mut stage_v), 1);

            let mut top_v = View::from(&top_bv);
            let mut body_v = View::from(&body_panel);
            root_panel.add_child_view(Some(&mut top_v));
            root_panel.add_child_view(Some(&mut body_v));
            root_layout.set_flex_for_view(Some(&mut body_v), 1);

            let mut root_v = View::from(&root_panel);
            window.add_child_view(Some(&mut root_v));

            // Keyboard accelerators global
            window.set_accelerator(CMD_NEW_TAB, 0x54, 0, 1, 0, 1);
            window.set_accelerator(CMD_NEW_EPHEMERAL, 0x4E, 1, 1, 0, 1);
            window.set_accelerator(CMD_CLOSE_TAB, 0x57, 0, 1, 0, 1);
            window.set_accelerator(CMD_REOPEN_TAB, 0x54, 1, 1, 0, 1);
            window.set_accelerator(CMD_TOGGLE_BOOKMARKS, 0x42, 1, 1, 0, 1);
            window.set_accelerator(CMD_TOGGLE_HISTORY, 0x48, 0, 1, 0, 1);
            window.set_accelerator(CMD_TOGGLE_DOWNLOADS, 0x4A, 0, 1, 0, 1);
            window.set_accelerator(CMD_BOOKMARK_PAGE, 0x44, 0, 1, 0, 1);
            window.set_accelerator(CMD_RELOAD, 0x52, 0, 1, 0, 1);
            window.set_accelerator(CMD_RELOAD, 0x74, 0, 0, 0, 1);
            window.set_accelerator(CMD_FULLSCREEN, 0x7A, 0, 0, 0, 1);
            window.set_accelerator(CMD_LOCK_NOW, 0x4C, 1, 1, 0, 1);
            window.set_accelerator(CMD_ZOOM_IN, 0xBB, 0, 1, 0, 1);
            window.set_accelerator(CMD_ZOOM_OUT, 0xBD, 0, 1, 0, 1);
            window.set_accelerator(CMD_ZOOM_RESET, 0x30, 0, 1, 0, 1);
            window.set_accelerator(CMD_FOCUS_ADDRESS_BAR, 0x4C, 0, 1, 0, 1);
            window.set_accelerator(CMD_FOCUS_ADDRESS_BAR, 0x44, 0, 0, 1, 1);
            window.set_accelerator(CMD_NEXT_TAB, 0x09, 0, 1, 0, 1);
            window.set_accelerator(CMD_PREV_TAB, 0x09, 1, 1, 0, 1);
            window.set_accelerator(CMD_NAV_BACK, 0x25, 0, 0, 1, 1);
            window.set_accelerator(CMD_NAV_FORWARD, 0x27, 0, 0, 1, 1);
            window.set_accelerator(CMD_DEVTOOLS, 0x7B, 0, 0, 0, 1);
            window.set_accelerator(CMD_DIAGNOSTICS, 0x59, 1, 1, 0, 1);

            window.show();
            let win_size = window.size();

            let shared = Arc::new(SharedRuntime::new(
                Arc::clone(&state.adblock),
                &state.prefs.adblock,
            ));

            let mut tabs_to_open: Vec<(Option<String>, bool, Option<String>)> = Vec::new();
            let mut restore_active_idx: Option<usize> = None;
            if self.initial_url != "about:blank" {
                tabs_to_open.push((None, false, Some(self.initial_url.clone())));
            } else if let Some(restored) = state.load_restored_session() {
                if !restored.tabs.is_empty() {
                    restore_active_idx = Some(restored.active);
                    for t in restored.tabs {
                        tabs_to_open.push((Some(t.profile_id), false, Some(t.url)));
                    }
                }
            }
            if tabs_to_open.is_empty() {
                tabs_to_open.push((None, false, None));
            }

            state.is_maximized = window.is_maximized() != 0;
            state.set_downloads_notify(Arc::new(|| {
                crate::scheme::post_ui_drain_task();
            }));

            let mut host = ShellHost {
                window: window.clone(),
                state,
                shared,
                cmd_rx,
                _shell_ctx: shell_ctx,
                profile_contexts: HashMap::new(),
                initializing_contexts: HashMap::new(),
                pending_profile_tabs: HashMap::new(),
                tabs_bv: HashMap::new(),
                tabs_mobile_bv: HashMap::new(),
                url_sync_guards: HashMap::new(),
                cdp_registrations: HashMap::new(),
                pending_cdp: HashMap::new(),
                next_cdp_msg_id: 1,
                simulations: HashMap::new(),
                shell_top_bv: top_bv,
                top_height_cell: top_h_cell,
                left_drawer_bv: left_bv,
                right_drawer_bv: right_bv,
                suggest_bv,
                modal_bv,
                pw_bv,
                lock_bv,
                stage_bar_bv,
                stage_bar_size,
                vk_bv,
                vk_h,
                stage_row_panel,
                stage_main_panel,
                monitor_bezel_panel,
                monitor_mid_panel,
                monitor_inner_panel,
                mon_top_bv,
                mon_bot_bv,
                phone_bezel_panel,
                phone_mid_panel,
                phone_inner_panel,
                phone_top_bv,
                phone_bot_bv,
                phone_size_cell,
                right_gutter_w: 0,
                last_applied_mobile_scale: HashMap::new(),
                dom_fullscreen: None,
                f11_fullscreen: false,
                last_stage_mode: 0,
                body_panel,
                body_layout,
                root_panel,
                root_layout,
                stage_panel,
                left_overlay: None,
                right_overlay: None,
                suggest_win: None,
                modal_win: None,
                pw_win: None,
                last_modal_size: None,
                active_menu: None,
                cef_download_cbs: HashMap::new(),
                cef_dl_map: HashMap::new(),
                last_had_active_dl: false,
                window_size: win_size,
                omnibox_bounds: None,
                shell_smoke: self.shell_smoke,
                shell_rendered_tabs: None,
                shell_theme_received: false,
                last_sent_regions: Vec::new(),
            };

            for (prof, eph, url) in tabs_to_open {
                host.open_tab_with_context(prof.as_deref(), eph, url.as_deref(), true);
            }
            if let Some(idx) = restore_active_idx {
                if let Some(id) = host.state.tabs.get(idx).map(|t| t.id) {
                    host.state.select_tab(id);
                    host.sync_active_tab_visibility();
                }
            }
            host.sync_shared_runtime();
            host.sync_layout_panes();
            host.push_snapshot();

            HOST_SLOT.with(|slot| {
                *slot.borrow_mut() = Some(host);
            });
            let mut tick = HostTickTask::new();
            let _ = post_delayed_task(ThreadId::UI, Some(&mut tick), 1000);
            drain_all_ui_work();
        }

        fn is_frameless(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn with_standard_window_buttons(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn on_accelerator(&self, _window: Option<&mut Window>, command_id: c_int) -> c_int {
            push_ui_event(UiEvent::Accelerator(command_id));
            1
        }

        fn can_resize(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn can_maximize(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn can_minimize(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn can_close(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn on_window_bounds_changed(&self, _window: Option<&mut Window>, _new_bounds: Option<&Rect>) {
            push_ui_event(UiEvent::WindowMoved);
        }

        fn on_window_closing(&self, window: Option<&mut Window>) {
            APP_CLOSING.store(true, Ordering::Relaxed);
            if let Some(w) = window {
                platform::sync_modal_owner_lock(cef_handle_to_isize(w.window_handle()), 0, false);
            }
            HOST_SLOT.with(|slot| {
                if let Some(host) = slot.borrow().as_ref() {
                    if let Some(sw) = host.suggest_win.as_ref() {
                        sw.close();
                    }
                    if let Some(mw) = host.modal_win.as_ref() {
                        mw.close();
                    }
                    if let Some(pw) = host.pw_win.as_ref() {
                        pw.close();
                    }
                }
            });
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            HOST_SLOT.with(|slot| {
                if let Some(host) = slot.borrow_mut().take() {
                    host.state.save_session_if_enabled();
                    host.state
                        .torrents
                        .shutdown_graceful(std::time::Duration::from_millis(800));
                }
            });
            clear_ui_command_dispatcher();
            quit_message_loop();
        }

        fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect {
            let (width, height) = default_window_size();
            Rect {
                x: 80,
                y: 80,
                width,
                height,
            }
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}

wrap_menu_model_delegate! {
    struct RolePickerMenuDelegate {
        items: PickerItemsMap,
    }

    impl MenuModelDelegate {
        fn execute_command(
            &self,
            _menu_model: Option<&mut MenuModel>,
            command_id: c_int,
            _event_flags: EventFlags,
        ) {
            if let Some(act) = self.items.borrow().get(&command_id).cloned() {
                push_ui_event(UiEvent::NativeMenuTriggered(act));
            }
        }
    }
}

wrap_window_delegate! {
    struct PopupWindowDelegate {
        popup_bv: Option<BrowserView>,
    }

    impl ViewDelegate {}

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            if let (Some(win), Some(bv)) = (window, self.popup_bv.as_ref()) {
                win.set_title(Some(&CefString::from(APP_TITLE)));
                let mut view = View::from(bv);
                win.add_child_view(Some(&mut view));
                win.show();
            }
        }

        fn can_resize(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn can_maximize(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn can_minimize(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn can_close(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect {
            Rect {
                x: 160,
                y: 120,
                width: 820,
                height: 680,
            }
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}

wrap_client! {
    struct ShellClient {}

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(ShellDisplayHandler::new())
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(ShellLifeSpanHandler::new())
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(ShellLoadHandler::new())
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(ShellRequestHandler::new())
        }
    }
}

wrap_display_handler! {
    struct ShellDisplayHandler {}

    impl DisplayHandler {
        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            if let Some(t) = title.map(|s| s.to_string()) {
                if let Some(rest) = t.strip_prefix("SHELL_RENDERED:") {
                    if let Ok(count) = rest.parse::<usize>() {
                        push_ui_event(UiEvent::ShellRendered(count));
                    }
                }
            }
        }

        fn on_console_message(
            &self,
            _browser: Option<&mut Browser>,
            level: LogSeverity,
            message: Option<&CefString>,
            _source: Option<&CefString>,
            line: c_int,
        ) -> c_int {
            if level == LogSeverity::ERROR || level == LogSeverity::FATAL {
                eprintln!(
                    "[shell-console:{}] {}",
                    line,
                    message.map(|m| m.to_string()).unwrap_or_default()
                );
            }
            0
        }
    }
}

wrap_load_handler! {
    struct ShellLoadHandler {}

    impl LoadHandler {
        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _http_status_code: c_int,
        ) {
            if let Some(frame) = frame.filter(|f| f.is_main() != 0) {
                push_ui_event(UiEvent::ShellPaneLoaded(frame.clone()));
            }
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            if error_code != Errorcode::ABORTED {
                eprintln!(
                    "[shell-load-err] code={:?} text={} url={}",
                    error_code.get_raw(),
                    error_text.map(|s| s.to_string()).unwrap_or_default(),
                    failed_url.map(|s| s.to_string()).unwrap_or_default()
                );
            }
        }
    }
}

wrap_life_span_handler! {
    struct ShellLifeSpanHandler {}

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: c_int,
            _target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut c_int>,
        ) -> c_int {
            1
        }
    }
}

wrap_request_handler! {
    struct ShellRequestHandler {}

    impl RequestHandler {
        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: c_int,
            _is_redirect: c_int,
        ) -> c_int {
            if let Some(req) = request {
                let u = CefString::from(&req.url()).to_string();
                if !u.starts_with("browserin://shell/") {
                    return 1;
                }
            }
            0
        }
    }
}

wrap_dev_tools_message_observer! {
    struct TabDevToolsObserver {
        tab_id: u64,
        is_mobile: bool,
    }

    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(
            &self,
            _browser: Option<&mut Browser>,
            message_id: c_int,
            success: c_int,
            result: Option<&[u8]>,
        ) {
            let json = result
                .and_then(|b| std::str::from_utf8(b).ok())
                .unwrap_or("")
                .to_owned();
            push_ui_event(UiEvent::CdpMethodResult {
                message_id,
                success: success != 0,
                json,
            });
        }

        fn on_dev_tools_event(
            &self,
            _browser: Option<&mut Browser>,
            method: Option<&CefString>,
            params: Option<&[u8]>,
        ) {
            let m = method.map(|s| s.to_string()).unwrap_or_default();
            if m == "Runtime.bindingCalled" {
                if let Some(raw) = params.and_then(|b| std::str::from_utf8(b).ok()) {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) {
                        if v["name"].as_str() == Some("__rtDualSync") {
                            if let Some(payload) = v["payload"].as_str() {
                                push_ui_event(UiEvent::DualSyncMessage {
                                    tab_id: self.tab_id,
                                    from_mobile: self.is_mobile,
                                    payload_json: payload.to_owned(),
                                });
                            }
                        } else if v["name"].as_str() == Some("__rtPwCap") && !self.is_mobile {
                            if let Some(payload) = v["payload"].as_str() {
                                if let Ok(val) = serde_json::from_str::<serde_json::Value>(payload) {
                                    if val["kind"].as_str() == Some("roletab_login_capture") {
                                        if let (Some(origin), Some(username), Some(password)) = (
                                            val["origin"]
                                                .as_str()
                                                .and_then(roletab_core::passwords::normalize_password_origin),
                                            val["username"].as_str().map(|s| s.trim().to_owned()),
                                            val["password"].as_str().map(str::to_owned),
                                        ) {
                                            if (1..=256).contains(&username.len())
                                                && (1..=4096).contains(&password.len())
                                            {
                                                push_ui_event(UiEvent::PasswordCaptured {
                                                    tab_id: self.tab_id,
                                                    origin,
                                                    username,
                                                    password,
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

wrap_client! {
    struct SiteClient {
        tab_id: u64,
        is_mobile: bool,
        shared: Arc<SharedRuntime>,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(SiteDisplayHandler::new(self.tab_id, self.is_mobile))
        }

        fn focus_handler(&self) -> Option<FocusHandler> {
            Some(SiteFocusHandler::new(Arc::clone(&self.shared)))
        }

        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(SiteKeyboardHandler::new(Arc::clone(&self.shared)))
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(SiteLifeSpanHandler::new(self.tab_id, Arc::clone(&self.shared)))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(SiteLoadHandler::new(self.tab_id, self.is_mobile))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(SiteRequestHandler::new(self.tab_id, Arc::clone(&self.shared)))
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(SiteDownloadHandler::new(self.tab_id, Arc::clone(&self.shared)))
        }

        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(SiteContextMenuHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
            ))
        }
    }
}

wrap_focus_handler! {
    struct SiteFocusHandler {
        shared: Arc<SharedRuntime>,
    }

    impl FocusHandler {
        fn on_set_focus(&self, _browser: Option<&mut Browser>, source: FocusSource) -> c_int {
            if source == FocusSource::NAVIGATION
                && self.shared.omnibox_editing.load(Ordering::Relaxed)
            {
                return 1;
            }
            0
        }

        fn on_got_focus(&self, _browser: Option<&mut Browser>) {
            self.shared.omnibox_editing.store(false, Ordering::Relaxed);
        }
    }
}

wrap_display_handler! {
    struct SiteDisplayHandler {
        tab_id: u64,
        is_mobile: bool,
    }

    impl DisplayHandler {
        fn on_address_change(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            if frame.is_some_and(|f| f.is_main() != 0) {
                if let Some(u) = url {
                    let s = u.to_string();
                    if self.is_mobile {
                        push_ui_event(UiEvent::MobilePaneUrl {
                            tab_id: self.tab_id,
                            url: s,
                        });
                    } else {
                        push_ui_event(UiEvent::TabUrl {
                            tab_id: self.tab_id,
                            url: s,
                        });
                    }
                }
            }
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            if !self.is_mobile {
                if let Some(t) = title {
                    push_ui_event(UiEvent::TabTitle {
                        tab_id: self.tab_id,
                        title: t.to_string(),
                    });
                }
            }
        }

        fn on_favicon_urlchange(
            &self,
            _browser: Option<&mut Browser>,
            icon_urls: Option<&mut CefStringList>,
        ) {
            if !self.is_mobile {
                if let Some(first) = read_cef_string_list(icon_urls).into_iter().next() {
                    push_ui_event(UiEvent::TabFavicon {
                        tab_id: self.tab_id,
                        favicon: first,
                    });
                }
            }
        }

        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: c_int) {
            push_ui_event(UiEvent::TabFullscreenChanged {
                tab_id: self.tab_id,
                is_mobile: self.is_mobile,
                fullscreen: fullscreen != 0,
            });
        }
    }
}

fn handle_site_pre_key(shared: &SharedRuntime, event: Option<&KeyEvent>) -> c_int {
    if shared.dom_fullscreen_active.load(Ordering::Relaxed) {
        if let Some(ev) = event {
            if ev.windows_key_code == 0x1B
                && (ev.type_ == KeyEventType::RAWKEYDOWN || ev.type_ == KeyEventType::KEYDOWN)
            {
                push_ui_event(UiEvent::ExitDomFullscreen);
                return 1;
            }
        }
    }
    0
}

wrap_keyboard_handler! {
    struct SiteKeyboardHandler {
        shared: Arc<SharedRuntime>,
    }

    impl KeyboardHandler {
        #[cfg(windows)]
        fn on_pre_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut cef::sys::MSG>,
            _is_keyboard_shortcut: Option<&mut c_int>,
        ) -> c_int {
            handle_site_pre_key(&self.shared, event)
        }

        #[cfg(target_os = "linux")]
        fn on_pre_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut cef::sys::XEvent>,
            _is_keyboard_shortcut: Option<&mut c_int>,
        ) -> c_int {
            handle_site_pre_key(&self.shared, event)
        }

        #[cfg(target_os = "macos")]
        fn on_pre_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: *mut u8,
            _is_keyboard_shortcut: Option<&mut c_int>,
        ) -> c_int {
            handle_site_pre_key(&self.shared, event)
        }
    }
}

wrap_life_span_handler! {
    struct SiteLifeSpanHandler {
        tab_id: u64,
        shared: Arc<SharedRuntime>,
    }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            user_gesture: c_int,
            popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut c_int>,
        ) -> c_int {
            let raw = target_url.map(|u| u.to_string()).unwrap_or_default();
            let lower = raw.to_ascii_lowercase();
            if lower.starts_with("browserin:") {
                return 1;
            }
            if !(lower == "about:blank"
                || lower.starts_with("http://")
                || lower.starts_with("https://"))
            {
                return 1;
            }
            let src_url = self
                .shared
                .tab_urls
                .read()
                .ok()
                .and_then(|m| m.get(&self.tab_id).cloned())
                .unwrap_or_default();
            let prefs = self.shared.adblock_prefs.read().unwrap().clone();
            let has_features = popup_features.is_some_and(|pf| {
                pf.width_set != 0 || pf.height_set != 0 || pf.x_set != 0 || pf.y_set != 0
            });
            let chk = self.shared.adblock.should_block_popup(
                &prefs,
                &self.tab_id.to_string(),
                &raw,
                &src_url,
                user_gesture != 0,
                has_features,
                now_ms(),
            );
            if chk.blocked {
                push_ui_event(UiEvent::PopupBlocked);
                return 1;
            }
            if !has_features
                && !raw.is_empty()
                && lower != "about:blank"
                && (target_disposition == WindowOpenDisposition::NEW_FOREGROUND_TAB
                    || target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB)
            {
                let (profile_id, is_ephemeral) = self
                    .shared
                    .tab_profiles
                    .read()
                    .ok()
                    .and_then(|m| m.get(&self.tab_id).map(|(pid, _, _, eph)| (Some(pid.clone()), *eph)))
                    .unwrap_or((None, false));
                push_ui_event(UiEvent::OpenLinkInProfile {
                    profile_id: if is_ephemeral { None } else { profile_id },
                    is_ephemeral,
                    url: raw,
                });
                return 1;
            }
            0
        }
    }
}

wrap_load_handler! {
    struct SiteLoadHandler {
        tab_id: u64,
        is_mobile: bool,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            _browser: Option<&mut Browser>,
            is_loading: c_int,
            can_go_back: c_int,
            can_go_forward: c_int,
        ) {
            if !self.is_mobile {
                push_ui_event(UiEvent::TabLoadState {
                    tab_id: self.tab_id,
                    is_loading: is_loading != 0,
                    can_back: can_go_back != 0,
                    can_forward: can_go_forward != 0,
                });
            }
        }

        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _http_status_code: c_int,
        ) {
            if let Some(f) = frame {
                if f.is_main() != 0 {
                    let url = CefString::from(&f.url()).to_string();
                    if self.is_mobile {
                        push_ui_event(UiEvent::MobilePaneLoadEnded {
                            tab_id: self.tab_id,
                            url,
                        });
                    } else {
                        push_ui_event(UiEvent::TabLoadEnded {
                            tab_id: self.tab_id,
                            url,
                        });
                    }
                }
            }
        }
    }
}

fn cef_resource_type_str(rt: ResourceType) -> &'static str {
    if rt == ResourceType::MAIN_FRAME {
        "document"
    } else if rt == ResourceType::SUB_FRAME {
        "sub_frame"
    } else if rt == ResourceType::STYLESHEET {
        "stylesheet"
    } else if rt == ResourceType::SCRIPT {
        "script"
    } else if rt == ResourceType::IMAGE {
        "image"
    } else if rt == ResourceType::FONT_RESOURCE {
        "font"
    } else if rt == ResourceType::XHR {
        "xmlhttprequest"
    } else if rt == ResourceType::MEDIA {
        "media"
    } else if rt == ResourceType::PING {
        "ping"
    } else {
        "other"
    }
}

wrap_resource_request_handler! {
    struct SiteResourceRequestHandler {
        tab_id: u64,
        shared: Arc<SharedRuntime>,
    }

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(req) = request else {
                return ReturnValue::CONTINUE;
            };
            let req_url = CefString::from(&req.url()).to_string();
            let rtype = cef_resource_type_str(req.resource_type());
            if rtype == "document" {
                return ReturnValue::CONTINUE;
            }
            let src_url = self
                .shared
                .tab_urls
                .read()
                .ok()
                .and_then(|m| m.get(&self.tab_id).cloned())
                .unwrap_or_default();
            let prefs = self.shared.adblock_prefs.read().unwrap().clone();
            let res = self.shared.adblock.should_block_request(
                &prefs,
                &self.tab_id.to_string(),
                &req_url,
                &src_url,
                rtype,
            );
            if res.blocked {
                push_bg_event(BgEvent::AdblockBlocked);
                return ReturnValue::CANCEL;
            }
            ReturnValue::CONTINUE
        }
    }
}

wrap_request_handler! {
    struct SiteRequestHandler {
        tab_id: u64,
        shared: Arc<SharedRuntime>,
    }

    impl RequestHandler {
        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: c_int,
            _is_redirect: c_int,
        ) -> c_int {
            if let Some(req) = request {
                let u = CefString::from(&req.url()).to_string();
                let lower = u.to_ascii_lowercase();
                if lower.starts_with("browserin:") {
                    return 1;
                }
                if is_magnet_uri(&u) {
                    push_ui_event(UiEvent::MagnetRequested { uri: u });
                    return 1;
                }
                if lower.starts_with("file://") && classify_local_media_url(&u).is_none() {
                    return 1;
                }
            }
            0
        }

        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            is_navigation: c_int,
            is_download: c_int,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut c_int>,
        ) -> Option<ResourceRequestHandler> {
            if is_navigation != 0 || is_download != 0 {
                return None;
            }
            Some(SiteResourceRequestHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
            ))
        }

        fn on_certificate_error(
            &self,
            _browser: Option<&mut Browser>,
            _cert_error: Errorcode,
            _request_url: Option<&CefString>,
            _ssl_info: Option<&mut Sslinfo>,
            _callback: Option<&mut Callback>,
        ) -> c_int {
            push_ui_event(UiEvent::TabCertWarning { tab_id: self.tab_id });
            0
        }

        fn on_render_process_terminated(
            &self,
            _browser: Option<&mut Browser>,
            status: TerminationStatus,
            _error_code: c_int,
            _error_string: Option<&CefString>,
        ) {
            let kind = if status == TerminationStatus::ABNORMAL_TERMINATION
                || status == TerminationStatus::PROCESS_WAS_KILLED
            {
                TabCrashKind::RenderProcessUnresponsive
            } else {
                TabCrashKind::RenderProcessExited
            };
            push_ui_event(UiEvent::TabCrashed {
                tab_id: self.tab_id,
                kind,
            });
        }
    }
}

wrap_download_handler! {
    struct SiteDownloadHandler {
        tab_id: u64,
        shared: Arc<SharedRuntime>,
    }

    impl DownloadHandler {
        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> c_int {
            let (Some(item), Some(cb)) = (download_item, callback) else {
                return 0;
            };
            let url = CefString::from(&item.url()).to_string();
            let raw_name = suggested_name
                .map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| infer_filename_from_url(&url));

            let (pid, pname, pcolor, eph) = self
                .shared
                .tab_profiles
                .read()
                .ok()
                .and_then(|m| m.get(&self.tab_id).cloned())
                .unwrap_or_else(|| ("default".into(), "Default".into(), "#2563EB".into(), false));

            let base_dir = HOST_SLOT
                .with(|slot| slot.borrow().as_ref().map(|h| h.state.download_target_for_active_profile()))
                .unwrap_or_else(|| platform::default_downloads_dir(None));
            let _ = std::fs::create_dir_all(&base_dir);
            let dest = resolve_unique_download_path(&base_dir, &raw_name);
            let file_name = dest
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&raw_name)
                .to_owned();

            let entry = DownloadEntry {
                id: format!("cef-dl-{}", uuid::Uuid::new_v4().simple()),
                tab_id: self.tab_id.to_string(),
                url,
                file_name,
                path: dest.to_string_lossy().into_owned(),
                profile_id: pid,
                profile_name: pname,
                profile_color: pcolor,
                is_ephemeral: eph,
                engine: DownloadEngineKind::WebView,
                segments: 1,
                active_threads: 1,
                received_bytes: 0,
                total_bytes: (item.total_bytes() > 0).then(|| item.total_bytes() as u64),
                speed_bps: 0,
                supports_range: false,
                started_at: now_ms(),
                finished_at: None,
                status: DownloadStatus::InProgress,
                error: None,
            };
            push_ui_event(UiEvent::DownloadRegister {
                cef_id: item.id(),
                entry,
            });
            cb.cont(Some(&CefString::from(dest.to_string_lossy().as_ref())), 0);
            1
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = download_item else {
                return;
            };
            let url = CefString::from(&item.url()).to_string();
            let mime = CefString::from(&item.mime_type()).to_string();
            let full_path = CefString::from(&item.full_path()).to_string();
            let total = (item.total_bytes() > 0).then(|| item.total_bytes() as u64);
            let received = item.received_bytes().max(0) as u64;
            let is_torrent_file = is_torrent_mime_or_path(&url, Some(&mime))
                || full_path.to_ascii_lowercase().ends_with(".torrent");

            push_ui_event(UiEvent::DownloadUpdate {
                cef_id: item.id(),
                received,
                total,
                speed: item.current_speed(),
                is_complete: item.is_complete() != 0,
                is_canceled: item.is_canceled() != 0,
                is_paused: item.is_paused() != 0,
                full_path,
                mime,
                is_torrent_file,
                callback: callback.cloned(),
            });
        }
    }
}

wrap_context_menu_handler! {
    struct SiteContextMenuHandler {
        tab_id: u64,
        shared: Arc<SharedRuntime>,
    }

    impl ContextMenuHandler {
        fn on_before_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
        ) {
            let (Some(p), Some(m)) = (params, model) else {
                return;
            };
            let lang = self.shared.language.read().unwrap().clone();
            let link = CefString::from(&p.link_url()).to_string();
            if !link.is_empty() && is_allowed_site_url(&link) {
                if let Some(sub) = m.add_sub_menu(
                    CTX_MENU_SUBMENU_ID,
                    Some(&CefString::from(lang.text("Buka Tautan di Profil", "Open Link in Profile"))),
                ) {
                    if let Ok(profs) = self.shared.profiles_snapshot.read() {
                        for (idx, (_, name)) in profs.iter().enumerate() {
                            sub.add_item(
                                CTX_MENU_PROFILE_BASE + idx as c_int,
                                Some(&CefString::from(name.as_str())),
                            );
                        }
                    }
                    sub.add_separator();
                    sub.add_item(
                        CTX_MENU_EPHEMERAL_ID,
                        Some(&CefString::from(lang.text("Tab Ephemeral", "Ephemeral Tab"))),
                    );
                }
                m.add_separator();
            } else {
                let page = CefString::from(&p.page_url()).to_string();
                if is_allowed_site_url(&page) && page != "about:blank" {
                    m.add_item(
                        CTX_MENU_BOOKMARK_ID,
                        Some(&CefString::from(lang.text("Simpan Bookmark Halaman", "Bookmark This Page"))),
                    );
                    m.add_separator();
                }
            }
        }

        fn on_context_menu_command(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            command_id: c_int,
            _event_flags: EventFlags,
        ) -> c_int {
            if command_id == CTX_MENU_BOOKMARK_ID {
                if let Some(p) = params {
                    let url = CefString::from(&p.page_url()).to_string();
                    push_ui_event(UiEvent::BookmarkPageFromContext {
                        tab_id: self.tab_id,
                        url,
                    });
                    return 1;
                }
            }
            if command_id == CTX_MENU_EPHEMERAL_ID {
                if let Some(p) = params {
                    let link = CefString::from(&p.link_url()).to_string();
                    push_ui_event(UiEvent::OpenLinkInProfile {
                        profile_id: None,
                        is_ephemeral: true,
                        url: link,
                    });
                    return 1;
                }
            }
            if command_id >= CTX_MENU_PROFILE_BASE {
                let idx = (command_id - CTX_MENU_PROFILE_BASE) as usize;
                let pid = self
                    .shared
                    .profiles_snapshot
                    .read()
                    .ok()
                    .and_then(|list| list.get(idx).map(|(id, _)| id.clone()));
                if let (Some(pid), Some(p)) = (pid, params) {
                    let link = CefString::from(&p.link_url()).to_string();
                    push_ui_event(UiEvent::OpenLinkInProfile {
                        profile_id: Some(pid),
                        is_ephemeral: false,
                        url: link,
                    });
                    return 1;
                }
            }
            0
        }
    }
}

// --- Fase 0 Smoke Test Views ---

wrap_client! {
    struct SmokeClient {
        window: Rc<RefCell<Option<Window>>>,
    }

    impl Client {
        fn load_handler(&self) -> Option<LoadHandler> {
            Some(SmokeLoadHandler::new(self.window.clone()))
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(SmokeLifeSpanHandler::new())
        }
    }
}

wrap_life_span_handler! {
    struct SmokeLifeSpanHandler {}

    impl LifeSpanHandler {
        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            // The native window can disappear before CEF finishes closing its browser.
            quit_message_loop();
        }
    }
}

wrap_load_handler! {
    struct SmokeLoadHandler {
        window: Rc<RefCell<Option<Window>>>,
    }

    impl LoadHandler {
        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _http_status_code: c_int,
        ) {
            if frame.is_some_and(|f| f.is_main() != 0) {
                println!("SMOKE_LOAD_END");
                let window = self.window.borrow().clone();
                if let Some(win) = window {
                    win.close();
                }
            }
        }
    }
}

wrap_window_delegate! {
    struct SmokeWindowDelegate {
        window: Rc<RefCell<Option<Window>>>,
        browser_view: Option<BrowserView>,
    }

    impl ViewDelegate {}

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            if let (Some(win), Some(bv)) = (window, self.browser_view.as_ref()) {
                *self.window.borrow_mut() = Some(win.clone());
                win.set_title(Some(&CefString::from(APP_TITLE)));
                let mut view = View::from(bv);
                win.add_child_view(Some(&mut view));
                win.show();
            }
        }

        fn can_resize(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn can_maximize(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn can_minimize(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn can_close(&self, _window: Option<&mut Window>) -> c_int {
            self.browser_view
                .as_ref()
                .and_then(|view| view.browser())
                .and_then(|browser| browser.host())
                .map_or(1, |host| host.try_close_browser())
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            *self.window.borrow_mut() = None;
        }

        fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect {
            let (width, height) = default_window_size();
            Rect {
                x: 80,
                y: 80,
                width,
                height,
            }
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}

// --- Fase 1 Automated Isolation Probe ---

struct ProbeHost {
    window: Window,
    layout: BoxLayout,
    write_phase: bool,
    completed: HashSet<String>,
    popup_triggered: bool,
    closing_scheduled: bool,
    persist_contexts: Vec<RequestContext>,
    _views: Vec<BrowserView>,
}

wrap_request_context_handler! {
    struct ProbeContextHandler {
        role: String,
        url: String,
        is_primary_a: bool,
    }

    impl RequestContextHandler {
        fn on_request_context_initialized(&self, request_context: Option<&mut RequestContext>) {
            let Some(ctx) = request_context else {
                return;
            };
            attach_probe_view(&self.role, &self.url, self.is_primary_a, ctx.clone());
        }
    }
}

fn attach_probe_view(role: &str, url: &str, is_primary_a: bool, mut ctx: RequestContext) {
    let created = browser_view_create(
        Some(&mut ProbeClient::new(is_primary_a)),
        Some(&CefString::from(url)),
        Some(&BrowserSettings::default()),
        None,
        Some(&mut ctx),
        Some(&mut SiteBrowserViewDelegate::new()),
    );
    eprintln!("[probe] attach view role={role} ok={}", created.is_some());
    PROBE_SLOT.with(|slot| {
        let mut guard = slot.borrow_mut();
        let Some(host) = guard.as_mut() else {
            return;
        };
        if let Some(bv) = created {
            let mut v = View::from(&bv);
            host.window.add_child_view(Some(&mut v));
            host.layout.set_flex_for_view(Some(&mut v), 1);
            host._views.push(bv);
            host.window.layout();
        }
    });
}

fn start_probe_context(
    data_root: &Path,
    profile_id: &str,
    role: &str,
    url: &str,
    is_primary_a: bool,
) -> RequestContext {
    let cache_dir = cef_profile_dir_under(data_root, profile_id).expect("ID profil probe tidak valid");
    std::fs::create_dir_all(&cache_dir).expect("gagal membuat direktori probe");
    let settings = RequestContextSettings {
        cache_path: CefString::from(cache_dir.to_string_lossy().as_ref()),
        persist_session_cookies: 1,
        ..Default::default()
    };
    let mut handler =
        ProbeContextHandler::new(role.to_owned(), url.to_owned(), is_primary_a);
    request_context_create_context(Some(&settings), Some(&mut handler))
        .expect("gagal membuat RequestContext probe CEF")
}

wrap_task! {
    struct CloseProbeWindowTask {}

    impl Task {
        fn execute(&self) {
            PROBE_SLOT.with(|slot| {
                if let Some(host) = slot.borrow().as_ref() {
                    host.window.close();
                }
            });
        }
    }
}

fn start_probe_window(write_phase: bool, probe_dir: PathBuf, base_url: String) {
    let mut win_delegate = ProbeWindowDelegate::new(write_phase, probe_dir, base_url);
    let _ = window_create_top_level(Some(&mut win_delegate));
}

wrap_window_delegate! {
    struct ProbeWindowDelegate {
        write_phase: bool,
        probe_dir: PathBuf,
        base_url: String,
    }

    impl ViewDelegate {}

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let Some(win) = window else {
                return;
            };
            win.set_title(Some(&CefString::from("Browserin Isolation Probe")));
            let box_cfg = BoxLayoutSettings {
                horizontal: 1,
                cross_axis_alignment: AxisAlignment::STRETCH,
                ..Default::default()
            };
            let layout = win
                .set_to_box_layout(Some(&box_cfg))
                .expect("gagal set box layout probe");

            let mut state = ShellState::load(self.probe_dir.clone())
                .expect("gagal load ShellState probe");
            if self.write_phase && state.profiles.len() < 2 {
                state
                    .save_profile_from_modal(None, "Role B", "#2563EB", "")
                    .expect("gagal membuat Role B probe");
            }
            let prof_a_id = state.profiles[0].id.clone();
            let prof_b_id = state
                .profiles
                .get(1)
                .map(|p| p.id.clone())
                .expect("Role B harus ada");

            PROBE_SLOT.with(|slot| {
                *slot.borrow_mut() = Some(ProbeHost {
                    window: win.clone(),
                    layout: layout.clone(),
                    write_phase: self.write_phase,
                    completed: HashSet::new(),
                    popup_triggered: false,
                    closing_scheduled: false,
                    persist_contexts: Vec::new(),
                    _views: Vec::new(),
                });
            });

            let base = self.base_url.trim_end_matches('/');
            let (ctx_a, ctx_b) = if self.write_phase {
                let ctx_a = start_probe_context(
                    &state.data_root,
                    &prof_a_id,
                    "profile_a",
                    &format!("{base}/set?role=profile_a&val=val_a"),
                    true,
                );
                let ctx_b = start_probe_context(
                    &state.data_root,
                    &prof_b_id,
                    "profile_b",
                    &format!("{base}/set?role=profile_b&val=val_b"),
                    false,
                );
                let ctx_e1 = make_ephemeral_request_context();
                let ctx_e2 = make_ephemeral_request_context();
                attach_probe_view(
                    "eph_1",
                    &format!("{base}/set?role=eph_1&val=val_e1"),
                    false,
                    ctx_e1,
                );
                attach_probe_view(
                    "eph_2",
                    &format!("{base}/set?role=eph_2&val=val_e2"),
                    false,
                    ctx_e2,
                );
                (ctx_a, ctx_b)
            } else {
                let ctx_a = start_probe_context(
                    &state.data_root,
                    &prof_a_id,
                    "profile_a",
                    &format!("{base}/check?stage=verify&role=profile_a"),
                    false,
                );
                let ctx_b = start_probe_context(
                    &state.data_root,
                    &prof_b_id,
                    "profile_b",
                    &format!("{base}/check?stage=verify&role=profile_b"),
                    false,
                );
                let ctx_eph_new = make_ephemeral_request_context();
                attach_probe_view(
                    "eph_new",
                    &format!("{base}/check?stage=verify&role=eph_new"),
                    false,
                    ctx_eph_new,
                );
                (ctx_a, ctx_b)
            };

            PROBE_SLOT.with(|slot| {
                if let Some(host) = slot.borrow_mut().as_mut() {
                    host.persist_contexts.push(ctx_a);
                    host.persist_contexts.push(ctx_b);
                }
            });

            win.show();
        }

        fn can_resize(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn can_maximize(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn can_minimize(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn can_close(&self, _window: Option<&mut Window>) -> c_int {
            1
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            PROBE_SLOT.with(|slot| {
                *slot.borrow_mut() = None;
            });
            quit_message_loop();
        }

        fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect {
            Rect {
                x: 60,
                y: 60,
                width: 960,
                height: 540,
            }
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}

wrap_client! {
    struct ProbeClient {
        click_sso_on_done: bool,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(ProbeDisplayHandler::new(self.click_sso_on_done))
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(ProbeLifeSpanHandler::new())
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(ProbeLoadHandler::new())
        }
    }
}

wrap_life_span_handler! {
    struct ProbeLifeSpanHandler {}

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut c_int>,
        ) -> c_int {
            if let Some(url) = target_url {
                let lower = url.to_string().to_ascii_lowercase();
                if lower.starts_with("http://") || lower.starts_with("https://") {
                    return 0;
                }
            }
            1
        }
    }
}

wrap_load_handler! {
    struct ProbeLoadHandler {}

    impl LoadHandler {
        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            eprintln!(
                "[probe-load-err] code={:?} text={} url={}",
                error_code.get_raw(),
                error_text.map(|s| s.to_string()).unwrap_or_default(),
                failed_url.map(|s| s.to_string()).unwrap_or_default()
            );
        }
    }
}

wrap_task! {
    struct ClickSsoTask {
        browser: Browser,
        attempt: u8,
    }

    impl Task {
        fn execute(&self) {
            let mut should_click = false;
            PROBE_SLOT.with(|slot| {
                if let Some(host) = slot.borrow().as_ref() {
                    if !host.completed.contains("popup_oauth_popup") && !host.closing_scheduled {
                        should_click = true;
                    }
                }
            });
            if !should_click {
                return;
            }
            if let Some(host) = self.browser.host() {
                let pt = MouseEvent {
                    x: 40,
                    y: 40,
                    modifiers: 0,
                };
                host.set_focus(1);
                host.send_mouse_move_event(Some(&pt), 0);
                host.send_mouse_click_event(Some(&pt), MouseButtonType::LEFT, 0, 1);
                host.send_mouse_click_event(Some(&pt), MouseButtonType::LEFT, 1, 1);
            }
            if self.attempt < 4 {
                let mut next = ClickSsoTask::new(self.browser.clone(), self.attempt + 1);
                let _ = post_delayed_task(ThreadId::UI, Some(&mut next), 250);
            }
        }
    }
}

wrap_display_handler! {
    struct ProbeDisplayHandler {
        click_sso_on_done: bool,
    }

    impl DisplayHandler {
        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            let Some(title_str) = title.map(|t| t.to_string()) else {
                return;
            };
            let Some(marker) = extract_done_marker(&title_str) else {
                return;
            };

            let mut should_click_sso = false;
            let mut flush_targets: Option<Vec<RequestContext>> = None;

            PROBE_SLOT.with(|slot| {
                let mut guard = slot.borrow_mut();
                let Some(host) = guard.as_mut() else {
                    return;
                };
                eprintln!("[probe] done marker received: {marker}");
                host.completed.insert(marker.clone());

                if host.write_phase
                    && self.click_sso_on_done
                    && marker == "write_profile_a"
                    && !host.popup_triggered
                {
                    host.popup_triggered = true;
                    should_click_sso = true;
                }

                let expected = if host.write_phase {
                    expected_write_markers()
                } else {
                    expected_verify_markers()
                };
                if !host.closing_scheduled
                    && expected.iter().all(|req| host.completed.contains(*req))
                {
                    host.closing_scheduled = true;
                    flush_targets = Some(host.persist_contexts.clone());
                }
            });

            if should_click_sso {
                if let Some(b) = browser {
                    if let Some(host) = b.host() {
                        host.set_focus(1);
                    }
                    let mut task = ClickSsoTask::new(b.clone(), 1);
                    let _ = post_delayed_task(ThreadId::UI, Some(&mut task), 150);
                }
            }

            if let Some(contexts) = flush_targets {
                for ctx in contexts {
                    if let Some(cm) = ctx.cookie_manager(None) {
                        cm.flush_store(None);
                    }
                }
                let mut close_task = CloseProbeWindowTask::new();
                let _ = post_delayed_task(ThreadId::UI, Some(&mut close_task), 300);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DrawerSide {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OverlaySyncPlan {
    set_bounds: bool,
    set_visible: Option<bool>,
}

/// Menghitung persegi overlay sidebar kiri/kanan pada jendela utama.
fn compute_drawer_overlay_rect(side: DrawerSide, win_w: c_int, body_h: c_int, top_h: c_int) -> Rect {
    let drawer_w = 390.min((win_w - 80).max(260));
    let x = match side {
        DrawerSide::Left => 0,
        DrawerSide::Right => (win_w - drawer_w).max(0),
    };
    Rect {
        x,
        y: top_h,
        width: drawer_w,
        height: body_h,
    }
}

/// Menentukan apakah pembaruan bounds atau visibilitas overlay perlu dikirim ke CEF agar overlay yang sudah tampil tidak mencuri fokus.
fn plan_overlay_sync(
    cur_visible: bool,
    cur_bounds: &Rect,
    want_visible: bool,
    target_bounds: &Rect,
) -> OverlaySyncPlan {
    let bounds_changed = (
        cur_bounds.x,
        cur_bounds.y,
        cur_bounds.width,
        cur_bounds.height,
    ) != (
        target_bounds.x,
        target_bounds.y,
        target_bounds.width,
        target_bounds.height,
    );
    OverlaySyncPlan {
        set_bounds: want_visible && (!cur_visible || bounds_changed),
        set_visible: match (cur_visible, want_visible) {
            (false, true) => Some(true),
            (true, false) => Some(false),
            _ => None,
        },
    }
}

/// Menentukan apakah fokus topbar perlu dipulihkan saat overlay berubah selama omnibox sedang diedit.
fn should_reclaim_omnibox_focus(
    omnibox_editing: bool,
    locked: bool,
    modal_open: bool,
    overlay_activated: bool,
) -> bool {
    omnibox_editing && !locked && !modal_open && overlay_activated
}

/// Menyelaraskan satu overlay sidebar hanya saat visibilitas atau ukurannya benar-benar berubah.
fn sync_drawer_overlay(
    window: &Window,
    view: &BrowserView,
    overlay: &mut Option<OverlayController>,
    want_visible: bool,
    target_bounds: Rect,
) -> bool {
    if want_visible && overlay.is_none() {
        *overlay = window.add_overlay_view(Some(&mut View::from(view)), DockingMode::CUSTOM, 1);
    }
    let Some(ov) = overlay.as_ref() else {
        return false;
    };
    let plan = plan_overlay_sync(
        ov.is_visible() != 0,
        &ov.bounds(),
        want_visible,
        &target_bounds,
    );
    if plan.set_bounds {
        ov.set_bounds(Some(&target_bounds));
    }
    if let Some(vis) = plan.set_visible {
        ov.set_visible(if vis { 1 } else { 0 });
        return vis;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_request_events_do_not_reserve_an_inline_release_manifest() {
        assert!(std::mem::size_of::<BgEvent>() < std::mem::size_of::<UpdateCheckResult>());
    }

    #[test]
    fn overlay_sync_skips_redundant_show_and_bounds_when_already_open() {
        let bounds = compute_drawer_overlay_rect(DrawerSide::Right, 1280, 660, 78);
        let plan = plan_overlay_sync(true, &bounds, true, &bounds);
        assert!(!plan.set_bounds);
        assert_eq!(plan.set_visible, None);
    }

    #[test]
    fn overlay_sync_shows_once_and_updates_only_on_bounds_or_visibility_change() {
        let b1 = compute_drawer_overlay_rect(DrawerSide::Left, 1280, 660, 78);
        let b2 = compute_drawer_overlay_rect(DrawerSide::Left, 1440, 720, 78);
        let open_plan = plan_overlay_sync(false, &Rect::default(), true, &b1);
        assert!(open_plan.set_bounds);
        assert_eq!(open_plan.set_visible, Some(true));

        let resize_plan = plan_overlay_sync(true, &b1, true, &b2);
        assert!(resize_plan.set_bounds);
        assert_eq!(resize_plan.set_visible, None);

        let close_plan = plan_overlay_sync(true, &b2, false, &b2);
        assert!(!close_plan.set_bounds);
        assert_eq!(close_plan.set_visible, Some(false));
    }

    #[test]
    fn drawer_overlay_rect_positions_left_and_right_within_window() {
        let left = compute_drawer_overlay_rect(DrawerSide::Left, 1280, 660, 78);
        assert_eq!((left.x, left.y, left.width, left.height), (0, 78, 390, 660));

        let right = compute_drawer_overlay_rect(DrawerSide::Right, 1280, 660, 78);
        assert_eq!((right.x, right.y, right.width, right.height), (890, 78, 390, 660));

        let narrow = compute_drawer_overlay_rect(DrawerSide::Right, 380, 500, 78);
        assert_eq!(narrow.width, 300);
        assert_eq!(narrow.x, 80);
    }

    #[test]
    fn should_restore_omnibox_focus_only_when_editing_and_unlocked() {
        assert!(should_reclaim_omnibox_focus(true, false, false, true));
        assert!(!should_reclaim_omnibox_focus(true, false, false, false));
        assert!(!should_reclaim_omnibox_focus(false, false, false, true));
        assert!(!should_reclaim_omnibox_focus(true, true, false, true));
        assert!(!should_reclaim_omnibox_focus(true, false, true, true));
    }

    #[test]
    fn modal_view_serializes_confirm_and_bookmark_fields_in_camel_case() {
        let confirm = ModalView::Confirm {
            title: "Hapus Profil".to_owned(),
            message: "Yakin?".to_owned(),
            confirm_label: "Hapus".to_owned(),
            is_warning: true,
            pending: crate::state::PendingConfirmAction::DeleteProfile {
                id: "p1".to_owned(),
            },
        };
        let cv = serde_json::to_value(&confirm).unwrap();
        assert_eq!(cv["kind"], "confirm");
        assert_eq!(cv["confirmLabel"], "Hapus");
        assert_eq!(cv["isWarning"], true);

        let bm = ModalView::BookmarkForm {
            id: None,
            title: "Docs".to_owned(),
            url: "https://example.test".to_owned(),
            folder: "Umum".to_owned(),
            target_profile_id: Some("p1".to_owned()),
            profile_only: true,
            error: None,
        };
        let bv = serde_json::to_value(&bm).unwrap();
        assert_eq!(bv["kind"], "bookmark_form");
        assert_eq!(bv["targetProfileId"], "p1");
        assert_eq!(bv["profileOnly"], true);
    }
}
