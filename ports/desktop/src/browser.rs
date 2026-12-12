use std::cell::Cell;
use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use roletab_core::adblock::{
    add_whitelist, extract_http_host, is_local_bypass_host, is_whitelisted, remove_whitelist,
    AdblockPreferences,
};
use roletab_core::bookmarks::BookmarkManager;
use roletab_core::history::HistoryManager;
use roletab_core::mobile_sim::{
    profile_for_preset, DevicePresetId, IPHONE_USER_AGENT, MOBILE_DEVICE_CATALOG,
};
use roletab_core::navigation_timing::{NavigationTiming, TIMING_SCRIPT};
use roletab_core::omnibox::{normalize_address_input_with_provider, SearchProvider};
use roletab_core::passwords::{build_autofill_script, PasswordVaultManager};
use roletab_core::profile::{
    create_profile_record, default_color_for_name, load_profiles_store, ProfileRecord,
};
use roletab_core::responsive::{compact_split_widths, MobilePreset, PaneRole};
use roletab_core::session::{load_session, save_session, SessionTab, SessionWindow};
use roletab_core::state::{load_preferences, save_preferences, AppPreferences, Language};
use roletab_core::webkit_filter;
use roletab_core::workspace::{
    create_workspace_preset, delete_workspace_preset, load_workspaces, WorkspacePreset,
    WorkspaceTabSpec,
};
use serde::Deserialize;
use serde_json::{json, Value};
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Window, WindowBuilder};
use url::Url;
use wry::{NewWindowResponse, PageLoadEvent, Rect, WebView, WebViewBuilder};

mod content_filter;
mod downloads;
mod platform;
mod vault;
mod vault_key;

const CHROME_URL: &str = "browserin://app/";
const CHROME_HTML: &str = include_str!("chrome.html");
const CHROME_HEIGHT: u32 = 88;
const CHROME_WITH_PANES_HEIGHT: u32 = 112;
const MAX_TABS: usize = 64;

fn web_url(raw: &str) -> Option<Url> {
    if raw.len() > 16_384 {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

fn viewport_width(available: u32, preset: Option<DevicePresetId>) -> u32 {
    let requested = preset
        .and_then(profile_for_preset)
        .map_or(available, |device| device.width);
    requested.min(available).max(1)
}

fn site_webview(builder: WebViewBuilder<'_>) -> WebViewBuilder<'_> {
    builder
        .with_visible(false)
        .with_devtools(true)
        .with_navigation_handler(|url| url == "about:blank" || web_url(&url).is_some())
        .with_new_window_req_handler(|url, _| {
            if url == "about:blank" || web_url(&url).is_some() {
                NewWindowResponse::Allow
            } else {
                NewWindowResponse::Deny
            }
        })
}

fn download_completion(proxy: &EventLoopProxy<BrowserEvent>) -> downloads::Completion {
    let proxy = proxy.clone();
    Rc::new(move |result| {
        let _ = proxy.send_event(BrowserEvent::Download(result));
    })
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Command {
    Ready,
    Navigate { text: String },
    New { profile: Option<String> },
    Select { id: u64 },
    Close { id: u64 },
    Reopen,
    Back,
    Forward,
    Reload,
    Library { open: bool },
    CreateProfile { name: String },
    SaveWorkspace { name: String, include_ephemeral: bool },
    OpenWorkspace { id: String },
    DeleteWorkspace { id: String },
    Bookmark,
    StopLibrary,
    DeveloperTools,
    MobileDeveloperTools { tab: u64 },
    MeasureNavigation { tab: u64 },
    TimingPane { tab: u64, pane: PaneRole },
    Viewport { tab: u64, preset: Option<DevicePresetId> },
    DualView { tab: u64, enabled: bool },
    MobileWidth { tab: u64, preset: MobilePreset },
    MobileUserAgent { tab: u64, enabled: bool },
    Language { language: Language },
    Search { provider: SearchProvider },
    Restore { enabled: bool },
    FilterSettings,
    FilterEnabled { enabled: bool },
    FilterException { tab: u64, url: String },
    Vault {
        tab: u64,
        #[serde(flatten)]
        request: vault::Request,
    },
}

enum BrowserEvent {
    Command(Command),
    Page(u64, String, PageLoadEvent),
    Title(u64, String),
    MobilePage {
        tab: u64,
        instance: uuid::Uuid,
        phase: PageLoadEvent,
        url: String,
    },
    Timing(TimingRequest, Option<NavigationTiming>),
    Download(Result<PathBuf, String>),
    FilterCompiled,
    Vault(u64, vault::Outcome),
}

type FilterResult = Result<content_filter::Rule, String>;

struct PendingFilter {
    prefs: AdblockPreferences,
    result: Rc<Cell<Option<FilterResult>>>,
}

#[derive(Clone)]
struct Page {
    profile: Option<String>,
    url: String,
}

fn workspace_pages(preset: &WorkspacePreset, profiles: &[ProfileRecord]) -> Vec<Page> {
    preset.tabs
        .iter()
        .filter_map(|tab| {
            let url = web_url(&tab.url)?.to_string();
            let profile = if tab.is_ephemeral {
                None
            } else {
                let profile = profiles.iter().find(|profile| profile.id == tab.profile_id)?;
                Some(profile.id.clone())
            };
            Some(Page { profile, url })
        })
        .collect()
}

struct Tab {
    view: Option<WebView>,
    id: u64,
    page: Page,
    title: String,
    loading: bool,
    navigation: u64,
    timing: PaneTiming,
    timing_pane: PaneRole,
    viewport: Option<DevicePresetId>,
    dual_view: Option<DualView>,
}

struct DualView {
    mobile: WebView,
    instance: uuid::Uuid,
    timing: PaneTiming,
    preset: MobilePreset,
    mobile_user_agent: bool,
}

#[derive(Default)]
struct PaneTiming {
    ready: bool,
    sample: Option<NavigationTiming>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct TimingRequest {
    tab: u64,
    pane: PaneRole,
    id: uuid::Uuid,
}

impl Tab {
    fn timing_target(&self) -> Option<(&WebView, &PaneTiming)> {
        match self.timing_pane {
            PaneRole::Desktop => Some((self.view.as_ref()?, &self.timing)),
            PaneRole::Mobile => {
                let dual = self.dual_view.as_ref()?;
                Some((&dual.mobile, &dual.timing))
            }
        }
    }

    fn selected_timing(&mut self) -> Option<&mut PaneTiming> {
        match self.timing_pane {
            PaneRole::Desktop => Some(&mut self.timing),
            PaneRole::Mobile => self.dual_view.as_mut().map(|dual| &mut dual.timing),
        }
    }
}

struct Browser {
    tabs: Vec<Tab>,
    chrome: WebView,
    platform: platform::Surface,
    window: Window,
    proxy: EventLoopProxy<BrowserEvent>,
    data: PathBuf,
    profiles: Vec<ProfileRecord>,
    prefs: AppPreferences,
    filter: Option<content_filter::Rule>,
    pending_filter: Option<PendingFilter>,
    bookmarks: BookmarkManager,
    history: HistoryManager,
    passwords: Arc<PasswordVaultManager>,
    vault_panel: Option<vault::Panel>,
    vault_pending: bool,
    workspaces: Vec<WorkspacePreset>,
    closed: Vec<Page>,
    active: usize,
    next_id: u64,
    chrome_ready: bool,
    library: bool,
    timing_request: Option<TimingRequest>,
    notice: String,
    save_at: Option<Instant>,
    session_dirty: bool,
    _instance: File,
}

const APP_NAME: &str = if cfg!(feature = "gar07-preview") { "Browserin Preview" } else { "Browserin" };
const DATA_ID: &str = if cfg!(feature = "gar07-preview") {
    "com.gar07.browserin.preview"
} else {
    "com.browserin.browser"
};

pub fn run() -> Result<(), Box<dyn Error>> {
    platform::check_runtime()?;
    let data = dirs::data_local_dir()
        .ok_or("Application data location unavailable")?
        .join(DATA_ID);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&data)?;
    let instance = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(data.join("instance.lock"))?;
    if unsafe { libc::flock(instance.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err("Browserin is already running or the profile lock is unavailable".into());
    }
    let profiles_path = data.join("profiles.json");
    let mut profiles = load_profiles_store(&profiles_path);
    fs::create_dir_all(data.join("profiles"))?;
    if profiles.is_empty() {
        profiles.push(create_profile_record(
            &data.join("profiles"),
            &profiles_path,
            &data.join("profile_names.json"),
            "Default",
            None,
            None,
        )?);
    }
    let prefs = load_preferences(&data.join("preferences.json"));
    let event_loop = EventLoopBuilder::<BrowserEvent>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title(APP_NAME)
        .with_inner_size(LogicalSize::new(1120.0, 740.0))
        .with_min_inner_size(LogicalSize::new(440.0, 340.0))
        .with_visible(cfg!(target_os = "linux"))
        .build(&event_loop)?;
    let mut surface = platform::Surface::new(&window)?;
    let proxy = event_loop.create_proxy();
    let commands = proxy.clone();
    let chrome = surface.build(&window, None, &data, None, move |builder| {
        builder
            .with_incognito(true)
            .with_url(CHROME_URL)
            .with_custom_protocol("browserin".into(), |_, request| {
                use wry::http::{Response, StatusCode};
                let allowed = request.uri().to_string() == CHROME_URL && request.method() == "GET";
                Response::builder()
                    .status(if allowed {
                        StatusCode::OK
                    } else {
                        StatusCode::NOT_FOUND
                    })
                    .header("Content-Type", "text/html; charset=utf-8")
                    .header("Cache-Control", "no-store")
                    .body(if allowed {
                        CHROME_HTML.as_bytes().into()
                    } else {
                        b"".as_slice().into()
                    })
                    .expect("valid static chrome response")
            })
            .with_navigation_handler(|url| url == CHROME_URL)
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_ipc_handler(move |request| {
                if request.uri().to_string() == CHROME_URL && request.body().len() <= 20_000 {
                    if let Ok(command) = serde_json::from_str::<Command>(request.body()) {
                        let _ = commands.send_event(BrowserEvent::Command(command));
                    }
                }
            })
    })?;
    let mut browser = Browser {
        tabs: Vec::new(),
        chrome,
        platform: surface,
        window,
        proxy,
        profiles,
        prefs,
        filter: None,
        pending_filter: None,
        bookmarks: BookmarkManager::new(data.join("bookmarks.json")),
        history: HistoryManager::new(data.join("history")),
        passwords: Arc::new(vault::manager(data.join("passwords"), DATA_ID)),
        vault_panel: None,
        vault_pending: false,
        workspaces: load_workspaces(&data.join("workspaces.json")),
        closed: Vec::new(),
        active: 0,
        next_id: 1,
        chrome_ready: false,
        library: false,
        timing_request: None,
        notice: String::new(),
        save_at: None,
        session_dirty: false,
        data,
        _instance: instance,
    };
    let target = std::env::args()
        .skip(1)
        .find_map(|arg| web_url(&arg))
        .map(|url| url.to_string());
    let mut restored = if browser.prefs.restore_session {
        load_session(&browser.data.join("session.json"))
            .into_iter()
            .next()
            .unwrap_or_default()
    } else {
        SessionWindow::default()
    };
    restored.retain_profiles(|id| browser.profiles.iter().any(|profile| profile.id == id));
    browser.active = restored.active.min(MAX_TABS - 1);
    for page in restored.tabs.into_iter().take(MAX_TABS) {
        browser.add(Page {
            profile: Some(page.profile_id),
            url: page.url,
        });
    }
    if target.is_some() || browser.tabs.is_empty() {
        if browser.tabs.len() == MAX_TABS {
            browser.tabs.pop();
        }
        browser.active = browser.tabs.len();
        browser.add(Page {
            profile: Some(browser.default_profile()),
            url: target.unwrap_or_default(),
        });
    }
    if browser.prefs.adblock.enabled {
        browser.change_filter(browser.prefs.adblock.clone());
    }
    browser.layout();
    let startup_deadline = Instant::now() + Duration::from_secs(15);
    event_loop.run(move |event, _, flow| {
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                browser.save();
                *flow = ControlFlow::Exit;
                return;
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. },
                ..
            } => browser.layout(),
            Event::UserEvent(event) => browser.handle(event),
            _ => {}
        }
        if browser
            .save_at
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            browser.save();
        }
        *flow = if browser.chrome_ready {
            browser
                .save_at
                .map_or(ControlFlow::Wait, ControlFlow::WaitUntil)
        } else if Instant::now() < startup_deadline {
            ControlFlow::WaitUntil(startup_deadline)
        } else {
            eprintln!("Browserin: browser controls did not finish loading");
            ControlFlow::ExitWithCode(1)
        };
    });
}

impl Browser {
    fn default_profile(&self) -> String {
        self.profiles
            .iter()
            .find(|profile| profile.is_default)
            .unwrap_or(&self.profiles[0])
            .id
            .clone()
    }

    fn add(&mut self, page: Page) {
        let id = self.next_id;
        self.next_id += 1;
        self.tabs.push(Tab {
            view: None,
            id,
            title: String::new(),
            loading: false,
            navigation: 0,
            page,
            timing: PaneTiming::default(),
            timing_pane: PaneRole::Desktop,
            viewport: None,
            dual_view: None,
        });
    }

    fn new_tab(&mut self, page: Page) {
        if self.tabs.len() >= MAX_TABS {
            self.notice = self
                .prefs
                .language
                .text(
                    "Batas 64 tab tercapai.",
                    "The 64-tab limit has been reached.",
                )
                .into();
            return;
        }
        self.active = self.tabs.len();
        self.add(page);
        self.library = false;
    }

    fn load_active(&mut self) -> wry::Result<()> {
        let tab = &mut self.tabs[self.active];
        if tab.view.is_some()
            || tab.page.url.is_empty()
            || (self.prefs.adblock.enabled && self.filter.is_none())
        {
            return Ok(());
        }
        let id = tab.id;
        let title_events = self.proxy.clone();
        let load_events = self.proxy.clone();
        let on_download = download_completion(&self.proxy);
        let url = tab.page.url.clone();
        let ephemeral = tab.page.profile.is_none();
        let view = self.platform.build(
            &self.window,
            tab.page.profile.as_deref(),
            &self.data,
            Some(on_download),
            move |builder| {
                site_webview(builder)
                    .with_incognito(ephemeral)
                    .with_document_title_changed_handler(move |title| {
                        let _ = title_events
                            .send_event(BrowserEvent::Title(id, title.chars().take(256).collect()));
                    })
                    .with_on_page_load_handler(move |phase, url| {
                        let _ = load_events.send_event(BrowserEvent::Page(id, url, phase));
                    })
            },
        )?;
        if let Some(rule) = &self.filter {
            content_filter::Target::new(&view)
                .map_err(std::io::Error::other)?
                .install(Some(rule));
        }
        view.load_url(&url)?;
        tab.view = Some(view);
        Ok(())
    }

    fn layout(&self) {
        let size = self
            .window
            .inner_size()
            .to_logical::<u32>(self.window.scale_factor());
        let rect = |x, y, width, height| Rect {
            position: LogicalPosition::new(x, y).into(),
            size: LogicalSize::new(width, height).into(),
        };
        let active = &self.tabs[self.active];
        let chrome_height = if self.library || active.view.is_none() {
            size.height
        } else if active.dual_view.is_some() {
            CHROME_WITH_PANES_HEIGHT
        } else {
            CHROME_HEIGHT
        };
        let _ = self
            .chrome
            .set_bounds(rect(0, 0, size.width.max(1), chrome_height.max(1)));
        let total_width = size.width.max(1);
        let content_height = size.height.saturating_sub(chrome_height).max(1);
        for (index, tab) in self.tabs.iter().enumerate() {
            if let Some(view) = &tab.view {
                let visible = index == self.active && !self.library;
                if let Some(dual) = &tab.dual_view {
                    let (desktop, divider, mobile) = compact_split_widths(total_width, dual.preset);
                    if visible {
                        let _ = view.set_bounds(rect(0, chrome_height, desktop, content_height));
                        if mobile > 0 {
                            let _ = dual.mobile.set_bounds(rect(
                                desktop + divider,
                                chrome_height,
                                mobile,
                                content_height,
                            ));
                        }
                    }
                    let _ = dual.mobile.set_visible(visible && mobile > 0);
                } else if visible {
                    let width = viewport_width(total_width, tab.viewport);
                    let _ = view.set_bounds(rect(
                        total_width.saturating_sub(width) / 2,
                        chrome_height,
                        width,
                        content_height,
                    ));
                }
                let _ = view.set_visible(visible);
            }
        }
    }

    fn handle(&mut self, event: BrowserEvent) {
        let mut relayout = false;
        match event {
            BrowserEvent::Command(command) => {
                relayout = true;
                if let Err(error) = self
                    .command(command)
                    .and_then(|()| self.load_active().map_err(|e| e.to_string()))
                {
                    eprintln!("Browserin: {error}");
                    self.notice = error;
                }
            }
            BrowserEvent::Page(id, url, phase) => {
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
                    let url = web_url(&url);
                    tab.loading = matches!(phase, PageLoadEvent::Started);
                    if tab.loading {
                        tab.navigation = tab.navigation.wrapping_add(1);
                    }
                    tab.timing.ready = !tab.loading && url.is_some();
                    tab.timing.sample = None;
                    if self.timing_request.is_some_and(|pending| {
                        pending.tab == id && pending.pane == PaneRole::Desktop
                    }) {
                        self.timing_request = None;
                    }
                    if let Some(url) = url {
                        tab.page.url = url.to_string();
                        if !tab.loading && self.prefs.save_history {
                            if let Some(profile) = &tab.page.profile {
                                self.history.record_visit(
                                    profile,
                                    &tab.page.url,
                                    &tab.title,
                                    now_ms(),
                                );
                            }
                        }
                        self.mark_session();
                    }
                }
            }
            BrowserEvent::MobilePage { tab, instance, phase, url } => {
                if let Some(dual) = self.tabs
                    .iter_mut()
                    .find(|entry| entry.id == tab)
                    .and_then(|entry| entry.dual_view.as_mut())
                    .filter(|dual| dual.instance == instance)
                {
                    dual.timing.ready =
                        matches!(phase, PageLoadEvent::Finished) && web_url(&url).is_some();
                    dual.timing.sample = None;
                    if self.timing_request.is_some_and(|pending| {
                        pending.tab == tab && pending.pane == PaneRole::Mobile
                    }) {
                        self.timing_request = None;
                    }
                }
            }
            BrowserEvent::Title(id, title) => {
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
                    tab.title = title;
                }
            }
            BrowserEvent::Timing(request, result) => {
                if self.timing_request == Some(request) {
                    self.timing_request = None;
                    let active = &mut self.tabs[self.active];
                    if self.library && active.id == request.tab && active.timing_pane == request.pane {
                        if let Some(timing) = active.selected_timing().filter(|timing| timing.ready) {
                            timing.sample = result;
                        }
                    }
                }
            }
            BrowserEvent::Download(result) => {
                self.notice = match result {
                    Ok(path) => path.display().to_string(),
                    Err(message) => message,
                };
                self.library = true;
                relayout = true;
            }
            BrowserEvent::Vault(tab, outcome) => {
                relayout = self.finish_vault(tab, outcome);
            }
            BrowserEvent::FilterCompiled => {
                if let Some(pending) = self.pending_filter.take() {
                    let result = pending.result.take();
                    let applied = result
                        .unwrap_or_else(|| Err("Missing compiled content filter".into()))
                        .and_then(|rule| self.install_filter(pending.prefs, Some(rule)));
                    match applied {
                        Ok(()) => {
                            if let Err(error) = self.load_active() {
                                self.notice = error.to_string();
                            }
                        }
                        Err(error) => self.filter_failed(&error),
                    }
                    relayout = true;
                }
            }
        }
        let active = &self.tabs[self.active];
        if self.timing_request.is_some_and(|pending| {
            active.id != pending.tab || active.timing_pane != pending.pane || !self.library
        }) {
            self.timing_request = None;
        }
        if self.vault_panel.as_ref().is_some_and(|panel| !self.library || panel.tab != active.id) {
            self.vault_panel = None;
        }
        if relayout {
            self.layout();
        }
        self.render();
    }

    fn command(&mut self, command: Command) -> Result<(), String> {
        match command {
            Command::Vault { tab, request } => self.start_vault(tab, request),
            Command::MeasureNavigation { tab } => self.measure_navigation(tab)?,
            Command::TimingPane { tab, pane } => {
                let active = &mut self.tabs[self.active];
                if self.library && active.id == tab && active.dual_view.is_some() {
                    active.timing_pane = pane;
                }
            }
            Command::Ready => {
                self.chrome_ready = true;
                self.window.set_visible(true);
            }
            Command::New { profile } => {
                if profile
                    .as_ref()
                    .is_some_and(|id| !self.profiles.iter().any(|entry| entry.id == *id))
                {
                    return Err("Profile unavailable".into());
                }
                self.new_tab(Page {
                    profile,
                    url: String::new(),
                });
                self.mark_session();
            }
            Command::Select { id } => {
                if let Some(index) = self.tabs.iter().position(|tab| tab.id == id) {
                    self.active = index;
                    self.library = false;
                    self.mark_session();
                }
            }
            Command::Close { id } => {
                if let Some(index) = self.tabs.iter().position(|tab| tab.id == id) {
                    let tab = self.tabs.remove(index);
                    if tab.page.profile.is_some() && web_url(&tab.page.url).is_some() {
                        if self.closed.len() == 20 {
                            self.closed.remove(0);
                        }
                        self.closed.push(tab.page);
                    }
                    if self.tabs.is_empty() {
                        self.add(Page {
                            profile: Some(self.default_profile()),
                            url: String::new(),
                        });
                    }
                    if index < self.active {
                        self.active -= 1;
                    }
                    self.active = self.active.min(self.tabs.len() - 1);
                    self.mark_session();
                }
            }
            Command::Reopen => {
                if self.tabs.len() < MAX_TABS {
                    if let Some(page) = self.closed.pop() {
                        self.new_tab(page);
                        self.mark_session();
                    }
                }
            }
            Command::Navigate { text } => {
                if text.trim().is_empty() {
                    return Ok(());
                }
                let url = normalize_address_input_with_provider(&text, self.prefs.search_provider)?;
                let url = web_url(url.as_str())
                    .ok_or_else(|| "Only HTTP(S) addresses are supported".to_owned())?;
                self.library = false;
                let tab = &mut self.tabs[self.active];
                if let Some(view) = &tab.view {
                    view.load_url(url.as_str()).map_err(|e| e.to_string())?;
                }
                let mobile = tab
                    .dual_view
                    .as_ref()
                    .map(|dual| dual.mobile.load_url(url.as_str()))
                    .transpose();
                tab.page.url = url.into();
                self.mark_session();
                mobile.map_err(|error| error.to_string())?;
            }
            Command::Back | Command::Forward | Command::Reload => {
                self.timing_request = None;
                let active = &mut self.tabs[self.active];
                active.navigation = active.navigation.wrapping_add(1);
                if let Some(view) = &active.view {
                    platform::navigate(view, &command);
                }
                if let Some(dual) = &active.dual_view {
                    platform::navigate(&dual.mobile, &command);
                }
            }
            Command::DeveloperTools => {
                if let Some(view) = &self.tabs[self.active].view {
                    view.open_devtools();
                }
            }
            Command::MobileDeveloperTools { tab } => {
                let active = &self.tabs[self.active];
                if active.id == tab {
                    if let Some(dual) = &active.dual_view {
                        dual.mobile.open_devtools();
                    }
                }
            }
            Command::DualView { tab, enabled } => self.set_dual_view(tab, enabled)?,
            Command::MobileWidth { tab, preset } => {
                let active = &mut self.tabs[self.active];
                if active.id == tab {
                    if let Some(dual) = &mut active.dual_view {
                        dual.preset = preset;
                    }
                }
            }
            Command::MobileUserAgent { tab, enabled } => {
                let active = &mut self.tabs[self.active];
                if let Some(dual) = active.dual_view.as_mut().filter(|_| active.id == tab) {
                    if !platform::set_user_agent(&dual.mobile, enabled.then_some(IPHONE_USER_AGENT)) {
                        return Err(self
                            .prefs
                            .language
                            .text(
                                "User-Agent pane Mobile gagal diubah.",
                                "Could not change the Mobile pane user agent.",
                            )
                            .into());
                    }
                    dual.mobile_user_agent = enabled;
                    self.notice = self
                        .prefs
                        .language
                        .text(
                            "Muat ulang halaman untuk menguji User-Agent.",
                            "Reload the page to test the user agent.",
                        )
                        .into();
                }
            }
            Command::Viewport { tab, preset } => {
                let active = &mut self.tabs[self.active];
                if active.id == tab
                    && active.dual_view.is_none()
                    && preset.is_none_or(|id| profile_for_preset(id).is_some())
                {
                    active.viewport = preset;
                }
            }
            Command::Library { open } => self.library = open,
            Command::StopLibrary => self.library = false,
            Command::CreateProfile { name } => {
                let profile = create_profile_record(
                    &self.data.join("profiles"),
                    &self.data.join("profiles.json"),
                    &self.data.join("profile_names.json"),
                    &name,
                    None,
                    None,
                )?;
                self.new_tab(Page {
                    profile: Some(profile.id.clone()),
                    url: String::new(),
                });
                self.profiles.push(profile);
            }
            Command::SaveWorkspace { name, include_ephemeral } if self.library => {
                self.save_workspace(&name, include_ephemeral)?;
            }
            Command::OpenWorkspace { id } if self.library => self.open_workspace(&id)?,
            Command::DeleteWorkspace { id } if self.library => {
                delete_workspace_preset(&self.data.join("workspaces.json"), &id).map_err(|error| {
                    eprintln!("Browserin workspace: {error}");
                    self.prefs.language.text("Workspace gagal dihapus.", "Could not delete the workspace.").to_owned()
                })?;
                self.workspaces.retain(|workspace| workspace.id != id);
                self.notice.clear();
            }
            Command::SaveWorkspace { .. } | Command::OpenWorkspace { .. } | Command::DeleteWorkspace { .. } => {}
            Command::Bookmark => {
                let tab = &self.tabs[self.active];
                if tab.page.profile.is_none() {
                    return Ok(());
                }
                if let Some(url) = web_url(&tab.page.url) {
                    if let Some(entry) = self.bookmarks.find_by_url(url.as_str()) {
                        self.bookmarks.remove_bookmark(&entry.id)?;
                    } else {
                        self.bookmarks.upsert_bookmark(
                            None,
                            &tab.title,
                            url.as_str(),
                            "",
                            None,
                            false,
                            None,
                            now_ms() / 1_000,
                        )?;
                    }
                }
            }
            Command::Language { language } => {
                self.prefs.language = language;
                save_preferences(&self.data.join("preferences.json"), &self.prefs)?;
            }
            Command::Search { provider } => {
                self.prefs.search_provider = provider;
                save_preferences(&self.data.join("preferences.json"), &self.prefs)?;
            }
            Command::Restore { enabled } => {
                self.prefs.restore_session = enabled;
                save_preferences(&self.data.join("preferences.json"), &self.prefs)?;
                self.mark_session();
            }
            Command::FilterSettings => self.library = true,
            Command::FilterEnabled { enabled } => {
                if self.pending_filter.is_none() {
                    let mut prefs = self.prefs.adblock.clone();
                    prefs.enabled = enabled;
                    self.change_filter(prefs);
                }
            }
            Command::FilterException { tab, url } => {
                let active = &self.tabs[self.active];
                if self.pending_filter.is_none()
                    && self.filter.is_some()
                    && active.id == tab
                    && active.page.url == url
                {
                    if let Some(domain) = webkit_filter::exception_domain(&url) {
                        let mut prefs = self.prefs.adblock.clone();
                        if !remove_whitelist(&mut prefs.whitelist, &domain) {
                            if is_whitelisted(&domain, &prefs.whitelist) {
                                return Ok(());
                            }
                            add_whitelist(&mut prefs.whitelist, &domain)?;
                        }
                        self.change_filter(prefs);
                    }
                }
            }
        }
        Ok(())
    }

    fn save_workspace(&mut self, raw_name: &str, include_ephemeral: bool) -> Result<(), String> {
        let language = &self.prefs.language;
        let name = raw_name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(language.text(
                "Gunakan nama Workspace 1–60 karakter.",
                "Use a workspace name of 1–60 characters.",
            ).into());
        }
        if self.workspaces.iter().any(|workspace| workspace.name.eq_ignore_ascii_case(name)) {
            return Err(language.text("Nama Workspace sudah dipakai.", "That workspace name is in use.").into());
        }
        let entries: Vec<_> = self.tabs.iter().filter_map(|tab| {
            let url = web_url(&tab.page.url)?.to_string();
            let profile = match tab.page.profile.as_deref() {
                Some(id) => Some(self.profiles.iter().find(|profile| profile.id == id)?),
                None if include_ephemeral => None,
                None => return None,
            };
            Some(WorkspaceTabSpec {
                profile_id: profile.map_or("ephemeral", |profile| &profile.id).into(),
                profile_name: profile.map_or("Ephemeral", |profile| &profile.name).into(),
                profile_color: profile.map_or_else(|| default_color_for_name("Ephemeral"), |profile| profile.color.clone()),
                is_ephemeral: profile.is_none(),
                url,
            })
        }).collect();
        if entries.is_empty() {
            return Err(language.text(
                "Buka tab HTTP(S) untuk disimpan.",
                "Open an HTTP(S) tab to save it.",
            ).into());
        }
        let workspace = create_workspace_preset(&self.data.join("workspaces.json"), name, entries, None)
            .map_err(|error| {
                eprintln!("Browserin workspace: {error}");
                language.text("Workspace gagal disimpan.", "Could not save the workspace.").to_owned()
            })?;
        self.workspaces.insert(0, workspace);
        self.notice.clear();
        Ok(())
    }

    fn open_workspace(&mut self, id: &str) -> Result<(), String> {
        let language = &self.prefs.language;
        let preset = self.workspaces.iter().find(|workspace| workspace.id == id).ok_or_else(|| {
            language.text("Workspace tidak tersedia.", "The workspace is unavailable.").to_owned()
        })?;
        let pages = workspace_pages(preset, &self.profiles);
        if pages.is_empty() {
            return Err(language.text(
                "Workspace ini tidak memiliki tab yang dapat dibuka.",
                "This workspace has no tabs that can be opened.",
            ).into());
        }
        if pages.len() > MAX_TABS.saturating_sub(self.tabs.len()) {
            return Err(language.text(
                "Tutup beberapa tab untuk membuka Workspace ini.",
                "Close some tabs before opening this workspace.",
            ).into());
        }
        let skipped = preset.tabs.len() - pages.len();
        self.notice = if skipped > 0 {
            if *language == Language::Id {
                format!("{skipped} tab dilewati karena profil atau alamatnya tidak tersedia.")
            } else {
                format!("{skipped} tabs were skipped because their profiles or addresses were unavailable.")
            }
        } else {
            String::new()
        };
        for page in pages {
            self.add(page);
        }
        self.active = self.tabs.len() - 1;
        self.library = skipped > 0;
        self.mark_session();
        Ok(())
    }

    fn change_filter(&mut self, prefs: AdblockPreferences) {
        if !prefs.enabled {
            if let Err(error) = self.install_filter(prefs, None) {
                self.filter_failed(&error);
            }
            return;
        }
        let proxy = self.proxy.clone();
        let rules = webkit_filter::rules(&prefs).to_string();
        let result = Rc::new(Cell::new(None));
        let completed = Rc::clone(&result);
        match content_filter::compile(&self.data.join("content-rules"), rules, move |result| {
            // Native handles stay on the UI thread. The event only wakes the browser loop.
            completed.set(Some(result));
            let _ = proxy.send_event(BrowserEvent::FilterCompiled);
        }) {
            Ok(()) => self.pending_filter = Some(PendingFilter { prefs, result }),
            Err(error) => self.filter_failed(&error.to_string()),
        }
    }

    fn install_filter(
        &mut self,
        prefs: AdblockPreferences,
        rule: Option<content_filter::Rule>,
    ) -> Result<(), String> {
        let targets = self
            .tabs
            .iter()
            .flat_map(|tab| {
                tab.view
                    .iter()
                    .chain(tab.dual_view.iter().map(|dual| &dual.mobile))
            })
            .map(content_filter::Target::new)
            .collect::<Result<Vec<_>, _>>()?;
        if self.prefs.adblock != prefs {
            let mut next = self.prefs.clone();
            next.adblock = prefs;
            save_preferences(&self.data.join("preferences.json"), &next)?;
            self.prefs = next;
            self.notice = self
                .prefs
                .language
                .text("Muat ulang untuk menerapkan filter.", "Reload to apply the filter.")
                .into();
        } else {
            self.notice.clear();
        }
        for target in targets {
            target.install(rule.as_ref());
        }
        self.filter = rule;
        Ok(())
    }

    fn filter_failed(&mut self, error: &str) {
        eprintln!("Browserin content filter: {error}");
        self.notice = self
            .prefs
            .language
            .text("Filter gagal diterapkan.", "Could not apply the filter.")
            .into();
    }

    fn set_dual_view(&mut self, id: u64, enabled: bool) -> Result<(), String> {
        let tab = &mut self.tabs[self.active];
        if tab.id != id || tab.dual_view.is_some() == enabled {
            return Ok(());
        }
        if !enabled {
            tab.dual_view = None;
            tab.timing_pane = PaneRole::Desktop;
            return Ok(());
        }
        let Some((primary, url)) = tab.view.as_ref().zip(web_url(&tab.page.url)) else {
            return Err(self
                .prefs
                .language
                .text(
                    "Buka halaman untuk memakai Dual-View.",
                    "Open a page to use Dual-View.",
                )
                .into());
        };
        let instance = uuid::Uuid::new_v4();
        let proxy = self.proxy.clone();
        let mobile = self
            .platform
            .build_companion(
                &self.window,
                primary,
                site_webview(WebViewBuilder::new())
                    .with_focused(false)
                    .with_on_page_load_handler(move |phase, url| {
                        let _ = proxy.send_event(BrowserEvent::MobilePage {
                            tab: id,
                            instance,
                            phase,
                            url,
                        });
                    }),
                download_completion(&self.proxy),
            )
            .map_err(|error| error.to_string())?;
        if let Some(rule) = &self.filter {
            content_filter::Target::new(&mobile)?.install(Some(rule));
        }
        mobile
            .load_url(url.as_str())
            .map_err(|error| error.to_string())?;
        tab.viewport = None;
        tab.dual_view = Some(DualView {
            mobile,
            instance,
            timing: PaneTiming::default(),
            preset: MobilePreset::default(),
            mobile_user_agent: false,
        });
        if self.library {
            let _ = self.chrome.focus();
        }
        Ok(())
    }

    fn measure_navigation(&mut self, id: u64) -> Result<(), String> {
        let tab = &self.tabs[self.active];
        if !self.library || tab.id != id || self.timing_request.is_some() {
            return Ok(());
        }
        let Some((view, _)) = tab.timing_target().filter(|(_, timing)| timing.ready) else {
            return Ok(());
        };
        let request = TimingRequest {
            tab: id,
            pane: tab.timing_pane,
            id: uuid::Uuid::new_v4(),
        };
        let proxy = self.proxy.clone();
        view.evaluate_script_with_callback(TIMING_SCRIPT, move |raw| {
            let result = NavigationTiming::parse(&raw);
            let _ = proxy.send_event(BrowserEvent::Timing(request, result));
        }).map_err(|error| error.to_string())?;
        self.timing_request = Some(request);
        Ok(())
    }

    fn start_vault(&mut self, tab: u64, request: vault::Request) {
        let active = &self.tabs[self.active];
        if !self.library || active.id != tab || self.vault_pending {
            return;
        }
        let Some(profile) = active.page.profile.clone() else {
            return;
        };
        let document = if matches!(&request, vault::Request::Fill { .. }) && !active.loading {
            active.view.as_ref()
                .and_then(|view| view.url().ok())
                .and_then(|url| web_url(&url))
                .map(|url| (url, active.navigation))
        } else {
            None
        };
        let panel = self.vault_panel.get_or_insert_with(|| vault::Panel {
            tab,
            state: "closed",
            entries: Vec::new(),
        });
        if !matches!(&request, vault::Request::List) && panel.state != "ready" {
            return;
        }
        let manager = Arc::clone(&self.passwords);
        let proxy = self.proxy.clone();
        self.vault_pending = std::thread::Builder::new()
            .name("browserin-vault".into())
            .spawn(move || {
                let outcome = vault::execute(&manager, &profile, request, document, now_ms() / 1000);
                manager.clear_memory_cache();
                let _ = proxy.send_event(BrowserEvent::Vault(tab, outcome));
            })
            .is_ok();
        if !self.vault_pending {
            panel.state = "failed";
        }
    }

    fn finish_vault(&mut self, tab: u64, outcome: vault::Outcome) -> bool {
        self.vault_pending = false;
        let active = &self.tabs[self.active];
        let Some(panel) = self.vault_panel.as_mut()
            .filter(|panel| self.library && active.id == tab && panel.tab == tab)
        else {
            return false;
        };
        match outcome {
            vault::Outcome::Entries(entries) => {
                panel.state = "ready";
                panel.entries = entries;
            }
            vault::Outcome::Unavailable => {
                panel.state = "unavailable";
                panel.entries.clear();
            }
            vault::Outcome::Failed => panel.state = "failed",
            vault::Outcome::Fill(fill) => {
                if let Some(view) = active.view.as_ref().filter(|view| {
                    !active.loading && active.navigation == fill.generation
                        && view.url().is_ok_and(|url| url == fill.url)
                }) {
                    let expected = serde_json::to_string(&fill.url).expect("URL serializes");
                    let fill_script = zeroize::Zeroizing::new(build_autofill_script(
                        &fill.origin, &fill.username, &fill.password,
                    ));
                    let script = zeroize::Zeroizing::new(format!(
                        "if (location.href === {expected}) {{ {} }}", fill_script.as_str()
                    ));
                    if view.evaluate_script(&script).is_ok() {
                        self.library = false;
                        return true;
                    }
                }
                panel.state = "failed";
            }
        }
        false
    }

    fn render(&self) {
        let active = &self.tabs[self.active];
        let timing = active.timing_target().map(|(_, timing)| timing);
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .map(|tab| {
                let role = tab
                    .page
                    .profile
                    .as_ref()
                    .and_then(|id| self.profiles.iter().find(|p| &p.id == id));
                json!({ "id": tab.id, "title": tab.title, "url": tab.page.url,
                "profile": role.map(|p| p.name.as_str()), "loading": tab.loading })
            })
            .collect();
        let bookmarks: Vec<Value> = if self.library && active.page.profile.is_some() {
            self.bookmarks
                .list(None, "")
                .iter()
                .take(100)
                .map(|entry| json!({ "title": entry.title, "url": entry.url }))
                .collect()
        } else {
            Vec::new()
        };
        let history = if self.library {
            active
                .page
                .profile
                .as_deref()
                .map(|id| self.history.list(id, "", 0, 50, now_ms()))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let filter_host = active.page.url.as_str();
        let filter_domain = webkit_filter::exception_domain(filter_host);
        let filter_status = if self.pending_filter.is_some() {
            "pending"
        } else if self.filter.is_none() {
            if self.prefs.adblock.enabled { "failed" } else { "off" }
        } else if extract_http_host(filter_host)
            .is_some_and(|host| is_local_bypass_host(&host) || is_whitelisted(&host, &self.prefs.adblock.whitelist))
        {
            "excepted"
        } else {
            "on"
        };
        let vault = (self.library && active.page.profile.is_some()).then(|| {
            let panel = self.vault_panel.as_ref();
            json!({
                "pending": self.vault_pending,
                "status": panel.map_or("closed", |panel| panel.state),
                "entries": panel.map(|panel| &panel.entries),
                "origin": web_url(&active.page.url).and_then(|url| vault::autofill_origin(&url)),
            })
        });
        let state = json!({
            "tabs": tabs, "selected": active.id, "initial": active.view.is_none(),
            "profiles": self.profiles.iter().map(|p| json!({"id": p.id, "name": p.name})).collect::<Vec<_>>(),
            "defaultProfile": self.default_profile(), "language": self.prefs.language,
            "provider": self.prefs.search_provider, "restore": self.prefs.restore_session,
            "version": crate::BUILD_VERSION,
            "vault": vault,
            "filter": {
                "status": filter_status, "enabled": self.prefs.adblock.enabled,
                "inherited": filter_domain.as_ref().is_some_and(|domain| {
                    is_whitelisted(domain, &self.prefs.adblock.whitelist)
                        && !self.prefs.adblock.whitelist.contains(domain)
                }),
                "site": filter_domain,
            },
            "timing": if self.library { timing.and_then(|timing| timing.sample.as_ref()).map(|sample| sample.display(&self.prefs.language)) } else { None },
            "timingPane": active.timing_pane.tag(),
            "measuring": self.timing_request.is_some(),
            "canMeasure": timing.is_some_and(|timing| timing.ready),
            "library": self.library, "viewport": active.viewport, "notice": self.notice,
            "dualView": active.dual_view.as_ref().map(|dual| json!({
                "preset": dual.preset, "width": dual.preset.width_dip(),
                "mobileUserAgent": dual.mobile_user_agent,
            })),
            "viewportPresets": if self.library {
                MOBILE_DEVICE_CATALOG.iter().map(|device| json!({
                    "id": device.id, "label": device.label, "width": device.width,
                })).collect::<Vec<_>>()
            } else { Vec::new() },
            "bookmarked": active.page.profile.is_some() && self.bookmarks.is_bookmarked(&active.page.url),
            "bookmarks": bookmarks, "history": history,
            "workspaces": if self.library {
                self.workspaces.iter().map(|workspace| json!({
                    "id": workspace.id, "name": workspace.name, "count": workspace.tabs.len(),
                })).collect::<Vec<_>>()
            } else { Vec::new() },
            "workspaceHasEphemeral": self.library && self.tabs.iter()
                .any(|tab| tab.page.profile.is_none() && web_url(&tab.page.url).is_some()),
        });
        let _ = self
            .chrome
            .evaluate_script(&format!("window.renderBrowserin({state})"));
    }

    fn mark_session(&mut self) {
        self.session_dirty = true;
        self.save_at = Some(Instant::now() + Duration::from_millis(450));
    }

    fn save(&mut self) {
        self.save_at = None;
        self.history.flush_dirty();
        if !self.session_dirty {
            return;
        }
        let path = self.data.join("session.json");
        let result = if self.prefs.restore_session {
            let active = self.tabs[self.active].id;
            let mut window = SessionWindow::default();
            for tab in &self.tabs {
                if let Some(profile_id) = tab.page.profile.as_ref() {
                    if let Some(url) = web_url(&tab.page.url) {
                        if tab.id == active {
                            window.active = window.tabs.len();
                        }
                        window.tabs.push(SessionTab {
                            profile_id: profile_id.clone(),
                            url: url.into(),
                        });
                    }
                }
            }
            save_session(&path, vec![window])
        } else {
            fs::remove_file(path).or_else(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    Ok(())
                } else {
                    Err(e)
                }
            })
        };
        if let Err(error) = &result {
            eprintln!("Browserin session: {error}");
        }
        self.session_dirty = result.is_err();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        viewport_width, web_url, workspace_pages, Command, DevicePresetId, PaneRole, ProfileRecord,
        WorkspacePreset,
    };

    #[test]
    fn viewport_presets_use_catalog_width_and_fit_the_window() {
        let phone = Some(DevicePresetId::IphoneSe);
        let tablet = Some(DevicePresetId::IpadMini);
        assert_eq!(viewport_width(1120, None), 1120);
        assert_eq!(viewport_width(1120, phone), 375);
        assert_eq!(viewport_width(1120, tablet), 744);
        assert_eq!(viewport_width(440, tablet), 440);
        assert_eq!(viewport_width(0, phone), 1);
        assert_eq!(viewport_width(1120, Some(DevicePresetId::Custom)), 1120);
    }

    #[test]
    fn viewport_command_carries_the_tab_and_selected_preset() {
        let command = serde_json::from_str::<Command>(
            r#"{"action":"viewport","tab":6,"preset":"pixel8"}"#,
        )
        .unwrap();
        assert!(matches!(
            command,
            Command::Viewport {
                tab: 6,
                preset: Some(DevicePresetId::Pixel8)
            }
        ));
        assert!(serde_json::from_str::<Command>(r#"{"action":"viewport","preset":"pixel8"}"#).is_err());
        assert!(serde_json::from_str::<Command>(r#"{"action":"viewport","tab":6,"preset":"999px"}"#).is_err());
    }

    #[test]
    fn workspaces_keep_order_and_never_replace_an_unavailable_profile() {
        let profile: ProfileRecord = serde_json::from_value(serde_json::json!({
            "id": "qa", "name": "QA", "color": "#4A70CC",
        })).unwrap();
        let workspace: WorkspacePreset = serde_json::from_value(serde_json::json!({
            "id": "fixture", "name": "Workspace", "updatedAt": 0, "tabs": [
                {"profileId": "qa", "profileName": "QA", "profileColor": "", "isEphemeral": false, "url": "https://example.test/one"},
                {"profileId": "deleted", "profileName": "Old", "profileColor": "", "isEphemeral": false, "url": "https://example.test/skip"},
                {"profileId": "qa", "profileName": "QA", "profileColor": "", "isEphemeral": false, "url": "file:///tmp/skip"},
                {"profileId": "qa", "profileName": "QA", "profileColor": "", "isEphemeral": true, "url": "https://example.test/temporary"},
            ],
        })).unwrap();
        let pages = workspace_pages(&workspace, &[profile]);
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].profile.as_deref(), Some("qa"));
        assert_eq!(pages[0].url, "https://example.test/one");
        assert_eq!(pages[1].profile, None);
        assert_eq!(pages[1].url, "https://example.test/temporary");
    }

    #[test]
    fn navigation_diagnostics_commands_require_a_tab_and_known_pane() {
        let command = serde_json::from_str::<Command>(
            r#"{"action":"timing_pane","tab":8,"pane":"mobile"}"#,
        )
        .unwrap();
        assert!(matches!(command, Command::TimingPane { tab: 8, pane: PaneRole::Mobile }));
        assert!(serde_json::from_str::<Command>(
            r#"{"action":"timing_pane","tab":8,"pane":"both"}"#,
        )
        .is_err());
        assert!(
            serde_json::from_str::<Command>(r#"{"action":"measure_navigation"}"#).is_err()
        );
    }

    #[test]
    fn site_views_only_accept_web_urls_without_credentials() {
        assert!(web_url("https://example.test/").is_some());
        assert!(web_url("http://localhost:8080/").is_some());
        for url in [
            "browserin://app/",
            "file:///etc/passwd",
            "https://name:pass@example.test/",
            "javascript:alert(1)",
        ] {
            assert!(web_url(url).is_none(), "{url}");
        }
    }
}
