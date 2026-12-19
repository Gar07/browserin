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
    draw_text, fill_rect, fill_rounded, measure_text_width, px_to_dip, set_pointer_cursor,
    D2dFactorySet, LogicalRect, TextAlign,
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
/// in the text generator's case).
pub const AI_TEXT_GENERATOR_URL: &str = "https://null.perchance.org/browserin-text-generator";
pub const AI_IMAGE_GENERATOR_URL: &str = "https://null.perchance.org/browserin-img-generator";

/// Canonical generator hosts (`<publicId>.perchance.org`): the
/// Perchance shell only fully enables a generator as the top
/// frame on its canonical subdomain host. Its headless escape
/// hatch — `navigator.webdriver === true` (spoofed by
/// `AI_WEBDRIVER_SPOOF_JS`) plus `allow_direct_iframe_view` in
/// the URL — keeps the shell document instead of redirecting
/// to the perchance.org parent page, where the generator API
/// lives in an iframe our shell poll cannot reach. Navigating
/// the hidden controllers straight to the canonical hosts
/// avoids the null.perchance.org redirector stub, whose poll
/// state can stall before the generator ever becomes ready.
/// The ids are the two AI generators' published public ids;
/// if a generator is ever forked/republished (new id), the
/// poll-reported `generatorPublicId` retry in the state
/// handlers retargets navigation automatically.
const AI_TEXT_PUBLIC_ID: &str = "b458126d0063e59d40236d84016ba3aa";
const AI_IMAGE_PUBLIC_ID: &str = "f88012f55d02b4b173306034d96e3566";
const AI_TEXT_HIDDEN_URL: &str =
    "https://b458126d0063e59d40236d84016ba3aa.perchance.org/browserin-text-generator?allow_direct_iframe_view=1";
const AI_IMAGE_HIDDEN_URL: &str =
    "https://f88012f55d02b4b173306034d96e3566.perchance.org/browserin-img-generator?allow_direct_iframe_view=1";

/// Document-created script for the hidden AI controllers: reports
/// `navigator.webdriver === true` so the Perchance shell honors
/// `allow_direct_iframe_view` (see `AI_TEXT_HIDDEN_URL`). Top
/// frame only: the shell check runs in the top document, and
/// spoofing subframes would poison fingerprinting (e.g. the
/// image embed's Cloudflare Turnstile verification, which must
/// see the genuine webdriver value).
const AI_WEBDRIVER_SPOOF_JS: &str = r#"(function(){try{if(window.top!==window)return;}catch(e){return;}try{Object.defineProperty(Navigator.prototype,'webdriver',{get:function(){return true;},configurable:true});}catch(e){try{Object.defineProperty(navigator,'webdriver',{value:true,configurable:true});}catch(_){}}})();"#;

/// Size of the temporary visible surface shown for the hidden
/// image controller while a generation runs (see
/// `BrowserWindow::set_ai_image_visible`).
const AI_IMAGE_VISIBLE_W_DIP: f32 = 480.0;
const AI_IMAGE_VISIBLE_H_DIP: f32 = 360.0;

/// Bottom-left rect inside `vp` for the temporarily visible
/// image controller: at most the preferred size, shrunk to fit
/// small viewports, never empty.
fn ai_image_visible_rect_px(vp: RECT, dpi: u32) -> RECT {
    let vw = (vp.right - vp.left).max(0);
    let vh = (vp.bottom - vp.top).max(0);
    let w = dip_to_px(AI_IMAGE_VISIBLE_W_DIP, dpi).min(vw).max(1);
    let h = dip_to_px(AI_IMAGE_VISIBLE_H_DIP, dpi).min(vh).max(1);
    RECT {
        left: vp.left,
        top: vp.bottom - h,
        right: vp.left + w,
        bottom: vp.bottom,
    }
}

fn is_ai_text_url(url: &str) -> bool {
    url.contains("browserin-text-generator")
}

fn is_ai_image_url(url: &str) -> bool {
    url.contains("browserin-img-generator")
}

fn is_ai_url(url: &str) -> bool {
    is_ai_text_url(url) || is_ai_image_url(url)
}

/// Minimal RFC 3986 component percent-encoding for the image
/// generator's `?prompt=` query parameter.
fn percent_encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn build_ai_image_url(prompt: &str) -> String {
    format!(
        "{AI_IMAGE_GENERATOR_URL}?prompt={}&count=1&auto=1",
        percent_encode_component(prompt)
    )
}

/// Short host label for AI status diagnostics (`a.b.c` from a URL).
fn ai_host_label(url: &str) -> String {
    let after_scheme = url.split("://").nth(1).unwrap_or(url);
    let host = after_scheme.split('/').next().unwrap_or(after_scheme);
    host.chars().take(48).collect()
}

/// URL for the text generator's own auto-send (`?prompt=&auto=1`):
/// the page waits for its AI plugin internally before sending.
fn build_ai_text_url(prompt: &str) -> String {
    format!(
        "{AI_TEXT_GENERATOR_URL}?prompt={}&auto=1",
        percent_encode_component(prompt)
    )
}

/// Poller injected into the hidden text-generator controller: reports
/// `browserinText` status/output changes back to the shell bridge.
const AI_TEXT_POLLER_JS: &str = r#"(function(){if(window.__brAiPoll)return;window.__brAiPoll=1;var last='';setInterval(function(){try{var bt=window.browserinText;var st=bt?bt.getStatus():'',out=bt?bt.getOutput():'';var plugin=false;try{plugin=typeof root!=='undefined'&&typeof root.generateText==='function';}catch(e){}var key=st+'|'+out+'|'+plugin;if(key!==last){last=key;if(window.chrome&&window.chrome.webview){window.chrome.webview.postMessage({kind:'roletab_ai_text_state',status:st,output:out,ready:!!bt,plugin:plugin,href:location.href,publicId:window.generatorPublicId||'',webdriver:navigator.webdriver===true});}}}catch(e){}},400);})();"#;

/// Poller injected into the hidden image-generator controller: on a
/// finished state it posts the generated data URLs to the shell.
const AI_IMAGE_POLLER_JS: &str = r#"(function(){if(window.__brAiPoll)return;window.__brAiPoll=1;var last='';function grab(){try{if(window.imgGen&&typeof window.imgGen.getImages==='function')return window.imgGen.getImages()||[];}catch(e){}try{return Array.from(document.querySelectorAll('img.generated-image')).map(function(i){return{dataUrl:i.src,src:i.src};});}catch(e){return[];}}setInterval(async function(){try{var el=document.querySelector('[data-testid="status"]');var st=el?el.dataset.state:'';if(st==='generating'){var gi=grab();if(gi.length&&gi[0].dataUrl&&gi[0].dataUrl.indexOf('data:')===0&&window.chrome&&window.chrome.webview){window.chrome.webview.postMessage({kind:'roletab_ai_image_done',status:'done',images:gi.map(function(i){return i.dataUrl||i.src||'';})});return;}}if(!st||st===last)return;last=st;var imgs=[];if(st==='done'||st==='stopped'||st==='error'){imgs=grab();var tries=0;while(!imgs.length&&tries<15){await new Promise(function(r){setTimeout(r,400);});imgs=grab();tries++;}}if(window.chrome&&window.chrome.webview){window.chrome.webview.postMessage({kind:'roletab_ai_image_state',status:st,ready:!!window.imgGen,plugin:window.__imgGenReady===true,href:location.href,publicId:window.generatorPublicId||'',webdriver:navigator.webdriver===true});if(st==='done'||st==='stopped'||st==='error'){window.chrome.webview.postMessage({kind:'roletab_ai_image_done',status:st,images:imgs.map(function(i){return i.dataUrl||i.src||'';})});}}}catch(e){}},600);})();"#;

/// Shell-driven poll script for the hidden text controller. Returns
/// a JSON string describing generator readiness + current status/
/// output. Executed periodically by the shell (Win32 timer) via
/// `execute_script_with_result`, so it does not depend on in-page
/// timers, which Chromium throttles in hidden/occluded pages.
const AI_TEXT_POLL_JS: &str = r#"(function(){try{if(!window.browserinText)return JSON.stringify({kind:'ai_text_poll',status:'',output:'',ready:false,plugin:false,href:location.href,publicId:window.generatorPublicId||'',webdriver:navigator.webdriver===true});var plugin=false;try{plugin=typeof root!=='undefined'&&typeof root.generateText==='function';}catch(e){}return JSON.stringify({kind:'ai_text_poll',status:window.browserinText.getStatus()||'',output:window.browserinText.getOutput()||'',ready:true,plugin:plugin,href:location.href,publicId:window.generatorPublicId||'',webdriver:navigator.webdriver===true});}catch(e){return JSON.stringify({kind:'ai_text_poll',status:'error',output:String(e&&e.message||e),ready:false,plugin:false,href:'',publicId:''});}})()"#;

/// Shell-driven poll script for the hidden image controller.
const AI_IMAGE_POLL_JS: &str = r#"(function(){try{var api=window.imgGen;if(!api)return JSON.stringify({kind:'ai_image_poll',status:'',ready:false,plugin:false,images:[],href:location.href,publicId:window.generatorPublicId||'',webdriver:navigator.webdriver===true});var plugin=false;try{plugin=window.__imgGenReady===true;}catch(e){}var st='';try{var el=document.querySelector('[data-testid=status]');st=el?el.dataset.state:'';}catch(e){}if(!st){try{st=api.getState().state||'';}catch(e){}}var imgs=[];if(st==='done'||st==='stopped'||st==='generating'){try{imgs=(api.getImages()||[]).map(function(i){return i.dataUrl||i.src||'';}).filter(function(s){return s.indexOf('data:')===0;});}catch(e){}}var note='';try{note=String(el?el.textContent:'').trim().slice(0,40);}catch(e){}try{note+=' |ifr:'+document.querySelectorAll('iframe.text-to-image-plugin-image-iframe').length;}catch(e){}return JSON.stringify({kind:'ai_image_poll',status:st||'',ready:true,plugin:plugin,images:imgs,note:note,href:location.href,publicId:window.generatorPublicId||'',webdriver:navigator.webdriver===true});}catch(e){return JSON.stringify({kind:'ai_image_poll',status:'error',ready:false,plugin:false,images:[],href:'',publicId:''});}})()"#;

/// Script that sends `prompt` through the text generator's public
/// `browserinText.sendPrompt` API. Executed by the shell once the
/// shell poll reports the generator's AI plugin ready.
fn ai_text_send_now_js(prompt: &str) -> String {
    let json = serde_json::to_string(prompt).unwrap_or_else(|_| "\"\"".into());
    format!("(function(){{if(window.browserinText)window.browserinText.sendPrompt({json});}})();")
}

/// Script that starts one image generation through the image
/// generator's public `imgGen.generate({prompt, count})` API.
fn ai_image_generate_js(prompt: &str) -> String {
    let json = serde_json::to_string(prompt).unwrap_or_else(|_| "\"\"".into());
    format!("(function(){{if(window.imgGen)window.imgGen.generate({{prompt:{json},count:1}});}})();")
}

fn decode_base64(s: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut vals: Vec<u32> = Vec::with_capacity(clean.len());
    for b in &clean {
        if *b == b'=' {
            break;
        }
        vals.push(val(*b)?);
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for chunk in vals.chunks(4) {
        match chunk.len() {
            4 => {
                let n = (chunk[0] << 18) | (chunk[1] << 12) | (chunk[2] << 6) | chunk[3];
                out.push((n >> 16) as u8);
                out.push((n >> 8) as u8);
                out.push(n as u8);
            }
            3 => {
                let n = (chunk[0] << 18) | (chunk[1] << 12) | (chunk[2] << 6);
                out.push((n >> 16) as u8);
                out.push((n >> 8) as u8);
            }
            2 => {
                let n = (chunk[0] << 18) | (chunk[1] << 12);
                out.push((n >> 16) as u8);
            }
            _ => return None,
        }
    }
    Some(out)
}

/// Decodes a `data:image/<kind>;base64,...` URL into bytes + file ext.
fn decode_image_data_url(s: &str) -> Option<(Vec<u8>, &'static str)> {
    let comma = s.find(',')?;
    let header = &s[..comma];
    let ext = if header.contains("jpeg") || header.contains("jpg") {
        "jpg"
    } else if header.contains("gif") {
        "gif"
    } else if header.contains("webp") {
        "webp"
    } else {
        "png"
    };
    let bytes = decode_base64(&s[comma + 1..])?;
    if bytes.is_empty() {
        return None;
    }
    Some((bytes, ext))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AiContextMode {
    Text,
    Image,
}

struct PendingAiContext {
    source_tab_id: String,
    mode: AiContextMode,
}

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

#[derive(Clone, Copy)]
enum PendingWinCmd {
    Minimize,
    ToggleMaximize,
    Close,
}

#[derive(Clone, Copy)]
struct NavLayout {
    nav_y: f32,
    nav_xs: [f32; 4],
    role_rect: LogicalRect,
    role_compact_icon_only: bool,
    omnibox_rect: LogicalRect,
    update_rect: Option<LogicalRect>,
    tool_rects: [LogicalRect; 7],
    tool_count: usize,
}

#[derive(Clone, Copy)]
struct TabStripLayout {
    bookmark_btn: LogicalRect,
    tabs_start_x: f32,
    avail_tabs_w: f32,
    tab_w: f32,
    clamped_scroll_x: f32,
    add_x: f32,
}

fn compute_tab_strip_layout(
    w_dip: f32,
    tab_h: f32,
    tab_count: usize,
    scroll_x: f32,
) -> TabStripLayout {
    let bm_w = 32.0_f32;
    let bookmark_btn = LogicalRect::new(6.0, 5.0, bm_w, (tab_h - 5.0).max(20.0));
    let tabs_start_x = 42.0_f32;
    let right_caption_w = 166.0_f32; // overflow + 3 window buttons
    let add_controls_w = 34.0_f32;
    let avail_tabs_w = (w_dip - tabs_start_x - right_caption_w - add_controls_w - 8.0).max(60.0);
    let tab_w = compute_tab_width(avail_tabs_w, tab_count);
    let total_tabs_w = tab_w * tab_count as f32;
    let max_scroll = (total_tabs_w - avail_tabs_w).max(0.0);
    let clamped_scroll_x = scroll_x.clamp(0.0, max_scroll);
    let add_x = (tabs_start_x + total_tabs_w - clamped_scroll_x).min(tabs_start_x + avail_tabs_w) + 4.0;
    TabStripLayout {
        bookmark_btn,
        tabs_start_x,
        avail_tabs_w,
        tab_w,
        clamped_scroll_x,
        add_x,
    }
}

#[derive(Clone, Copy)]
struct SplitBarRects {
    bar: LogicalRect,
    desktop_lbl: Option<LogicalRect>,
    desktop_btn: LogicalRect,
    sync_scroll_btn: LogicalRect,
    sync_input_btn: LogicalRect,
    sync_click_btn: LogicalRect,
    mobile_ua_btn: LogicalRect,
    mobile_lbl: Option<LogicalRect>,
    mobile_btn: LogicalRect,
    close_btn: LogicalRect,
}

fn split_rect_to_logical(r: SplitRect) -> LogicalRect {
    LogicalRect::new(r.x, r.y, r.w, r.h)
}

fn stage_rect_to_logical(r: StageRect) -> LogicalRect {
    LogicalRect::new(r.x, r.y, r.w, r.h)
}

fn compute_mobile_sim_stage_container(vp: LogicalRect, drawer: Option<DrawerTab>) -> StageRect {
    match drawer {
        Some(DrawerTab::Bookmarks) => {
            let eff_w = (vp.w - DRAWER_WIDTH_DIP).max(260.0);
            let dw = (vp.w - eff_w).max(0.0);
            StageRect::new(vp.x + dw, vp.y, eff_w, vp.h)
        }
        Some(_) => {
            let eff_w = (vp.w - DRAWER_WIDTH_DIP).max(260.0);
            StageRect::new(vp.x, vp.y, eff_w, vp.h)
        }
        None => StageRect::new(vp.x, vp.y, vp.w, vp.h),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MobileSimDropdownKind {
    Device,
    Orientation,
    UaMode,
    ColorScheme,
    Zoom,
    Keyboard,
    GeoPreset,
    GeoRadius,
}

fn logical_to_px_rect(r: LogicalRect, dpi: u32) -> RECT {
    RECT {
        left: dip_to_px(r.x, dpi),
        top: dip_to_px(r.y, dpi),
        right: dip_to_px(r.x + r.w, dpi),
        bottom: dip_to_px(r.y + r.h, dpi),
    }
}

fn compute_split_bar_rects(bar_sr: SplitRect) -> SplitBarRects {
    let bar = split_rect_to_logical(bar_sr);
    let cy = bar.y + (bar.h - 24.0) * 0.5;
    let right = bar.x + bar.w;
    let close_btn = LogicalRect::new((right - 30.0).max(bar.x + 8.0), cy, 24.0, 24.0);
    let mobile_btn = LogicalRect::new((close_btn.x - 78.0).max(bar.x + 8.0), cy, 72.0, 24.0);
    let show_labels = bar.w >= 860.0;
    let mobile_lbl = if show_labels {
        Some(LogicalRect::new(mobile_btn.x - 46.0, bar.y, 42.0, bar.h))
    } else {
        None
    };
    let right_limit = mobile_lbl.map(|r| r.x).unwrap_or(mobile_btn.x) - 6.0;

    let mut x = bar.x + 10.0;
    let desktop_lbl = if show_labels {
        let r = LogicalRect::new(x, bar.y, 48.0, bar.h);
        x += 50.0;
        Some(r)
    } else {
        None
    };
    let desktop_w: f32 = if bar.w >= 540.0 { 118.0 } else { 96.0 };
    let desktop_btn = LogicalRect::new(x, cy, desktop_w.min((right_limit - x).max(40.0)), 24.0);
    x = desktop_btn.x + desktop_btn.w + 6.0;

    let take_slot = |cur_x: &mut f32, want: f32, min_vis: f32| -> LogicalRect {
        let w = (right_limit - *cur_x).clamp(0.0, want);
        if w < min_vis {
            return LogicalRect::new(*cur_x, cy, 0.0, 24.0);
        }
        let r = LogicalRect::new(*cur_x, cy, w, 24.0);
        *cur_x += w + 6.0;
        r
    };

    let sync_scroll_btn = take_slot(&mut x, 88.0, 70.0);
    let sync_input_btn = take_slot(&mut x, 86.0, 68.0);
    let sync_click_btn = take_slot(&mut x, 84.0, 66.0);
    let mobile_ua_btn = take_slot(&mut x, 84.0, 66.0);

    SplitBarRects {
        bar,
        desktop_lbl,
        desktop_btn,
        sync_scroll_btn,
        sync_input_btn,
        sync_click_btn,
        mobile_ua_btn,
        mobile_lbl,
        mobile_btn,
        close_btn,
    }
}

/// Draws hardware-styled Monitor (left) and Smartphone (right) mockup frames around the
/// responsive split WebView viewports using native Direct2D primitives.
fn draw_split_device_frames(rt: &ID2D1HwndRenderTarget, pal: &ThemePalette, sl: &SplitLayout) {
    let stage_bg = if pal.is_dark {
        d2d_rgb(19, 21, 26)
    } else {
        d2d_rgb(232, 236, 242)
    };
    let bezel_bg = if pal.is_dark {
        d2d_rgb(33, 37, 46)
    } else {
        d2d_rgb(34, 38, 48)
    };
    let bezel_rim = if pal.is_dark {
        d2d_rgb(66, 74, 92)
    } else {
        d2d_rgb(78, 86, 104)
    };
    let screen_rim = d2d_rgb(12, 14, 18);

    // Unified studio backdrop
    let mon_stage = split_rect_to_logical(sl.monitor.stage);
    let div_r = split_rect_to_logical(sl.divider);
    let ph_stage = split_rect_to_logical(sl.phone.stage);
    fill_rect(rt, mon_stage, stage_bg);
    fill_rect(rt, div_r, stage_bg);
    fill_rect(rt, ph_stage, stage_bg);
    let div_x = div_r.x + div_r.w * 0.5;
    draw_line(rt, div_x, div_r.y, div_x, div_r.y + div_r.h, 1.0, pal.border);

    // ---- Desktop Monitor Frame ----
    let bezel = split_rect_to_logical(sl.monitor.bezel);
    let chin = split_rect_to_logical(sl.monitor.chin);
    let desktop_scr = split_rect_to_logical(sl.desktop);

    // Outer monitor bezel (standless, flush-aligned with smartphone chassis)
    fill_rounded(rt, bezel, 10.0, bezel_bg);
    draw_rounded(rt, bezel, 10.0, 1.25, bezel_rim);

    // Tiny webcam pinhole centered in top bezel
    let cam_dot = LogicalRect::new(bezel.x + bezel.w * 0.5 - 2.0, bezel.y + 2.2, 4.0, 4.0);
    fill_rounded(rt, cam_dot, 2.0, d2d_rgb(18, 22, 30));

    // Inner display cutout stroke around desktop WebView
    draw_rect_outline(rt, desktop_scr, screen_rim);

    // Monitor bottom chin separator + brand mark + static power LED
    draw_line(rt, bezel.x + 2.0, chin.y, bezel.x + bezel.w - 2.0, chin.y, 1.0, d2d_rgb(52, 58, 72));
    let brand_bar = LogicalRect::new(bezel.x + bezel.w * 0.5 - 12.0, chin.y + chin.h * 0.5 - 1.25, 24.0, 2.5);
    fill_rounded(rt, brand_bar, 1.25, d2d_rgb(76, 84, 102));
    let power_led = LogicalRect::new(chin.x + chin.w - 14.0, chin.y + chin.h * 0.5 - 2.0, 4.0, 4.0);
    fill_rounded(rt, power_led, 2.0, pal.ok);

    // ---- Mobile Smartphone Frame ----
    let chassis = split_rect_to_logical(sl.phone.chassis);
    let mobile_scr = split_rect_to_logical(sl.mobile);
    let island = split_rect_to_logical(sl.phone.island);
    let home_bar = split_rect_to_logical(sl.phone.home_bar);
    let side_pwr = split_rect_to_logical(sl.phone.side_power);
    let side_vu = split_rect_to_logical(sl.phone.side_vol_up);
    let side_vd = split_rect_to_logical(sl.phone.side_vol_dn);

    let side_btn_col = d2d_rgb(68, 76, 94);
    fill_rounded(rt, side_pwr, 1.25, side_btn_col);
    fill_rounded(rt, side_vu, 1.25, side_btn_col);
    fill_rounded(rt, side_vd, 1.25, side_btn_col);

    // Phone chassis (radius 14px <= 15px limit)
    fill_rounded(rt, chassis, 14.0, bezel_bg);
    draw_rounded(rt, chassis, 14.0, 1.5, bezel_rim);

    // Dynamic island + front camera lens
    fill_rounded(rt, island, 4.5, d2d_rgb(13, 15, 20));
    draw_rounded(rt, island, 4.5, 1.0, d2d_rgb(50, 56, 70));
    let lens_outer = LogicalRect::new(sl.phone.camera_x - 2.4, sl.phone.camera_y - 2.4, 4.8, 4.8);
    fill_rounded(rt, lens_outer, 2.4, d2d_rgb(30, 38, 56));
    let lens_glint = LogicalRect::new(sl.phone.camera_x - 1.0, sl.phone.camera_y - 1.0, 2.0, 2.0);
    fill_rounded(rt, lens_glint, 1.0, d2d_rgb(90, 118, 170));

    // Inner display cutout stroke around mobile WebView
    draw_rect_outline(rt, mobile_scr, screen_rim);

    // Subtle bottom home gesture indicator bar
    fill_rounded(rt, home_bar, 2.0, d2d_rgb(104, 114, 134));
}

#[allow(clippy::too_many_arguments)]
fn draw_mobile_sim_stage(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: &ThemePalette,
    hover: Option<(f32, f32)>,
    tab: &LocalTab,
    msl: &MobileStageLayout,
    is_blank: bool,
    hits: &mut Vec<HitZone>,
    tooltips: &mut Vec<TooltipZone>,
) {
    let stage_bg = if pal.is_dark {
        d2d_rgb(19, 21, 26)
    } else {
        d2d_rgb(232, 236, 242)
    };
    let bezel_bg = d2d_rgb(33, 37, 46);
    let bezel_rim = if pal.is_dark {
        d2d_rgb(66, 74, 92)
    } else {
        d2d_rgb(78, 86, 104)
    };
    let screen_rim = d2d_rgb(12, 14, 18);

    let bg_r = stage_rect_to_logical(msl.stage_bg);
    let pill_r = stage_rect_to_logical(msl.pill_bar);
    let chassis_r = stage_rect_to_logical(msl.chassis);
    let wv_r = stage_rect_to_logical(msl.webview);
    let home_r = stage_rect_to_logical(msl.home_bar);
    let panel_r = stage_rect_to_logical(msl.control_panel);

    fill_rect(rt, bg_r, stage_bg);

    // Top compact status pill above device frame (real viewport dimensions & DPR)
    fill_rounded(rt, pill_r, 8.0, pal.surface_bg);
    draw_rounded(rt, pill_r, 8.0, 1.0, pal.border);
    let dpr_lbl = if (msl.dpr - msl.dpr.round()).abs() < 0.05 {
        format!("{:.1}", msl.dpr)
    } else {
        format!("{:.3}", msl.dpr).trim_end_matches('0').to_string()
    };
    let pill_txt = format!(
        "{} | {} x {} | DPR {} | {}%",
        tab.mobile_sim.preset_label(),
        msl.viewport_w,
        msl.viewport_h,
        dpr_lbl,
        (msl.effective_scale * 100.0).round() as u32
    );
    draw_text(rt, &f.ui_11, &pill_txt, pill_r, pal.text_main, TextAlign::Center);

    // Phone chassis (radius 14px <= 15px limit)
    fill_rounded(rt, chassis_r, 14.0, bezel_bg);
    draw_rounded(rt, chassis_r, 14.0, 1.5, bezel_rim);
    if let Some(notch_sr) = msl.notch {
        let notch_r = stage_rect_to_logical(notch_sr);
        fill_rounded(rt, notch_r, 5.0, d2d_rgb(13, 15, 20));
        draw_rounded(rt, notch_r, 5.0, 1.0, d2d_rgb(50, 56, 70));
    }
    fill_rounded(rt, home_r, 2.0, d2d_rgb(104, 114, 134));

    if is_blank {
        fill_rect(rt, wv_r, pal.toolbar_bg);
        let cx = wv_r.x + wv_r.w * 0.5;
        let cy = wv_r.y + wv_r.h * 0.5 - 24.0;
        draw_icon(
            f,
            rt,
            IconKind::Smartphone,
            LogicalRect::new(cx - 20.0, cy - 32.0, 40.0, 32.0),
            24.0,
            pal.accent,
        );
        draw_text(
            rt,
            &f.ui_12_bold,
            "Siap Uji Mobile",
            LogicalRect::new(wv_r.x + 12.0, cy + 6.0, (wv_r.w - 24.0).max(40.0), 20.0),
            pal.text_main,
            TextAlign::Center,
        );
        draw_text(
            rt,
            &f.ui_11,
            "Ketik URL di Address Bar",
            LogicalRect::new(wv_r.x + 12.0, cy + 28.0, (wv_r.w - 24.0).max(40.0), 18.0),
            pal.text_muted,
            TextAlign::Center,
        );
        let btn_w = (wv_r.w - 32.0).clamp(96.0, 136.0);
        let go_btn = LogicalRect::new(cx - btn_w * 0.5, cy + 54.0, btn_w, 28.0);
        if go_btn.y + go_btn.h <= wv_r.y + wv_r.h - 6.0 {
            let hov = hover.is_some_and(|(hx, hy)| go_btn.contains(hx, hy));
            fill_rounded(rt, go_btn, 8.0, if hov { pal.hover_overlay } else { pal.surface_bg });
            draw_rounded(rt, go_btn, 8.0, 1.0, pal.border);
            draw_text(rt, &f.ui_11, "Fokus URL", go_btn, pal.text_main, TextAlign::Center);
            hits.push(HitZone {
                rect: go_btn,
                action: HitAction::FocusOmnibox,
                in_caption_bar: false,
            });
        }
    }
    draw_rect_outline(rt, wv_r, screen_rim);

    // Realistic visual Virtual Keyboard at bottom of screen cutout when active
    if let Some(kb_sr) = msl.keyboard {
        let kb_r = stage_rect_to_logical(kb_sr);
        let kb_bg = if pal.is_dark { d2d_rgb(28, 31, 38) } else { d2d_rgb(212, 217, 225) };
        let key_bg = if pal.is_dark { d2d_rgb(56, 61, 74) } else { d2d_rgb(248, 250, 252) };
        fill_rect(rt, kb_r, kb_bg);
        draw_line(rt, kb_r.x, kb_r.y, kb_r.x + kb_r.w, kb_r.y, 1.0, pal.border);

        let top_lbl_h = if kb_r.h >= 72.0 { 16.0 } else { 0.0 };
        if top_lbl_h > 0.0 {
            draw_text(
                rt,
                &f.ui_11,
                "Virtual Keyboard - 280px",
                LogicalRect::new(kb_r.x + 6.0, kb_r.y + 2.0, kb_r.w - 12.0, 14.0),
                pal.text_muted,
                TextAlign::Center,
            );
        }
        let rows_top = kb_r.y + top_lbl_h + 4.0;
        let rows_avail = (kb_r.h - top_lbl_h - 8.0).max(16.0);
        let row_h = ((rows_avail - 9.0) / 4.0).max(4.0);
        for (ri, cols) in [10usize, 9, 7, 3].into_iter().enumerate() {
            let ry = rows_top + ri as f32 * (row_h + 3.0);
            if ry + row_h > kb_r.y + kb_r.h - 2.0 {
                break;
            }
            let row_pad = if ri == 1 { 10.0 } else if ri == 2 { 22.0 } else { 6.0 };
            let uw = (kb_r.w - row_pad * 2.0).max(20.0);
            let gap = 3.0_f32;
            if ri == 3 {
                let side_w = (uw * 0.22).max(16.0);
                let space_w = (uw - side_w * 2.0 - gap * 2.0).max(24.0);
                let k1 = LogicalRect::new(kb_r.x + row_pad, ry, side_w, row_h);
                let k2 = LogicalRect::new(k1.x + k1.w + gap, ry, space_w, row_h);
                let k3 = LogicalRect::new(k2.x + k2.w + gap, ry, side_w, row_h);
                for kr in [k1, k2, k3] {
                    fill_rounded(rt, kr, 3.0, key_bg);
                }
            } else {
                let kw = ((uw - gap * (cols.saturating_sub(1) as f32)) / cols as f32).max(4.0);
                for ci in 0..cols {
                    let kr = LogicalRect::new(kb_r.x + row_pad + ci as f32 * (kw + gap), ry, kw, row_h);
                    fill_rounded(rt, kr, 3.0, key_bg);
                }
            }
        }
        draw_rect_outline(rt, kb_r, screen_rim);
    }

    // ---- Inline Control Panel beside Device Frame ----
    fill_rounded(rt, panel_r, 12.0, pal.panel_bg);
    draw_rounded(rt, panel_r, 12.0, 1.0, pal.border);

    let pad = 12.0_f32;
    let inner_x = panel_r.x + pad;
    let inner_w = (panel_r.w - pad * 2.0).max(80.0);
    let mut y = panel_r.y + 10.0;

    // Header row
    let close_btn = LogicalRect::new(inner_x + inner_w - 26.0, y, 26.0, 26.0);
    let rot_btn = LogicalRect::new(close_btn.x - 30.0, y, 26.0, 26.0);
    let kb_btn = LogicalRect::new(rot_btn.x - 30.0, y, 26.0, 26.0);
    draw_icon(
        f,
        rt,
        IconKind::Smartphone,
        LogicalRect::new(inner_x, y + 3.0, 18.0, 20.0),
        15.0,
        pal.accent,
    );
    draw_text(
        rt,
        &f.ui_12_bold,
        "Mobile Sim",
        LogicalRect::new(inner_x + 22.0, y, (kb_btn.x - inner_x - 26.0).max(40.0), 26.0),
        pal.text_main,
        TextAlign::Left,
    );
    for (br, ico, active_flag, act, tip_k, tip_t) in [
        (kb_btn, IconKind::Keyboard, tab.mobile_sim.virtual_keyboard, HitAction::MobileSimToggleKeyboard, "msim_kb", "Tampilkan / Sembunyikan Virtual Keyboard"),
        (rot_btn, IconKind::RotateCw, false, HitAction::MobileSimRotate, "msim_rot", "Putar Portrait / Landscape"),
        (close_btn, IconKind::Xmark, false, HitAction::MobileSimClose, "msim_close", "Tutup Mobile Sim"),
    ] {
        let hov = hover.is_some_and(|(hx, hy)| br.contains(hx, hy));
        if active_flag || hov {
            fill_rounded(rt, br, 6.0, pal.hover_overlay);
        }
        draw_icon(f, rt, ico, br, 13.0, if active_flag { pal.accent } else { pal.text_main });
        hits.push(HitZone { rect: br, action: act, in_caption_bar: false });
        tooltips.push(TooltipZone {
            rect: br,
            key: tip_k,
            text: tip_t.into(),
            warning_title: None,
        });
    }
    y += 30.0;
    draw_line(rt, panel_r.x + 1.0, y, panel_r.x + panel_r.w - 1.0, y, 1.0, pal.border);
    y += 8.0;

    let panel_bottom = panel_r.y + panel_r.h;
    let draw_dd_row = |cur_y: &mut f32,
                       label: &str,
                       value: &str,
                       kind: MobileSimDropdownKind,
                       hits: &mut Vec<HitZone>| {
        if *cur_y + 25.0 > panel_bottom - 6.0 {
            return;
        }
        let lbl_w = (inner_w * 0.40).clamp(68.0, 102.0);
        let btn_w = (inner_w - lbl_w - 6.0).max(70.0);
        let lbl_r = LogicalRect::new(inner_x, *cur_y, lbl_w, 24.0);
        let btn_r = LogicalRect::new(inner_x + lbl_w + 6.0, *cur_y, btn_w, 24.0);
        draw_text(rt, &f.ui_11, label, lbl_r, pal.text_muted, TextAlign::Left);
        let hov = hover.is_some_and(|(hx, hy)| btn_r.contains(hx, hy));
        fill_rounded(rt, btn_r, 6.0, if hov { pal.hover_overlay } else { pal.surface_bg });
        draw_rounded(rt, btn_r, 6.0, 1.0, pal.border);
        draw_text(
            rt,
            &f.ui_11,
            value,
            LogicalRect::new(btn_r.x + 8.0, btn_r.y, (btn_r.w - 24.0).max(20.0), btn_r.h),
            pal.text_main,
            TextAlign::Left,
        );
        draw_icon(
            f,
            rt,
            IconKind::ChevronDown,
            LogicalRect::new(btn_r.x + btn_r.w - 18.0, btn_r.y, 14.0, btn_r.h),
            10.0,
            pal.text_muted,
        );
        hits.push(HitZone {
            rect: btn_r,
            action: HitAction::MobileSimDropdown(kind, btn_r),
            in_caption_bar: false,
        });
        *cur_y += 28.0;
    };

    let draw_action_btn = |rect: LogicalRect,
                           text: &str,
                           primary: bool,
                           act: HitAction,
                           hits: &mut Vec<HitZone>| {
        if rect.y + rect.h > panel_bottom - 6.0 {
            return;
        }
        let hov = hover.is_some_and(|(hx, hy)| rect.contains(hx, hy));
        let bg = if primary {
            pal.accent
        } else if hov {
            pal.hover_overlay
        } else {
            pal.surface_bg
        };
        let fg = if primary { contrast_fg(pal.accent) } else { pal.text_main };
        fill_rounded(rt, rect, 8.0, bg);
        if !primary {
            draw_rounded(rt, rect, 8.0, 1.0, pal.border);
        }
        draw_text(rt, &f.ui_11, text, rect, fg, TextAlign::Center);
        hits.push(HitZone {
            rect,
            action: act,
            in_caption_bar: false,
        });
    };

    // Global page reload button positioned above tool sections
    if y + 26.0 <= panel_bottom - 6.0 {
        draw_action_btn(
            LogicalRect::new(inner_x, y, inner_w, 26.0),
            "Reload Halaman",
            true,
            HitAction::MobileSimReload,
            hits,
        );
        y += 32.0;
    }
    if y + 8.0 <= panel_bottom - 6.0 {
        draw_line(rt, inner_x, y, inner_x + inner_w, y, 1.0, pal.border);
        y += 8.0;
    }

    if y + 18.0 <= panel_bottom - 6.0 {
        draw_text(
            rt,
            &f.ui_12_bold,
            "Perangkat & Tampilan",
            LogicalRect::new(inner_x, y, inner_w, 18.0),
            pal.text_main,
            TextAlign::Left,
        );
        y += 20.0;
    }

    draw_dd_row(&mut y, "Perangkat", tab.mobile_sim.preset_label(), MobileSimDropdownKind::Device, hits);
    draw_dd_row(&mut y, "Orientasi", tab.mobile_sim.orientation.label(), MobileSimDropdownKind::Orientation, hits);
    draw_dd_row(&mut y, "User-Agent", tab.mobile_sim.ua_mode.label(), MobileSimDropdownKind::UaMode, hits);
    draw_dd_row(&mut y, "Skema Warna", tab.mobile_sim.color_scheme.label(), MobileSimDropdownKind::ColorScheme, hits);
    draw_dd_row(&mut y, "Skala Zoom", tab.mobile_sim.zoom_mode.label(), MobileSimDropdownKind::Zoom, hits);
    draw_dd_row(
        &mut y,
        "Keyboard",
        if tab.mobile_sim.virtual_keyboard { "Tampil" } else { "Tersembunyi" },
        MobileSimDropdownKind::Keyboard,
        hits,
    );

    let half_w = ((inner_w - 6.0) * 0.5).max(56.0);
    if y + 26.0 <= panel_bottom - 6.0 {
        draw_action_btn(
            LogicalRect::new(inner_x, y, half_w, 26.0),
            "Atur Custom",
            false,
            HitAction::MobileSimOpenCustomDevice,
            hits,
        );
        draw_action_btn(
            LogicalRect::new(inner_x + half_w + 6.0, y, inner_w - half_w - 6.0, 26.0),
            "Putar Layar",
            false,
            HitAction::MobileSimRotate,
            hits,
        );
        y += 32.0;
    }

    if y + 8.0 <= panel_bottom - 6.0 {
        draw_line(rt, inner_x, y, inner_x + inner_w, y, 1.0, pal.border);
        y += 8.0;
    }

    // Section: Lokasi GPS (Latitude / Longitude)
    if y + 18.0 <= panel_bottom - 6.0 {
        draw_icon(
            f,
            rt,
            IconKind::MapPin,
            LogicalRect::new(inner_x, y + 1.0, 16.0, 16.0),
            13.0,
            pal.accent,
        );
        draw_text(
            rt,
            &f.ui_12_bold,
            "Lokasi GPS",
            LogicalRect::new(inner_x + 20.0, y, inner_w - 20.0, 18.0),
            pal.text_main,
            TextAlign::Left,
        );
        y += 20.0;
    }

    draw_dd_row(&mut y, "Lokasi", tab.mobile_sim.geo.preset.label(), MobileSimDropdownKind::GeoPreset, hits);
    draw_dd_row(&mut y, "Radius Acak", tab.mobile_sim.geo.random_radius.label(), MobileSimDropdownKind::GeoRadius, hits);

    if y + 24.0 <= panel_bottom - 6.0 {
        let coords_r = LogicalRect::new(inner_x, y, inner_w, 22.0);
        fill_rounded(rt, coords_r, 6.0, pal.omnibox_bg);
        draw_rounded(rt, coords_r, 6.0, 1.0, pal.border);
        draw_text(
            rt,
            &f.ui_11,
            &tab.mobile_sim.geo.summary_text(),
            LogicalRect::new(coords_r.x + 8.0, coords_r.y, (coords_r.w - 16.0).max(20.0), coords_r.h),
            if tab.mobile_sim.geo.is_overriding() { pal.text_main } else { pal.text_muted },
            TextAlign::Left,
        );
        y += 28.0;
    }

    if y + 26.0 <= panel_bottom - 6.0 {
        draw_action_btn(
            LogicalRect::new(inner_x, y, half_w, 26.0),
            "Atur Koordinat",
            false,
            HitAction::MobileSimOpenCustomCoords,
            hits,
        );
        draw_action_btn(
            LogicalRect::new(inner_x + half_w + 6.0, y, inner_w - half_w - 6.0, 26.0),
            "Acak Lokasi",
            tab.mobile_sim.geo.is_overriding(),
            HitAction::MobileSimRandomizeGeo,
            hits,
        );
        y += 32.0;
    }

    if tab.mobile_sim.geo.is_overriding() && y + 26.0 <= panel_bottom - 6.0 {
        draw_action_btn(
            LogicalRect::new(inner_x, y, inner_w, 26.0),
            "Reset Lokasi",
            false,
            HitAction::MobileSimResetGeo,
            hits,
        );
    }
}

fn draw_rect_outline(rt: &ID2D1HwndRenderTarget, r: LogicalRect, color: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F) {
    draw_rounded(rt, r, 0.0, 1.0, color);
}

fn is_blank_url(url: &str) -> bool {
    let s = url.trim();
    s.is_empty() || s.eq_ignore_ascii_case("about:blank")
}

fn palette_bg_rgb(palette: &ThemePalette) -> (u8, u8, u8) {
    (
        (palette.toolbar_bg.r * 255.0).round().clamp(0.0, 255.0) as u8,
        (palette.toolbar_bg.g * 255.0).round().clamp(0.0, 255.0) as u8,
        (palette.toolbar_bg.b * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

fn compute_omnibox_adblock_chip_w(omni_w: f32, enabled: bool, show_count: bool) -> f32 {
    if !enabled || omni_w <= 190.0 {
        0.0
    } else if show_count {
        48.0
    } else {
        28.0
    }
}

fn compute_nav_layout(
    w_dip: f32,
    tab_h: f32,
    bar_h: f32,
    role_name_w: f32,
    has_update: bool,
    mode: AppMode,
) -> NavLayout {
    let tight = w_dip < 560.0;
    let nav_y = tab_h + (bar_h - 28.0) * 0.5;
    let nav_xs = if tight {
        [6.0, 34.0, 62.0, 90.0]
    } else {
        [8.0, 38.0, 68.0, 98.0]
    };
    let role_x = if tight { 120.0 } else { 132.0 };
    let role_compact_icon_only = w_dip < 500.0;
    let role_w = if role_compact_icon_only {
        28.0
    } else if w_dip < 640.0 {
        (role_name_w + 30.0).clamp(58.0, 86.0)
    } else {
        (role_name_w + 34.0).clamp(70.0, 128.0)
    };
    let role_rect = LogicalRect::new(role_x, nav_y + 2.0, role_w, 24.0);

    let (tool_size, tool_step, right_margin) = if tight {
        (24.0_f32, 26.0_f32, 6.0_f32)
    } else {
        (28.0_f32, 30.0_f32, 8.0_f32)
    };
    // 5 base tools + AI assistant (first slot) + optional dev toolbox.
    let tool_count: usize = if feature_allowed_in_mode(mode, DevFeature::DeveloperToolbox) {
        7
    } else {
        6
    };
    let tool_block_w = tool_step * (tool_count.saturating_sub(1) as f32) + tool_size + right_margin;
    let rx_start = (w_dip - tool_block_w).max(role_x + role_w + 56.0);
    let tool_y = tab_h + (bar_h - tool_size) * 0.5;
    let mut tool_rects = [LogicalRect::new(0.0, 0.0, 0.0, 0.0); 7];
    for (i, slot) in tool_rects.iter_mut().take(tool_count).enumerate() {
        *slot = LogicalRect::new(rx_start + i as f32 * tool_step, tool_y, tool_size, tool_size);
    }

    let (update_rect, right_edge) = if has_update && w_dip >= 680.0 {
        (
            Some(LogicalRect::new(rx_start - 74.0, nav_y + 2.0, 68.0, 24.0)),
            rx_start - 80.0,
        )
    } else {
        (None, rx_start - 6.0)
    };

    let omni_x = role_x + role_w + 8.0;
    let omni_w = (right_edge - omni_x).max(48.0);
    let omnibox_rect = LogicalRect::new(omni_x, nav_y, omni_w, 28.0);

    NavLayout {
        nav_y,
        nav_xs,
        role_rect,
        role_compact_icon_only,
        omnibox_rect,
        update_rect,
        tool_rects,
        tool_count,
    }
}

#[derive(Clone)]
struct HitZone {
    rect: LogicalRect,
    action: HitAction,
    in_caption_bar: bool,
}

#[derive(Clone)]
struct TooltipZone {
    rect: LogicalRect,
    key: &'static str,
    text: String,
    warning_title: Option<&'static str>,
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

enum MenuContext {
    RolePicker(Vec<(String, String, bool)>),
    TabOverflow,
    TabContext(String),
    ProfileActions(String),
    BookmarkActions(String),
    DownloadItemActions { id: String, is_torrent: bool },
    PasswordPrompt(PendingPasswordSave),
    DevToolsPicker(String),
    DrawerDropdown(DropdownKind),
    MobileSimDropdown(MobileSimDropdownKind),
    AdblockQuick,
}

#[derive(Clone)]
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

fn compute_viewport_rect_dip(w_dip: f32, h_dip: f32, top_h_dip: f32, is_fullscreen: bool) -> LogicalRect {
    if is_fullscreen {
        LogicalRect::new(0.0, 0.0, w_dip.max(100.0), h_dip.max(80.0))
    } else {
        LogicalRect::new(0.0, top_h_dip, w_dip.max(100.0), (h_dip - top_h_dip).max(80.0))
    }
}

/// Resolves Dual-View visibility when one of the split panes enters HTML5 DOM fullscreen.
fn resolve_split_fullscreen_visibility(
    desktop_key: &str,
    mobile_key: &str,
    tab_visible: bool,
    html_fullscreen_ctrl: Option<&str>,
) -> (bool, bool, bool) {
    match html_fullscreen_ctrl {
        Some(fs) if fs == desktop_key => (tab_visible, false, false),
        Some(fs) if fs == mobile_key => (false, tab_visible, false),
        _ => (tab_visible, tab_visible, true),
    }
}

static REG_MAIN: OnceLock<()> = OnceLock::new();

pub struct WindowBundle {
    pub hwnd: HWND,
    pub edit_colors: std::cell::Cell<(windows::Win32::Foundation::COLORREF, windows::Win32::Foundation::COLORREF, HBRUSH)>,
    pub state: Rc<RefCell<BrowserWindow>>,
}

pub struct BrowserWindow {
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

#[derive(Clone)]
enum PendingModal {
    ClearHistory { profile_id: String, profile_name: String },
    ClearDownloads,
    CreateProfile,
    EditProfile(String),
    EditProfileDns { profile_id: String, force_custom: bool },
    EditProfileProxy { profile_id: String, force_mode: Option<ProxyMode> },
    EditTorrentProxy,
    LockSetup(Option<String>),
    LockChange(Option<String>),
    LockDisable(Option<String>),
    AddAdblockWhitelist(Option<String>),
    CustomSoundVolume { init_val: String, error: Option<String> },
    AddCredential(String),
    ImportProfile,
    ExportProfile(String),
    ImportBookmarksHtml,
    ExportBookmarksHtml,
    BookmarkUpsert {
        edit_id: Option<String>,
        title: String,
        url: String,
        folder: String,
        target_profile_id: Option<String>,
        profile_only: bool,
        favicon_url: Option<String>,
    },
    ClearProfileCache(String),
    ClearAllCache,
    ClearProfileData(String),
    DeleteProfile(String),
    PickDownloadsDir,
    DownloadUrl { init_url: String, error: Option<String> },
    AddTorrent { init_input: String, error: Option<String> },
    ConfirmTorrentMagnet {
        uri: String,
        profile_id: String,
        profile_name: String,
        profile_color: String,
        is_ephemeral: bool,
        save_dir: PathBuf,
        proxy_url: Option<String>,
    },
    ConfirmTorrentBytes {
        bytes: Vec<u8>,
        source_url: String,
        profile_id: String,
        profile_name: String,
        profile_color: String,
        is_ephemeral: bool,
        save_dir: PathBuf,
        proxy_url: Option<String>,
    },
    ConfirmDeleteDownloadFromDisk {
        id: String,
        is_torrent: bool,
        name: String,
        path: String,
    },
    InfoNotice {
        title: String,
        message: String,
    },
    ConfirmSyncClick(String),
    ConfirmDefaultBrowserUnregister,
    ConfirmDeletePassword {
        profile_id: String,
        entry_id: String,
        origin: String,
        username: String,
    },
    MobileCustomDevice(String),
    MobileCustomCoords(String),
    RestoreSession { session: SavedSession },
}

/// A regular tab captured at close time for Ctrl+Shift+T reopen (item 15).
#[derive(Debug, Clone)]
struct ClosedTab {
    profile_id: String,
    url: String,
    title: String,
    is_pinned: bool,
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn unix_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn local_utc_offset_secs() -> i64 {
    use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    unsafe {
        let mut tzi = TIME_ZONE_INFORMATION::default();
        let state = GetTimeZoneInformation(&mut tzi);
        let bias_mins = match state {
            1 => tzi.Bias + tzi.StandardBias,
            2 => tzi.Bias + tzi.DaylightBias,
            _ => tzi.Bias,
        };
        -i64::from(bias_mins) * 60
    }
}

pub fn create_browser_window(
    core: Arc<CoreContext>,
    webview2_version: String,
    factories: Rc<D2dFactorySet>,
    init_profile_key: String,
    init_ephemeral: bool,
    init_url: Option<String>,
) -> Rc<WindowBundle> {
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None).unwrap_or_default().into() };
    REG_MAIN.get_or_init(|| unsafe {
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
            lpfnWndProc: Some(main_wnd_proc),
            hInstance: hinst,
            hIcon: icon_big,
            hIconSm: icon_sm,
            hCursor: arrow_cursor(),
            lpszClassName: w!("BrowserinMainWindow"),
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });

    let prefs = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let palette = palette_for(&prefs.theme, prefs.accent_color.as_deref());
    let (tx, rx) = mpsc::channel();

    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("BrowserinMainWindow"),
            w!("Browserin"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_VISIBLE,
            100,
            60,
            1360,
            860,
            None,
            None,
            Some(hinst),
            None,
        )
        .expect("Gagal membuat window Browserin")
    };

    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let edit_brush = unsafe { CreateSolidBrush(palette.omnibox_bg_ref) };
    let edit_font = create_ui_font(dpi, 14.0);

    let mk_edit = |subclass_id: usize| unsafe {
        let ed = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            0,
            0,
            10,
            10,
            Some(hwnd),
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default();
        SendMessageW(ed, WM_SETFONT, Some(WPARAM(edit_font.0 as usize)), Some(LPARAM(1)));
        let _ = SetWindowSubclass(ed, Some(edit_subclass_proc), subclass_id, hwnd.0 as usize);
        ed
    };

    let url_edit = mk_edit(1);
    let find_edit = mk_edit(2);
    let lock_edit = unsafe {
        let style = WS_CHILD
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                (ES_AUTOHSCROLL | ES_PASSWORD | ES_CENTER) as u32,
            );
        let ed = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            style,
            0,
            0,
            10,
            10,
            Some(hwnd),
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default();
        SendMessageW(ed, WM_SETFONT, Some(WPARAM(edit_font.0 as usize)), Some(LPARAM(1)));
        let _ = SetWindowSubclass(ed, Some(edit_subclass_proc), 3, hwnd.0 as usize);
        ed
    };
    let startup_locked = core.lock.is_locked();
    unsafe {
        let _ = ShowWindow(if startup_locked { lock_edit } else { url_edit }, SW_SHOW);
        if startup_locked {
            let _ = SetFocus(Some(lock_edit));
        }
    }

    let popup = FloatingPopup::new(hwnd, tx.clone(), factories.clone(), palette);
    let drawer_win = FloatingDrawer::new(hwnd, tx.clone(), factories.clone(), palette);
    let initial_downloads = core.downloads.list();
    let initial_torrents = core.torrents.snapshot_tasks();

    let win = Rc::new(RefCell::new(BrowserWindow {
        hwnd,
        core,
        webview2_version,
        factories,
        rt: RefCell::new(None),
        app_icon: RefCell::new(None),
        palette,
        edit_brush: std::cell::Cell::new(edit_brush),
        edit_font: std::cell::Cell::new(edit_font),
        url_edit,
        find_edit,
        lock_edit,
        lock_error: None,
        pending_startup_tab: None,
        tx,
        rx,
        env_cache: Rc::new(EnvCache::new()),
        controllers: Rc::new(RefCell::new(HashMap::new())),
        popup,
        drawer_win,
        menu_ctx: None,
        tabs: Vec::new(),
        active_tab_id: None,
        downloads: initial_downloads,
        torrents: initial_torrents,
        download_filter: DownloadFilter::All,
        hits: Vec::new(),
        tab_rects: Vec::new(),
        omnibox_rect: LogicalRect::new(0.0, 0.0, 100.0, 30.0),
        viewport_rect_dip: LogicalRect::new(0.0, 78.0, 1360.0, 782.0),
        hover_pt: None,
        tooltips: Vec::new(),
        tooltip_key: None,
        tab_scroll_x: 0.0,
        dragging_tab_idx: None,
        drag_start_x: 0.0,
        is_dragging_tab: false,
        url_dirty: false,
        suppress_edit: false,
        typed_query: String::new(),
        suggestions: Vec::new(),
        suggest_sel: -1,
        find_open: false,
        drawer: None,
        monitor_subtab: MonitorSubTab::Info,
        history_filter: String::new(),
        history_rows: Vec::new(),
        bookmark_query: String::new(),
        bookmark_filter: BookmarkScopeFilter::ActiveProfile,
        bookmark_notice: None,
        profile_query: String::new(),
        download_query: String::new(),
        dev_query: String::new(),
        dev_active_config_tab: DevToolId::DualView,
        update_result: None,
        update_status: "Siap memeriksa rilis terbaru".into(),
        update_percent: None,
        monitor_dns_profile_id: None,
        revealed_password_id: None,
        clipboard_secret: None,
        closed_tabs: Vec::new(),
        pending_session_restore: None,
        action_notice: None,
        pending_ai_context: None,
        ai_subtab: AiSubTab::Chat,
        ai_chat: Vec::new(),
        ai_chat_busy: false,
        ai_chat_status: "Siap".into(),
        ai_images: Vec::new(),
        ai_image_busy: false,
        ai_image_status: "Siap".into(),
        ai_last_image_prompt: String::new(),
        ai_env_key: None,
        ai_pending_text_prompt: None,
        ai_text_sent: false,
        ai_image_sent: false,
        ai_text_redirected: false,
        ai_image_redirected: false,
        ai_image_visible: false,
        pending_dns_profiles: HashSet::new(),
        pending_proxy_profiles: HashSet::new(),
        pending_dns_respawns: Vec::new(),
        pending_cache_clear_profiles: HashSet::new(),
        auto_cache_cleared_at: HashMap::new(),
        pending_external_urls: Vec::new(),
        default_browser_status: query_default_browser_status(),
        default_browser_notice: None,
        pending_modal: None,
        pending_win_cmd: None,
        manual_fullscreen: false,
        html_fullscreen_ctrl: None,
        fullscreen_saved_win: None,
    }));

    let bundle = Rc::new(WindowBundle {
        hwnd,
        edit_colors: std::cell::Cell::new((palette.omnibox_bg_ref, palette.text_main_ref, edit_brush)),
        state: win.clone(),
    });
    let raw_ptr = Rc::into_raw(bundle.clone()) as isize;
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_ptr);
        let margins = MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 1,
            cyBottomHeight: 0,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        );
        let _ = SetTimer(Some(hwnd), TIMER_SLEEP_TICK, 30_000, None);
    }

    {
        let mut bw = win.borrow_mut();
        let notifier = bw.download_notifier();
        bw.core.torrents.set_notify(notifier);
        bw.enforce_cache_limit_now(true);
        // Audit item 15: with session restore opted in and no explicit CLI
        // URL, load the previous session first and offer to restore it
        // instead of opening the default blank tab right away. The prompt
        // is queued now (unlocked) or right after unlock (locked).
        let session_candidate = if init_url.is_none()
            && bw
                .core
                .preferences
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .session_restore_enabled
        {
            match load_session(&session_path_for(&bw.core.profiles_store_path)) {
                Ok(Some(s)) if !s.tabs.is_empty() => Some(s),
                Ok(_) => None,
                Err(e) => {
                    eprintln!("ERROR memuat sesi tersimpan: {e}");
                    None
                }
            }
        } else {
            None
        };
        let has_session_candidate = session_candidate.is_some();
        if let Some(s) = session_candidate {
            bw.pending_session_restore = Some(s);
        }
        if bw.core.lock.is_locked() {
            bw.pending_startup_tab = Some((init_profile_key, init_ephemeral, init_url));
        } else if has_session_candidate {
            // Defer the default tab: the restore prompt decides whether it
            // opens (decline) or the restored tabs replace it (accept).
            bw.pending_startup_tab = Some((init_profile_key, init_ephemeral, init_url));
            bw.queue_session_restore_modal();
        } else {
            bw.open_tab(init_profile_key, init_ephemeral, init_url.as_deref());
        }
        bw.layout_children();
        let tx_u = bw.tx.clone();
        check_github_release_async(env!("CARGO_PKG_VERSION").to_string(), hwnd, tx_u);
    }

    bundle
}

fn create_ui_font(dpi: u32, pt: f32) -> HFONT {
    unsafe {
        CreateFontW(
            -dip_to_px(pt, dpi),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            FONT_OUTPUT_PRECISION(0),
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            w!("Segoe UI"),
        )
    }
}

fn get_edit_text(ed: HWND) -> String {
    // Audit item 19: size the buffer from the control's actual text length
    // instead of truncating at a fixed 2048 UTF-16 units.
    unsafe {
        let len = GetWindowTextLengthW(ed).max(0) as usize;
        let mut buf = vec![0_u16; len + 1];
        let copied = GetWindowTextW(ed, &mut buf).max(0) as usize;
        String::from_utf16_lossy(&buf[..copied.min(len)])
    }
}

impl BrowserWindow {
    pub fn open_tab(&mut self, profile_key: String, is_ephemeral: bool, target_url: Option<&str>) {
        let tab_id = format!("tab-{}", uuid::Uuid::new_v4().simple());
        let (prof_id, display_name, color, data_dir, proxy_url, default_url, effective_ephemeral) = if is_ephemeral {
            // The ephemeral *controller* runs in WebView2 in-private mode, so
            // session data (cookies, storage, cache) lives in memory and is
            // never written to disk. `data_dir` remains only as the
            // environment cache key / lifecycle handle; the folder is
            // deliberately NOT pre-created here (audit item 7).
            let dir = self.core.ephemeral_dir.join(&tab_id);
            (
                format!("ephemeral-{tab_id}"),
                "Ephemeral".to_string(),
                EPHEMERAL_BADGE_COLOR.to_string(),
                dir.display().to_string(),
                None,
                None,
                true,
            )
        } else {
            // Audit item 19: an unknown profile key must NEVER silently
            // create a new profile (or panic). Fall back to the existing
            // default/first profile; only a genuine first run (empty
            // store) bootstraps "Default", and if even that fails the tab
            // opens ephemeral instead of unwrapping a panic.
            let rec_opt = match find_profile_record(
                &self.core.profiles_dir,
                &self.core.profiles_store_path,
                &self.core.profile_names_path,
                &profile_key,
            ) {
                Some(r) => Some(r),
                None => {
                    let def_pref = self
                        .core
                        .preferences
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .default_profile
                        .clone();
                    let list = sync_profiles_store(
                        &self.core.profiles_dir,
                        &self.core.profiles_store_path,
                        &self.core.profile_names_path,
                        def_pref.as_deref(),
                    );
                    if let Some(r) = list.iter().find(|r| r.is_default).or(list.first()).cloned() {
                        eprintln!(
                            "Profil untuk kunci '{profile_key}' tidak ditemukan; memakai profil existing '{}'.",
                            r.name
                        );
                        Some(r)
                    } else {
                        match create_profile_record(
                            &self.core.profiles_dir,
                            &self.core.profiles_store_path,
                            &self.core.profile_names_path,
                            "Default",
                            None,
                            None,
                        ) {
                            Ok(r) => Some(r),
                            Err(e) => {
                                eprintln!("Gagal membuat profil bootstrap Default: {e}");
                                None
                            }
                        }
                    }
                }
            };
            match rec_opt {
                Some(rec) => {
                    let dir = profile_data_dir(&self.core.profiles_dir, &rec.id);
                    let _ = std::fs::create_dir_all(&dir);
                    let proxy = build_profile_proxy_url(&rec.proxy_mode, rec.proxy_address.as_deref())
                        .ok()
                        .flatten()
                        .map(|u| u.to_string());
                    touch_profile_last_used(&self.core.profiles_store_path, &rec.id);
                    (
                        rec.id,
                        rec.name,
                        rec.color,
                        dir.display().to_string(),
                        proxy,
                        rec.default_url,
                        false,
                    )
                }
                None => {
                    let dir = self.core.ephemeral_dir.join(&tab_id);
                    (
                        format!("ephemeral-{tab_id}"),
                        "Ephemeral".to_string(),
                        EPHEMERAL_BADGE_COLOR.to_string(),
                        dir.display().to_string(),
                        None,
                        None,
                        true,
                    )
                }
            }
        };

        let search_engine = self
            .core
            .preferences
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .search_engine;
        let url = target_url
            .and_then(|u| normalize_address_input_with_engine(u, search_engine).ok())
            .map(|u| u.to_string())
            .or(default_url)
            .unwrap_or_else(|| "about:blank".to_string());

        let initial_title = if is_ai_text_url(&url) {
            "AI Assistant".into()
        } else if is_ai_image_url(&url) {
            "AI Image".into()
        } else if local_media_tab_kind(&url).is_some() {
            extract_local_media_display_title(&url).unwrap_or_else(|| "Media".into())
        } else {
            "Tab Baru".into()
        };

        let entry = TabEntry {
            id: tab_id.clone(),
            window_label: "main".into(),
            profile_id: prof_id.clone(),
            profile_key: display_name.clone(),
            profile_color: color.clone(),
            is_ephemeral: effective_ephemeral,
            is_sleeping: false,
            is_pinned: false,
            is_playing_audio: false,
            browser_pid: None,
            memory_mb: None,
            zoom_factor: 1.0,
            crash_kind: None,
            last_active_at: unix_now_secs(),
            can_go_back: false,
            can_go_forward: false,
            is_loading: false,
            has_cert_warning: false,
            favicon_url: None,
            title: initial_title,
            url: url.clone(),
        };

        self.tabs.push(LocalTab {
            entry,
            data_dir: data_dir.clone(),
            proxy_url: proxy_url.clone(),
            favicon: None,
            split: ResponsiveSplitConfig::default(),
            sync_guard: UrlSyncGuard::default(),
            last_mobile_emulation: None,
            mobile_sim: MobileSimConfig::default(),
            last_mobile_sim_sig: None,
            adblock_blocked: 0,
        });
        if !effective_ephemeral && self.monitor_dns_profile_id.is_none() {
            self.monitor_dns_profile_id = Some(prof_id.clone());
        }
        self.activate_tab_by_id(&tab_id);
        if !effective_ephemeral && (self.pending_dns_profiles.contains(&prof_id) || self.pending_proxy_profiles.contains(&prof_id)) {
            self.flush_pending_dns_and_spawn(&prof_id, &tab_id);
        } else {
            if !effective_ephemeral && !self.env_cache.is_live(&data_dir) {
                self.write_profile_dns_to_disk(&prof_id);
            }
            self.spawn_webview_for(&tab_id);
        }
        if target_url.is_none() {
            self.focus_url_bar_select_all();
        }
        self.mark_session_dirty();
    }

    fn open_external_launch_target(&mut self, url: &str) {
        if local_media_tab_kind(url).is_some() {
            self.open_tab("ephemeral".into(), true, Some(url));
            return;
        }
        let (target, def_pref) = {
            let p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            (p.external_link_target, p.default_profile.clone())
        };
        let list = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def_pref.as_deref(),
        );
        let default_pair = if let Some(p) = list.iter().find(|r| r.is_default).or(list.first()) {
            (p.id.clone(), false)
        } else {
            ("ephemeral".to_string(), true)
        };
        let active_pair = self.active_tab().map(|t| {
            if t.entry.is_ephemeral {
                ("ephemeral".to_string(), true)
            } else {
                (t.entry.profile_id.clone(), false)
            }
        });
        let (dest_id, dest_eph) = resolve_external_link_profile(target, default_pair, active_pair);
        self.open_tab(dest_id, dest_eph, Some(url));
    }

    /// Profile pair for AI tabs: the active tab's profile (so an
    /// ephemeral session stays ephemeral), else the default profile.
    fn ai_profile_pair(&self) -> (String, bool) {
        if let Some(t) = self.active_tab() {
            return (t.entry.profile_id.clone(), t.entry.is_ephemeral);
        }
        let def = self
            .core
            .preferences
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .default_profile
            .clone();
        match def {
            Some(d) => (d, false),
            None => ("ephemeral".to_string(), true),
        }
    }

    /// Environment details for hidden AI controllers, derived from
    /// the active tab's profile (ephemeral stays ephemeral).
    fn ai_env_pair(&self) -> (String, String, String, bool, String, Option<String>) {
        let (pid, eph) = self.ai_profile_pair();
        if eph {
            return (
                pid,
                "Ephemeral".to_string(),
                EPHEMERAL_BADGE_COLOR.to_string(),
                true,
                self.core.ephemeral_dir.join("ai-hidden").display().to_string(),
                None,
            );
        }
        if let Some(rec) = find_profile_record(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            &pid,
        ) {
            let dir = profile_data_dir(&self.core.profiles_dir, &rec.id);
            let proxy = build_profile_proxy_url(&rec.proxy_mode, rec.proxy_address.as_deref())
                .ok()
                .flatten()
                .map(|u| u.to_string());
            return (
                rec.id,
                rec.name,
                rec.color,
                false,
                dir.display().to_string(),
                proxy,
            );
        }
        (
            "ephemeral-ai".to_string(),
            "Ephemeral".to_string(),
            EPHEMERAL_BADGE_COLOR.to_string(),
            true,
            self.core.ephemeral_dir.join("ai-hidden").display().to_string(),
            None,
        )
    }

    /// Ensures the hidden headless controller for `image` exists in
    /// the current profile environment. Returns true when a live
    /// controller is already mapped (caller may navigate it now);
    /// false when creation is in flight (WebViewCreated will fire).
    fn ensure_ai_controller(&mut self, image: bool) -> bool {
        let id = if image { AI_IMAGE_CTRL_ID } else { AI_TEXT_CTRL_ID };
        let (pid, pname, pcolor, eph, data_dir, proxy) = self.ai_env_pair();
        let key = format!("{data_dir}|{}", proxy.as_deref().unwrap_or(""));
        if let Some(ctrl) = self.controllers.borrow().get(id).cloned() {
            if self.ai_env_key.as_deref() == Some(key.as_str()) {
                return true;
            }
            ctrl.close();
            self.controllers.borrow_mut().remove(id);
            self.ai_env_key = None;
            // The pending chat prompt is intentionally kept: if a
            // request was in flight, the recreated controller will
            // navigate to the generator and the shell poll will
            // (re)send once its plugin is ready (sent flags reset).
            self.ai_text_sent = false;
            self.ai_image_sent = false;
            self.ai_image_visible = false;
        }
        self.ai_env_key = Some(key);
        let core_ref = self.core.clone();
        let provider: Rc<dyn Fn() -> Vec<(String, String, bool)>> = Rc::new(move || {
            let def = core_ref
                .preferences
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .default_profile
                .clone();
            sync_profiles_store(
                &core_ref.profiles_dir,
                &core_ref.profiles_store_path,
                &core_ref.profile_names_path,
                def.as_deref(),
            )
            .into_iter()
            .map(|p| (p.id, p.name, false))
            .collect()
        });
        create_tab_webview(
            self.hwnd,
            self.tx.clone(),
            self.env_cache.clone(),
            self.controllers.clone(),
            provider,
            TabSpawnParams {
                tab_id: id.to_string(),
                profile_id: pid,
                profile_name: pname,
                profile_color: pcolor,
                is_ephemeral: eph,
                data_dir,
                proxy_url: proxy,
                initial_url: "about:blank".to_string(),
                download_prefs_provider: self.make_download_prefs_provider(),
                bounds: RECT { left: 0, top: 0, right: 1, bottom: 1 },
                // Deliberately visible at 1x1: a WebView2 controller
                // with IsVisible=false reports a hidden document, so
                // Chromium throttles its timers (the generator's
                // plugin-wait and our result pollers) to ~1/min,
                // which made chat/image requests appear dead. Idle
                // 1x1 is effectively invisible to the user; for
                // image generation the surface is temporarily
                // enlarged (`set_ai_image_visible`) because the
                // cross-origin embed + its Turnstile widget still
                // stall in an occluded 1x1 document.
                visible: true,
                zoom_factor: 1.0,
                bg_color: palette_bg_rgb(&self.palette),
                mobile_emulation: None,
                mobile_sim: None,
                install_dev_hooks: false,
                core: self.core.clone(),
            },
        );
        false
    }

    /// Queues a chat prompt for the hidden text controller. The
    /// shell poller (Win32 timer + ExecuteScript results) watches
    /// the generator page and sends the prompt via its public
    /// `browserinText.sendPrompt` API once its AI plugin is ready;
    /// streaming replies come back through the same poll.
    fn ai_send_chat(&mut self, prompt: &str) {
        if self.ai_chat_busy {
            eprintln!("AI chat: send ignored while busy");
            return;
        }
        self.ai_chat.push(AiChatEntry {
            user: true,
            text: prompt.to_string(),
        });
        self.ai_chat.push(AiChatEntry {
            user: false,
            text: String::new(),
        });
        self.ai_chat_busy = true;
        self.ai_chat_status = "Memuat AI...".to_string();
        self.ai_text_sent = false;
        self.ai_text_redirected = false;
        let live = self.ensure_ai_controller(false);
        self.ai_pending_text_prompt = Some(prompt.to_string());
        if live {
            if let Some(ctrl) = self.controllers.borrow().get(AI_TEXT_CTRL_ID).cloned() {
                ctrl.enable_focus_emulation(); ctrl.install_document_script(AI_WEBDRIVER_SPOOF_JS);
                ctrl.navigate(AI_TEXT_HIDDEN_URL);
            } else {
                eprintln!("AI chat: controller vanished before navigate");
            }
        }
        self.arm_ai_watchdog();
        self.arm_ai_poll();
        if self.drawer.is_some() {
            self.sync_drawer(false);
        }
    }

    /// Queues an image prompt for the hidden image controller. The
    /// shell poller waits for the generator's `imgGen` plugin and
    /// then starts generation via `imgGen.generate({prompt, count})`;
    /// finished data URLs are read back by the same poll.
    fn ai_send_image(&mut self, prompt: &str) {
        if self.ai_image_busy {
            eprintln!("AI image: send ignored while busy");
            return;
        }
        self.ai_last_image_prompt = prompt.to_string();
        self.ai_images.push(AiImageEntry {
            prompt: prompt.to_string(),
            status: "Memuat AI...".to_string(),
            file_path: None,
        });
        self.ai_image_busy = true;
        self.ai_image_status = "Memuat AI...".to_string();
        self.ai_image_sent = false;
        self.ai_image_redirected = false;
        if self.ensure_ai_controller(true) {
            if let Some(ctrl) = self.controllers.borrow().get(AI_IMAGE_CTRL_ID).cloned() {
                ctrl.enable_focus_emulation(); ctrl.install_document_script(AI_WEBDRIVER_SPOOF_JS);
                ctrl.navigate(AI_IMAGE_HIDDEN_URL);
            } else {
                eprintln!("AI image: controller vanished before navigate");
            }
        }
        self.arm_ai_watchdog();
        self.arm_ai_poll();
        if self.drawer.is_some() {
            self.sync_drawer(false);
        }
    }

    /// Arms the AI watchdog: if neither chat nor image produces a
    /// terminal status within 180 s, the sidebar shows a visible
    /// timeout error instead of hanging on "Memuat AI..." forever.
    fn arm_ai_watchdog(&mut self) {
        unsafe {
            let _ = SetTimer(Some(self.hwnd), TIMER_AI_WATCHDOG, 180_000, None);
        }
    }

    fn disarm_ai_watchdog(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_AI_WATCHDOG);
        }
    }

    fn ai_watchdog_tick(&mut self) {
        let mut changed = false;
        if self.ai_chat_busy {
            self.ai_chat_busy = false;
            self.ai_chat_status =
                "Gagal: AI tidak merespons (timeout 180 dtk). Coba lagi atau periksa koneksi.".to_string();
            if let Some(last) = self.ai_chat.iter_mut().rev().find(|e| !e.user) {
                if last.text.is_empty() {
                    last.text = self.ai_chat_status.clone();
                }
            }
            changed = true;
        }
        if self.ai_image_busy {
            self.ai_image_busy = false;
            self.ai_image_status =
                "Gagal: AI tidak merespons (timeout 180 dtk). Coba lagi atau periksa koneksi.".to_string();
            if let Some(last) = self.ai_images.last_mut() {
                if last.file_path.is_none() {
                    last.status = self.ai_image_status.clone();
                }
            }
            self.set_ai_image_visible(false);
            changed = true;
        }
        self.stop_ai_poll_if_idle();
        if changed && self.drawer.is_some() {
            self.sync_drawer(false);
        }
    }

    /// Arms the shell-side AI poll (700 ms): each tick executes a
    /// small status script in the busy hidden controller(s) and the
    /// JSON result returns as an `AiTextState`/`AiImageState` event.
    fn arm_ai_poll(&mut self) {
        unsafe {
            let _ = SetTimer(Some(self.hwnd), TIMER_AI_POLL, 700, None);
        }
    }

    fn stop_ai_poll_if_idle(&mut self) {
        if !self.ai_chat_busy && !self.ai_image_busy {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_AI_POLL);
            }
        }
    }

    fn ai_poll_tick(&mut self) {
        if self.ai_chat_busy {
            if let Some(ctrl) = self.controllers.borrow().get(AI_TEXT_CTRL_ID).cloned() {
                ctrl.execute_script_with_result(AI_TEXT_POLL_JS, self.hwnd, self.tx.clone());
            }
        }
        if self.ai_image_busy && self.ai_image_visible {
            self.set_ai_image_visible(true);
        }
        if self.ai_image_busy {
            if let Some(ctrl) = self.controllers.borrow().get(AI_IMAGE_CTRL_ID).cloned() {
                ctrl.execute_script_with_result(AI_IMAGE_POLL_JS, self.hwnd, self.tx.clone());
            }
        }
        self.stop_ai_poll_if_idle();
    }

    fn ai_stop_current(&mut self) {
        let (id, script): (&str, &str) = match self.ai_subtab {
            AiSubTab::Chat => (
                AI_TEXT_CTRL_ID,
                "if(window.browserinText){window.browserinText.stop();}",
            ),
            AiSubTab::Image => (
                AI_IMAGE_CTRL_ID,
                "if(window.imgGen){window.imgGen.stop();}",
            ),
        };
        if let Some(ctrl) = self.controllers.borrow().get(id).cloned() {
            ctrl.execute_script(script);
        }
        if matches!(self.ai_subtab, AiSubTab::Image) {
            self.set_ai_image_visible(false);
        }
    }

    /// Shows or hides the image controller's real surface.
    ///
    /// Image generation cannot complete in a 1x1 occluded
    /// controller: the Perchance embed (cross-origin subframe)
    /// starts hidden, and its Cloudflare Turnstile verification
    /// widget never finishes there, so generation stalls at
    /// "generating" forever (CDP focus emulation does not reach
    /// cross-origin subframes). While a generation runs, the
    /// controller therefore gets a genuinely visible rect at
    /// the viewport's bottom-left; every terminal path restores
    /// the 1x1 bounds. The bottom-left corner overlaps the web
    /// page briefly — that visibility is exactly what the embed
    /// needs. Re-asserted on every shell poll tick while busy
    /// so window resizes cannot strand it offscreen.
    fn set_ai_image_visible(&mut self, show: bool) {
        self.ai_image_visible = show;
        let rect = if show {
            let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
            ai_image_visible_rect_px(self.viewport_px_rect(), dpi)
        } else {
            RECT { left: 0, top: 0, right: 1, bottom: 1 }
        };
        if let Some(ctrl) = self.controllers.borrow().get(AI_IMAGE_CTRL_ID).cloned() {
            ctrl.set_bounds(rect, true);
        }
    }

    /// Asks the active page (via a shell-injected script) to post its
    /// selection/text back so it can be sent to the AI generator.
    /// Only ever triggered by an explicit drawer click.
    fn request_ai_page_context(&mut self, mode: AiContextMode) {
        let Some(t) = self.active_tab().cloned() else {
            self.action_notice = Some("Buka halaman web terlebih dahulu.".into());
            self.sync_drawer(false);
            return;
        };
        if is_ai_url(&t.entry.url)
            || local_media_tab_kind(&t.entry.url).is_some()
            || is_blank_url(&t.entry.url)
        {
            self.action_notice =
                Some("Buka halaman web biasa dulu, lalu coba lagi.".into());
            self.sync_drawer(false);
            return;
        }
        let script = "(function(){try{var sel=(window.getSelection?window.getSelection().toString():'');var hasSel=sel.trim().length>0;var txt=hasSel?sel:(document.body?document.body.innerText:'');if(window.chrome&&window.chrome.webview){window.chrome.webview.postMessage({kind:'roletab_ai_page_text',title:document.title||'',url:location.href,text:txt.slice(0,30000),has_selection:hasSel});}}catch(e){}})();";
        self.pending_ai_context = Some(PendingAiContext {
            source_tab_id: t.entry.id.clone(),
            mode,
        });
        if let Some(ctrl) = self.controllers.borrow().get(&t.entry.id).cloned() {
            ctrl.execute_script(script);
            self.action_notice = Some("Mengambil teks halaman untuk AI...".into());
        } else {
            self.pending_ai_context = None;
            self.action_notice = Some("WebView halaman belum siap.".into());
            eprintln!("AI: controller for source tab {} not found", t.entry.id);
        }
        self.sync_drawer(false);
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_ai_text_state(&mut self, status: &str, output: &str, ready: bool, plugin: bool, href: &str, public_id: &str, webdriver: bool) {
        let terminal = matches!(status, "done" | "error" | "stopped");
        if terminal {
            self.disarm_ai_watchdog();
        }
        match status {
            "loading" => {
                self.ai_chat_busy = true;
                self.ai_chat_status = "AI sedang menulis...".to_string();
            }
            "done" => {
                self.ai_chat_busy = false;
                self.ai_chat_status = "Selesai".to_string();
            }
            "error" => {
                self.ai_chat_busy = false;
                self.ai_chat_status = "Gagal — lihat pesan terakhir".to_string();
            }
            "stopped" => {
                self.ai_chat_busy = false;
                self.ai_chat_status = "Dihentikan".to_string();
            }
            _ => {
                if self.ai_chat_busy {
                    self.ai_chat_status = if !ready {
                        let host = ai_host_label(href);
                        if host.is_empty() || host == "about:blank" {
                            "Memuat generator AI...".to_string()
                        } else {
                            format!("Memuat generator AI… ({host}, wd={})", if webdriver { "on" } else { "off" })
                        }
                    } else if !plugin {
                        "Menunggu plugin AI generator...".to_string()
                    } else if self.ai_text_sent {
                        "AI sedang menulis...".to_string()
                    } else {
                        "Mengirim ke AI...".to_string()
                    };
                }
            }
        }
        // One retry: if the poll shows we are not on the canonical
        // generator host top frame (the shell redirected us to the
        // perchance.org parent page, or we are sitting on the null
        // redirector stub), re-register the webdriver spoof and
        // navigate to the canonical host once — with the
        // poll-reported publicId when available, else the
        // published id constant.
        if self.ai_chat_busy
            && !ready
            && !self.ai_text_redirected
            && !href.is_empty()
            && !href.contains("about:blank")
        {
            let pid = if public_id.is_empty() {
                AI_TEXT_PUBLIC_ID
            } else {
                public_id
            };
            let want_host = format!("{pid}.perchance.org");
            if !href.contains(&want_host) {
                self.ai_text_redirected = true;
                if let Some(ctrl) = self.controllers.borrow().get(AI_TEXT_CTRL_ID).cloned() {
                    ctrl.enable_focus_emulation(); ctrl.install_document_script(AI_WEBDRIVER_SPOOF_JS);
                    ctrl.navigate(&format!(
                        "https://{want_host}/browserin-text-generator?allow_direct_iframe_view=1"
                    ));
                }
            }
        }
        // Send-on-ready: the shell poll observed the generator's AI
        // plugin callable, so deliver the queued prompt now (once).
        if self.ai_chat_busy
            && plugin
            && !self.ai_text_sent
            && self.ai_pending_text_prompt.is_some()
        {
            let prompt = self.ai_pending_text_prompt.take().unwrap_or_default();
            if let Some(ctrl) = self.controllers.borrow().get(AI_TEXT_CTRL_ID).cloned() {
                ctrl.execute_script(&ai_text_send_now_js(&prompt));
            }
            self.ai_text_sent = true;
        }
        if !output.is_empty() {
            if let Some(last) = self.ai_chat.iter_mut().rev().find(|e| !e.user) {
                last.text = output.to_string();
            }
        }
        if terminal {
            self.stop_ai_poll_if_idle();
        }
        if self.drawer.is_some() {
            self.sync_drawer(false);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_ai_image_state(&mut self, status: &str, ready: bool, plugin: bool, images: &[String], href: &str, public_id: &str, webdriver: bool, note: &str) {
        match status {
            "done" => {
                // `done` with no images yet: keep polling; the next
                // shell poll tick will fetch the finished <img>s.
                if !images.is_empty() {
                    self.handle_ai_image_done("done", images);
                }
                return;
            }
            "error" | "stopped" => {
                self.handle_ai_image_done(status, &[]);
                return;
            }
            "generating" | "loading" => {
                self.ai_image_busy = true;
                let surface = if self.ai_image_visible { " ·surface:visible" } else { "" };
                self.ai_image_status = if note.is_empty() {
                    format!("Membuat gambar… ({status})")
                } else {
                    format!("Membuat gambar… ({status}, {note}{surface})")
                };
                // The generator appends the finished <img> before
                // its own bookkeeping (img.decode()/state) runs;
                // if that later step stalls in the hidden 1x1
                // controller, harvest the image straight from
                // the DOM poll instead of waiting for `done`.
                if !images.is_empty() {
                    self.handle_ai_image_done("done", images);
                    return;
                }
            }
            _ => {
                if self.ai_image_busy && !images.is_empty() {
                    self.handle_ai_image_done("done", images);
                    return;
                }
                if self.ai_image_busy {
                    self.ai_image_status = if !ready {
                        let host = ai_host_label(href);
                        if host.is_empty() || host == "about:blank" {
                            "Memuat generator AI...".to_string()
                        } else {
                            format!("Memuat generator AI… ({host}, wd={})", if webdriver { "on" } else { "off" })
                        }
                    } else if !plugin {
                        "Menunggu plugin AI generator...".to_string()
                    } else if self.ai_image_sent {
                        if status.is_empty() {
                            "Membuat gambar...".to_string()
                        } else if note.is_empty() {
                            format!("Membuat gambar… ({status})")
                        } else {
                            format!("Membuat gambar… ({status}, {note})")
                        }
                    } else {
                        "Mengirim ke AI...".to_string()
                    };
                }
            }
        }
        // One retry to the canonical host (see the text handler).
        if self.ai_image_busy
            && !ready
            && !self.ai_image_redirected
            && !href.is_empty()
            && !href.contains("about:blank")
        {
            let pid = if public_id.is_empty() {
                AI_IMAGE_PUBLIC_ID
            } else {
                public_id
            };
            let want_host = format!("{pid}.perchance.org");
            if !href.contains(&want_host) {
                self.ai_image_redirected = true;
                if let Some(ctrl) = self.controllers.borrow().get(AI_IMAGE_CTRL_ID).cloned() {
                    ctrl.enable_focus_emulation(); ctrl.install_document_script(AI_WEBDRIVER_SPOOF_JS);
                    ctrl.navigate(&format!(
                        "https://{want_host}/browserin-img-generator?allow_direct_iframe_view=1"
                    ));
                }
            }
        }
        // Generate-on-ready (once per request).
        if self.ai_image_busy && plugin && !self.ai_image_sent {
            self.set_ai_image_visible(true);
            if let Some(ctrl) = self.controllers.borrow().get(AI_IMAGE_CTRL_ID).cloned() {
                ctrl.execute_script(&ai_image_generate_js(&self.ai_last_image_prompt.clone()));
            }
            self.ai_image_sent = true;
        }
        if self.drawer.is_some() {
            self.sync_drawer(false);
        }
    }

    fn save_ai_image(&self, bytes: &[u8], ext: &str, idx: usize) -> Result<String, String> {
        let dir = self.core.effective_downloads_dir().join("browserin-ai");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let name = format!("ai-{}-{idx}.{ext}", unix_now_ms());
        let path = dir.join(name);
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        Ok(path.display().to_string())
    }

    fn handle_ai_image_done(&mut self, status: &str, images: &[String]) {
        self.disarm_ai_watchdog();
        self.set_ai_image_visible(false);
        self.ai_image_busy = false;
        self.ai_image_status = match status {
            "done" => "Selesai".to_string(),
            "stopped" => "Dihentikan".to_string(),
            _ => "Gagal".to_string(),
        };
        let mut saved: Vec<String> = Vec::new();
        for (i, data_url) in images.iter().enumerate() {
            match decode_image_data_url(data_url) {
                Some((bytes, ext)) => match self.save_ai_image(&bytes, ext, i) {
                    Ok(path) => saved.push(path),
                    Err(e) => eprintln!("AI image: gagal menyimpan hasil: {e}"),
                },
                None => eprintln!("AI image: data URL hasil tidak valid"),
            }
        }
        if saved.is_empty() {
            if let Some(last) = self.ai_images.last_mut() {
                last.status = self.ai_image_status.clone();
                if last.file_path.is_none() && status == "done" {
                    last.status = "Gagal menyimpan gambar".to_string();
                }
            }
        } else {
            for path in saved {
                let reuse = self
                    .ai_images
                    .last()
                    .is_some_and(|e| e.file_path.is_none() && e.status != "Selesai");
                if reuse {
                    let last = self.ai_images.last_mut().unwrap();
                    last.status = "Selesai".to_string();
                    last.file_path = Some(path);
                } else {
                    self.ai_images.push(AiImageEntry {
                        prompt: self.ai_last_image_prompt.clone(),
                        status: "Selesai".to_string(),
                        file_path: Some(path),
                    });
                }
            }
        }
        self.stop_ai_poll_if_idle();
        if self.drawer.is_some() {
            self.sync_drawer(false);
        }
    }

    fn handle_ai_page_text(
        &mut self,
        tab_id: &str,
        title: &str,
        url: &str,
        text: &str,
        has_selection: bool,
    ) {
        let Some(pend) = self.pending_ai_context.take() else {
            return;
        };
        if pend.source_tab_id != tab_id {
            // Stale reply (user already navigated / another request won).
            return;
        }
        match pend.mode {
            AiContextMode::Text => {
                let intro = if has_selection {
                    "Berikut teks terpilih dari sebuah halaman web. Ringkas teks ini dan sebutkan poin-poin pentingnya dalam Bahasa Indonesia."
                } else {
                    "Ringkas halaman web berikut dan sebutkan poin-poin pentingnya dalam Bahasa Indonesia."
                };
                let prompt = format!("{intro}\n\nURL: {url}\nJudul: {title}\n\n---\n{text}");
                self.ai_subtab = AiSubTab::Chat;
                self.drawer = Some(DrawerTab::AiAssistant);
                self.ai_send_chat(&prompt);
            }
            AiContextMode::Image => {
                let basis = if has_selection {
                    text.chars().take(300).collect::<String>()
                } else if !title.trim().is_empty() {
                    title.to_string()
                } else {
                    text.chars().take(300).collect::<String>()
                };
                let prompt = format!(
                    "Digital illustration inspired by this web page: {basis}"
                );
                self.ai_subtab = AiSubTab::Image;
                self.drawer = Some(DrawerTab::AiAssistant);
                self.ai_send_image(&prompt);
            }
        }
    }

    fn write_profile_dns_to_disk(&self, pid: &str) {
        if let Some(rec) = find_profile_record(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            pid,
        ) {
            let dir = profile_data_dir(&self.core.profiles_dir, &rec.id);
            let tpl = resolve_profile_dns_template(&rec.dns_mode, rec.dns_template.as_deref())
                .ok()
                .flatten();
            let _ = write_profile_local_state_dns(&dir, tpl.as_deref());
        }
    }

    fn apply_profile_dns_update(
        &mut self,
        pid: &str,
        mode: DnsMode,
        custom_tpl: Option<&str>,
    ) -> Result<(), String> {
        let updated = update_profile_dns_record(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            pid,
            mode,
            custom_tpl,
        )?;
        let dir = profile_data_dir(&self.core.profiles_dir, &updated.id)
            .display()
            .to_string();
        let has_live_ctrl = self.tabs.iter().any(|t| {
            !t.entry.is_ephemeral
                && t.entry.profile_id == updated.id
                && self.controllers.borrow().contains_key(&t.entry.id)
        });
        if !has_live_ctrl && !self.env_cache.is_live(&dir) {
            self.env_cache.invalidate(&dir);
            let tpl = resolve_profile_dns_template(&updated.dns_mode, updated.dns_template.as_deref())
                .ok()
                .flatten();
            let _ = write_profile_local_state_dns(&PathBuf::from(&dir), tpl.as_deref());
            self.pending_dns_profiles.remove(&updated.id);
        } else {
            self.pending_dns_profiles.insert(updated.id);
        }
        Ok(())
    }

    fn apply_profile_proxy_update(
        &mut self,
        pid: &str,
        mode: ProxyMode,
        raw_addr: Option<&str>,
    ) -> Result<(), String> {
        let existing = find_profile_record(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            pid,
        )
        .ok_or_else(|| "Profil tidak ditemukan".to_string())?;
        let updated = update_profile_record(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            pid,
            &existing.name,
            None,
            None,
            Some(mode),
            Some(raw_addr.unwrap_or("").to_string()),
        )?;
        let next_proxy = build_profile_proxy_url(&updated.proxy_mode, updated.proxy_address.as_deref())
            .ok()
            .flatten()
            .map(|u| u.to_string());
        for t in &mut self.tabs {
            if !t.entry.is_ephemeral && t.entry.profile_id == updated.id {
                t.proxy_url = next_proxy.clone();
            }
        }
        let dir = profile_data_dir(&self.core.profiles_dir, &updated.id)
            .display()
            .to_string();
        let has_live_ctrl = self.tabs.iter().any(|t| {
            !t.entry.is_ephemeral
                && t.entry.profile_id == updated.id
                && self.controllers.borrow().contains_key(&t.entry.id)
        });
        if !has_live_ctrl && !self.env_cache.is_live(&dir) {
            self.env_cache.invalidate(&dir);
            self.pending_proxy_profiles.remove(&updated.id);
        } else {
            self.pending_proxy_profiles.insert(updated.id);
        }
        Ok(())
    }

    fn flush_pending_dns_and_spawn(&mut self, pid: &str, target_tab_id: &str) {
        let dir = profile_data_dir(&self.core.profiles_dir, pid)
            .display()
            .to_string();
        let mut affected_tabs = Vec::new();
        for t in &mut self.tabs {
            if !t.entry.is_ephemeral && t.entry.profile_id == pid {
                affected_tabs.push(t.entry.id.clone());
                if t.entry.id != target_tab_id {
                    t.entry.is_sleeping = true;
                    t.entry.is_loading = false;
                    t.entry.is_playing_audio = false;
                } else {
                    t.entry.is_sleeping = false;
                    t.entry.crash_kind = None;
                }
            }
        }
        {
            let mut ctrls = self.controllers.borrow_mut();
            for tid in affected_tabs {
                if let Some(c) = ctrls.remove(&tid) {
                    c.close();
                }
                if let Some(mc) = ctrls.remove(&mobile_ctrl_key(&tid)) {
                    mc.close();
                }
            }
        }
        self.env_cache.invalidate(&dir);
        if !self.env_cache.is_live(&dir) {
            self.write_profile_dns_to_disk(pid);
            self.pending_dns_profiles.remove(pid);
            self.pending_proxy_profiles.remove(pid);
            self.spawn_webview_for(target_tab_id);
        } else if !self
            .pending_dns_respawns
            .iter()
            .any(|(_, _, tid)| tid == target_tab_id)
        {
            self.pending_dns_respawns
                .push((dir, pid.to_string(), target_tab_id.to_string()));
        }
        self.layout_children();
        self.sync_drawer(false);
        self.repaint();
    }

    fn is_tab_webview_visible(&self, entry: &TabEntry) -> bool {
        self.active_tab_id.as_deref() == Some(entry.id.as_str())
            && !entry.is_sleeping
            && entry.crash_kind.is_none()
            && !is_blank_url(&entry.url)
    }

    fn spawn_webview_for(&self, tab_id: &str) {
        let Some(t) = self.tabs.iter().find(|x| x.entry.id == tab_id) else {
            return;
        };
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let (bounds, zoom_factor) = if let Some(sl) = self.active_split_layout(t) {
            (
                logical_to_px_rect(split_rect_to_logical(sl.desktop), dpi),
                sl.desktop_zoom,
            )
        } else {
            (self.viewport_px_rect(), t.entry.zoom_factor)
        };
        let download_prefs_provider = self.make_download_prefs_provider();
        let core_ref = self.core.clone();
        let provider: Rc<dyn Fn() -> Vec<(String, String, bool)>> = Rc::new(move || {
            let def = core_ref.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
            sync_profiles_store(
                &core_ref.profiles_dir,
                &core_ref.profiles_store_path,
                &core_ref.profile_names_path,
                def.as_deref(),
            )
            .into_iter()
            .map(|p| (p.id, p.name, false))
            .collect()
        });

        create_tab_webview(
            self.hwnd,
            self.tx.clone(),
            self.env_cache.clone(),
            self.controllers.clone(),
            provider,
            TabSpawnParams {
                tab_id: t.entry.id.clone(),
                profile_id: t.entry.profile_id.clone(),
                profile_name: t.entry.profile_key.clone(),
                profile_color: t.entry.profile_color.clone(),
                is_ephemeral: t.entry.is_ephemeral,
                data_dir: t.data_dir.clone(),
                proxy_url: t.proxy_url.clone(),
                initial_url: t.entry.url.clone(),
                download_prefs_provider,
                bounds,
                visible: self.is_tab_webview_visible(&t.entry),
                zoom_factor,
                bg_color: palette_bg_rgb(&self.palette),
                mobile_emulation: None,
                mobile_sim: if self.is_dev_mode() && t.mobile_sim.enabled {
                    Some(t.mobile_sim.clone())
                } else {
                    None
                },
                install_dev_hooks: self.is_dev_mode(),
                core: self.core.clone(),
            },
        );

        if self.is_dev_mode() && t.split.enabled && !is_blank_url(&t.entry.url) {
            self.spawn_mobile_webview_for(tab_id);
        }
    }

    fn make_download_prefs_provider(&self) -> Arc<dyn Fn(&str) -> DownloadDispatchPrefs> {
        let core_dl = self.core.clone();
        Arc::new(move |profile_name: &str| {
            let base = core_dl.effective_downloads_dir();
            let prefs = core_dl.preferences.lock().unwrap_or_else(|e| e.into_inner());
            let target_dir = resolve_download_target_dir(
                &base,
                profile_name,
                prefs.group_downloads_by_profile,
            );
            DownloadDispatchPrefs {
                target_dir,
                segmented_enabled: prefs.segmented_downloads_enabled,
                threads: prefs.download_threads,
                torrent_enabled: prefs.torrent.enabled,
            }
        })
    }

    fn download_notifier(&self) -> Arc<dyn Fn() + Send + Sync> {
        let hwnd_raw = self.hwnd.0 as isize;
        let tx = self.tx.clone();
        Arc::new(move || {
            post_event(
                HWND(hwnd_raw as *mut _),
                &tx,
                AppEvent::DownloadListChanged,
            );
        })
    }

    fn configured_download_threads(&self) -> u8 {
        let p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
        if p.segmented_downloads_enabled {
            p.download_threads.max(1)
        } else {
            1
        }
    }

    fn resolve_download_target_context(
        &self,
        tab_id: Option<&str>,
    ) -> (String, String, String, String, bool, Option<String>, PathBuf, u8) {
        let tab = tab_id
            .and_then(|id| self.tabs.iter().find(|t| t.entry.id == id))
            .or_else(|| self.active_tab());
        let (tid, profile_id, profile_name, profile_color, is_ephemeral, proxy_url) =
            if let Some(t) = tab {
                (
                    t.entry.id.clone(),
                    t.entry.profile_id.clone(),
                    t.entry.profile_key.clone(),
                    t.entry.profile_color.clone(),
                    t.entry.is_ephemeral,
                    t.proxy_url.clone(),
                )
            } else {
                let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
                let rec = sync_profiles_store(
                    &self.core.profiles_dir,
                    &self.core.profiles_store_path,
                    &self.core.profile_names_path,
                    def.as_deref(),
                )
                .into_iter()
                .next();
                if let Some(p) = rec {
                    let px = build_profile_proxy_url(&p.proxy_mode, p.proxy_address.as_deref())
                        .ok()
                        .flatten()
                        .map(|u| u.to_string());
                    (String::new(), p.id, p.name, p.color, false, px)
                } else {
                    (
                        String::new(),
                        "ephemeral".into(),
                        "Ephemeral".to_string(),
                        EPHEMERAL_BADGE_COLOR.into(),
                        true,
                        None,
                    )
                }
            };
        let base = self.core.effective_downloads_dir();
        let prefs = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
        let dir = resolve_download_target_dir(&base, &profile_name, prefs.group_downloads_by_profile);
        let th = if prefs.segmented_downloads_enabled {
            prefs.download_threads.max(1)
        } else {
            1
        };
        (
            tid,
            profile_id,
            profile_name,
            profile_color,
            is_ephemeral,
            proxy_url,
            dir,
            th,
        )
    }

    fn restart_download_entry(&mut self, entry: DownloadEntry, reuse_id: bool) {
        if !(entry.url.starts_with("http://") || entry.url.starts_with("https://")) {
            return;
        }
        let proxy_url = self.profile_proxy_url_string(&entry.profile_id, entry.is_ephemeral);
        let threads = self.configured_download_threads();
        let target_dir = PathBuf::from(&entry.path)
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| {
                let base = self.core.effective_downloads_dir();
                let g = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).group_downloads_by_profile;
                resolve_download_target_dir(&base, &entry.profile_name, g)
            });
        let old_id = entry.id.clone();
        self.core.downloads.remove_entry(&old_id);
        let _dl_id = self.core.downloads.start_segmented_download(
            SegmentedDownloadRequest {
                dl_id: reuse_id.then_some(old_id),
                tab_id: entry.tab_id,
                profile_id: entry.profile_id,
                profile_name: entry.profile_name,
                profile_color: entry.profile_color,
                is_ephemeral: entry.is_ephemeral,
                url: entry.url,
                target_dir,
                file_name_override: Some(entry.file_name),
                total_bytes: None,
                supports_range: false,
                threads,
                cookie_header: None,
                user_agent: None,
                proxy_url,
                probe_before_start: true,
            },
            self.download_notifier(),
        );
    }

    fn profile_proxy_url_string(&self, profile_id: &str, is_ephemeral: bool) -> Option<String> {
        if is_ephemeral {
            return None;
        }
        let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
        let rec = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def.as_deref(),
        )
        .into_iter()
        .find(|p| p.id == profile_id)?;
        build_profile_proxy_url(&rec.proxy_mode, rec.proxy_address.as_deref())
            .ok()
            .flatten()
            .map(|u| u.to_string())
    }

    fn spawn_mobile_webview_for(&self, tab_id: &str) {
        let Some(t) = self.tabs.iter().find(|x| x.entry.id == tab_id) else {
            return;
        };
        if !t.split.enabled {
            return;
        }
        let mobile_key = mobile_ctrl_key(&t.entry.id);
        if self.controllers.borrow().contains_key(&mobile_key) {
            return;
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let sl = compute_split_layout(
            self.viewport_rect_dip.x,
            self.viewport_rect_dip.y,
            self.viewport_rect_dip.w,
            self.viewport_rect_dip.h,
            &t.split,
        );
        let bounds = logical_to_px_rect(split_rect_to_logical(sl.mobile), dpi);
        let mw = sl.mobile.w.round().max(240.0) as u32;
        let mh = sl.mobile.h.round().max(320.0) as u32;
        let download_prefs_provider = self.make_download_prefs_provider();
        let core_ref = self.core.clone();
        let provider: Rc<dyn Fn() -> Vec<(String, String, bool)>> = Rc::new(move || {
            let def = core_ref.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
            sync_profiles_store(
                &core_ref.profiles_dir,
                &core_ref.profiles_store_path,
                &core_ref.profile_names_path,
                def.as_deref(),
            )
            .into_iter()
            .map(|p| (p.id, p.name, false))
            .collect()
        });

        create_tab_webview(
            self.hwnd,
            self.tx.clone(),
            self.env_cache.clone(),
            self.controllers.clone(),
            provider,
            TabSpawnParams {
                tab_id: mobile_key,
                profile_id: t.entry.profile_id.clone(),
                profile_name: t.entry.profile_key.clone(),
                profile_color: t.entry.profile_color.clone(),
                is_ephemeral: t.entry.is_ephemeral,
                data_dir: t.data_dir.clone(),
                proxy_url: t.proxy_url.clone(),
                initial_url: t.entry.url.clone(),
                download_prefs_provider,
                bounds,
                visible: self.is_tab_webview_visible(&t.entry),
                zoom_factor: 1.0,
                bg_color: palette_bg_rgb(&self.palette),
                mobile_emulation: Some((mw, mh, t.split.mobile_ua)),
                mobile_sim: None,
                install_dev_hooks: self.is_dev_mode(),
                core: self.core.clone(),
            },
        );
    }

    fn is_dev_mode(&self) -> bool {
        let mode = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).app_mode;
        feature_allowed_in_mode(mode, DevFeature::DeveloperToolbox)
    }

    fn set_app_mode(&mut self, next_mode: AppMode) {
        let prev_mode = {
            let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            let old = p.app_mode;
            if old == next_mode {
                return;
            }
            p.app_mode = next_mode;
            if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
            old
        };
        if prev_mode == AppMode::Developer && next_mode == AppMode::Casual {
            let mut restored_desktops = Vec::new();
            let mut close_mobile_keys = Vec::new();
            let mut clear_sim_ids = Vec::new();
            for t in &mut self.tabs {
                if t.split.enabled {
                    t.split.enabled = false;
                    t.last_mobile_emulation = None;
                    t.sync_guard.reset();
                    close_mobile_keys.push(mobile_ctrl_key(&t.entry.id));
                    restored_desktops.push((t.entry.id.clone(), t.entry.zoom_factor));
                }
                if t.mobile_sim.enabled {
                    t.mobile_sim.enabled = false;
                    t.last_mobile_sim_sig = None;
                    clear_sim_ids.push((t.entry.id.clone(), t.entry.zoom_factor));
                }
            }
            {
                let mut ctrls = self.controllers.borrow_mut();
                for mkey in close_mobile_keys {
                    if let Some(mc) = ctrls.remove(&mkey) {
                        mc.close();
                    }
                }
                for (did, z) in restored_desktops {
                    if let Some(dc) = ctrls.get(&did) {
                        dc.set_zoom(z);
                    }
                }
                for (sid, z) in clear_sim_ids {
                    if let Some(sc) = ctrls.get(&sid) {
                        sc.clear_mobile_simulation();
                        sc.set_zoom(z);
                    }
                }
            }
            if self.drawer == Some(DrawerTab::DeveloperToolbox) {
                self.drawer = None;
                self.drawer_win.hide();
            }
            self.dev_query.clear();
        } else if next_mode == AppMode::Developer {
            for t in &self.tabs {
                if let Some(dc) = self.controllers.borrow().get(&t.entry.id) {
                    dc.ensure_dev_hooks(PaneRole::Desktop);
                }
            }
        }
        self.layout_children();
        self.sync_drawer(false);
        self.repaint();
    }

    fn active_mobile_sim_layout(&self, t: &LocalTab) -> Option<MobileStageLayout> {
        if !self.is_dev_mode() || !t.mobile_sim.enabled || self.html_fullscreen_ctrl.is_some() {
            return None;
        }
        let container = compute_mobile_sim_stage_container(self.viewport_rect_dip, self.drawer);
        Some(compute_stage_layout(container, &t.mobile_sim))
    }

    fn set_active_mobile_sim_enabled(&mut self, enable: bool) {
        if enable && !self.is_dev_mode() {
            return;
        }
        if enable && self.active_tab().is_some_and(|t| t.split.enabled) {
            self.set_active_split_enabled(false);
        }
        let Some(id) = self.active_tab_id.clone() else {
            return;
        };
        let mut restore_zoom = None;
        let mut need_reload = false;
        if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == id) {
            if t.mobile_sim.enabled == enable {
                return;
            }
            t.mobile_sim.enabled = enable;
            t.last_mobile_sim_sig = None;
            if enable {
                need_reload = !is_blank_url(&t.entry.url);
            } else {
                restore_zoom = Some(t.entry.zoom_factor);
            }
        }
        if !enable {
            if let Some(ctrl) = self.controllers.borrow().get(&id) {
                ctrl.clear_mobile_simulation();
                if let Some(z) = restore_zoom {
                    ctrl.set_zoom(z);
                }
            }
        }
        if self.drawer == Some(DrawerTab::DeveloperToolbox) {
            self.sync_drawer(false);
        }
        self.layout_children();
        if need_reload {
            if let Some(t) = self.tabs.iter().find(|x| x.entry.id == id) {
                let scale = self
                    .active_mobile_sim_layout(t)
                    .map(|m| m.effective_scale)
                    .unwrap_or(1.0);
                if let Some(ctrl) = self.controllers.borrow().get(&id) {
                    ctrl.reload_after_mobile_simulation_sync(&t.mobile_sim, scale);
                }
            }
        }
        self.repaint();
    }

    fn active_split_layout(&self, t: &LocalTab) -> Option<SplitLayout> {
        if !t.split.enabled {
            return None;
        }
        Some(compute_split_layout(
            self.viewport_rect_dip.x,
            self.viewport_rect_dip.y,
            self.viewport_rect_dip.w,
            self.viewport_rect_dip.h,
            &t.split,
        ))
    }

    fn set_active_split_enabled(&mut self, enable: bool) {
        if enable && !self.is_dev_mode() {
            return;
        }
        if enable && self.active_tab().is_some_and(|t| t.mobile_sim.enabled) {
            self.set_active_mobile_sim_enabled(false);
        }
        let Some(id) = self.active_tab_id.clone() else {
            return;
        };
        let mut need_spawn_mobile = false;
        let mut restore_zoom = None;
        let mut current_url = None;
        if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == id) {
            if t.split.enabled == enable {
                return;
            }
            t.split.enabled = enable;
            t.last_mobile_emulation = None;
            t.sync_guard.reset();
            if enable {
                t.sync_guard.note_shared_navigation(&t.entry.url, unix_now_ms());
                need_spawn_mobile = !is_blank_url(&t.entry.url)
                    && !t.entry.is_sleeping
                    && t.entry.crash_kind.is_none();
                current_url = Some(t.entry.url.clone());
            } else {
                restore_zoom = Some(t.entry.zoom_factor);
            }
        }
        if !enable {
            let mobile_key = mobile_ctrl_key(&id);
            if let Some(mc) = self.controllers.borrow_mut().remove(&mobile_key) {
                mc.close();
            }
            if let Some(z) = restore_zoom {
                if let Some(dc) = self.controllers.borrow().get(&id) {
                    dc.set_zoom(z);
                }
            }
        } else if need_spawn_mobile {
            if let Some(dc) = self.controllers.borrow().get(&id) {
                dc.ensure_dev_hooks(PaneRole::Desktop);
            }
            self.spawn_mobile_webview_for(&id);
            let _ = current_url;
        } else if enable {
            if let Some(dc) = self.controllers.borrow().get(&id) {
                dc.ensure_dev_hooks(PaneRole::Desktop);
            }
        }
        if self.drawer == Some(DrawerTab::DeveloperToolbox) {
            self.sync_drawer(false);
        }
        self.layout_children();
        self.repaint();
    }

    fn active_tab(&self) -> Option<&LocalTab> {
        let id = self.active_tab_id.as_deref()?;
        self.tabs.iter().find(|t| t.entry.id == id)
    }

    fn active_tab_mut(&mut self) -> Option<&mut LocalTab> {
        let id = self.active_tab_id.clone()?;
        self.tabs.iter_mut().find(|t| t.entry.id == id)
    }

    fn activate_tab_by_id(&mut self, tab_id: &str) {
        if self
            .html_fullscreen_ctrl
            .as_deref()
            .is_some_and(|fs| split_ctrl_key(fs).0 != tab_id)
        {
            self.clear_html_fullscreen(true);
        }
        self.popup.hide();
        self.url_dirty = false;
        self.active_tab_id = Some(tab_id.to_string());
        let mut wake_pending_dns: Option<String> = None;
        if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == tab_id) {
            t.entry.last_active_at = unix_now_secs();
            if !t.entry.is_ephemeral {
                self.monitor_dns_profile_id = Some(t.entry.profile_id.clone());
            }
            if t.entry.is_sleeping {
                t.entry.is_sleeping = false;
                let split_on = t.split.enabled && !is_blank_url(&t.entry.url);
                if !t.entry.is_ephemeral
                    && (self.pending_dns_profiles.contains(&t.entry.profile_id)
                        || self.pending_proxy_profiles.contains(&t.entry.profile_id))
                {
                    wake_pending_dns = Some(t.entry.profile_id.clone());
                } else if let Some(ctrl) = self.controllers.borrow().get(tab_id) {
                    ctrl.resume();
                    if split_on {
                        if let Some(mctrl) = self.controllers.borrow().get(&mobile_ctrl_key(tab_id)) {
                            mctrl.resume();
                        } else {
                            self.spawn_mobile_webview_for(tab_id);
                        }
                    }
                } else {
                    self.spawn_webview_for(tab_id);
                }
            }
        }
        if let Some(pid) = wake_pending_dns {
            self.flush_pending_dns_and_spawn(&pid, tab_id);
            return;
        }
        self.sync_url_edit();
        self.layout_children();
        if self.drawer == Some(DrawerTab::History) {
            self.reload_history_rows();
        }
        if self.drawer.is_some() {
            self.sync_drawer(false);
        }
        self.repaint();
    }

    fn close_tab_by_id(&mut self, tab_id: &str) {
        let Some(idx) = self.tabs.iter().position(|t| t.entry.id == tab_id) else {
            return;
        };
        if self
            .html_fullscreen_ctrl
            .as_deref()
            .is_some_and(|fs| split_ctrl_key(fs).0 == tab_id)
        {
            self.clear_html_fullscreen(false);
        }
        let is_eph = self.tabs[idx].entry.is_ephemeral;
        let data_dir = self.tabs[idx].data_dir.clone();
        // Audit item 15: remember regular tabs for Ctrl+Shift+T reopen.
        // Ephemeral tabs are deliberately never recorded.
        if !is_eph && !self.tabs[idx].entry.url.trim().is_empty() {
            let e = &self.tabs[idx].entry;
            self.closed_tabs.push(ClosedTab {
                profile_id: e.profile_id.clone(),
                url: e.url.clone(),
                title: e.title.clone(),
                is_pinned: e.is_pinned,
            });
            if self.closed_tabs.len() > 20 {
                self.closed_tabs.remove(0);
            }
        }
        {
            let mut ctrls = self.controllers.borrow_mut();
            if let Some(ctrl) = ctrls.remove(tab_id) {
                ctrl.close();
            }
            if let Some(mctrl) = ctrls.remove(&mobile_ctrl_key(tab_id)) {
                mctrl.close();
            }
        }
        self.tabs.remove(idx);
        self.core.adblock.remove_tab_stats(tab_id);

        if is_eph {
            std::thread::spawn(move || {
                let _ = delete_dir_with_retry(&PathBuf::from(data_dir), 5, std::time::Duration::from_millis(80));
            });
        }

        if self.tabs.is_empty() {
            let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
            let list = sync_profiles_store(
                &self.core.profiles_dir,
                &self.core.profiles_store_path,
                &self.core.profile_names_path,
                def.as_deref(),
            );
            if let Some(p) = list.iter().find(|r| r.is_default).or(list.first()) {
                self.open_tab(p.id.clone(), false, None);
            } else {
                self.open_tab("ephemeral".into(), true, None);
            }
            return;
        }

        if self.active_tab_id.as_deref() == Some(tab_id) {
            let next_idx = idx.min(self.tabs.len() - 1);
            let next_id = self.tabs[next_idx].entry.id.clone();
            self.activate_tab_by_id(&next_id);
        } else {
            self.repaint();
        }
        self.mark_session_dirty();
    }

    fn sleep_tab(&mut self, tab_id: &str) {
        let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == tab_id) else {
            return;
        };
        if t.entry.is_sleeping {
            return;
        }
        t.entry.is_sleeping = true;
        t.entry.is_loading = false;
        t.entry.is_playing_audio = false;
        t.entry.memory_mb = None;
        if let Some(ctrl) = self.controllers.borrow().get(tab_id) {
            ctrl.try_suspend();
        }
        if let Some(mctrl) = self.controllers.borrow().get(&mobile_ctrl_key(tab_id)) {
            mctrl.try_suspend();
        }
        self.layout_children();
        self.repaint();
    }

    fn navigate_active(&mut self, raw: &str) {
        let search_engine = self
            .core
            .preferences
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .search_engine;
        let url = match normalize_address_input_with_engine(raw, search_engine) {
            Ok(u) => u,
            Err(e) => {
                // Audit item 19: surface why navigation did not happen
                // (e.g. search disabled) instead of silently doing nothing.
                self.action_notice = Some(e);
                if self.drawer.is_some() {
                    self.sync_drawer(false);
                }
                return;
            }
        };
        let url_str = url.to_string();
        let Some(id) = self.active_tab_id.clone() else {
            return;
        };
        let mut spawn_mobile_after = false;
        let now_ms = unix_now_ms();
        if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == id) {
            t.entry.url = url_str.clone();
            t.entry.crash_kind = None;
            t.sync_guard.note_shared_navigation(&url_str, now_ms);
            if t.entry.is_sleeping {
                t.entry.is_sleeping = false;
                if let Some(ctrl) = self.controllers.borrow().get(&id) {
                    ctrl.resume();
                }
                if t.split.enabled {
                    if let Some(mctrl) = self.controllers.borrow().get(&mobile_ctrl_key(&id)) {
                        mctrl.resume();
                    }
                }
            }
            if t.split.enabled && !is_blank_url(&url_str) {
                spawn_mobile_after = true;
            }
        }
        self.url_dirty = false;
        self.popup.hide();
        self.sync_url_edit();
        self.layout_children();
        if let Some(ctrl) = self.controllers.borrow().get(&id).cloned() {
            ctrl.navigate(&url_str);
            ctrl.focus();
        }
        if spawn_mobile_after {
            let mkey = mobile_ctrl_key(&id);
            if let Some(mctrl) = self.controllers.borrow().get(&mkey).cloned() {
                mctrl.navigate(&url_str);
            } else {
                self.spawn_mobile_webview_for(&id);
            }
        }
        self.action_notice = None;
        self.mark_session_dirty();
        self.repaint();
    }

    fn focus_url_bar_select_all(&self) {
        if self.core.lock.is_locked() || self.is_fullscreen() {
            return;
        }
        unsafe {
            let _ = SetFocus(Some(self.url_edit));
            SendMessageW(
                self.url_edit,
                EM_SETSEL,
                Some(WPARAM(0)),
                Some(LPARAM(isize::MAX)),
            );
        }
    }

    fn sync_url_edit(&mut self) {
        if self.url_dirty {
            return;
        }
        let text = match self.active_tab() {
            Some(t) if t.entry.url != "about:blank" => t.entry.url.clone(),
            _ => String::new(),
        };
        if get_edit_text(self.url_edit) == text {
            return;
        }
        self.suppress_edit = true;
        let w = HSTRING::from(text);
        unsafe {
            let _ = SetWindowTextW(self.url_edit, &w);
            if GetFocus() == self.url_edit {
                SendMessageW(
                    self.url_edit,
                    EM_SETSEL,
                    Some(WPARAM(0)),
                    Some(LPARAM(isize::MAX)),
                );
            }
        }
        self.suppress_edit = false;
    }

    fn viewport_px_rect(&self) -> RECT {
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        RECT {
            left: dip_to_px(self.viewport_rect_dip.x, dpi),
            top: dip_to_px(self.viewport_rect_dip.y, dpi),
            right: dip_to_px(self.viewport_rect_dip.x + self.viewport_rect_dip.w, dpi),
            bottom: dip_to_px(self.viewport_rect_dip.y + self.viewport_rect_dip.h, dpi),
        }
    }

    fn sync_universal_audio(&self) {
        let (vol, eff_muted) = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).effective_audio_state();
        for ctrl in self.controllers.borrow().values() {
            ctrl.set_muted(eff_muted);
        }
        let pids: Vec<u32> = self
            .tabs
            .iter()
            .filter_map(|t| t.entry.browser_pid)
            .filter(|&p| p != 0)
            .collect();
        apply_universal_audio(&pids, vol, eff_muted);
    }

    fn is_fullscreen(&self) -> bool {
        !self.core.lock.is_locked()
            && (self.manual_fullscreen || self.html_fullscreen_ctrl.is_some())
    }

    fn sync_fullscreen_window_state(&mut self) {
        let want_fs = self.is_fullscreen();
        unsafe {
            if want_fs && self.fullscreen_saved_win.is_none() {
                let style = GetWindowLongPtrW(self.hwnd, GWL_STYLE);
                let mut placement = WINDOWPLACEMENT {
                    length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                    ..Default::default()
                };
                let _ = GetWindowPlacement(self.hwnd, &mut placement);
                self.fullscreen_saved_win = Some(FullscreenSavedWindow { style, placement });

                self.popup.hide();
                self.menu_ctx = None;
                self.tooltip_key = None;
                self.drawer = None;
                self.drawer_win.hide();
                self.find_open = false;

                let fs_style = (WS_POPUP | WS_CLIPCHILDREN | WS_VISIBLE).0 as isize;
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, fs_style);
                let zero_margins = MARGINS::default();
                let _ = DwmExtendFrameIntoClientArea(self.hwnd, &zero_margins);

                let hmon = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    let mr = mi.rcMonitor;
                    let _ = SetWindowPos(
                        self.hwnd,
                        Some(HWND_TOP),
                        mr.left,
                        mr.top,
                        (mr.right - mr.left).max(320),
                        (mr.bottom - mr.top).max(240),
                        SWP_FRAMECHANGED | SWP_NOOWNERZORDER | SWP_NOACTIVATE,
                    );
                } else {
                    let _ = SetWindowPos(
                        self.hwnd,
                        Some(HWND_TOP),
                        0,
                        0,
                        0,
                        0,
                        SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER | SWP_NOACTIVATE,
                    );
                }
            } else if !want_fs {
                if let Some(saved) = self.fullscreen_saved_win.take() {
                    SetWindowLongPtrW(self.hwnd, GWL_STYLE, saved.style);
                    let _ = SetWindowPlacement(self.hwnd, &saved.placement);
                    if saved.placement.showCmd == SW_SHOWMAXIMIZED.0 as u32 {
                        let _ = ShowWindow(self.hwnd, SW_SHOWMAXIMIZED);
                    }
                    let margins = MARGINS {
                        cxLeftWidth: 0,
                        cxRightWidth: 0,
                        cyTopHeight: 1,
                        cyBottomHeight: 0,
                    };
                    let _ = DwmExtendFrameIntoClientArea(self.hwnd, &margins);
                    let _ = SetWindowPos(
                        self.hwnd,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }

    fn clear_html_fullscreen(&mut self, exit_dom_js: bool) {
        if let Some(fs_key) = self.html_fullscreen_ctrl.take() {
            if exit_dom_js {
                if let Some(ctrl) = self.controllers.borrow().get(&fs_key) {
                    ctrl.exit_dom_fullscreen();
                }
            }
            self.sync_fullscreen_window_state();
            self.layout_children();
            self.repaint();
        }
    }

    fn exit_fullscreen(&mut self, exit_dom_js: bool) {
        let had_any = self.manual_fullscreen
            || self.html_fullscreen_ctrl.is_some()
            || self.fullscreen_saved_win.is_some();
        if !had_any {
            return;
        }
        if let Some(fs_key) = self.html_fullscreen_ctrl.take() {
            if exit_dom_js {
                if let Some(ctrl) = self.controllers.borrow().get(&fs_key) {
                    ctrl.exit_dom_fullscreen();
                }
            }
        }
        self.manual_fullscreen = false;
        self.sync_fullscreen_window_state();
        self.layout_children();
        self.repaint();
    }

    /// Hides any revealed vault password and cancels its auto-hide timer
    /// (audit item 10).
    fn hide_revealed_password(&mut self) {
        self.revealed_password_id = None;
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_PASSWORD_REVEAL);
        }
    }

    /// Reveals a vault password and schedules its automatic re-hide.
    fn show_revealed_password(&mut self, entry_id: String) {
        self.revealed_password_id = Some(entry_id);
        unsafe {
            let _ = SetTimer(
                Some(self.hwnd),
                TIMER_PASSWORD_REVEAL,
                (PASSWORD_REVEAL_SECS * 1000) as u32,
                None,
            );
        }
    }

    // ---- Session restore (audit item 15) ----

    fn session_path(&self) -> PathBuf {
        session_path_for(&self.core.profiles_store_path)
    }

    fn session_restore_enabled(&self) -> bool {
        self.core
            .preferences
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .session_restore_enabled
    }

    /// Schedules a debounced session save (no-op while restore is off).
    fn mark_session_dirty(&self) {
        if self.session_restore_enabled() {
            unsafe {
                let _ = SetTimer(Some(self.hwnd), TIMER_SESSION_SAVE, 1_000, None);
            }
        }
    }

    fn save_session_now(&self, clean_shutdown: bool) {
        let path = self.session_path();
        if !self.session_restore_enabled() {
            clear_session_files(&path);
            return;
        }
        let inputs: Vec<SessionTabInput> = self
            .tabs
            .iter()
            .map(|t| SessionTabInput {
                profile_id: t.entry.profile_id.clone(),
                url: t.entry.url.clone(),
                title: t.entry.title.clone(),
                is_pinned: t.entry.is_pinned,
                is_ephemeral: t.entry.is_ephemeral,
            })
            .collect();
        let active_idx = self
            .active_tab_id
            .as_deref()
            .and_then(|id| self.tabs.iter().position(|t| t.entry.id == id));
        let session = build_saved_session(&inputs, active_idx, clean_shutdown, unix_now_secs());
        if session.tabs.is_empty() {
            clear_session_files(&path);
            return;
        }
        if let Err(e) = save_session(&path, &session) {
            eprintln!("ERROR menyimpan sesi: {e}");
        }
    }

    /// Moves a loaded startup session into the pending-modal slot and wakes
    /// the message loop so the prompt executes promptly.
    fn queue_session_restore_modal(&mut self) {
        if let Some(session) = self.pending_session_restore.take() {
            self.pending_modal = Some(PendingModal::RestoreSession { session });
            let tx = self.tx.clone();
            post_event(self.hwnd, &tx, AppEvent::DownloadListChanged);
        }
    }

    /// Closes every tab without recording closed-tab history or opening a
    /// replacement tab (used when restored tabs replace the startup tab).
    fn close_all_tabs_silent(&mut self) {
        let old_tabs: Vec<LocalTab> = std::mem::take(&mut self.tabs);
        for t in &old_tabs {
            {
                let mut ctrls = self.controllers.borrow_mut();
                if let Some(ctrl) = ctrls.remove(&t.entry.id) {
                    ctrl.close();
                }
                if let Some(mctrl) = ctrls.remove(&mobile_ctrl_key(&t.entry.id)) {
                    mctrl.close();
                }
            }
            self.core.adblock.remove_tab_stats(&t.entry.id);
            if t.entry.is_ephemeral {
                let data_dir = t.data_dir.clone();
                std::thread::spawn(move || {
                    let _ = delete_dir_with_retry(
                        &PathBuf::from(data_dir),
                        5,
                        std::time::Duration::from_millis(80),
                    );
                });
            }
        }
        self.active_tab_id = None;
    }

    fn restore_session_tabs(&mut self, session: &SavedSession) {
        self.pending_startup_tab = None;
        self.close_all_tabs_silent();
        for t in &session.tabs {
            self.open_tab(t.profile_id.clone(), false, Some(&t.url));
            if let Some(last) = self.tabs.last_mut() {
                last.entry.is_pinned = t.is_pinned;
                if !t.title.is_empty() {
                    last.entry.title = t.title.clone();
                }
            }
        }
        if let Some(idx) = session.active_index {
            if idx < self.tabs.len() {
                let id = self.tabs[idx].entry.id.clone();
                self.activate_tab_by_id(&id);
            }
        }
        self.mark_session_dirty();
    }

    /// Reopens the most recently closed regular tab (Ctrl+Shift+T).
    fn reopen_closed_tab(&mut self) {
        let Some(closed) = self.closed_tabs.pop() else {
            self.action_notice =
                Some("Tidak ada tab tertutup yang dapat dibuka kembali.".to_string());
            if self.drawer.is_some() {
                self.sync_drawer(false);
            }
            return;
        };
        self.open_tab(closed.profile_id.clone(), false, Some(&closed.url));
        if let Some(last) = self.tabs.last_mut() {
            last.entry.is_pinned = closed.is_pinned;
            if !closed.title.is_empty() {
                last.entry.title = closed.title.clone();
            }
        }
        let label = if closed.title.trim().is_empty() {
            closed.url.clone()
        } else {
            closed.title.clone()
        };
        self.action_notice = Some(format!("Tab dibuka kembali: {label}"));
    }

    fn lock_browser_now(&mut self) {
        if !self.core.lock.lock() {
            return;
        }
        self.exit_fullscreen(true);
        self.core.passwords.clear_memory_cache();
        self.hide_revealed_password();
        self.lock_error = None;
        self.drawer = None;
        self.drawer_win.hide();
        self.popup.hide();
        self.menu_ctx = None;
        self.tooltip_key = None;
        self.find_open = false;
        unsafe {
            let _ = SetWindowTextW(self.lock_edit, w!(""));
        }
        self.layout_children();
        unsafe {
            let _ = SetFocus(Some(self.lock_edit));
        }
        self.repaint();
    }

    fn try_unlock_browser(&mut self) {
        let pw = get_edit_text(self.lock_edit);
        unsafe {
            let _ = SetWindowTextW(self.lock_edit, w!(""));
        }
        match self.core.lock.verify_and_unlock(&pw, unix_now_secs()) {
            Ok(()) => {
                self.lock_error = None;
                unsafe {
                    let _ = ShowWindow(self.lock_edit, SW_HIDE);
                    let _ = ShowWindow(self.url_edit, SW_SHOW);
                }
                if let Some((pk, eph, u)) = self.pending_startup_tab.take() {
                    self.open_tab(pk, eph, u.as_deref());
                }
                let queued_ext: Vec<String> = std::mem::take(&mut self.pending_external_urls);
                for u in queued_ext {
                    self.open_external_launch_target(&u);
                }
                // Audit item 15: offer session restore right after unlock.
                if self.pending_session_restore.is_some() {
                    self.queue_session_restore_modal();
                }
                self.sync_url_edit();
                self.layout_children();
                self.sync_universal_audio();
                if let Some(id) = self.active_tab_id.clone() {
                    if let Some(ctrl) = self.controllers.borrow().get(&id).cloned() {
                        ctrl.focus();
                    }
                } else {
                    unsafe {
                        let _ = SetFocus(Some(self.url_edit));
                    }
                }
                self.repaint();
            }
            Err(err) => {
                self.lock_error = Some(err);
                unsafe {
                    let _ = SetFocus(Some(self.lock_edit));
                }
                self.repaint();
            }
        }
    }

    /// Publishes each tab's Dual-View state to its WebView2 controllers so
    /// the bridge handler can reject sync messages unless Dual-View is
    /// actually active for that tab (audit item 6).
    fn refresh_sync_bridge_flags(&self) {
        let flags: Vec<(String, bool)> = self
            .tabs
            .iter()
            .map(|t| (t.entry.id.clone(), t.split.enabled))
            .collect();
        let ctrls = self.controllers.borrow();
        for (tab_id, enabled) in &flags {
            if let Some(c) = ctrls.get(tab_id) {
                c.set_dual_view_active(*enabled);
            }
            let mkey = mobile_ctrl_key(tab_id);
            if let Some(c) = ctrls.get(&mkey) {
                c.set_dual_view_active(*enabled);
            }
        }
    }

    fn layout_children(&mut self) {
        self.refresh_sync_bridge_flags();
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let w_dip = px_to_dip((rc.right - rc.left).max(1), dpi);
        let h_dip = px_to_dip((rc.bottom - rc.top).max(1), dpi);

        let density = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).ui_density;
        let (tab_h, bar_h) = shell_metrics(density);

        if self.core.lock.is_locked() {
            let top_h = tab_h + bar_h;
            self.viewport_rect_dip =
                LogicalRect::new(0.0, top_h, w_dip.max(100.0), (h_dip - top_h).max(80.0));
            let vp_px = self.viewport_px_rect();
            self.drawer_win.hide();
            self.popup.hide();
            for ctrl in self.controllers.borrow().values() {
                ctrl.set_bounds(vp_px, false);
            }
            let card_w = (w_dip - 48.0).clamp(260.0, 400.0);
            let card_h = 248.0;
            let card_x = (w_dip - card_w) * 0.5;
            let card_y = tab_h + ((h_dip - tab_h - card_h) * 0.5).max(16.0);
            let fallback_text_h = dip_to_px(18.0, dpi);
            let text_h = measure_font_line_height_px(self.hwnd, self.edit_font.get(), fallback_text_h);
            let box_y_px = dip_to_px(card_y + 116.0, dpi);
            let box_h_px = dip_to_px(34.0, dpi);
            let (ed_y, ed_h) = compute_centered_edit_box(box_y_px, box_h_px, text_h);
            unsafe {
                let _ = ShowWindow(self.url_edit, SW_HIDE);
                let _ = ShowWindow(self.find_edit, SW_HIDE);
                let _ = SetWindowPos(
                    self.lock_edit,
                    None,
                    dip_to_px(card_x + 28.0, dpi),
                    ed_y,
                    dip_to_px((card_w - 56.0).max(80.0), dpi),
                    ed_h,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            return;
        }

        let find_h = if self.find_open { 38.0 } else { 0.0 };
        let top_h = tab_h + bar_h + find_h;
        let in_fullscreen = self.is_fullscreen();
        self.viewport_rect_dip = compute_viewport_rect_dip(w_dip, h_dip, top_h, in_fullscreen);

        if in_fullscreen {
            self.omnibox_rect = LogicalRect::new(0.0, 0.0, 0.0, 0.0);
            unsafe {
                let _ = ShowWindow(self.lock_edit, SW_HIDE);
                let _ = ShowWindow(self.url_edit, SW_HIDE);
                let _ = ShowWindow(self.find_edit, SW_HIDE);
            }
        } else {
            // Compute omnibox bounds in Row 2
            let role_name = self.active_tab().map(|t| t.entry.profile_key.as_str()).unwrap_or("Role");
            let role_name_w = measure_text_width(&self.factories.dwrite, &self.factories.ui_11, role_name);
            let has_update = self.update_result.as_ref().is_some_and(|u| u.available);
            let app_mode = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).app_mode;
            let nav = compute_nav_layout(w_dip, tab_h, bar_h, role_name_w, has_update, app_mode);
            self.omnibox_rect = nav.omnibox_rect;

            let zoom_w = if self.active_tab().is_some_and(|t| {
                !t.split.enabled && !t.mobile_sim.enabled && (t.entry.zoom_factor - 1.0).abs() > 0.01
            }) {
                48.0
            } else {
                0.0
            };
            let (eff_muted, adblock_w) = {
                let p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                let (_, m) = p.effective_audio_state();
                let ab_w = self.omnibox_adblock_chip_width(&p.adblock, self.omnibox_rect.w);
                (m, ab_w)
            };
            let show_audio_chip = (eff_muted || self.active_tab().is_some_and(|t| t.entry.is_playing_audio))
                && self.omnibox_rect.w > 150.0;
            let audio_w = if show_audio_chip { 26.0 } else { 0.0 };
            let star_w = if self.omnibox_rect.w > 110.0 { 26.0 } else { 0.0 };
            let fallback_text_h = dip_to_px(18.0, dpi);
            let text_h = measure_font_line_height_px(self.hwnd, self.edit_font.get(), fallback_text_h);
            let omni_y_px = dip_to_px(self.omnibox_rect.y, dpi);
            let omni_h_px = dip_to_px(self.omnibox_rect.h, dpi);
            let ed_x = dip_to_px(self.omnibox_rect.x + 28.0, dpi);
            let (ed_y, ed_h) = compute_centered_edit_box(omni_y_px, omni_h_px, text_h);
            let ed_w = dip_to_px(
                (self.omnibox_rect.w - 60.0 - zoom_w - audio_w - adblock_w - star_w).max(40.0),
                dpi,
            );
            unsafe {
                let _ = ShowWindow(self.lock_edit, SW_HIDE);
                let _ = ShowWindow(self.url_edit, SW_SHOW);
                let _ = SetWindowPos(
                    self.url_edit,
                    None,
                    ed_x,
                    ed_y,
                    ed_w,
                    ed_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }

            // Find bar edit
            unsafe {
                if self.find_open {
                    let fy = tab_h + bar_h + 7.0;
                    let _ = SetWindowPos(
                        self.find_edit,
                        None,
                        dip_to_px((w_dip - 300.0).max(16.0), dpi),
                        dip_to_px(fy, dpi),
                        dip_to_px(210.0, dpi),
                        dip_to_px(24.0, dpi),
                        SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                } else {
                    let _ = ShowWindow(self.find_edit, SW_HIDE);
                }
            }
        }

        // Sync active WebView2 bounds, visibility, and responsive split viewport scaling
        let vp_px = self.viewport_px_rect();
        let active_msim_layout = self.active_tab().and_then(|t| self.active_mobile_sim_layout(t));
        let mut mobile_emu_updates: Vec<(String, u32, u32, bool)> = Vec::new();
        let mut mobile_sim_updates: Vec<(String, MobileSimConfig, f32)> = Vec::new();
        let dev_mode = self.is_dev_mode();
        let html_fs_ctrl = self.html_fullscreen_ctrl.as_deref();
        let active_tab_id_snap = self.active_tab_id.clone();
        let ctrls = self.controllers.borrow();
        for t in &mut self.tabs {
            let vis = active_tab_id_snap.as_deref() == Some(t.entry.id.as_str())
                && !t.entry.is_sleeping
                && t.entry.crash_kind.is_none()
                && !is_blank_url(&t.entry.url);
            let mkey = mobile_ctrl_key(&t.entry.id);
            if t.split.enabled {
                let (show_desk, show_mob, use_split) =
                    resolve_split_fullscreen_visibility(&t.entry.id, &mkey, vis, html_fs_ctrl);
                if use_split {
                    let sl = compute_split_layout(
                        self.viewport_rect_dip.x,
                        self.viewport_rect_dip.y,
                        self.viewport_rect_dip.w,
                        self.viewport_rect_dip.h,
                        &t.split,
                    );
                    if let Some(ctrl) = ctrls.get(&t.entry.id) {
                        ctrl.set_bounds(logical_to_px_rect(split_rect_to_logical(sl.desktop), dpi), vis);
                        ctrl.set_zoom(sl.desktop_zoom);
                    }
                    if let Some(mctrl) = ctrls.get(&mkey) {
                        mctrl.set_bounds(logical_to_px_rect(split_rect_to_logical(sl.mobile), dpi), vis);
                        mctrl.set_zoom(1.0);
                        let mw = sl.mobile.w.round().max(240.0) as u32;
                        let mh = sl.mobile.h.round().max(320.0) as u32;
                        let next_emu = (mw, mh, t.split.mobile_ua);
                        if t.last_mobile_emulation != Some(next_emu) {
                            t.last_mobile_emulation = Some(next_emu);
                            mobile_emu_updates.push((mkey, mw, mh, t.split.mobile_ua));
                        }
                    }
                } else {
                    if let Some(ctrl) = ctrls.get(&t.entry.id) {
                        ctrl.set_bounds(vp_px, show_desk);
                        if show_desk {
                            ctrl.set_zoom(1.0);
                        }
                    }
                    if let Some(mctrl) = ctrls.get(&mkey) {
                        mctrl.set_bounds(vp_px, show_mob);
                        if show_mob {
                            mctrl.set_zoom(1.0);
                        }
                    }
                }
            } else if dev_mode && t.mobile_sim.enabled {
                if html_fs_ctrl == Some(t.entry.id.as_str()) {
                    if let Some(ctrl) = ctrls.get(&t.entry.id) {
                        ctrl.set_bounds(vp_px, vis);
                    }
                } else if active_tab_id_snap.as_deref() == Some(t.entry.id.as_str()) {
                    if let Some(msl) = active_msim_layout {
                        if let Some(ctrl) = ctrls.get(&t.entry.id) {
                            ctrl.set_bounds(logical_to_px_rect(stage_rect_to_logical(msl.webview), dpi), vis);
                            ctrl.set_zoom(1.0);
                            let scale_milli = (msl.effective_scale * 1000.0).round() as u32;
                            let next_sig = (t.mobile_sim.clone(), scale_milli);
                            if t.last_mobile_sim_sig.as_ref() != Some(&next_sig) {
                                t.last_mobile_sim_sig = Some(next_sig);
                                mobile_sim_updates.push((
                                    t.entry.id.clone(),
                                    t.mobile_sim.clone(),
                                    msl.effective_scale,
                                ));
                            }
                        }
                    }
                } else if let Some(ctrl) = ctrls.get(&t.entry.id) {
                    ctrl.set_bounds(vp_px, false);
                }
                if let Some(mctrl) = ctrls.get(&mkey) {
                    mctrl.set_bounds(vp_px, false);
                }
            } else {
                if let Some(ctrl) = ctrls.get(&t.entry.id) {
                    ctrl.set_bounds(vp_px, vis);
                }
                if let Some(mctrl) = ctrls.get(&mkey) {
                    mctrl.set_bounds(vp_px, false);
                }
            }
        }
        for (mkey, mw, mh, use_ua) in mobile_emu_updates {
            if let Some(mctrl) = ctrls.get(&mkey) {
                mctrl.set_mobile_emulation(mw, mh, use_ua);
            }
        }
        for (tid, cfg, scale) in mobile_sim_updates {
            if let Some(ctrl) = ctrls.get(&tid) {
                ctrl.apply_mobile_simulation(&cfg, scale);
            }
        }
        drop(ctrls);
        self.reposition_drawer();
    }

    fn compute_drawer_rect_px(&self) -> (i32, i32, i32, i32) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let density = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).ui_density;
        let (tab_h, bar_h) = shell_metrics(density);
        let top_h = tab_h + bar_h + if self.find_open { 38.0 } else { 0.0 };
        let top_px = dip_to_px(top_h, dpi);
        let avail_w = (rc.right - rc.left).max(200);
        let w_px =
            dip_to_px(DRAWER_WIDTH_DIP, dpi).min((avail_w - dip_to_px(16.0, dpi)).max(200));
        let left_px = if self.drawer == Some(DrawerTab::Bookmarks) {
            0
        } else {
            (rc.right - w_px).max(0)
        };
        let h_px = (rc.bottom - top_px).max(120);
        (left_px, top_px, w_px, h_px)
    }

    fn reposition_drawer(&self) {
        if self.drawer.is_none() || unsafe { IsIconic(self.hwnd).as_bool() } {
            self.drawer_win.hide();
            return;
        }
        let (x, y, w, h) = self.compute_drawer_rect_px();
        self.drawer_win.reposition(x, y, w, h);
    }

    fn sync_drawer(&self, reset_scroll: bool) {
        let Some(active_drawer) = self.drawer else {
            self.drawer_win.hide();
            return;
        };
        if unsafe { IsIconic(self.hwnd).as_bool() } {
            self.drawer_win.hide();
            return;
        }
        let (pt_x, pt_y, w_px, h_px) = self.compute_drawer_rect_px();

        let prefs = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let open_entries: Vec<TabEntry> = self.tabs.iter().map(|t| t.entry.clone()).collect();
        let summaries = roletab_core::profile::build_profile_summaries(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            &open_entries,
            prefs.default_profile.as_deref(),
        );
        let workspaces = load_workspaces(&self.core.workspaces_path);
        let total_mem = compute_dedup_memory_mb(&open_entries);
        let is_eph = self
            .active_tab()
            .map(|t| t.entry.is_ephemeral)
            .unwrap_or(true);
        let effective_dl = self.core.effective_downloads_dir().display().to_string();
        let has_custom_dl = prefs
            .downloads_dir
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());

        let active_pers_id = self
            .active_tab()
            .filter(|t| !t.entry.is_ephemeral)
            .map(|t| t.entry.profile_id.clone());
        let active_origin = self
            .active_tab()
            .and_then(|t| normalize_password_origin(&t.entry.url));
        let monitor_dns_profile_id = self
            .monitor_dns_profile_id
            .clone()
            .filter(|pid| summaries.iter().any(|p| &p.id == pid))
            .or_else(|| active_pers_id.clone())
            .or_else(|| summaries.iter().find(|p| p.is_default).map(|p| p.id.clone()))
            .or_else(|| summaries.first().map(|p| p.id.clone()));

        let mut passwords = monitor_dns_profile_id
            .as_deref()
            .map(|pid| self.core.passwords.list_for_profile(pid))
            .unwrap_or_default();
        if let Some(orig) = active_origin.as_deref() {
            passwords.sort_by_key(|e| if e.origin == orig { 0_u8 } else { 1_u8 });
        }
        let password_never_count = monitor_dns_profile_id
            .as_deref()
            .map(|pid| self.core.passwords.never_count(pid))
            .unwrap_or(0);
        let password_load_error = monitor_dns_profile_id
            .as_deref()
            .and_then(|pid| self.core.passwords.vault_load_error(pid));
        let site_permissions = monitor_dns_profile_id
            .as_deref()
            .map(|pid| {
                self.core
                    .site_permissions_for(pid)
                    .lock()
                    .unwrap()
                    .entries()
            })
            .unwrap_or_default();

        let bm_filter_pid = match self.bookmark_filter {
            BookmarkScopeFilter::All => None,
            BookmarkScopeFilter::ActiveProfile => active_pers_id.as_deref(),
        };
        let bookmarks = if self.bookmark_filter == BookmarkScopeFilter::ActiveProfile && bm_filter_pid.is_none() {
            Vec::new()
        } else {
            self.core.bookmarks.list(bm_filter_pid, &self.bookmark_query)
        };

        let snap = DrawerSnapshot {
            active: active_drawer,
            monitor_subtab: self.monitor_subtab,
            is_ephemeral: is_eph,
            active_tab_profile_id: active_pers_id,
            active_origin,
            monitor_dns_profile_id,
            pending_dns_profiles: self.pending_dns_profiles.clone(),
            pending_proxy_profiles: self.pending_proxy_profiles.clone(),
            passwords,
            password_never_count,
            password_load_error,
            site_permissions,
            revealed_password_id: self.revealed_password_id.clone(),
            history: self.history_rows.clone(),
            history_query: self.history_filter.clone(),
            bookmarks,
            bookmark_query: self.bookmark_query.clone(),
            bookmark_filter: self.bookmark_filter,
            bookmark_notice: self.bookmark_notice.clone(),
            action_notice: self.action_notice.clone(),
            local_tz_offset_secs: local_utc_offset_secs(),
            now_ms: unix_now_ms(),
            profiles: summaries,
            profile_query: self.profile_query.clone(),
            downloads: self.downloads.clone(),
            torrents: self.torrents.clone(),
            download_filter: self.download_filter,
            download_query: self.download_query.clone(),
            downloads_dir_display: effective_dl,
            has_custom_downloads_dir: has_custom_dl,
            workspaces,
            tabs: open_entries,
            total_memory_mb: total_mem,
            prefs,
            lock_enabled: self.core.lock.is_enabled(),
            default_browser_status: self.default_browser_status,
            default_browser_notice: self.default_browser_notice.clone(),
            update_result: self.update_result.clone(),
            update_status: self.update_status.clone(),
            update_percent: self.update_percent,
            webview2_version: self.webview2_version.clone(),
            dev_query: self.dev_query.clone(),
            dev_dual_view_active: self.active_tab().is_some_and(|t| t.split.enabled),
            dev_mobile_sim_active: self.active_tab().is_some_and(|t| t.mobile_sim.enabled),
            dev_split_config: self
                .active_tab()
                .map(|t| t.split.clone())
                .unwrap_or_default(),
            dev_desktop_zoom_pct: self
                .active_tab()
                .and_then(|t| self.active_split_layout(t))
                .map(|sl| (sl.desktop_zoom * 100.0).round() as u32)
                .unwrap_or(100),
            dev_active_config_tab: self.dev_active_config_tab,
            dev_can_devtools: self.active_tab().is_some(),
            ai_subtab: self.ai_subtab,
            ai_chat: self.ai_chat.clone(),
            ai_chat_status: self.ai_chat_status.clone(),
            ai_images: self.ai_images.clone(),
            ai_image_status: self.ai_image_status.clone(),
        };
        self.drawer_win.show_or_update(
            pt_x,
            pt_y,
            w_px,
            h_px,
            reset_scroll,
            snap,
        );
    }

    fn repaint(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn hit_at(&self, px: f32, py: f32) -> Option<HitAction> {
        self.hits.iter().find(|h| h.rect.contains(px, py)).map(|h| h.action.clone())
    }

    fn reload_history_rows(&mut self) {
        let Some(t) = self.active_tab() else {
            self.history_rows.clear();
            return;
        };
        if t.entry.is_ephemeral {
            self.history_rows.clear();
            return;
        }
        self.history_rows = self.core.history.list(
            &t.entry.profile_id,
            &self.history_filter,
            0,
            200,
            unix_now_ms(),
        );
    }

    fn refresh_suggestions(&mut self) {
        let Some(t) = self.active_tab() else {
            return;
        };
        let bm = if self.typed_query.trim().is_empty() {
            Vec::new()
        } else {
            let bm_pid = if t.entry.is_ephemeral {
                None
            } else {
                Some(t.entry.profile_id.as_str())
            };
            self.core
                .bookmarks
                .search_suggestions(bm_pid, t.entry.is_ephemeral, &self.typed_query, 4)
        };
        let hist = if t.entry.is_ephemeral {
            Vec::new()
        } else {
            self.core.history.search(&t.entry.profile_id, &self.typed_query, 7, unix_now_ms())
        };
        self.suggestions = build_suggestions_with_bookmarks(&self.typed_query, bm, hist);
        self.suggest_sel = -1;
        if self.suggestions.is_empty() {
            self.popup.hide();
            return;
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let mut pt = POINT {
            x: dip_to_px(self.omnibox_rect.x, dpi),
            y: dip_to_px(self.omnibox_rect.y + self.omnibox_rect.h + 2.0, dpi),
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut pt);
        }
        self.popup
            .show_suggestions(pt.x, pt.y, self.omnibox_rect.w, self.suggestions.clone(), -1);
    }

    fn show_role_picker_menu(&mut self) {
        if self.popup.is_visible() && matches!(self.menu_ctx, Some(MenuContext::RolePicker(_))) {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
        let profiles = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def.as_deref(),
        );
        let mut rows = Vec::new();
        let mut ctx = Vec::new();
        for p in profiles {
            let id = format!("role:{}", p.id);
            ctx.push((id.clone(), p.id.clone(), false));
            rows.push(MenuRow {
                id,
                label: p.name,
                badge_color: Some(p.color),
                is_separator: false,
            });
        }
        rows.push(MenuRow {
            id: "sep".into(),
            label: "".into(),
            badge_color: None,
            is_separator: true,
        });
        rows.push(MenuRow {
            id: "eph".into(),
            label: "Tab Ephemeral Baru".into(),
            badge_color: Some(EPHEMERAL_BADGE_COLOR.into()),
            is_separator: false,
        });
        rows.push(MenuRow {
            id: "create".into(),
            label: "Buat Profil".into(),
            badge_color: None,
            is_separator: false,
        });
        self.menu_ctx = Some(MenuContext::RolePicker(ctx));
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let mut pt = POINT {
            x: dip_to_px(132.0, dpi),
            y: dip_to_px(72.0, dpi),
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut pt);
        }
        self.popup.show_menu(pt.x, pt.y, 210.0, rows);
    }

    fn show_overflow_menu(&mut self) {
        if self.popup.is_visible() && matches!(self.menu_ctx, Some(MenuContext::TabOverflow)) {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let mut rows = Vec::new();
        for t in &self.tabs {
            let title = if t.entry.title.trim().is_empty() { &t.entry.url } else { &t.entry.title };
            rows.push(MenuRow {
                id: format!("ovf:{}", t.entry.id),
                label: format!("[{}] {}", t.entry.profile_key, title),
                badge_color: Some(t.entry.profile_color.clone()),
                is_separator: false,
            });
        }
        self.menu_ctx = Some(MenuContext::TabOverflow);
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let w_dip = px_to_dip(rc.right - rc.left, dpi);
        let mut pt = POINT {
            x: dip_to_px((w_dip - 260.0).max(20.0), dpi),
            y: dip_to_px(38.0, dpi),
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut pt);
        }
        self.popup.show_menu(pt.x, pt.y, 250.0, rows);
    }

    fn show_tab_context_menu(&mut self, tab_id: String, screen_pt: POINT) {
        let pinned = self
            .tabs
            .iter()
            .find(|t| t.entry.id == tab_id)
            .is_some_and(|t| t.entry.is_pinned);
        let rows = vec![
            MenuRow {
                id: "ctx:pin".into(),
                label: if pinned { "Lepas Sematan" } else { "Sematkan Tab" }.into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "ctx:sleep".into(),
                label: "Sleep Tab".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "ctx:close".into(),
                label: "Tutup Tab".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "ctx:others".into(),
                label: "Tutup Lainnya".into(),
                badge_color: None,
                is_separator: false,
            },
        ];
        self.menu_ctx = Some(MenuContext::TabContext(tab_id));
        self.popup.show_menu(screen_pt.x, screen_pt.y, 170.0, rows);
    }

    fn show_devtools_picker_menu(&mut self, tab_id: String) {
        if self.popup.is_visible()
            && matches!(&self.menu_ctx, Some(MenuContext::DevToolsPicker(cur)) if cur == &tab_id)
        {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let rows = vec![
            MenuRow {
                id: "dt:desktop".into(),
                label: "DevTools Desktop".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "dt:mobile".into(),
                label: "DevTools Mobile".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "dt:both".into(),
                label: "Buka Keduanya".into(),
                badge_color: None,
                is_separator: false,
            },
        ];
        self.menu_ctx = Some(MenuContext::DevToolsPicker(tab_id));
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let w_dip = px_to_dip((rc.right - rc.left).max(1), dpi);
        let density = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).ui_density;
        let (tab_h, bar_h) = shell_metrics(density);
        let mut pt = POINT {
            x: dip_to_px((w_dip - 188.0).max(12.0), dpi),
            y: dip_to_px(tab_h + bar_h + 2.0, dpi),
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut pt);
        }
        self.popup.show_menu(pt.x, pt.y, 178.0, rows);
    }

    fn show_profile_actions_menu(&mut self, pid: String, screen_x: i32, screen_y: i32) {
        if self.popup.is_visible()
            && matches!(&self.menu_ctx, Some(MenuContext::ProfileActions(cur)) if cur == &pid)
        {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let is_default = find_profile_record(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            &pid,
        )
        .is_some_and(|r| r.is_default);
        let rows = vec![
            MenuRow {
                id: "pa:open".into(),
                label: "Tab Baru".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "pa:edit".into(),
                label: "Edit Profil".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "pa:dns".into(),
                label: "Atur DNS".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "pa:proxy".into(),
                label: "Atur Proxy".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "pa:default".into(),
                label: if is_default { "Hapus Default" } else { "Set Profil Default" }.into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "pa:export".into(),
                label: "Ekspor Zip".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "pa:clear_cache".into(),
                label: "Clear Cache".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "pa:clear".into(),
                label: "Bersihkan Data".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "sep".into(),
                label: String::new(),
                badge_color: None,
                is_separator: true,
            },
            MenuRow {
                id: "pa:delete".into(),
                label: "Hapus Profil".into(),
                badge_color: None,
                is_separator: false,
            },
        ];
        self.menu_ctx = Some(MenuContext::ProfileActions(pid));
        self.popup.show_menu(screen_x, screen_y, 190.0, rows);
    }

    fn show_bookmark_actions_menu(&mut self, bm_id: String, screen_x: i32, screen_y: i32) {
        if self.popup.is_visible()
            && matches!(&self.menu_ctx, Some(MenuContext::BookmarkActions(cur)) if cur == &bm_id)
        {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
        let profiles = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def.as_deref(),
        );
        let mut rows = vec![
            MenuRow {
                id: "bm:new_tab".into(),
                label: "Buka Tab Baru".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "bm:edit".into(),
                label: "Edit Bookmark".into(),
                badge_color: None,
                is_separator: false,
            },
            MenuRow {
                id: "sep".into(),
                label: String::new(),
                badge_color: None,
                is_separator: true,
            },
        ];
        for p in profiles.into_iter().take(6) {
            rows.push(MenuRow {
                id: format!("bm:open_prof:{}", p.id),
                label: format!("Buka: {}", p.name),
                badge_color: Some(p.color),
                is_separator: false,
            });
        }
        rows.push(MenuRow {
            id: "sep2".into(),
            label: String::new(),
            badge_color: None,
            is_separator: true,
        });
        rows.push(MenuRow {
            id: "bm:delete".into(),
            label: "Hapus Bookmark".into(),
            badge_color: None,
            is_separator: false,
        });
        self.menu_ctx = Some(MenuContext::BookmarkActions(bm_id));
        self.popup.show_menu(screen_x, screen_y, 196.0, rows);
    }

    fn show_download_item_actions_menu(
        &mut self,
        item_id: String,
        is_torrent: bool,
        screen_x: i32,
        screen_y: i32,
    ) {
        if self.popup.is_visible()
            && matches!(
                &self.menu_ctx,
                Some(MenuContext::DownloadItemActions { id, is_torrent: cur_tor })
                if id == &item_id && *cur_tor == is_torrent
            )
        {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let mut rows: Vec<MenuRow> = Vec::new();
        let row = |id: &str, label: &str| MenuRow {
            id: id.to_string(),
            label: label.to_string(),
            badge_color: None,
            is_separator: false,
        };
        let sep = || MenuRow {
            id: "sep".into(),
            label: String::new(),
            badge_color: None,
            is_separator: true,
        };
        if is_torrent {
            let Some(tor) = self.torrents.iter().find(|t| t.id == item_id) else {
                return;
            };
            match tor.state {
                TorrentState::Initializing | TorrentState::Downloading | TorrentState::Seeding => {
                    rows.push(row("dlm:pause", "Jeda"));
                }
                TorrentState::Paused | TorrentState::Error => {
                    rows.push(row("dlm:resume", "Lanjut"));
                }
                TorrentState::Completed => {
                    rows.push(row("dlm:open", "Buka File"));
                    rows.push(row("dlm:reveal", "Buka Folder"));
                    let p = resolve_torrent_open_path(tor);
                    if !resolve_torrent_media_targets(&p).is_empty() {
                        rows.push(row("dlm:open_os", "Buka Aplikasi OS"));
                    }
                }
            }
        } else {
            let Some(dl) = self.downloads.iter().find(|d| d.id == item_id) else {
                return;
            };
            match dl.status {
                DownloadStatus::InProgress => {
                    rows.push(row("dlm:pause", "Jeda"));
                    rows.push(row("dlm:cancel", "Batal"));
                }
                DownloadStatus::Paused => {
                    rows.push(row("dlm:resume", "Lanjut"));
                    rows.push(row("dlm:cancel", "Batal"));
                }
                DownloadStatus::Failed | DownloadStatus::Cancelled => {
                    rows.push(row("dlm:resume", "Lanjut"));
                }
                DownloadStatus::Completed => {
                    rows.push(row("dlm:open", "Buka File"));
                    rows.push(row("dlm:reveal", "Buka Folder"));
                    if classify_local_media_file(std::path::Path::new(&dl.path))
                        .is_some_and(LocalMediaKind::is_rich_media)
                    {
                        rows.push(row("dlm:open_os", "Buka Aplikasi OS"));
                    }
                }
            }
        }
        rows.push(sep());
        rows.push(row("dlm:remove_list", "Hapus Riwayat"));
        rows.push(row("dlm:remove_disk", "Hapus dari Disk"));
        self.menu_ctx = Some(MenuContext::DownloadItemActions {
            id: item_id,
            is_torrent,
        });
        self.popup.show_menu(screen_x, screen_y, 190.0, rows);
    }

    fn open_bookmark_url_with_binding(
        &mut self,
        url: &str,
        target_profile_id: Option<&str>,
        force_new_tab: bool,
    ) {
        let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
        let profiles = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def.as_deref(),
        );
        let avail_ids: Vec<String> = profiles.into_iter().map(|p| p.id).collect();
        let (active_pid, active_eph) = self
            .active_tab()
            .map(|t| (Some(t.entry.profile_id.clone()), t.entry.is_ephemeral))
            .unwrap_or((None, true));
        let (resolved_opt, needs_target_prof) = resolve_bookmark_open_profile(
            target_profile_id,
            &avail_ids,
            active_pid.as_deref(),
            active_eph,
        );
        if needs_target_prof {
            if let Some(pid) = resolved_opt {
                self.open_tab(pid, false, Some(url));
                return;
            }
        }
        if force_new_tab {
            let (pid, eph) = self
                .active_tab()
                .map(|t| (t.entry.profile_id.clone(), t.entry.is_ephemeral))
                .unwrap_or_else(|| {
                    def.filter(|d| avail_ids.iter().any(|p| p == d))
                        .or_else(|| avail_ids.into_iter().next())
                        .map(|id| (id, false))
                        .unwrap_or_else(|| ("ephemeral".to_string(), true))
                });
            self.open_tab(pid, eph, Some(url));
        } else {
            self.navigate_active(url);
        }
    }

    fn prompt_bookmark_for_active_tab(&mut self) {
        let Some(t) = self.active_tab().cloned() else {
            return;
        };
        let Ok(clean_url) = normalize_bookmark_url(&t.entry.url) else {
            self.bookmark_notice = Some("Buka halaman web terlebih dahulu.".into());
            if self.drawer == Some(DrawerTab::Bookmarks) {
                self.sync_drawer(false);
            }
            return;
        };
        if let Some(existing) = self.core.bookmarks.find_by_url(&clean_url) {
            self.open_bookmark_modal_for_entry(existing);
        } else {
            let title = if t.entry.title.trim().is_empty() {
                clean_url.clone()
            } else {
                t.entry.title
            };
            self.pending_modal = Some(PendingModal::BookmarkUpsert {
                edit_id: None,
                title,
                url: clean_url,
                folder: DEFAULT_BOOKMARK_FOLDER.into(),
                target_profile_id: (!t.entry.is_ephemeral).then_some(t.entry.profile_id),
                profile_only: false,
                favicon_url: t.entry.favicon_url,
            });
        }
    }

    fn open_bookmark_modal_for_entry(&mut self, bm: BookmarkEntry) {
        self.pending_modal = Some(PendingModal::BookmarkUpsert {
            edit_id: Some(bm.id),
            title: bm.title,
            url: bm.url,
            folder: bm.folder,
            target_profile_id: bm.target_profile_id,
            profile_only: bm.profile_only,
            favicon_url: bm.favicon_url,
        });
    }

    fn show_drawer_dropdown_menu(
        &mut self,
        kind: DropdownKind,
        anchor_right_x: i32,
        anchor_y: i32,
    ) {
        if self.popup.is_visible()
            && matches!(&self.menu_ctx, Some(MenuContext::DrawerDropdown(cur)) if cur == &kind)
        {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let (prefs, lock_enabled, dot_hex) = {
            let p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            let dot = p.accent_color.clone().unwrap_or_else(|| "#3B82F6".to_string());
            (p.clone(), self.core.lock.is_enabled(), dot)
        };
        let opt = |id: &str, label: &str, active: bool| MenuRow {
            id: id.into(),
            label: label.into(),
            badge_color: if active { Some(dot_hex.clone()) } else { None },
            is_separator: false,
        };
        let rows: Vec<MenuRow> = match &kind {
            DropdownKind::AppMode => vec![
                opt("mode:casual", "Kasual", prefs.app_mode == AppMode::Casual),
                opt("mode:developer", "Developer", prefs.app_mode == AppMode::Developer),
            ],
            DropdownKind::Theme => vec![
                opt("theme:system", "Sistem", prefs.theme == ThemeMode::System),
                opt("theme:dark", "Gelap", prefs.theme == ThemeMode::Dark),
                opt("theme:light", "Terang", prefs.theme == ThemeMode::Light),
                opt("theme:contrast", "Kontras Tinggi", prefs.theme == ThemeMode::HighContrast),
            ],
            DropdownKind::Density => vec![
                opt("dens:comfortable", "Nyaman", prefs.ui_density == UiDensity::Comfortable),
                opt("dens:compact", "Ringkas", prefs.ui_density == UiDensity::Compact),
            ],
            DropdownKind::SleepMinutes => [0_u32, 5, 15, 30, 60]
                .into_iter()
                .map(|m| {
                    let lbl = if m == 0 { "Mati".into() } else { format!("{m} menit") };
                    opt(&format!("sleep:{m}"), &lbl, prefs.sleep_idle_minutes == m)
                })
                .collect(),
            DropdownKind::SaveHistory => vec![
                opt("hist:on", "Aktif", prefs.save_history),
                opt("hist:off", "Mati", !prefs.save_history),
            ],
            DropdownKind::HistoryRetention => [7_u32, 30, 90, 0]
                .into_iter()
                .map(|d| {
                    let lbl = if d == 0 { "Selamanya".into() } else { format!("{d} Hari") };
                    opt(&format!("ret:{d}"), &lbl, prefs.history_retention_days == d)
                })
                .collect(),
            DropdownKind::SavePasswords => vec![
                opt("pw:on", "Aktif", prefs.save_passwords),
                opt("pw:off", "Mati", !prefs.save_passwords),
            ],
            DropdownKind::CacheLimitMb => [0_u32, 64, 128, 256, 512]
                .into_iter()
                .map(|mb| opt(&format!("ccl:{mb}"), &format_cache_limit_label(mb), normalize_cache_limit_mb(prefs.cache_limit_mb) == mb))
                .collect(),
            DropdownKind::AdblockEnabled => vec![
                opt("ab:on", "Aktif", prefs.adblock.enabled),
                opt("ab:off", "Mati", !prefs.adblock.enabled),
            ],
            DropdownKind::AdblockLevel => vec![
                opt(
                    "ablvl:aggr",
                    "Agresif (Rekomendasi)",
                    prefs.adblock.level == AdblockLevel::Aggressive,
                ),
                opt(
                    "ablvl:std",
                    "Standar",
                    prefs.adblock.level == AdblockLevel::Standard,
                ),
            ],
            DropdownKind::AdblockCosmetic => vec![
                opt("abc:on", "Aktif", prefs.adblock.cosmetic_enabled),
                opt("abc:off", "Mati", !prefs.adblock.cosmetic_enabled),
            ],
            DropdownKind::DownloadsDir => vec![
                opt("dldir:pick", "Pilih Folder", prefs.downloads_dir.is_some()),
                opt("dldir:reset", "Bawaan OS", prefs.downloads_dir.is_none()),
            ],
            DropdownKind::GroupDownloads => vec![
                opt("dlgrp:on", "Aktif", prefs.group_downloads_by_profile),
                opt("dlgrp:off", "Mati", !prefs.group_downloads_by_profile),
            ],
            DropdownKind::SegmentedDownloads => vec![
                opt("dlseg:on", "Aktif", prefs.segmented_downloads_enabled),
                opt("dlseg:off", "Mati", !prefs.segmented_downloads_enabled),
            ],
            DropdownKind::DownloadThreads => [1_u8, 4, 8]
                .into_iter()
                .map(|t| opt(&format!("dlth:{t}"), &format!("{t} Thread"), prefs.download_threads == t))
                .collect(),
            DropdownKind::OpenMediaInTab => vec![
                opt("openmedia:tab", "Tab Browserin", prefs.open_downloaded_media_in_tab),
                opt("openmedia:os", "Aplikasi OS", !prefs.open_downloaded_media_in_tab),
            ],
            DropdownKind::TorrentEnabled => vec![
                opt("toren:on", "Aktif", prefs.torrent.enabled),
                opt("toren:off", "Mati", !prefs.torrent.enabled),
            ],
            DropdownKind::TorrentAutoStop => vec![
                opt("torstop:on", "Ya", prefs.torrent.auto_stop_seed),
                opt("torstop:off", "Tidak", !prefs.torrent.auto_stop_seed),
            ],
            DropdownKind::TorrentDht => {
                let has_socks = prefs
                    .torrent
                    .socks5_proxy
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty());
                let eff_on = prefs.torrent.enable_dht && !has_socks;
                vec![
                    opt("tordht:on", "Aktif", eff_on),
                    opt("tordht:off", "Mati", !eff_on),
                ]
            }
            DropdownKind::TorrentMaxDown => [
                (0_u32, "Bebas"),
                (512, "512 KB/s"),
                (1024, "1 MB/s"),
                (5120, "5 MB/s"),
                (10240, "10 MB/s"),
            ]
            .into_iter()
            .map(|(k, lbl)| opt(&format!("tordn:{k}"), lbl, prefs.torrent.max_download_kbps == k))
            .collect(),
            DropdownKind::TorrentMaxUp => [
                (0_u32, "Bebas"),
                (128, "128 KB/s"),
                (512, "512 KB/s"),
                (1024, "1 MB/s"),
            ]
            .into_iter()
            .map(|(k, lbl)| opt(&format!("torup:{k}"), lbl, prefs.torrent.max_upload_kbps == k))
            .collect(),
            DropdownKind::TorrentProxy => {
                let has_socks = prefs
                    .torrent
                    .socks5_proxy
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty());
                vec![
                    opt("torpx:edit", "Atur SOCKS5", has_socks),
                    opt("torpx:direct", "Direct", !has_socks),
                ]
            }
            DropdownKind::SoundMuted => vec![
                opt("sndmute:off", "Aktif", !prefs.sound_muted),
                opt("sndmute:on", "Dibisukan", prefs.sound_muted),
            ],
            DropdownKind::SoundVolume => {
                let presets = [0_u8, 25, 50, 75, 100];
                let is_custom = !presets.contains(&prefs.sound_volume);
                let mut rows: Vec<MenuRow> = presets
                    .into_iter()
                    .map(|v| {
                        let lbl = if v == 0 { "0% (Bisu)".into() } else { format!("{v}%") };
                        opt(&format!("sndvol:{v}"), &lbl, prefs.sound_volume == v)
                    })
                    .collect();
                let custom_lbl = if is_custom {
                    format!("Custom ({}%)", prefs.sound_volume)
                } else {
                    "Custom...".to_string()
                };
                rows.push(opt("sndvol:custom", &custom_lbl, is_custom));
                rows
            }
            DropdownKind::BrowserLockAction => {
                if lock_enabled {
                    vec![
                        opt("lock:now", "Kunci Sekarang", false),
                        opt("lock:change", "Ganti Sandi", false),
                        opt("lock:disable", "Nonaktifkan Kunci", false),
                    ]
                } else {
                    vec![opt("lock:setup", "Aktifkan Kunci", false)]
                }
            }
            DropdownKind::AutoLockMinutes => [0_u32, 5, 15, 30, 60]
                .into_iter()
                .map(|m| {
                    let lbl = if m == 0 { "Mati".into() } else { format!("{m} menit") };
                    opt(&format!("alock:{m}"), &lbl, prefs.auto_lock_minutes == m)
                })
                .collect(),
            DropdownKind::ExternalLinkTarget => [
                ("ext:default", ExternalLinkTarget::DefaultProfile),
                ("ext:active", ExternalLinkTarget::ActiveProfile),
                ("ext:ephemeral", ExternalLinkTarget::Ephemeral),
            ]
            .into_iter()
            .map(|(id, t)| opt(id, t.label(), prefs.external_link_target == t))
            .collect(),
            DropdownKind::NetworkProfile => {
                let list = sync_profiles_store(
                    &self.core.profiles_dir,
                    &self.core.profiles_store_path,
                    &self.core.profile_names_path,
                    prefs.default_profile.as_deref(),
                );
                list.into_iter()
                    .map(|p| MenuRow {
                        id: format!("netprof:{}", p.id),
                        label: p.name,
                        badge_color: Some(p.color),
                        is_separator: false,
                    })
                    .collect()
            }
            DropdownKind::ProfileDns(pid) => {
                let cur = find_profile_record(
                    &self.core.profiles_dir,
                    &self.core.profiles_store_path,
                    &self.core.profile_names_path,
                    pid,
                )
                .map(|r| r.dns_mode)
                .unwrap_or(DnsMode::System);
                vec![
                    opt("pdns:system", "Sistem", cur == DnsMode::System),
                    opt("pdns:cf", "Cloudflare", cur == DnsMode::Cloudflare),
                    opt("pdns:ggl", "Google", cur == DnsMode::Google),
                    opt("pdns:q9", "Quad9", cur == DnsMode::Quad9),
                    opt("pdns:ag", "AdGuard", cur == DnsMode::AdGuard),
                    opt("pdns:custom", "Custom URL", cur == DnsMode::Custom),
                ]
            }
            DropdownKind::ProfileProxy(pid) => {
                let cur = find_profile_record(
                    &self.core.profiles_dir,
                    &self.core.profiles_store_path,
                    &self.core.profile_names_path,
                    pid,
                )
                .map(|r| r.proxy_mode)
                .unwrap_or(ProxyMode::Direct);
                vec![
                    opt("ppx:direct", "Direct", cur == ProxyMode::Direct),
                    opt("ppx:http", "HTTP", cur == ProxyMode::Http),
                    opt("ppx:socks5", "SOCKS5", cur == ProxyMode::Socks5),
                ]
            }
            DropdownKind::SearchEngine => SearchEngine::all()
                .into_iter()
                .map(|e| {
                    let id = match e {
                        SearchEngine::Google => "search:google",
                        SearchEngine::Bing => "search:bing",
                        SearchEngine::DuckDuckGo => "search:duckduckgo",
                        SearchEngine::None => "search:none",
                    };
                    opt(id, e.label(), prefs.search_engine == e)
                })
                .collect(),
            DropdownKind::SessionRestore => vec![
                opt("sess:on", "Aktif", prefs.session_restore_enabled),
                opt("sess:off", "Mati", !prefs.session_restore_enabled),
            ],
            DropdownKind::DualViewDesktopPreset => {
                let cur = self
                    .active_tab()
                    .map(|t| t.split.desktop_preset)
                    .unwrap_or_default();
                vec![
                    opt("dvdesk:1280", "1280 px", cur == DesktopTargetPreset::W1280),
                    opt("dvdesk:1440", "1440 px", cur == DesktopTargetPreset::W1440),
                    opt("dvdesk:auto", "Auto", cur == DesktopTargetPreset::Auto),
                ]
            }
            DropdownKind::DualViewMobilePreset => {
                let cur = self
                    .active_tab()
                    .map(|t| t.split.mobile_preset)
                    .unwrap_or_default();
                vec![
                    opt("dvmob:360", "360 px", cur == MobilePreset::Phone360),
                    opt("dvmob:390", "390 px", cur == MobilePreset::Phone390),
                    opt("dvmob:430", "430 px", cur == MobilePreset::Phone430),
                ]
            }
        };
        self.open_popup_menu(MenuContext::DrawerDropdown(kind), rows, anchor_right_x, anchor_y);
    }

    fn open_popup_menu(&mut self, ctx: MenuContext, rows: Vec<MenuRow>, anchor_right_x: i32, anchor_y: i32) {
        if rows.is_empty() {
            return;
        }
        let max_lbl_w = rows
            .iter()
            .map(|r| measure_text_width(&self.factories.dwrite, &self.factories.ui_12, &r.label))
            .fold(90.0_f32, f32::max);
        let menu_w = (max_lbl_w + 48.0).clamp(150.0, 224.0);
        let mut wr = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut wr);
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let menu_w_px = dip_to_px(menu_w, dpi);
        let est_h_px = dip_to_px((rows.len() as f32) * 32.0 + 16.0, dpi);
        let x = (anchor_right_x - menu_w_px)
            .clamp(wr.left + 8, (wr.right - menu_w_px - 8).max(wr.left + 8));
        let y = if anchor_y + est_h_px > wr.bottom - 8 {
            (anchor_y - est_h_px - dip_to_px(30.0, dpi)).max(wr.top + 8)
        } else {
            anchor_y
        };
        self.tooltip_key = None;
        self.menu_ctx = Some(ctx);
        self.popup.show_menu(x, y, menu_w, rows);
    }

    fn show_mobile_sim_dropdown_menu(
        &mut self,
        kind: MobileSimDropdownKind,
        anchor_right_x: i32,
        anchor_y: i32,
    ) {
        if self.popup.is_visible()
            && matches!(self.menu_ctx, Some(MenuContext::MobileSimDropdown(cur)) if cur == kind)
        {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let Some(cfg) = self.active_tab().map(|t| t.mobile_sim.clone()) else {
            return;
        };
        let dot_hex = {
            let p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            p.accent_color.clone().unwrap_or_else(|| "#3B82F6".to_string())
        };
        let mk_row = |id: String, label: &str, active: bool| MenuRow {
            id,
            label: label.into(),
            badge_color: if active { Some(dot_hex.clone()) } else { None },
            is_separator: false,
        };
        let rows = match kind {
            MobileSimDropdownKind::Device => DevicePresetId::ALL
                .into_iter()
                .map(|p| mk_row(format!("ms_dev:{}", p.id_str()), p.label(), cfg.preset == p))
                .collect(),
            MobileSimDropdownKind::Orientation => [
                MobileOrientation::Portrait,
                MobileOrientation::Landscape,
            ]
            .into_iter()
            .map(|o| mk_row(format!("ms_ori:{}", o.id_str()), o.label(), cfg.orientation == o))
            .collect(),
            MobileSimDropdownKind::UaMode => UaPlatformMode::ALL
                .into_iter()
                .map(|u| mk_row(format!("ms_ua:{}", u.id_str()), u.label(), cfg.ua_mode == u))
                .collect(),
            MobileSimDropdownKind::ColorScheme => ColorSchemeMode::ALL
                .into_iter()
                .map(|c| mk_row(format!("ms_col:{}", c.id_str()), c.label(), cfg.color_scheme == c))
                .collect(),
            MobileSimDropdownKind::Zoom => ZoomMode::ALL
                .into_iter()
                .map(|z| mk_row(format!("ms_zoom:{}", z.id_str()), z.label(), cfg.zoom_mode == z))
                .collect(),
            MobileSimDropdownKind::Keyboard => vec![
                mk_row("ms_kb:off".into(), "Tersembunyi", !cfg.virtual_keyboard),
                mk_row("ms_kb:on".into(), "Tampil", cfg.virtual_keyboard),
            ],
            MobileSimDropdownKind::GeoPreset => GeoPresetId::ALL
                .into_iter()
                .map(|g| mk_row(format!("ms_geo:{}", g.id_str()), g.label(), cfg.geo.preset == g))
                .collect(),
            MobileSimDropdownKind::GeoRadius => GeoRandomRadius::ALL
                .into_iter()
                .map(|r| mk_row(format!("ms_rad:{}", r.id_str()), r.label(), cfg.geo.random_radius == r))
                .collect(),
        };
        self.open_popup_menu(MenuContext::MobileSimDropdown(kind), rows, anchor_right_x, anchor_y);
    }

    fn handle_mobile_sim_dropdown_pick(&mut self, kind: MobileSimDropdownKind, id: &str) {
        if !self.is_dev_mode() {
            return;
        }
        let mut open_custom_dev = false;
        let mut open_custom_geo = false;
        let mut need_reload = false;
        let active_id = self.active_tab_id.clone();
        if let Some(t) = self.active_tab_mut() {
            let prev_ua = t.mobile_sim.resolved_ua_mode();
            match kind {
                MobileSimDropdownKind::Device => {
                    if let Some(raw) = id.strip_prefix("ms_dev:").and_then(DevicePresetId::from_id) {
                        if raw == DevicePresetId::Custom {
                            open_custom_dev = true;
                        } else {
                            t.mobile_sim.preset = raw;
                            t.last_mobile_sim_sig = None;
                        }
                    }
                }
                MobileSimDropdownKind::Orientation => {
                    if let Some(raw) = id.strip_prefix("ms_ori:").and_then(MobileOrientation::from_id) {
                        t.mobile_sim.orientation = raw;
                        t.last_mobile_sim_sig = None;
                    }
                }
                MobileSimDropdownKind::UaMode => {
                    if let Some(raw) = id.strip_prefix("ms_ua:").and_then(UaPlatformMode::from_id) {
                        t.mobile_sim.ua_mode = raw;
                        t.last_mobile_sim_sig = None;
                    }
                }
                MobileSimDropdownKind::ColorScheme => {
                    if let Some(raw) = id.strip_prefix("ms_col:").and_then(ColorSchemeMode::from_id) {
                        t.mobile_sim.color_scheme = raw;
                        t.last_mobile_sim_sig = None;
                    }
                }
                MobileSimDropdownKind::Zoom => {
                    if let Some(raw) = id.strip_prefix("ms_zoom:").and_then(ZoomMode::from_id) {
                        t.mobile_sim.zoom_mode = raw;
                        t.last_mobile_sim_sig = None;
                    }
                }
                MobileSimDropdownKind::Keyboard => {
                    t.mobile_sim.virtual_keyboard = id == "ms_kb:on";
                    t.last_mobile_sim_sig = None;
                }
                MobileSimDropdownKind::GeoPreset => {
                    if let Some(raw) = id.strip_prefix("ms_geo:").and_then(GeoPresetId::from_id) {
                        if raw == GeoPresetId::Custom {
                            open_custom_geo = true;
                        } else {
                            t.mobile_sim.geo.apply_preset(raw);
                            t.last_mobile_sim_sig = None;
                        }
                    }
                }
                MobileSimDropdownKind::GeoRadius => {
                    if let Some(raw) = id.strip_prefix("ms_rad:").and_then(GeoRandomRadius::from_id) {
                        t.mobile_sim.geo.random_radius = raw;
                        if t.mobile_sim.geo.is_overriding() {
                            t.mobile_sim.geo.randomize_within_radius();
                        }
                        t.last_mobile_sim_sig = None;
                    }
                }
            }
            if t.mobile_sim.resolved_ua_mode() != prev_ua && !is_blank_url(&t.entry.url) {
                need_reload = true;
            }
        }
        if open_custom_dev {
            if let Some(tid) = active_id {
                self.pending_modal = Some(PendingModal::MobileCustomDevice(tid));
            }
            return;
        }
        if open_custom_geo {
            if let Some(tid) = active_id {
                self.pending_modal = Some(PendingModal::MobileCustomCoords(tid));
            }
            return;
        }
        self.layout_children();
        if need_reload {
            if let Some(tid) = active_id {
                if let Some(t) = self.tabs.iter().find(|x| x.entry.id == tid) {
                    let scale = self
                        .active_mobile_sim_layout(t)
                        .map(|m| m.effective_scale)
                        .unwrap_or(1.0);
                    if let Some(ctrl) = self.controllers.borrow().get(&tid) {
                        ctrl.reload_after_mobile_simulation_sync(&t.mobile_sim, scale);
                    }
                }
            }
        }
        self.repaint();
    }

    fn handle_drawer_dropdown_pick(&mut self, kind: DropdownKind, id: &str) {
        match kind {
            DropdownKind::AppMode => match id {
                "mode:casual" => self.set_app_mode(AppMode::Casual),
                "mode:developer" => self.set_app_mode(AppMode::Developer),
                _ => {}
            },
            DropdownKind::Theme => {
                let next = match id {
                    "theme:system" => Some(ThemeMode::System),
                    "theme:dark" => Some(ThemeMode::Dark),
                    "theme:light" => Some(ThemeMode::Light),
                    "theme:contrast" => Some(ThemeMode::HighContrast),
                    _ => None,
                };
                if let Some(theme) = next {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.theme = theme;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                        self.palette = palette_for(&p.theme, p.accent_color.as_deref());
                    }
                    self.apply_theme_to_controls();
                    self.sync_drawer(false);
                    self.repaint();
                }
            }
            DropdownKind::Density => {
                let next = match id {
                    "dens:comfortable" => Some(UiDensity::Comfortable),
                    "dens:compact" => Some(UiDensity::Compact),
                    _ => None,
                };
                if let Some(dens) = next {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.ui_density = dens;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.layout_children();
                    self.sync_drawer(false);
                    self.repaint();
                }
            }
            DropdownKind::SleepMinutes => {
                if let Some(m) = id.strip_prefix("sleep:").and_then(|s| s.parse::<u32>().ok()) {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.sleep_idle_minutes = m;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.sync_drawer(false);
                }
            }
            DropdownKind::SaveHistory => {
                let on = id == "hist:on";
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.save_history = on;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_drawer(false);
            }
            DropdownKind::HistoryRetention => {
                if let Some(days) = id.strip_prefix("ret:").and_then(|s| s.parse::<u32>().ok()) {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.history_retention_days = days;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.core.history.set_retention_days(u64::from(days), unix_now_ms());
                    self.reload_history_rows();
                    self.sync_drawer(false);
                }
            }
            DropdownKind::SavePasswords => {
                let on = id == "pw:on";
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.save_passwords = on;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_drawer(false);
            }
            DropdownKind::SearchEngine => {
                let next = match id {
                    "search:google" => Some(SearchEngine::Google),
                    "search:bing" => Some(SearchEngine::Bing),
                    "search:duckduckgo" => Some(SearchEngine::DuckDuckGo),
                    "search:none" => Some(SearchEngine::None),
                    _ => None,
                };
                if let Some(engine) = next {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.search_engine = engine;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.action_notice = Some(format!(
                        "Mesin pencari: {}.",
                        engine.label()
                    ));
                    self.sync_drawer(false);
                }
            }
            DropdownKind::SessionRestore => {
                let on = id == "sess:on";
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.session_restore_enabled = on;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                if on {
                    self.save_session_now(false);
                    self.action_notice =
                        Some("Pulihkan sesi aktif: tab reguler akan disimpan dan ditawarkan saat dibuka berikutnya.".into());
                } else {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_SESSION_SAVE);
                    }
                    self.pending_session_restore = None;
                    clear_session_files(&self.session_path());
                    self.action_notice =
                        Some("Pulihkan sesi mati: berkas sesi dihapus.".into());
                }
                self.sync_drawer(false);
            }
            DropdownKind::CacheLimitMb => {
                if let Some(raw) = id.strip_prefix("ccl:").and_then(|s| s.parse::<u32>().ok()) {
                    let next = normalize_cache_limit_mb(raw);
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.cache_limit_mb = next;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.auto_cache_cleared_at.clear();
                    self.enforce_cache_limit_now(true);
                    self.sync_drawer(false);
                }
            }
            DropdownKind::AdblockEnabled => {
                let on = id == "ab:on";
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.adblock.enabled = on;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_all_adblock_shields();
                self.layout_children();
                self.reload_active_if_web();
                self.sync_drawer(false);
                self.repaint();
            }
            DropdownKind::AdblockLevel => {
                let next = if id == "ablvl:std" {
                    AdblockLevel::Standard
                } else {
                    AdblockLevel::Aggressive
                };
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.adblock.level = next;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_all_adblock_shields();
                self.reload_active_if_web();
                self.sync_drawer(false);
                self.repaint();
            }
            DropdownKind::AdblockCosmetic => {
                let on = id == "abc:on";
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.adblock.cosmetic_enabled = on;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_all_adblock_shields();
                self.reload_active_if_web();
                self.sync_drawer(false);
                self.repaint();
            }
            DropdownKind::DownloadsDir => match id {
                "dldir:pick" => self.handle_drawer_action(DrawerAction::DownloadsPickFolder),
                "dldir:reset" => self.handle_drawer_action(DrawerAction::DownloadsResetFolder),
                _ => {}
            },
            DropdownKind::GroupDownloads => {
                let on = id == "dlgrp:on";
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.group_downloads_by_profile = on;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_drawer(false);
            }
            DropdownKind::SegmentedDownloads => {
                let on = id == "dlseg:on";
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.segmented_downloads_enabled = on;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_drawer(false);
            }
            DropdownKind::DownloadThreads => {
                if let Some(t) = id.strip_prefix("dlth:").and_then(|s| s.parse::<u8>().ok()) {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.download_threads = t.clamp(1, 8);
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.sync_drawer(false);
                }
            }
            DropdownKind::OpenMediaInTab => {
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.open_downloaded_media_in_tab = id == "openmedia:tab";
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_drawer(false);
            }
            DropdownKind::TorrentEnabled => {
                let tor_prefs = {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.torrent.enabled = id == "toren:on";
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    p.torrent.clone()
                };
                self.core.torrents.apply_preferences(tor_prefs);
                self.sync_drawer(false);
            }
            DropdownKind::TorrentAutoStop => {
                let tor_prefs = {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.torrent.auto_stop_seed = id == "torstop:on";
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    p.torrent.clone()
                };
                self.core.torrents.apply_preferences(tor_prefs);
                self.sync_drawer(false);
            }
            DropdownKind::TorrentDht => {
                let tor_prefs = {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.torrent.enable_dht = id == "tordht:on";
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    p.torrent.clone()
                };
                self.core.torrents.apply_preferences(tor_prefs);
                self.sync_drawer(false);
            }
            DropdownKind::TorrentMaxDown => {
                if let Some(k) = id.strip_prefix("tordn:").and_then(|s| s.parse::<u32>().ok()) {
                    let tor_prefs = {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.torrent.max_download_kbps = k;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                        p.torrent.clone()
                    };
                    self.core.torrents.apply_preferences(tor_prefs);
                    self.sync_drawer(false);
                }
            }
            DropdownKind::TorrentMaxUp => {
                if let Some(k) = id.strip_prefix("torup:").and_then(|s| s.parse::<u32>().ok()) {
                    let tor_prefs = {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.torrent.max_upload_kbps = k;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                        p.torrent.clone()
                    };
                    self.core.torrents.apply_preferences(tor_prefs);
                    self.sync_drawer(false);
                }
            }
            DropdownKind::TorrentProxy => match id {
                "torpx:edit" => self.handle_drawer_action(DrawerAction::EditTorrentProxy),
                "torpx:direct" => {
                    let tor_prefs = {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.torrent.socks5_proxy = None;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                        p.torrent.clone()
                    };
                    self.core.torrents.apply_preferences(tor_prefs);
                    self.sync_drawer(false);
                }
                _ => {}
            },
            DropdownKind::SoundMuted => {
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.sound_muted = id == "sndmute:on";
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_universal_audio();
                self.layout_children();
                self.sync_drawer(false);
                self.repaint();
            }
            DropdownKind::SoundVolume => {
                if id == "sndvol:custom" {
                    let init_val = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).sound_volume.to_string();
                    self.pending_modal = Some(PendingModal::CustomSoundVolume {
                        init_val,
                        error: None,
                    });
                } else if let Some(v) = id.strip_prefix("sndvol:").and_then(|s| s.parse::<u8>().ok()) {
                    self.handle_drawer_action(DrawerAction::SetSoundVolume(v));
                }
            }
            DropdownKind::BrowserLockAction => match id {
                "lock:now" => self.handle_drawer_action(DrawerAction::LockNow),
                "lock:change" => self.handle_drawer_action(DrawerAction::LockChangeOpen),
                "lock:disable" => self.handle_drawer_action(DrawerAction::LockDisableOpen),
                "lock:setup" => self.handle_drawer_action(DrawerAction::LockSetupOpen),
                _ => {}
            },
            DropdownKind::AutoLockMinutes => {
                if let Some(m) = id.strip_prefix("alock:").and_then(|s| s.parse::<u32>().ok()) {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.auto_lock_minutes = m;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.sync_drawer(false);
                }
            }
            DropdownKind::ExternalLinkTarget => {
                let next = match id {
                    "ext:default" => Some(ExternalLinkTarget::DefaultProfile),
                    "ext:active" => Some(ExternalLinkTarget::ActiveProfile),
                    "ext:ephemeral" => Some(ExternalLinkTarget::Ephemeral),
                    _ => None,
                };
                if let Some(target) = next {
                    {
                        let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                        p.external_link_target = target;
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    self.sync_drawer(false);
                }
            }
            DropdownKind::NetworkProfile => {
                if let Some(pid) = id.strip_prefix("netprof:") {
                    self.monitor_dns_profile_id = Some(pid.to_string());
                    self.hide_revealed_password();
                    self.sync_drawer(false);
                }
            }
            DropdownKind::ProfileDns(pid) => match id {
                "pdns:system" => self.handle_drawer_action(DrawerAction::ProfileSetDnsPreset(pid, DnsMode::System)),
                "pdns:cf" => self.handle_drawer_action(DrawerAction::ProfileSetDnsPreset(pid, DnsMode::Cloudflare)),
                "pdns:ggl" => self.handle_drawer_action(DrawerAction::ProfileSetDnsPreset(pid, DnsMode::Google)),
                "pdns:q9" => self.handle_drawer_action(DrawerAction::ProfileSetDnsPreset(pid, DnsMode::Quad9)),
                "pdns:ag" => self.handle_drawer_action(DrawerAction::ProfileSetDnsPreset(pid, DnsMode::AdGuard)),
                "pdns:custom" => self.handle_drawer_action(DrawerAction::ProfileEditDnsCustom(pid)),
                _ => {}
            },
            DropdownKind::ProfileProxy(pid) => match id {
                "ppx:direct" => self.handle_drawer_action(DrawerAction::ProfileSetProxyDirect(pid)),
                "ppx:http" => self.handle_drawer_action(DrawerAction::ProfileEditProxy(pid, Some(ProxyMode::Http))),
                "ppx:socks5" => self.handle_drawer_action(DrawerAction::ProfileEditProxy(pid, Some(ProxyMode::Socks5))),
                _ => {}
            },
            DropdownKind::DualViewDesktopPreset => {
                if !self.is_dev_mode() {
                    return;
                }
                let next = match id {
                    "dvdesk:1280" => Some(DesktopTargetPreset::W1280),
                    "dvdesk:1440" => Some(DesktopTargetPreset::W1440),
                    "dvdesk:auto" => Some(DesktopTargetPreset::Auto),
                    _ => None,
                };
                if let (Some(preset), Some(t)) = (next, self.active_tab_mut()) {
                    t.split.desktop_preset = preset;
                    self.layout_children();
                    if self.drawer == Some(DrawerTab::DeveloperToolbox) {
                        self.sync_drawer(false);
                    }
                    self.repaint();
                }
            }
            DropdownKind::DualViewMobilePreset => {
                if !self.is_dev_mode() {
                    return;
                }
                let next = match id {
                    "dvmob:360" => Some(MobilePreset::Phone360),
                    "dvmob:390" => Some(MobilePreset::Phone390),
                    "dvmob:430" => Some(MobilePreset::Phone430),
                    _ => None,
                };
                if let (Some(preset), Some(t)) = (next, self.active_tab_mut()) {
                    t.split.mobile_preset = preset;
                    t.last_mobile_emulation = None;
                    self.layout_children();
                    if self.drawer == Some(DrawerTab::DeveloperToolbox) {
                        self.sync_drawer(false);
                    }
                    self.repaint();
                }
            }
        }
    }

    fn handle_drawer_tooltip_changed(&mut self, tooltip: Option<(String, String, i32, i32)>) {
        if self.menu_ctx.is_some() {
            return;
        }
        match tooltip {
            Some((key, text, center_x, top_y)) => {
                let text_w = measure_text_width(&self.factories.dwrite, &self.factories.ui_11, &text);
                let tip_w = (text_w + 18.0).clamp(54.0, 260.0);
                let mut wr = RECT::default();
                unsafe {
                    let _ = GetWindowRect(self.hwnd, &mut wr);
                }
                let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
                let tip_w_px = dip_to_px(tip_w, dpi);
                let x = (center_x - tip_w_px / 2)
                    .clamp(wr.left + 8, (wr.right - tip_w_px - 8).max(wr.left + 8));
                self.tooltip_key = Some(key);
                self.popup.show_tooltip(x, top_y, tip_w, text);
            }
            None => {
                self.tooltip_key = None;
                self.popup.hide();
            }
        }
    }

    fn omnibox_adblock_chip_width(&self, ab: &roletab_core::adblock::AdblockPreferences, omni_w: f32) -> f32 {
        if !ab.enabled {
            return 0.0;
        }
        let active_url = self.active_tab().map(|t| t.entry.url.as_str()).unwrap_or("");
        let host = extract_http_host(active_url).unwrap_or_default();
        let local_bypass = !host.is_empty() && is_local_bypass_host(&host);
        let site_wl = !host.is_empty() && is_whitelisted(&host, &ab.whitelist);
        let blocked = self.active_tab().map(|t| t.adblock_blocked).unwrap_or(0);
        let show_count = !local_bypass && !site_wl && blocked > 0;
        compute_omnibox_adblock_chip_w(omni_w, true, show_count)
    }

    fn reload_active_if_web(&self) {
        let Some(t) = self.active_tab() else {
            return;
        };
        if is_blank_url(&t.entry.url) || t.entry.is_sleeping {
            return;
        }
        let id = t.entry.id.clone();
        let split_on = t.split.enabled;
        let ctrls = self.controllers.borrow();
        if let Some(c) = ctrls.get(&id) {
            c.reload();
        }
        if split_on {
            if let Some(mc) = ctrls.get(&mobile_ctrl_key(&id)) {
                mc.reload();
            }
        }
    }

    fn sync_all_adblock_shields(&self) {
        let ab = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
        for (id, ctrl) in self.controllers.borrow().iter() {
            if id.as_str() == AI_TEXT_CTRL_ID || id.as_str() == AI_IMAGE_CTRL_ID {
                continue;
            }
            ctrl.sync_adblock_shield(&ab);
        }
    }

    fn show_adblock_quick_popup(&mut self, rect: LogicalRect) {
        if self.popup.is_visible() && matches!(self.menu_ctx, Some(MenuContext::AdblockQuick)) {
            self.popup.hide();
            self.menu_ctx = None;
            return;
        }
        let ab_prefs = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
        let (tab_id, url, tab_blocked) = self
            .active_tab()
            .map(|t| (t.entry.id.clone(), t.entry.url.clone(), t.adblock_blocked))
            .unwrap_or_default();
        let host = extract_http_host(&url).unwrap_or_default();
        let is_local = !host.is_empty() && is_local_bypass_host(&host);
        let whitelisted = !host.is_empty() && is_whitelisted(&host, &ab_prefs.whitelist);
        let stats = self.core.adblock.tab_stats(&tab_id, &url, &ab_prefs);
        let eff_tab_blocked = tab_blocked.max(stats.blocked_count);
        let session_blocked = self.core.adblock.session_blocked_total();
        let blocked_popups = self.core.adblock.recent_blocked_popups(&tab_id);

        let mut wr = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut wr);
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let mut pt = POINT {
            x: dip_to_px(rect.x + rect.w, dpi),
            y: dip_to_px(rect.y + rect.h + 4.0, dpi),
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut pt);
        }
        let pop_w_px = dip_to_px(328.0, dpi);
        let x = (pt.x - pop_w_px).clamp(wr.left + 8, (wr.right - pop_w_px - 8).max(wr.left + 8));

        self.tooltip_key = None;
        self.menu_ctx = Some(MenuContext::AdblockQuick);
        self.popup.show_adblock_quick(
            x,
            pt.y,
            host,
            ab_prefs.enabled,
            whitelisted,
            is_local,
            eff_tab_blocked,
            session_blocked,
            blocked_popups,
        );
    }

    fn handle_action(&mut self, action: HitAction) {
        if self.core.lock.is_locked() {
            match action {
                HitAction::WinMin => { self.pending_win_cmd = Some(PendingWinCmd::Minimize); }
                HitAction::WinMax => { self.pending_win_cmd = Some(PendingWinCmd::ToggleMaximize); }
                HitAction::WinClose => { self.pending_win_cmd = Some(PendingWinCmd::Close); }
                HitAction::LockUnlockSubmit => self.try_unlock_browser(),
                _ => {}
            }
            return;
        }
        match action {
            HitAction::TabSelect(i) => {
                if let Some(t) = self.tabs.get(i) {
                    let id = t.entry.id.clone();
                    self.activate_tab_by_id(&id);
                }
            }
            HitAction::TabClose(i) => {
                if let Some(t) = self.tabs.get(i) {
                    let id = t.entry.id.clone();
                    self.close_tab_by_id(&id);
                }
            }
            HitAction::NewTab => {
                if let Some(t) = self.active_tab() {
                    let key = if t.entry.is_ephemeral { "ephemeral".into() } else { t.entry.profile_id.clone() };
                    let eph = t.entry.is_ephemeral;
                    self.open_tab(key, eph, None);
                }
            }
            HitAction::ActiveRolePill => self.show_role_picker_menu(),
            HitAction::OverflowTabs => self.show_overflow_menu(),
            HitAction::WinMin => { self.pending_win_cmd = Some(PendingWinCmd::Minimize); },
            HitAction::WinMax => { self.pending_win_cmd = Some(PendingWinCmd::ToggleMaximize); },
            HitAction::WinClose => { self.pending_win_cmd = Some(PendingWinCmd::Close); },
            HitAction::NavBack => {
                if let Some(id) = &self.active_tab_id {
                    if let Some(c) = self.controllers.borrow().get(id) { c.go_back(); }
                }
            }
            HitAction::NavFwd => {
                if let Some(id) = &self.active_tab_id {
                    if let Some(c) = self.controllers.borrow().get(id) { c.go_forward(); }
                }
            }
            HitAction::NavReload => {
                if let Some(id) = self.active_tab_id.clone() {
                    let info = self.tabs.iter().find(|t| t.entry.id == id).map(|t| {
                        (
                            t.entry.is_loading,
                            t.entry.is_ephemeral,
                            t.entry.profile_id.clone(),
                            t.split.enabled,
                        )
                    });
                    if let Some((loading, is_eph, pid, split_on)) = info {
                        let ctrls = self.controllers.borrow();
                        if loading {
                            if let Some(c) = ctrls.get(&id) {
                                c.stop();
                            }
                            if split_on {
                                if let Some(mc) = ctrls.get(&mobile_ctrl_key(&id)) {
                                    mc.stop();
                                }
                            }
                        } else if !is_eph
                            && (self.pending_dns_profiles.contains(&pid)
                                || self.pending_proxy_profiles.contains(&pid))
                        {
                            drop(ctrls);
                            self.flush_pending_dns_and_spawn(&pid, &id);
                        } else {
                            if let Some(c) = ctrls.get(&id) {
                                c.reload();
                            }
                            if split_on {
                                if let Some(mc) = ctrls.get(&mobile_ctrl_key(&id)) {
                                    mc.reload();
                                }
                            }
                        }
                    }
                }
            }
            HitAction::NavHome => {
                let target = self
                    .active_tab()
                    .filter(|t| !t.entry.is_ephemeral)
                    .and_then(|t| {
                        find_profile_record(
                            &self.core.profiles_dir,
                            &self.core.profiles_store_path,
                            &self.core.profile_names_path,
                            &t.entry.profile_id,
                        )
                    })
                    .and_then(|r| r.default_url)
                    .unwrap_or_else(|| "about:blank".to_string());
                self.navigate_active(&target);
            }
            HitAction::OmniboxZoom => self.adjust_active_zoom(None),
            HitAction::OmniboxAudioMute => self.handle_drawer_action(DrawerAction::ToggleSoundMuted),
            HitAction::OmniboxBookmark => self.prompt_bookmark_for_active_tab(),
            HitAction::OmniboxAdblock(rect) => self.show_adblock_quick_popup(rect),
            HitAction::OmniboxGo => {
                let text = get_edit_text(self.url_edit);
                self.navigate_active(&text);
            }
            HitAction::LockUnlockSubmit => self.try_unlock_browser(),
            HitAction::UpdatePill => {
                self.monitor_subtab = MonitorSubTab::Info;
                self.toggle_drawer(DrawerTab::Monitor);
            }
            HitAction::ToggleDrawer(dt) => self.toggle_drawer(dt),
            HitAction::SplitDropdownDesktop(rect) => {
                if !self.is_dev_mode() {
                    return;
                }
                let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
                let mut pt = POINT {
                    x: dip_to_px(rect.x + rect.w, dpi),
                    y: dip_to_px(rect.y + rect.h + 2.0, dpi),
                };
                unsafe {
                    let _ = ClientToScreen(self.hwnd, &mut pt);
                }
                self.show_drawer_dropdown_menu(DropdownKind::DualViewDesktopPreset, pt.x, pt.y);
            }
            HitAction::SplitDropdownMobile(rect) => {
                if !self.is_dev_mode() {
                    return;
                }
                let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
                let mut pt = POINT {
                    x: dip_to_px(rect.x + rect.w, dpi),
                    y: dip_to_px(rect.y + rect.h + 2.0, dpi),
                };
                unsafe {
                    let _ = ClientToScreen(self.hwnd, &mut pt);
                }
                self.show_drawer_dropdown_menu(DropdownKind::DualViewMobilePreset, pt.x, pt.y);
            }
            HitAction::SplitToggleSyncScroll => {
                if !self.is_dev_mode() {
                    return;
                }
                if let Some(t) = self.active_tab_mut() {
                    t.split.sync_scroll = !t.split.sync_scroll;
                }
                if self.drawer == Some(DrawerTab::DeveloperToolbox) {
                    self.sync_drawer(false);
                }
                self.repaint();
            }
            HitAction::SplitToggleSyncInput => {
                if !self.is_dev_mode() {
                    return;
                }
                if let Some(t) = self.active_tab_mut() {
                    t.split.sync_input = !t.split.sync_input;
                }
                if self.drawer == Some(DrawerTab::DeveloperToolbox) {
                    self.sync_drawer(false);
                }
                self.repaint();
            }
            HitAction::SplitToggleSyncClick => {
                if !self.is_dev_mode() {
                    return;
                }
                self.tooltip_key = None;
                self.popup.hide();
                let mut ask_id = None;
                if let Some(t) = self.active_tab_mut() {
                    if t.split.sync_click {
                        t.split.sync_click = false;
                    } else {
                        ask_id = Some(t.entry.id.clone());
                    }
                }
                if let Some(tid) = ask_id {
                    self.pending_modal = Some(PendingModal::ConfirmSyncClick(tid));
                }
                if self.drawer == Some(DrawerTab::DeveloperToolbox) {
                    self.sync_drawer(false);
                }
                self.repaint();
            }
            HitAction::SplitToggleMobileUa => {
                if !self.is_dev_mode() {
                    return;
                }
                let mut reload_mobile_key = None;
                if let Some(t) = self.active_tab_mut() {
                    t.split.mobile_ua = !t.split.mobile_ua;
                    t.last_mobile_emulation = None;
                    if t.split.enabled {
                        reload_mobile_key = Some(mobile_ctrl_key(&t.entry.id));
                    }
                }
                self.layout_children();
                if let Some(mkey) = reload_mobile_key {
                    if let Some(mc) = self.controllers.borrow().get(&mkey) {
                        mc.reload();
                    }
                }
                if self.drawer == Some(DrawerTab::DeveloperToolbox) {
                    self.sync_drawer(false);
                }
                self.repaint();
            }
            HitAction::SplitClose => self.set_active_split_enabled(false),
            HitAction::MobileSimDropdown(kind, rect) => {
                if !self.is_dev_mode() {
                    return;
                }
                let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
                let mut pt = POINT {
                    x: dip_to_px(rect.x + rect.w, dpi),
                    y: dip_to_px(rect.y + rect.h + 2.0, dpi),
                };
                unsafe {
                    let _ = ClientToScreen(self.hwnd, &mut pt);
                }
                self.show_mobile_sim_dropdown_menu(kind, pt.x, pt.y);
            }
            HitAction::MobileSimClose => self.set_active_mobile_sim_enabled(false),
            HitAction::MobileSimRotate => {
                if !self.is_dev_mode() {
                    return;
                }
                if let Some(t) = self.active_tab_mut() {
                    t.mobile_sim.orientation = t.mobile_sim.orientation.toggled();
                    t.last_mobile_sim_sig = None;
                }
                self.layout_children();
                self.repaint();
            }
            HitAction::MobileSimToggleKeyboard => {
                if !self.is_dev_mode() {
                    return;
                }
                if let Some(t) = self.active_tab_mut() {
                    t.mobile_sim.virtual_keyboard = !t.mobile_sim.virtual_keyboard;
                    t.last_mobile_sim_sig = None;
                }
                self.layout_children();
                self.repaint();
            }
            HitAction::MobileSimOpenCustomDevice => {
                if let Some(id) = self.active_tab_id.clone() {
                    self.pending_modal = Some(PendingModal::MobileCustomDevice(id));
                }
            }
            HitAction::MobileSimOpenCustomCoords => {
                if let Some(id) = self.active_tab_id.clone() {
                    self.pending_modal = Some(PendingModal::MobileCustomCoords(id));
                }
            }
            HitAction::MobileSimRandomizeGeo => {
                if !self.is_dev_mode() {
                    return;
                }
                if let Some(t) = self.active_tab_mut() {
                    t.mobile_sim.geo.randomize_within_radius();
                    t.last_mobile_sim_sig = None;
                }
                self.layout_children();
                self.repaint();
            }
            HitAction::MobileSimResetGeo => {
                if !self.is_dev_mode() {
                    return;
                }
                if let Some(t) = self.active_tab_mut() {
                    t.mobile_sim.geo.apply_preset(GeoPresetId::System);
                    t.last_mobile_sim_sig = None;
                }
                self.layout_children();
                self.repaint();
            }
            HitAction::MobileSimReload => {
                if let Some(id) = self.active_tab_id.clone() {
                    if let Some(c) = self.controllers.borrow().get(&id) {
                        c.reload();
                    }
                }
            }
            HitAction::DevTools => {
                if !self.is_dev_mode() {
                    return;
                }
                if let Some(t) = self.active_tab() {
                    let id = t.entry.id.clone();
                    if t.split.enabled && !is_blank_url(&t.entry.url) {
                        self.show_devtools_picker_menu(id);
                    } else if let Some(c) = self.controllers.borrow().get(&id) {
                        c.open_devtools();
                    }
                }
            }
            HitAction::FindNext => {
                let q = get_edit_text(self.find_edit);
                if let Some(id) = &self.active_tab_id {
                    if let Some(c) = self.controllers.borrow().get(id) { c.find_in_page(&q); }
                }
            }
            HitAction::FindClose => {
                self.find_open = false;
                self.layout_children();
                self.repaint();
            }
            HitAction::WakeTab | HitAction::RecoverTab => {
                if let Some(id) = self.active_tab_id.clone() {
                    let pending_pid = self
                        .tabs
                        .iter()
                        .find(|x| x.entry.id == id)
                        .filter(|x| {
                            !x.entry.is_ephemeral
                                && (self.pending_dns_profiles.contains(&x.entry.profile_id)
                                    || self.pending_proxy_profiles.contains(&x.entry.profile_id))
                        })
                        .map(|x| x.entry.profile_id.clone());
                    if let Some(t) = self.tabs.iter_mut().find(|x| x.entry.id == id) {
                        t.entry.crash_kind = None;
                        t.entry.is_sleeping = false;
                    }
                    if let Some(pid) = pending_pid {
                        self.flush_pending_dns_and_spawn(&pid, &id);
                        return;
                    }
                    if !self.controllers.borrow().contains_key(&id) {
                        self.spawn_webview_for(&id);
                    } else {
                        let split_on = self
                            .tabs
                            .iter()
                            .find(|x| x.entry.id == id)
                            .is_some_and(|x| x.split.enabled && !is_blank_url(&x.entry.url));
                        if let Some(c) = self.controllers.borrow().get(&id) {
                            c.resume();
                            c.reload();
                        }
                        if split_on {
                            let mkey = mobile_ctrl_key(&id);
                            if let Some(mc) = self.controllers.borrow().get(&mkey) {
                                mc.resume();
                                mc.reload();
                            } else {
                                self.spawn_mobile_webview_for(&id);
                            }
                        }
                    }
                    self.layout_children();
                    self.repaint();
                }
            }
            HitAction::FocusOmnibox => self.focus_url_bar_select_all(),
            HitAction::OpenTabInProfile { profile_id, is_ephemeral } => {
                self.open_tab(profile_id, is_ephemeral, None);
            }
            HitAction::OpenCreateProfileModal => {
                self.pending_modal = Some(PendingModal::CreateProfile);
            }
        }
    }

    fn target_monitor_profile_id(&self) -> Option<String> {
        let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
        let list = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def.as_deref(),
        );
        self.monitor_dns_profile_id
            .clone()
            .filter(|pid| list.iter().any(|p| &p.id == pid))
            .or_else(|| {
                self.active_tab()
                    .filter(|t| !t.entry.is_ephemeral)
                    .map(|t| t.entry.profile_id.clone())
            })
            .or_else(|| list.iter().find(|p| p.is_default).map(|p| p.id.clone()))
            .or_else(|| list.first().map(|p| p.id.clone()))
    }

    fn toggle_drawer(&mut self, dt: DrawerTab) {
        if dt == DrawerTab::DeveloperToolbox && !self.is_dev_mode() {
            return;
        }
        if self.is_fullscreen() {
            self.exit_fullscreen(true);
        }
        self.hide_revealed_password();
        if self.drawer == Some(dt) {
            self.drawer = None;
            self.drawer_win.hide();
        } else {
            self.drawer = Some(dt);
            self.history_filter.clear();
            self.bookmark_query.clear();
            self.bookmark_notice = None;
            self.profile_query.clear();
            self.download_query.clear();
            self.dev_query.clear();
            if dt == DrawerTab::History {
                self.reload_history_rows();
            }
            self.sync_drawer(true);
        }
        self.layout_children();
        self.repaint();
    }

    fn handle_drawer_action(&mut self, da: DrawerAction) {
        match da {
            DrawerAction::Close => {
                self.hide_revealed_password();
                self.drawer = None;
                self.drawer_win.hide();
                self.layout_children();
                self.repaint();
            }
            DrawerAction::SelectMonitorTab(sub) => {
                self.monitor_subtab = sub;
                self.hide_revealed_password();
                self.sync_drawer(true);
            }
            DrawerAction::BookmarkClearQuery => {
                self.drawer_win.clear_edit();
                self.bookmark_query.clear();
                self.sync_drawer(false);
            }
            DrawerAction::BookmarkFilterSelect(f) => {
                self.bookmark_filter = f;
                self.sync_drawer(false);
            }
            DrawerAction::BookmarkAddCurrent => {
                self.prompt_bookmark_for_active_tab();
            }
            DrawerAction::BookmarkImportHtml => {
                self.pending_modal = Some(PendingModal::ImportBookmarksHtml);
            }
            DrawerAction::BookmarkExportHtml => {
                self.pending_modal = Some(PendingModal::ExportBookmarksHtml);
            }
            DrawerAction::BookmarkOpen(id) => {
                if let Some(bm) = self.core.bookmarks.find_by_id(&id) {
                    self.open_bookmark_url_with_binding(
                        &bm.url,
                        bm.target_profile_id.as_deref(),
                        false,
                    );
                }
            }
            DrawerAction::BookmarkMenu(_) => {}
            DrawerAction::ClearHistory => {
                if let Some(t) = self.active_tab() {
                    if !t.entry.is_ephemeral {
                        self.pending_modal = Some(PendingModal::ClearHistory {
                            profile_id: t.entry.profile_id.clone(),
                            profile_name: t.entry.profile_key.clone(),
                        });
                    }
                }
            }
            DrawerAction::HistoryClearQuery => {
                self.drawer_win.clear_edit();
                self.history_filter.clear();
                self.reload_history_rows();
                self.sync_drawer(false);
            }
            DrawerAction::HistoryOpen(url) => self.navigate_active(&url),
            DrawerAction::HistoryDelete(url) => {
                if let Some(t) = self.active_tab() {
                    self.core.history.delete(&t.entry.profile_id, &url, unix_now_ms());
                    self.reload_history_rows();
                    self.sync_drawer(false);
                }
            }
            DrawerAction::CreateProfile => {
                self.pending_modal = Some(PendingModal::CreateProfile);
            }
            DrawerAction::ImportProfile => {
                self.pending_modal = Some(PendingModal::ImportProfile);
            }
            DrawerAction::ProfileClearQuery => {
                self.drawer_win.clear_edit();
                self.profile_query.clear();
                self.sync_drawer(false);
            }
            DrawerAction::ProfileMenu(_) => {}
            DrawerAction::ConfirmClearAllCache => {
                self.pending_modal = Some(PendingModal::ClearAllCache);
            }
            DrawerAction::DownloadOpen(path) => {
                self.open_local_path_in_tab_or_os(&PathBuf::from(path), false, false);
            }
            DrawerAction::DownloadReveal(path) => {
                let _ = roletab_core::downloads::reveal_in_explorer(&PathBuf::from(path));
            }
            DrawerAction::DownloadFilterSelect(f) => {
                self.download_filter = f;
                self.sync_drawer(false);
            }
            DrawerAction::DownloadClearQuery => {
                self.drawer_win.clear_edit();
                self.download_query.clear();
                self.sync_drawer(false);
            }
            DrawerAction::DownloadPromptUrl => {
                self.pending_modal = Some(PendingModal::DownloadUrl {
                    init_url: String::new(),
                    error: None,
                });
            }
            DrawerAction::DownloadPromptTorrent => {
                self.pending_modal = Some(PendingModal::AddTorrent {
                    init_input: String::new(),
                    error: None,
                });
            }
            DrawerAction::DownloadConfirmClear => {
                self.pending_modal = Some(PendingModal::ClearDownloads);
            }
            DrawerAction::DownloadPause(id) => {
                if let Some(entry) = self.downloads.iter().find(|d| d.id == id).cloned() {
                    if entry.engine == DownloadEngineKind::WebView {
                        self.env_cache.pause_webview_download(&id);
                        self.core.downloads.mark_webview_status(&id, DownloadStatus::Paused, None);
                    } else if !self.core.downloads.pause_segmented(&id) {
                        self.action_notice =
                            Some("Gagal menjeda unduhan: tugas tidak ditemukan.".into());
                    }
                    self.downloads = self.core.downloads.list();
                    self.sync_drawer(false);
                    self.repaint();
                }
            }
            DrawerAction::DownloadResume(id) => {
                if let Some(entry) = self.downloads.iter().find(|d| d.id == id).cloned() {
                    if entry.engine == DownloadEngineKind::WebView {
                        if entry.status == DownloadStatus::Paused && self.env_cache.resume_webview_download(&id) {
                            self.core.downloads.mark_webview_status(&id, DownloadStatus::InProgress, None);
                        } else {
                            self.restart_download_entry(entry, true);
                        }
                    } else {
                        let threads = self.configured_download_threads();
                        let proxy = self.profile_proxy_url_string(&entry.profile_id, entry.is_ephemeral);
                        if self.core.downloads.resume_segmented(
                            &id,
                            threads,
                            None,
                            None,
                            proxy,
                            self.download_notifier(),
                        ).is_err() {
                            self.restart_download_entry(entry, true);
                        }
                    }
                    self.downloads = self.core.downloads.list();
                    self.sync_drawer(false);
                    self.repaint();
                }
            }
            DrawerAction::DownloadCancel(id) => {
                if let Some(entry) = self.downloads.iter().find(|d| d.id == id).cloned() {
                    if entry.engine == DownloadEngineKind::WebView {
                        self.env_cache.cancel_webview_download(&id);
                        self.core.downloads.mark_webview_status(&id, DownloadStatus::Cancelled, None);
                    } else {
                        self.core.downloads.cancel_segmented(&id);
                    }
                    self.downloads = self.core.downloads.list();
                    self.sync_drawer(false);
                    self.repaint();
                }
            }
            DrawerAction::DownloadItemMenu { .. } => {}
            DrawerAction::DownloadRemove(id) => {
                if let Some(entry) = self.downloads.iter().find(|d| d.id == id) {
                    if entry.engine == DownloadEngineKind::WebView
                        && matches!(entry.status, DownloadStatus::InProgress | DownloadStatus::Paused)
                    {
                        self.env_cache.cancel_webview_download(&id);
                    }
                }
                self.core.downloads.remove_entry_with_disk(&id, false);
                self.downloads = self.core.downloads.list();
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::TorrentPause(id) => {
                self.core.torrents.pause_task(&id);
                self.torrents = self.core.torrents.snapshot_tasks();
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::TorrentResume(id) => {
                if let Err(e) = self.core.torrents.resume_task(&id) {
                    self.action_notice = Some(format!("Gagal melanjutkan torrent: {e}"));
                }
                self.torrents = self.core.torrents.snapshot_tasks();
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::TorrentRemove(id) => {
                self.core.torrents.remove_task(&id, false);
                self.torrents = self.core.torrents.snapshot_tasks();
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::TorrentOpen(path) => {
                self.open_local_path_in_tab_or_os(&PathBuf::from(path), true, false);
            }
            DrawerAction::TorrentReveal(path) => {
                let _ = roletab_core::downloads::reveal_in_explorer(&PathBuf::from(path));
            }
            DrawerAction::DownloadsPickFolder => {
                self.pending_modal = Some(PendingModal::PickDownloadsDir);
            }
            DrawerAction::DownloadsResetFolder => {
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.downloads_dir = None;
                    p.group_downloads_by_profile = false;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_drawer(false);
            }
            DrawerAction::EditTorrentProxy => {
                self.pending_modal = Some(PendingModal::EditTorrentProxy);
            }
            DrawerAction::WorkspaceCreate => {
                let name = self.drawer_win.read_edit_text();
                let entries: Vec<TabEntry> = self.tabs.iter().map(|t| t.entry.clone()).collect();
                let specs = specs_from_open_tabs(&entries);
                match create_workspace_preset(&self.core.workspaces_path, &name, specs, None) {
                    Ok(_) => {
                        self.drawer_win.clear_edit();
                        self.action_notice = Some("Workspace dibuat.".into());
                    }
                    Err(e) => {
                        self.action_notice = Some(format!("Gagal membuat workspace: {e}"));
                    }
                }
                self.sync_drawer(false);
            }
            DrawerAction::WorkspaceLaunch(ws_id) => {
                if let Some(ws) = load_workspaces(&self.core.workspaces_path).into_iter().find(|w| w.id == ws_id) {
                    for s in ws.tabs {
                        let key = if s.is_ephemeral { "ephemeral".into() } else { s.profile_id };
                        self.open_tab(key, s.is_ephemeral, Some(&s.url));
                    }
                }
            }
            DrawerAction::WorkspaceDelete(ws_id) => {
                if let Err(e) = delete_workspace_preset(&self.core.workspaces_path, &ws_id) {
                    self.action_notice = Some(format!("Gagal menghapus workspace: {e}"));
                } else {
                    self.action_notice = Some("Workspace dihapus.".into());
                }
                self.sync_drawer(false);
            }
            DrawerAction::TabSleep(tid) => {
                self.sleep_tab(&tid);
                self.sync_drawer(false);
            }
            DrawerAction::ProfileSetDnsPreset(pid, mode) => {
                if let Err(e) = self.apply_profile_dns_update(&pid, mode, None) {
                    self.action_notice = Some(format!("Gagal menerapkan DNS profil: {e}"));
                }
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::ProfileEditDnsCustom(pid) => {
                self.pending_modal = Some(PendingModal::EditProfileDns {
                    profile_id: pid,
                    force_custom: true,
                });
            }
            DrawerAction::ProfileSetProxyDirect(pid) => {
                if let Err(e) = self.apply_profile_proxy_update(&pid, ProxyMode::Direct, None) {
                    self.action_notice = Some(format!("Gagal menerapkan proxy profil: {e}"));
                }
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::ProfileEditProxy(pid, force_mode) => {
                self.pending_modal = Some(PendingModal::EditProfileProxy {
                    profile_id: pid,
                    force_mode,
                });
            }
            DrawerAction::PasswordAddOpen(pid) => {
                self.pending_modal = Some(PendingModal::AddCredential(pid));
            }
            DrawerAction::PasswordFill(entry_id) => {
                if let (Some(pid), Some(tab)) = (self.target_monitor_profile_id(), self.active_tab()) {
                    let tab_id = tab.entry.id.clone();
                    if !tab.entry.is_ephemeral && tab.entry.profile_id == pid {
                        if let Some(entry) = self
                            .core
                            .passwords
                            .list_for_profile(&pid)
                            .into_iter()
                            .find(|e| e.id == entry_id)
                        {
                            if let Some(ctrl) = self.controllers.borrow().get(&tab_id) {
                                ctrl.fill_credentials(&entry.origin, &entry.username, &entry.password);
                            }
                        }
                    }
                }
            }
            DrawerAction::PasswordToggleReveal(entry_id) => {
                if self.revealed_password_id.as_deref() == Some(entry_id.as_str()) {
                    self.hide_revealed_password();
                } else {
                    self.show_revealed_password(entry_id);
                }
                self.sync_drawer(false);
            }
            DrawerAction::PasswordCopy(entry_id) => {
                if let Some(pid) = self.target_monitor_profile_id() {
                    if let Some(entry) = self
                        .core
                        .passwords
                        .list_for_profile(&pid)
                        .into_iter()
                        .find(|e| e.id == entry_id)
                    {
                        copy_text_to_clipboard(self.hwnd, &entry.password);
                        // Audit item 10: schedule auto-clear; the timer only
                        // empties the clipboard if it still holds this text.
                        self.clipboard_secret = Some(entry.password.clone());
                        unsafe {
                            let _ = SetTimer(
                                Some(self.hwnd),
                                TIMER_CLIPBOARD_CLEAR,
                                (CLIPBOARD_SECRET_SECS * 1000) as u32,
                                None,
                            );
                        }
                    }
                }
            }
            DrawerAction::PasswordDelete(pid, entry_id) => {
                // Audit item 10: deletion requires explicit confirmation.
                if let Some(entry) = self
                    .core
                    .passwords
                    .list_for_profile(&pid)
                    .into_iter()
                    .find(|e| e.id == entry_id)
                {
                    self.pending_modal = Some(PendingModal::ConfirmDeletePassword {
                        profile_id: pid,
                        entry_id: entry.id.clone(),
                        origin: entry.origin.clone(),
                        username: entry.username.clone(),
                    });
                }
            }
            DrawerAction::PasswordVaultReset(pid) => {
                match self.core.passwords.reset_vault(&pid) {
                    Ok(()) => {
                        self.hide_revealed_password();
                        self.action_notice = Some("Brankas sandi direset.".into());
                    }
                    Err(e) => {
                        eprintln!("ERROR reset brankas sandi: {e}");
                        self.action_notice = Some(format!("Gagal mereset brankas sandi: {e}"));
                    }
                }
                self.sync_drawer(false);
            }
            DrawerAction::PasswordResetNever(pid) => {
                match self.core.passwords.clear_never_origins(&pid) {
                    Ok(()) => {
                        self.action_notice =
                            Some("Daftar origin tidak-pernah-simpan dibersihkan.".into());
                    }
                    Err(e) => {
                        self.action_notice =
                            Some(format!("Gagal membersihkan daftar never-save: {e}"));
                    }
                }
                self.sync_drawer(false);
            }
            DrawerAction::ToggleSoundMuted => {
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.sound_muted = !p.sound_muted;
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_universal_audio();
                self.layout_children();
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::SetSoundVolume(vol) => {
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.set_sound_volume(vol);
                    if vol > 0 && p.sound_muted {
                        p.sound_muted = false;
                    }
                    if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                self.sync_universal_audio();
                self.layout_children();
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::LockSetupOpen => {
                self.pending_modal = Some(PendingModal::LockSetup(None));
            }
            DrawerAction::LockNow => {
                self.lock_browser_now();
            }
            DrawerAction::LockChangeOpen => {
                self.pending_modal = Some(PendingModal::LockChange(None));
            }
            DrawerAction::LockDisableOpen => {
                self.pending_modal = Some(PendingModal::LockDisable(None));
            }
            DrawerAction::DefaultBrowserOpenSettings => {
                match open_windows_default_apps_settings() {
                    Ok(()) => {
                        self.default_browser_status = query_default_browser_status();
                        self.default_browser_notice =
                            Some("Pilih Browserin di Setelan Windows yang terbuka.".into());
                    }
                    Err(e) => {
                        self.default_browser_notice = Some(e);
                    }
                }
                self.sync_drawer(false);
            }
            DrawerAction::DefaultBrowserUnregister => {
                self.pending_modal = Some(PendingModal::ConfirmDefaultBrowserUnregister);
            }
            DrawerAction::OpenDropdown(_) => {}
            DrawerAction::AdblockAddWhitelist => {
                self.pending_modal = Some(PendingModal::AddAdblockWhitelist(None));
            }
            DrawerAction::AdblockRemoveWhitelist(dom) => {
                {
                    let mut p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    if remove_whitelist(&mut p.adblock.whitelist, &dom) {
                        if let Err(persist_err) = save_preferences(&self.core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                }
                self.sync_all_adblock_shields();
                self.reload_active_if_web();
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::SitePermissionRevoke(origin, kind) => {
                let pid = self
                    .monitor_dns_profile_id
                    .clone()
                    .filter(|pid| !pid.trim().is_empty())
                    .or_else(|| {
                        self.active_tab().and_then(|t| {
                            if t.entry.is_ephemeral {
                                None
                            } else {
                                Some(t.entry.profile_id.clone())
                            }
                        })
                    });
                if let Some(pid) = pid {
                    if let Err(e) = self
                        .core
                        .site_permissions_for(&pid)
                        .lock()
                        .unwrap()
                        .revoke(&origin, &kind)
                    {
                        eprintln!("ERROR mencabut izin situs: {e}");
                    }
                }
                self.sync_drawer(false);
                self.repaint();
            }
            DrawerAction::DevClearQuery => {
                self.drawer_win.clear_edit();
                self.dev_query.clear();
                self.sync_drawer(false);
            }
            DrawerAction::DevToggleTool(tid) => {
                if !self.is_dev_mode() {
                    return;
                }
                match tid {
                    DevToolId::DualView => {
                        let cur = self.active_tab().is_some_and(|t| t.split.enabled);
                        self.set_active_split_enabled(!cur);
                        if !cur {
                            self.dev_active_config_tab = DevToolId::DualView;
                        }
                        self.sync_drawer(false);
                    }
                    DevToolId::MobileSimulator => {
                        let cur = self.active_tab().is_some_and(|t| t.mobile_sim.enabled);
                        self.set_active_mobile_sim_enabled(!cur);
                    }
                    DevToolId::DevTools => {
                        self.handle_action(HitAction::DevTools);
                    }
                }
            }
            DrawerAction::DevSelectConfigTab(tid) => {
                self.dev_active_config_tab = tid;
                self.sync_drawer(false);
            }
            DrawerAction::DevSplitToggleSyncScroll => {
                self.handle_action(HitAction::SplitToggleSyncScroll);
            }
            DrawerAction::DevSplitToggleSyncInput => {
                self.handle_action(HitAction::SplitToggleSyncInput);
            }
            DrawerAction::DevSplitToggleSyncClick => {
                self.handle_action(HitAction::SplitToggleSyncClick);
            }
            DrawerAction::DevSplitToggleMobileUa => {
                self.handle_action(HitAction::SplitToggleMobileUa);
            }
            DrawerAction::DevOpenDevTools => {
                self.handle_action(HitAction::DevTools);
            }
            DrawerAction::CheckUpdate => {
                self.update_status = "Memeriksa pembaruan...".into();
                self.update_percent = None;
                check_github_release_async(env!("CARGO_PKG_VERSION").into(), self.hwnd, self.tx.clone());
                self.sync_drawer(false);
            }
            DrawerAction::InstallUpdate => {
                if let Some(up) = &self.update_result {
                    if let Some(url) = &up.download_url {
                        let name = up.asset_name.clone().unwrap_or_else(|| "Browserin-update.zip".into());
                        let checksums_url = up.checksums_url.clone();
                        self.update_status = "Mengunduh pembaruan...".into();
                        self.update_percent = Some(0);
                        download_update_async(url.clone(), name, checksums_url, self.hwnd, self.tx.clone());
                        self.sync_drawer(false);
                    }
                }
            }
            DrawerAction::AiAskAboutActivePage => {
                self.request_ai_page_context(AiContextMode::Text);
            }
            DrawerAction::AiImageFromActivePage => {
                self.request_ai_page_context(AiContextMode::Image);
            }
            DrawerAction::SelectAiTab(sub) => {
                self.ai_subtab = sub;
                self.sync_drawer(false);
            }
            DrawerAction::AiSendCurrent => {
                let prompt = self.drawer_win.read_edit_text();
                let prompt = prompt.trim().to_string();
                if prompt.is_empty() {
                    self.action_notice =
                        Some("Tulis prompt dulu di kotak atas.".into());
                } else {
                    self.drawer_win.clear_edit();
                    match self.ai_subtab {
                        AiSubTab::Chat => self.ai_send_chat(&prompt),
                        AiSubTab::Image => self.ai_send_image(&prompt),
                    }
                }
                self.sync_drawer(false);
            }
            DrawerAction::AiStopCurrent => {
                self.ai_stop_current();
                self.sync_drawer(false);
            }
            DrawerAction::AiOpenGeneratorTab => {
                // Manual fallback: open the generator as a visible
                // tab (e.g. when the hidden controller path fails),
                // carrying the last prompt when it fits in a URL.
                let (pid, eph) = self.ai_profile_pair();
                let url = match self.ai_subtab {
                    AiSubTab::Chat => {
                        let last = self.ai_chat.iter().rev().find(|e| e.user).map(|e| e.text.clone());
                        match last {
                            Some(p) if p.chars().count() <= 3000 => build_ai_text_url(&p),
                            _ => AI_TEXT_GENERATOR_URL.to_string(),
                        }
                    }
                    AiSubTab::Image => {
                        if self.ai_last_image_prompt.is_empty() {
                            AI_IMAGE_GENERATOR_URL.to_string()
                        } else {
                            build_ai_image_url(&self.ai_last_image_prompt.clone())
                        }
                    }
                };
                self.drawer = None;
                self.drawer_win.hide();
                self.layout_children();
                self.open_tab(pid, eph, Some(&url));
            }
            DrawerAction::AiOpenImageFile(path) => {
                let p = PathBuf::from(&path);
                match local_path_to_file_url(&p) {
                    Ok(file_url) => {
                        self.drawer = None;
                        self.drawer_win.hide();
                        self.layout_children();
                        self.open_tab("ephemeral".to_string(), true, Some(&file_url));
                    }
                    Err(e) => {
                        eprintln!("AI image: gagal membuka berkas hasil: {e}");
                        self.action_notice =
                            Some(format!("Gagal membuka gambar hasil: {e}"));
                        self.sync_drawer(false);
                    }
                }
            }
        }
    }

    fn update_edit_font_for_dpi(&self, dpi: u32) {
        let new_font = create_ui_font(dpi.max(96), 14.0);
        let old_font = self.edit_font.get();
        self.edit_font.set(new_font);
        unsafe {
            for ed in [self.url_edit, self.find_edit, self.lock_edit] {
                SendMessageW(
                    ed,
                    WM_SETFONT,
                    Some(WPARAM(new_font.0 as usize)),
                    Some(LPARAM(1)),
                );
            }
            if !old_font.is_invalid() {
                let _ = DeleteObject(old_font.into());
            }
        }
    }

    fn apply_theme_to_controls(&mut self) {
        self.popup.set_palette(self.palette);
        self.drawer_win.set_palette(self.palette);
        let (r, g, b) = palette_bg_rgb(&self.palette);
        for ctrl in self.controllers.borrow().values() {
            ctrl.set_background_color(r, g, b);
        }
        unsafe {
            let _ = DeleteObject(self.edit_brush.get().into());
        }
        let b = unsafe { CreateSolidBrush(self.palette.omnibox_bg_ref) };
        self.edit_brush.set(b);
        for ed in [self.url_edit, self.find_edit, self.lock_edit] {
            unsafe {
                let _ = InvalidateRect(Some(ed), None, true);
            }
        }
    }

    fn open_local_path_in_tab_or_os(
        &mut self,
        path: &std::path::Path,
        is_torrent: bool,
        force_os: bool,
    ) {
        if !path.exists() {
            self.pending_modal = Some(PendingModal::InfoNotice {
                title: "Berkas Tidak Ditemukan".into(),
                message: format!("Berkas tidak lagi tersedia di disk:\n{}", path.display()),
            });
            return;
        }
        let open_in_tab = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).open_downloaded_media_in_tab;
        if !force_os && open_in_tab {
            let candidate = if is_torrent {
                resolve_torrent_media_targets(path).into_iter().next()
            } else if classify_local_media_file(path).is_some_and(LocalMediaKind::is_rich_media) {
                Some(path.to_path_buf())
            } else {
                None
            };
            if let Some(media_path) = candidate {
                if let Ok(file_url) = local_path_to_file_url(&media_path) {
                    self.open_tab("ephemeral".into(), true, Some(&file_url));
                    return;
                }
            }
        }
        let w = HSTRING::from(path.display().to_string());
        unsafe {
            let _ = ShellExecuteW(None, w!("open"), &w, None, None, SW_SHOWNORMAL);
        }
    }

    fn sync_bundle_edit_colors(bundle: &WindowBundle) {
        if let Ok(bw) = bundle.state.try_borrow() {
            bundle.edit_colors.set((
                bw.palette.omnibox_bg_ref,
                bw.palette.text_main_ref,
                bw.edit_brush.get(),
            ));
        }
    }

    fn adjust_active_zoom(&mut self, delta: Option<f64>) {
        let Some(t) = self.active_tab_mut() else {
            return;
        };
        if t.split.enabled {
            return;
        }
        t.entry.zoom_factor = compute_next_zoom(t.entry.zoom_factor, delta);
        let z = t.entry.zoom_factor;
        let id = t.entry.id.clone();
        if let Some(c) = self.controllers.borrow().get(&id) {
            c.set_zoom(z);
        }
        self.layout_children();
        self.repaint();
    }

    fn handle_shortcut(&mut self, action: &str) {
        if self.core.lock.is_locked() {
            return;
        }
        self.core.lock.touch_activity(unix_now_secs());
        match action {
            "lock_browser" => self.lock_browser_now(),
            "new_tab" => self.handle_action(HitAction::NewTab),
            "close_tab" => {
                if let Some(id) = self.active_tab_id.clone() {
                    self.close_tab_by_id(&id);
                }
            }
            "new_ephemeral_tab" => self.open_tab("ephemeral".into(), true, None),
            "reopen_closed_tab" => self.reopen_closed_tab(),
            "nav_back" => self.handle_action(HitAction::NavBack),
            "nav_forward" => self.handle_action(HitAction::NavFwd),
            "focus_address_bar" => {
                if self.is_fullscreen() {
                    self.exit_fullscreen(true);
                }
                self.focus_url_bar_select_all();
            }
            "reload_tab" => self.handle_action(HitAction::NavReload),
            "toggle_fullscreen" => {
                if self.is_fullscreen() {
                    self.exit_fullscreen(true);
                } else {
                    self.manual_fullscreen = true;
                    self.sync_fullscreen_window_state();
                    self.layout_children();
                    self.repaint();
                }
            }
            "toggle_devtools" => self.handle_action(HitAction::DevTools),
            "toggle_mobile_sim" => {
                if self.is_dev_mode() {
                    let cur = self.active_tab().is_some_and(|t| t.mobile_sim.enabled);
                    self.set_active_mobile_sim_enabled(!cur);
                }
            }
            "find_in_page" => {
                if self.is_fullscreen() {
                    self.exit_fullscreen(true);
                }
                self.find_open = true;
                self.layout_children();
                unsafe {
                    let _ = SetFocus(Some(self.find_edit));
                    SendMessageW(self.find_edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(isize::MAX)));
                }
                self.repaint();
            }
            "open_history" => self.toggle_drawer(DrawerTab::History),
            "toggle_bookmark_modal" => self.prompt_bookmark_for_active_tab(),
            "toggle_bookmarks_drawer" => self.toggle_drawer(DrawerTab::Bookmarks),
            "next_tab" | "prev_tab" if self.tabs.len() > 1 => {
                let cur = self
                    .active_tab_id
                    .as_deref()
                    .and_then(|id| self.tabs.iter().position(|t| t.entry.id == id))
                    .unwrap_or(0);
                let next = if action == "next_tab" {
                    (cur + 1) % self.tabs.len()
                } else {
                    (cur + self.tabs.len() - 1) % self.tabs.len()
                };
                let nid = self.tabs[next].entry.id.clone();
                self.activate_tab_by_id(&nid);
            }
            "zoom_in" => self.adjust_active_zoom(Some(0.1)),
            "zoom_out" => self.adjust_active_zoom(Some(-0.1)),
            "zoom_reset" => self.adjust_active_zoom(None),
            _ => {}
        }
    }

    fn run_sleep_tick(&mut self) {
        let now = unix_now_secs();
        let auto_lock_mins = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).auto_lock_minutes;
        if self.core.lock.check_auto_lock(auto_lock_mins, now) {
            self.lock_browser_now();
            return;
        }
        for t in &mut self.tabs {
            if let Some(pid) = t.entry.browser_pid {
                if !t.entry.is_sleeping {
                    t.entry.memory_mb = read_process_memory_mb(pid);
                }
            }
        }
        let mins = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).sleep_idle_minutes;
        let threshold = if mins == 0 { None } else { Some(u64::from(mins) * 60) };
        let entries: Vec<TabEntry> = self.tabs.iter().map(|t| t.entry.clone()).collect();
        let active_ids: Vec<String> = self.active_tab_id.iter().cloned().collect();
        let sleep_ids = compute_idle_sleep_candidates(
            &entries,
            &active_ids,
            &self.downloads,
            unix_now_secs(),
            threshold,
        );
        for id in sleep_ids {
            self.sleep_tab(&id);
        }
        self.enforce_cache_limit_now(false);
        if self.drawer == Some(DrawerTab::Monitor) {
            self.sync_drawer(false);
        }
    }

    fn clear_cache_for_profile(&mut self, profile_id: &str) -> u64 {
        let ctrls = self.controllers.borrow();
        let mut live_dispatched = false;
        for t in &self.tabs {
            if !t.entry.is_ephemeral && t.entry.profile_id == profile_id {
                if let Some(c) = ctrls.get(&t.entry.id) {
                    if c.clear_disk_cache(self.hwnd, self.tx.clone(), profile_id.to_string()) {
                        live_dispatched = true;
                        break;
                    }
                }
            }
        }
        drop(ctrls);

        let pdir = profile_data_dir(&self.core.profiles_dir, profile_id);
        let stats = clear_profile_cache_dirs(&pdir);
        if stats.had_locked_files || live_dispatched {
            self.pending_cache_clear_profiles.insert(profile_id.to_string());
        } else {
            self.pending_cache_clear_profiles.remove(profile_id);
        }
        stats.freed_bytes
    }

    fn clear_cache_for_all_profiles(&mut self) -> u64 {
        let def = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
        let profiles = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def.as_deref(),
        );
        let mut freed = 0_u64;
        for prof in profiles {
            freed = freed.saturating_add(self.clear_cache_for_profile(&prof.id));
        }
        freed
    }

    fn enforce_cache_limit_now(&mut self, ignore_cooldown: bool) {
        let (limit_mb, def) = {
            let p = self.core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            (normalize_cache_limit_mb(p.cache_limit_mb), p.default_profile.clone())
        };
        if limit_mb == 0 {
            return;
        }
        let profiles = sync_profiles_store(
            &self.core.profiles_dir,
            &self.core.profiles_store_path,
            &self.core.profile_names_path,
            def.as_deref(),
        );
        let now = unix_now_secs();
        let mut cleared_any = false;
        for prof in profiles {
            let has_open_tab = self
                .tabs
                .iter()
                .any(|t| !t.entry.is_ephemeral && t.entry.profile_id == prof.id);
            if !ignore_cooldown && has_open_tab {
                if let Some(&last_ts) = self.auto_cache_cleared_at.get(&prof.id) {
                    if now.saturating_sub(last_ts) < 120 {
                        continue;
                    }
                }
            }
            let pdir = profile_data_dir(&self.core.profiles_dir, &prof.id);
            let total_bytes = dir_size_bytes(&pdir);
            let cache_bytes = profile_cache_size_bytes(&pdir);
            if should_auto_clear_profile_cache(total_bytes, cache_bytes, limit_mb) {
                self.clear_cache_for_profile(&prof.id);
                self.auto_cache_cleared_at.insert(prof.id.clone(), now);
                cleared_any = true;
            }
        }
        if cleared_any && self.drawer == Some(DrawerTab::Profiles) {
            self.sync_drawer(false);
        }
    }
}

pub fn compute_tab_width(avail_width_dip: f32, count: usize) -> f32 {
    if count == 0 {
        return 190.0;
    }
    (avail_width_dip / count as f32).clamp(112.0, 214.0)
}

unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass_id: usize,
    ref_data: usize,
) -> LRESULT {
    let parent = HWND(ref_data as *mut _);
    let ptr = GetWindowLongPtrW(parent, GWLP_USERDATA) as *const WindowBundle;
    if !ptr.is_null() {
        let bundle = &*ptr;
        match (subclass_id, msg) {
            (1, WM_LBUTTONDOWN) => {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    if bw.menu_ctx.is_some() {
                        bw.popup.hide();
                        bw.menu_ctx = None;
                    }
                }
                if GetFocus() != hwnd {
                    let _ = SetFocus(Some(hwnd));
                    SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(isize::MAX)));
                    if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                        if get_edit_text(hwnd).trim().is_empty() {
                            bw.typed_query.clear();
                            bw.refresh_suggestions();
                        }
                    }
                    return LRESULT(0);
                }
            }
            (1, WM_SETFOCUS) => {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    if bw.menu_ctx.is_some() {
                        bw.popup.hide();
                        bw.menu_ctx = None;
                    }
                }
            }
            (1, WM_KILLFOCUS) => {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.url_dirty = false;
                    bw.popup.hide();
                    bw.repaint();
                }
            }
            (1 | 2, WM_KEYDOWN) if wparam.0 == 0x7A => {
                let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
                let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                if !ctrl && !shift {
                    if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                        bw.handle_shortcut("toggle_fullscreen");
                    }
                    return LRESULT(0);
                }
            }
            (1, WM_KEYDOWN) => {
                let vk = wparam.0 as u32;
                let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                if vk == 0x0D {
                    if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                        let picked_bm = if bw.popup.is_visible() && bw.suggest_sel >= 0 {
                            bw.suggestions.get(bw.suggest_sel as usize).cloned()
                        } else {
                            None
                        };
                        if let Some(s) = picked_bm {
                            if s.kind == "bookmark" {
                                bw.open_bookmark_url_with_binding(
                                    &s.url,
                                    s.target_profile_id.as_deref(),
                                    false,
                                );
                            } else {
                                bw.navigate_active(&s.url);
                            }
                        } else {
                            let target = get_edit_text(hwnd);
                            bw.navigate_active(&target);
                        }
                    }
                    return LRESULT(0);
                } else if vk == 0x1B {
                    if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                        if bw.popup.is_visible() {
                            bw.popup.hide();
                            bw.suppress_edit = true;
                            let w = HSTRING::from(bw.typed_query.as_str());
                            let _ = SetWindowTextW(hwnd, &w);
                            bw.suppress_edit = false;
                        } else {
                            bw.url_dirty = false;
                            bw.sync_url_edit();
                            bw.repaint();
                            let ctrl = bw
                                .active_tab_id
                                .as_ref()
                                .and_then(|id| bw.controllers.borrow().get(id).cloned());
                            drop(bw);
                            if let Some(c) = ctrl {
                                c.focus();
                            }
                        }
                    }
                    return LRESULT(0);
                } else if vk == 0x28 || vk == 0x26 {
                    if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                        if bw.popup.is_visible() && !bw.suggestions.is_empty() {
                            let n = bw.suggestions.len() as i32;
                            bw.suggest_sel = if vk == 0x28 {
                                if bw.suggest_sel + 1 >= n { -1 } else { bw.suggest_sel + 1 }
                            } else if bw.suggest_sel < 0 {
                                n - 1
                            } else {
                                bw.suggest_sel - 1
                            };
                            let preview = if bw.suggest_sel >= 0 {
                                bw.suggestions[bw.suggest_sel as usize].url.clone()
                            } else {
                                bw.typed_query.clone()
                            };
                            bw.suppress_edit = true;
                            let w = HSTRING::from(preview.as_str());
                            let _ = SetWindowTextW(hwnd, &w);
                            SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(preview.len())), Some(LPARAM(preview.len() as isize)));
                            bw.suppress_edit = false;
                            let dpi = GetDpiForWindow(parent).max(96);
                            let mut pt = POINT {
                                x: dip_to_px(bw.omnibox_rect.x, dpi),
                                y: dip_to_px(bw.omnibox_rect.y + bw.omnibox_rect.h + 2.0, dpi),
                            };
                            let _ = ClientToScreen(parent, &mut pt);
                            bw.popup.show_suggestions(
                                pt.x,
                                pt.y,
                                bw.omnibox_rect.w,
                                bw.suggestions.clone(),
                                bw.suggest_sel,
                            );
                            return LRESULT(0);
                        }
                    }
                } else if vk == 0x2E && shift {
                    if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                        if bw.popup.is_visible() && bw.suggest_sel >= 0 {
                            if let Some(item) = bw.suggestions.get(bw.suggest_sel as usize).cloned() {
                                if item.kind == "history" {
                                    if let Some(t) = bw.active_tab() {
                                        bw.core.history.delete(&t.entry.profile_id, &item.url, unix_now_ms());
                                        bw.refresh_suggestions();
                                    }
                                }
                            }
                            return LRESULT(0);
                        }
                    }
                }
            }
            (2, WM_KEYDOWN) if wparam.0 == 0x0D => {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.handle_action(HitAction::FindNext);
                }
                return LRESULT(0);
            }
            (2, WM_KEYDOWN) if wparam.0 == 0x1B => {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.handle_action(HitAction::FindClose);
                }
                return LRESULT(0);
            }
            (3, WM_KEYDOWN) if wparam.0 == 0x0D => {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.try_unlock_browser();
                }
                return LRESULT(0);
            }
            (1..=3, WM_CHAR) if matches!(wparam.0, 0x09 | 0x0D | 0x1B) => {
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

impl BrowserWindow {
    fn sync_hover_tooltip(&mut self) {
        if self.menu_ctx.is_some() {
            self.tooltip_key = None;
            return;
        }
        let target = self
            .hover_pt
            .and_then(|(hx, hy)| self.tooltips.iter().find(|tz| tz.rect.contains(hx, hy)).cloned());

        if let Some(tz) = target {
            if self.tooltip_key.as_deref() == Some(tz.key) {
                return;
            }
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(self.hwnd, &mut rc);
            }
            let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
            let w_dip = px_to_dip((rc.right - rc.left).max(1), dpi);

            if let Some(warn_title) = tz.warning_title {
                let tip_w = 316.0_f32;
                let mut pt = POINT {
                    x: dip_to_px(tz.rect.x.min((w_dip - tip_w - 8.0).max(8.0)), dpi),
                    y: dip_to_px(tz.rect.y + tz.rect.h + 4.0, dpi),
                };
                unsafe {
                    let _ = ClientToScreen(self.hwnd, &mut pt);
                }
                self.tooltip_key = Some(tz.key.to_string());
                self.popup.show_warning_tooltip(
                    pt.x,
                    pt.y,
                    tip_w,
                    warn_title.into(),
                    tz.text,
                );
            } else {
                let text_w = measure_text_width(&self.factories.dwrite, &self.factories.ui_11, &tz.text);
                let tip_w = (text_w + 18.0).clamp(54.0, 260.0);
                let raw_x = tz.rect.x + (tz.rect.w - tip_w) * 0.5;
                let mut pt = POINT {
                    x: dip_to_px(raw_x.clamp(8.0, (w_dip - tip_w - 8.0).max(8.0)), dpi),
                    y: dip_to_px(tz.rect.y + tz.rect.h + 4.0, dpi),
                };
                unsafe {
                    let _ = ClientToScreen(self.hwnd, &mut pt);
                }
                self.tooltip_key = Some(tz.key.to_string());
                self.popup.show_tooltip(pt.x, pt.y, tip_w, tz.text);
            }
        } else if self.tooltip_key.take().is_some() {
            self.popup.hide();
        }
    }
}

fn exec_pending_win_cmd(bundle: &WindowBundle) {
    let cmd = {
        let Ok(mut bw) = bundle.state.try_borrow_mut() else {
            return;
        };
        bw.pending_win_cmd.take()
    };
    let Some(cmd) = cmd else {
        return;
    };
    unsafe {
        match cmd {
            PendingWinCmd::Minimize => { let _ = ShowWindow(bundle.hwnd, SW_MINIMIZE); }
            PendingWinCmd::ToggleMaximize => {
                let sw = if IsZoomed(bundle.hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE };
                let _ = ShowWindow(bundle.hwnd, sw);
            }
            PendingWinCmd::Close => { let _ = DestroyWindow(bundle.hwnd); }
        }
    }
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCALCSIZE && wparam.0 != 0 {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        if (style & WS_CAPTION.0) == 0 {
            return LRESULT(0);
        }
        let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
        let orig_top = params.rgrc[0].top;
        let _ = DefWindowProcW(hwnd, msg, wparam, lparam);
        params.rgrc[0].top = orig_top;
        if IsZoomed(hwnd).as_bool() {
            let dpi = GetDpiForWindow(hwnd).max(96);
            let pad = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi)
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            params.rgrc[0].top += pad;
        }
        return LRESULT(0);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowBundle;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let bundle = &*ptr;

    match msg {
        WM_SETCURSOR => {
            if wparam.0 != hwnd.0 as usize || (lparam.0 & 0xFFFF) as u32 != HTCLIENT {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = ScreenToClient(hwnd, &mut pt);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let px = px_to_dip(pt.x, dpi);
            let py = px_to_dip(pt.y, dpi);
            let clickable = bundle
                .state
                .try_borrow()
                .ok()
                .is_some_and(|bw| bw.hit_at(px, py).is_some());
            set_pointer_cursor(clickable);
            LRESULT(1)
        }
        WM_PARENTNOTIFY => {
            if (wparam.0 & 0xFFFF) as u32 == WM_LBUTTONDOWN {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.popup.hide();
                    bw.menu_ctx = None;
                }
            }
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let def_hit = DefWindowProcW(hwnd, msg, wparam, lparam);
            if def_hit != LRESULT(HTCLIENT as isize) {
                return def_hit;
            }
            let mut pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let _ = ScreenToClient(hwnd, &mut pt);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let edge = dip_to_px(7.0, dpi);
            if !IsZoomed(hwnd).as_bool() && pt.y < edge {
                if pt.x < edge {
                    return LRESULT(HTTOPLEFT as isize);
                }
                if pt.x >= rc.right - edge {
                    return LRESULT(HTTOPRIGHT as isize);
                }
                return LRESULT(HTTOP as isize);
            }

            let px = px_to_dip(pt.x, dpi);
            let py = px_to_dip(pt.y, dpi);
            let Ok(bw) = bundle.state.try_borrow() else {
                return LRESULT(HTCLIENT as isize);
            };
            if bw.is_fullscreen() {
                return LRESULT(HTCLIENT as isize);
            }
            let density = bw.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).ui_density;
            let (tab_h, _) = shell_metrics(density);
            if py < tab_h {
                if bw.hits.iter().any(|h| h.in_caption_bar && h.rect.contains(px, py)) {
                    return LRESULT(HTCLIENT as isize);
                }
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) == 0 {
                if let Ok(bw) = bundle.state.try_borrow() {
                    bw.popup.hide();
                }
            } else if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                let next_status = query_default_browser_status();
                let status_changed = bw.default_browser_status != next_status;
                bw.default_browser_status = next_status;
                if next_status == DefaultBrowserStatus::Default {
                    bw.default_browser_notice = None;
                }
                bw.reposition_drawer();
                if status_changed && bw.drawer == Some(DrawerTab::Monitor) {
                    bw.sync_drawer(false);
                }
            }
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let dpi = GetDpiForWindow(hwnd).max(96);
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            mmi.ptMinTrackSize.x = dip_to_px(460.0, dpi);
            mmi.ptMinTrackSize.y = dip_to_px(320.0, dpi);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam.0 & 0xFFFF) as u32).max(96);
            let suggested = &*(lparam.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.update_edit_font_for_dpi(new_dpi);
                bw.layout_children();
                bw.repaint();
            }
            LRESULT(0)
        }
        WM_MOVE => {
            if let Ok(bw) = bundle.state.try_borrow() {
                bw.popup.hide();
            }
            LRESULT(0)
        }
        WM_SIZE => {
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.popup.hide();
                bw.layout_children();
                bw.repaint();
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut _);
            let (bg, fg, br) = bundle.edit_colors.get();
            SetBkColor(hdc, bg);
            SetTextColor(hdc, fg);
            LRESULT(br.0 as isize)
        }
        WM_COMMAND => {
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let ctrl = HWND(lparam.0 as *mut _);
            if code == EN_CHANGE {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    if ctrl == bw.url_edit && !bw.suppress_edit {
                        bw.url_dirty = true;
                        bw.typed_query = get_edit_text(bw.url_edit);
                        let _ = SetTimer(Some(hwnd), TIMER_SUGGEST, 80, None);
                    }
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            let tid = wparam.0;
            if tid == TIMER_SUGGEST {
                let _ = KillTimer(Some(hwnd), TIMER_SUGGEST);
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.refresh_suggestions();
                }
            } else if tid == TIMER_HISTORY_FLUSH {
                let _ = KillTimer(Some(hwnd), TIMER_HISTORY_FLUSH);
                if let Ok(bw) = bundle.state.try_borrow() {
                    let core = bw.core.clone();
                    std::thread::spawn(move || core.history.flush_dirty());
                }
            } else if tid == TIMER_SLEEP_TICK {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.run_sleep_tick();
                }
            } else if tid == TIMER_PASSWORD_REVEAL {
                let _ = KillTimer(Some(hwnd), TIMER_PASSWORD_REVEAL);
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.hide_revealed_password();
                    bw.sync_drawer(false);
                    bw.repaint();
                }
            } else if tid == TIMER_CLIPBOARD_CLEAR {
                let _ = KillTimer(Some(hwnd), TIMER_CLIPBOARD_CLEAR);
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    if let Some(expected) = bw.clipboard_secret.take() {
                        clear_clipboard_if_matches(bw.hwnd, &expected);
                    }
                }
            } else if tid == TIMER_SESSION_SAVE {
                let _ = KillTimer(Some(hwnd), TIMER_SESSION_SAVE);
                if let Ok(bw) = bundle.state.try_borrow() {
                    bw.save_session_now(false);
                }
            } else if tid == TIMER_AI_WATCHDOG {
                let _ = KillTimer(Some(hwnd), TIMER_AI_WATCHDOG);
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.ai_watchdog_tick();
                }
            } else if tid == TIMER_AI_POLL {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.ai_poll_tick();
                }
            }
            LRESULT(0)
        }
        WM_APP_EVENT => {
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.drain_events();
            }
            BrowserWindow::sync_bundle_edit_colors(bundle);
            exec_pending_modal(bundle);
            exec_pending_win_cmd(bundle);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let px = px_to_dip((lparam.0 & 0xFFFF) as i16 as i32, dpi);
            let py = px_to_dip(((lparam.0 >> 16) & 0xFFFF) as i16 as i32, dpi);

            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.hover_pt = Some((px, py));
                bw.sync_hover_tooltip();
                if let Some(drag_i) = bw.dragging_tab_idx {
                    if (px - bw.drag_start_x).abs() > 8.0 {
                        bw.is_dragging_tab = true;
                        if let Some(target_i) = bw.tab_rects.iter().position(|r| px >= r.x && px <= r.x + r.w) {
                            if target_i != drag_i && target_i < bw.tabs.len() {
                                let item = bw.tabs.remove(drag_i);
                                bw.tabs.insert(target_i, item);
                                bw.dragging_tab_idx = Some(target_i);
                            }
                        }
                    }
                }
                bw.repaint();
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.hover_pt = None;
                bw.sync_hover_tooltip();
                bw.repaint();
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let dpi = GetDpiForWindow(hwnd).max(96);
            let px = px_to_dip((lparam.0 & 0xFFFF) as i16 as i32, dpi);
            let py = px_to_dip(((lparam.0 >> 16) & 0xFFFF) as i16 as i32, dpi);
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.core.lock.touch_activity(unix_now_secs());
                let hit = bw.hit_at(px, py);
                let is_toggle_menu = matches!(
                    hit,
                    Some(HitAction::ActiveRolePill) | Some(HitAction::OverflowTabs)
                );
                if !is_toggle_menu {
                    bw.tooltip_key = None;
                    bw.popup.hide();
                    bw.menu_ctx = None;
                }
                if let Some(HitAction::TabSelect(i)) = hit {
                    bw.dragging_tab_idx = Some(i);
                    bw.drag_start_x = px;
                    bw.is_dragging_tab = false;
                    bw.handle_action(HitAction::TabSelect(i));
                } else if let Some(act) = hit {
                    bw.handle_action(act);
                }
            }
            BrowserWindow::sync_bundle_edit_colors(bundle);
            exec_pending_modal(bundle);
            exec_pending_win_cmd(bundle);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.dragging_tab_idx = None;
                bw.is_dragging_tab = false;
            }
            LRESULT(0)
        }
        WM_MBUTTONDOWN => {
            let dpi = GetDpiForWindow(hwnd).max(96);
            let px = px_to_dip((lparam.0 & 0xFFFF) as i16 as i32, dpi);
            let py = px_to_dip(((lparam.0 >> 16) & 0xFFFF) as i16 as i32, dpi);
            let close_idx = bundle
                .state
                .try_borrow()
                .ok()
                .filter(|bw| !bw.core.lock.is_locked())
                .and_then(|bw| match bw.hit_at(px, py) {
                    Some(HitAction::TabSelect(i)) => Some(i),
                    _ => None,
                });
            if let Some(i) = close_idx {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.handle_action(HitAction::TabClose(i));
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let dpi = GetDpiForWindow(hwnd).max(96);
            let pt_client = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let px = px_to_dip(pt_client.x, dpi);
            let py = px_to_dip(pt_client.y, dpi);
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                if !bw.core.lock.is_locked() {
                    if let Some(HitAction::TabSelect(i)) = bw.hit_at(px, py) {
                        if let Some(t) = bw.tabs.get(i) {
                            let tid = t.entry.id.clone();
                            let mut pt_scr = pt_client;
                            let _ = ClientToScreen(hwnd, &mut pt_scr);
                            bw.show_tab_context_menu(tid, pt_scr);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as f32;
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                if !bw.core.lock.is_locked() {
                    let dpi = GetDpiForWindow(hwnd).max(96);
                    let mut pt = POINT {
                        x: (lparam.0 & 0xFFFF) as i16 as i32,
                        y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                    };
                    let _ = ScreenToClient(hwnd, &mut pt);
                    let py = px_to_dip(pt.y, dpi);
                    let density = bw.core.preferences.lock().unwrap_or_else(|e| e.into_inner()).ui_density;
                    let (tab_h, _) = shell_metrics(density);
                    if py < tab_h {
                        bw.tab_scroll_x = (bw.tab_scroll_x - delta * 0.4).max(0.0);
                        bw.repaint();
                    }
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u32;
            let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
            let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
            let alt = GetKeyState(VK_MENU.0 as i32) < 0;
            if let Some(act) = crate::webview_host::map_accelerator_key(vk, ctrl, shift, alt) {
                if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                    bw.handle_shortcut(act);
                }
                exec_pending_modal(bundle);
                exec_pending_win_cmd(bundle);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            if let Ok(mut bw) = bundle.state.try_borrow_mut() {
                bw.paint();
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), TIMER_SLEEP_TICK);
            {
                let bw = bundle.state.borrow();
                // Audit item 15: graceful exit rewrites the session clean.
                bw.save_session_now(true);
                bw.core.history.flush_dirty();
                bw.core.passwords.clear_memory_cache();
                bw.core
                    .torrents
                    .shutdown_graceful(std::time::Duration::from_millis(450));
                for c in bw.controllers.borrow().values() {
                    c.close();
                }
                bw.controllers.borrow_mut().clear();
                bw.env_cache.clear_all();
                let _ = DeleteObject(bw.edit_brush.get().into());
                let _ = DeleteObject(bw.edit_font.get().into());
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Rc::from_raw(ptr));
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn measure_font_line_height_px(hwnd: HWND, font: HFONT, fallback_px: i32) -> i32 {
    unsafe {
        let hdc = GetDC(Some(hwnd));
        if hdc.is_invalid() {
            return fallback_px;
        }
        let old = SelectObject(hdc, font.into());
        let mut tm = TEXTMETRICW::default();
        let ok = GetTextMetricsW(hdc, &mut tm).as_bool();
        let _ = SelectObject(hdc, old);
        let _ = ReleaseDC(Some(hwnd), hdc);
        if ok && tm.tmHeight > 0 {
            tm.tmHeight + 2
        } else {
            fallback_px
        }
    }
}

pub fn compute_centered_edit_box(omni_y_px: i32, omni_h_px: i32, text_h_px: i32) -> (i32, i32) {
    let max_h = (omni_h_px - 4).max(16);
    let ed_h = text_h_px.clamp(16, max_h);
    let ed_y = omni_y_px + ((omni_h_px - ed_h) / 2);
    (ed_y, ed_h)
}

#[allow(dead_code)]
fn _unused_helpers() {
    let _ = (IsIconic, WM_APP);
}

fn copy_text_to_clipboard(hwnd: HWND, text: &str) {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide.len() * std::mem::size_of::<u16>();
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        // Audit item 10: keep copied vault passwords out of clipboard
        // monitors/history. This helper's only caller copies vault
        // passwords, so the exclusion applies to everything written here.
        let excl_fmt = RegisterClipboardFormatW(
            w!("ExcludeClipboardContentsFromMonitorProcessing"),
        );
        if excl_fmt != 0 {
            let _ = SetClipboardData(excl_fmt, None);
        }
        let no_hist_fmt = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        if no_hist_fmt != 0 {
            if let Ok(hmem2) = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of::<u32>()) {
                let ptr2 = GlobalLock(hmem2) as *mut u32;
                if ptr2.is_null() {
                    let _ = GlobalFree(Some(hmem2));
                } else {
                    *ptr2 = 0;
                    let _ = GlobalUnlock(hmem2);
                    if SetClipboardData(no_hist_fmt, Some(HANDLE(hmem2.0))).is_err() {
                        let _ = GlobalFree(Some(hmem2));
                    }
                }
            }
        }
        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) else {
            let _ = CloseClipboard();
            return;
        };
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            let _ = GlobalFree(Some(hmem));
            let _ = CloseClipboard();
            return;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(hmem);
        if SetClipboardData(13, Some(HANDLE(hmem.0))).is_err() {
            let _ = GlobalFree(Some(hmem));
        }
        let _ = CloseClipboard();
    }
}

fn read_clipboard_text(hwnd: HWND) -> Option<String> {
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return None;
        }
        let handle = GetClipboardData(13).ok();
        let text = handle.and_then(|h| {
            let ptr = GlobalLock(HGLOBAL(h.0)) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0_usize;
            while len < 8192 && *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let s = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(HGLOBAL(h.0));
            Some(s)
        });
        let _ = CloseClipboard();
        text
    }
}

/// Empties the clipboard only when it still holds exactly `expected`
/// (audit item 10 auto-clear); newer clipboard content is left untouched.
fn clear_clipboard_if_matches(hwnd: HWND, expected: &str) {
    if read_clipboard_text(hwnd).as_deref() != Some(expected) {
        return;
    }
    unsafe {
        if OpenClipboard(Some(hwnd)).is_ok() {
            let _ = EmptyClipboard();
            let _ = CloseClipboard();
        }
    }
}

fn local_media_tab_kind(url: &str) -> Option<LocalMediaKind> {
    classify_local_media_url(url).filter(|k| k.is_rich_media())
}

fn media_tab_icon(kind: LocalMediaKind) -> IconKind {
    match kind {
        LocalMediaKind::Pdf => IconKind::FilePdf,
        LocalMediaKind::Image => IconKind::Image,
        LocalMediaKind::Video => IconKind::Video,
        LocalMediaKind::Audio => IconKind::Audio,
        LocalMediaKind::Html => IconKind::Globe,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use roletab_core::state::UiDensity;

    #[test]
    fn computes_chrome_tab_widths_within_bounds() {
        assert_eq!(compute_tab_width(1000.0, 0), 190.0);
        assert_eq!(compute_tab_width(1000.0, 2), 214.0);
        assert_eq!(compute_tab_width(1000.0, 20), 112.0);
        assert!((compute_tab_width(1000.0, 6) - 166.666).abs() < 1.0);
    }

    #[test]
    fn ai_generator_urls_and_image_prompt_encoding() {
        assert!(is_ai_text_url("https://abc.perchance.org/browserin-text-generator"));
        assert!(is_ai_image_url("https://null.perchance.org/browserin-img-generator?prompt=x"));
        assert!(!is_ai_url("https://example.com/browserin"));
        assert_eq!(percent_encode_component("a b&c/d"), "a%20b%26c%2Fd");
        assert_eq!(percent_encode_component("café"), "caf%C3%A9");
        assert_eq!(
            build_ai_image_url("kucing oren"),
            "https://null.perchance.org/browserin-img-generator?prompt=kucing%20oren&count=1&auto=1"
        );
        // Base64 / data-URL decoding for AI image results.
        assert_eq!(decode_base64("aGVsbG8="), Some(b"hello".to_vec()));
        assert_eq!(decode_base64("aGVsbG8"), Some(b"hello".to_vec()));
        let (bytes, ext) = decode_image_data_url("data:image/jpeg;base64,aGVsbG8=").unwrap();
        assert_eq!(bytes, b"hello");
        assert_eq!(ext, "jpg");
        assert!(decode_image_data_url("bukan-url").is_none());
        // Send-on-ready scripts embed prompts as JSON strings, and
        // the shell poll scripts must use the real generator APIs
        // (`imgGen.getImages()` — there is no `imgGen.get()`).
        let js = ai_text_send_now_js("halo \"dunia\"");
        assert!(js.contains("browserinText.sendPrompt"));
        assert!(js.contains("halo \\\"dunia\\\""));
        let gjs = ai_image_generate_js("kucing oren");
        assert!(gjs.contains("imgGen.generate"));
        assert!(gjs.contains("kucing oren"));
        assert!(AI_TEXT_POLL_JS.contains("browserinText"));
        assert!(AI_IMAGE_POLL_JS.contains("getImages"));
        assert!(!AI_IMAGE_POLL_JS.contains("imgGen.get()"));
        assert!(AI_IMAGE_POLLER_JS.contains("getImages"));
        assert!(!AI_IMAGE_POLLER_JS.contains("imgGen.get()"));
        // Hidden controllers must defeat the shell's top-level
        // redirect to the perchance.org parent page.
        assert!(AI_TEXT_HIDDEN_URL.contains("allow_direct_iframe_view"));
        assert!(AI_IMAGE_HIDDEN_URL.contains("allow_direct_iframe_view"));
        assert!(AI_WEBDRIVER_SPOOF_JS.contains("webdriver"));
        assert!(AI_WEBDRIVER_SPOOF_JS.contains("window.top!==window"));
    }

    #[test]
    fn computes_ai_image_visible_rect_within_viewport() {
        let vp = RECT { left: 100, top: 200, right: 1100, bottom: 900 };
        let r = ai_image_visible_rect_px(vp, 96);
        assert_eq!((r.left, r.right - r.left), (100, 480));
        assert_eq!(r.bottom, 900);
        assert_eq!(r.bottom - r.top, 360);
        let small = RECT { left: 0, top: 0, right: 300, bottom: 200 };
        let r2 = ai_image_visible_rect_px(small, 96);
        assert_eq!((r2.right - r2.left, r2.bottom - r2.top), (300, 200));
        assert_eq!((r2.left, r2.top), (0, 0));
    }

    #[test]
    fn computes_shell_density_heights_cleanly() {
        assert_eq!(shell_metrics(UiDensity::Comfortable), (38.0, 40.0));
        assert_eq!(shell_metrics(UiDensity::Compact), (34.0, 36.0));
    }

    #[test]
    fn computes_responsive_nav_layout_without_overlap_or_overflow() {
        for (mode, expected_cnt) in [(AppMode::Casual, 6usize), (AppMode::Developer, 7usize)] {
            for (w, has_upd) in [(460.0, true), (540.0, false), (800.0, true), (1920.0, true)] {
                let nav = compute_nav_layout(w, 38.0, 40.0, 72.0, has_upd, mode);
                assert_eq!(nav.tool_count, expected_cnt);
                let omni_right = nav.omnibox_rect.x + nav.omnibox_rect.w;
                let first_tool = nav.tool_rects[0].x;
                let last_tool = nav.tool_rects[nav.tool_count - 1];
                assert!(omni_right <= first_tool + 0.1, "omnibox overlapped right tools at w={w}, mode={mode:?}");
                assert!(last_tool.x + last_tool.w <= w + 0.1, "right tools overflowed window at w={w}, mode={mode:?}");
                assert!(nav.nav_xs[3] + 28.0 <= nav.role_rect.x, "nav buttons overlapped role pill at w={w}, mode={mode:?}");
            }
        }
    }

    #[test]
    fn computes_split_bar_controls_within_bounds() {
        let cfg = ResponsiveSplitConfig {
            enabled: true,
            ..Default::default()
        };
        for vw in [520.0, 760.0, 1280.0, 1920.0] {
            let sl = compute_split_layout(0.0, 78.0, vw, 800.0, &cfg);
            let rects = compute_split_bar_rects(sl.bar);
            assert!(rects.desktop_btn.x + rects.desktop_btn.w <= rects.mobile_btn.x);
            for slot in [
                rects.sync_scroll_btn,
                rects.sync_input_btn,
                rects.sync_click_btn,
                rects.mobile_ua_btn,
            ] {
                if slot.w > 0.0 {
                    assert!(slot.x >= rects.desktop_btn.x + rects.desktop_btn.w);
                    assert!(slot.x + slot.w <= rects.mobile_btn.x);
                }
            }
            if vw >= 760.0 {
                assert!(rects.sync_input_btn.w > 0.0);
                assert!(rects.sync_click_btn.w > 0.0);
                assert!(rects.mobile_ua_btn.w > 0.0);
            }
            assert!(rects.mobile_btn.x + rects.mobile_btn.w <= rects.close_btn.x);
            assert!(rects.close_btn.x + rects.close_btn.w <= sl.bar.x + sl.bar.w);
            assert!(sl.monitor.bezel.x + sl.monitor.bezel.w <= sl.divider.x + 0.1);
            assert!(sl.divider.x + sl.divider.w <= sl.phone.chassis.x + 0.1);
            assert!(sl.desktop.w > 120.0 && sl.mobile.w >= 240.0);
        }
    }

    #[test]
    fn detects_blank_tab_urls_accurately() {
        assert!(is_blank_url(""));
        assert!(is_blank_url("   "));
        assert!(is_blank_url("about:blank"));
        assert!(is_blank_url("ABOUT:BLANK"));
        assert!(!is_blank_url("https://google.com"));
    }

    #[test]
    fn centers_url_edit_with_descender_headroom_across_dpis() {
        // 100% DPI (96): 28px omnibox, 20px font line height -> centered 20px box
        assert_eq!(compute_centered_edit_box(40, 28, 20), (44, 20));
        // 150% DPI (144): 42px omnibox, 31px font line height -> full 31px fits inside 42px box
        assert_eq!(compute_centered_edit_box(60, 42, 31), (65, 31));
        // 200% DPI (192): 56px omnibox, 40px font line height -> full 40px fits cleanly
        assert_eq!(compute_centered_edit_box(80, 56, 40), (88, 40));
    }

    #[test]
    fn computes_omnibox_adblock_chip_width_within_narrow_and_wide_bounds() {
        assert_eq!(compute_omnibox_adblock_chip_w(160.0, true, true), 0.0);
        assert_eq!(compute_omnibox_adblock_chip_w(260.0, false, true), 0.0);
        assert_eq!(compute_omnibox_adblock_chip_w(260.0, true, false), 28.0);
        assert_eq!(compute_omnibox_adblock_chip_w(260.0, true, true), 48.0);
    }

    #[test]
    fn computes_fullscreen_viewport_and_split_visibility() {
        let norm = compute_viewport_rect_dip(1280.0, 800.0, 78.0, false);
        assert_eq!((norm.x, norm.y, norm.w, norm.h), (0.0, 78.0, 1280.0, 722.0));
        let fs = compute_viewport_rect_dip(1920.0, 1080.0, 78.0, true);
        assert_eq!((fs.x, fs.y, fs.w, fs.h), (0.0, 0.0, 1920.0, 1080.0));

        assert_eq!(
            resolve_split_fullscreen_visibility("tab-1", "tab-1::mobile", true, None),
            (true, true, true)
        );
        assert_eq!(
            resolve_split_fullscreen_visibility("tab-1", "tab-1::mobile", true, Some("tab-1")),
            (true, false, false)
        );
        assert_eq!(
            resolve_split_fullscreen_visibility("tab-1", "tab-1::mobile", true, Some("tab-1::mobile")),
            (false, true, false)
        );
    }

    #[test]
    fn computes_mobile_sim_stage_and_panel_without_overlap() {
        let mut cfg = MobileSimConfig {
            enabled: true,
            preset: DevicePresetId::Iphone15Pro,
            virtual_keyboard: true,
            ..MobileSimConfig::default()
        };
        cfg.geo.apply_preset(GeoPresetId::Medan);
        let stage = compute_stage_layout(StageRect::new(0.0, 78.0, 1280.0, 720.0), &cfg);
        assert!(!stage.chassis.overlaps(stage.control_panel));
        assert!(!stage.webview.overlaps(stage.control_panel));
        assert!(stage.keyboard.is_some());
        let dist = roletab_core::mobile_sim::haversine_distance_m(
            roletab_core::mobile_sim::MEDAN_BASE_LAT,
            roletab_core::mobile_sim::MEDAN_BASE_LON,
            cfg.geo.latitude,
            cfg.geo.longitude,
        );
        assert!(dist <= roletab_core::mobile_sim::MEDAN_RANDOM_RADIUS_M + 0.01);

        // Hiding DeveloperToolbox shifts Mobile Sim stage container & expands webview scale consistently
        let vp = LogicalRect::new(0.0, 78.0, 1280.0, 720.0);
        let open_c = compute_mobile_sim_stage_container(vp, Some(DrawerTab::DeveloperToolbox));
        let closed_c = compute_mobile_sim_stage_container(vp, None);
        let s_open = compute_stage_layout(open_c, &cfg);
        let s_closed = compute_stage_layout(closed_c, &cfg);
        assert!(s_closed.webview.x > s_open.webview.x);
        assert!(s_closed.effective_scale >= s_open.effective_scale);

        let bm_c = compute_mobile_sim_stage_container(vp, Some(DrawerTab::Bookmarks));
        assert_eq!(bm_c.x, DRAWER_WIDTH_DIP);
    }

    #[test]
    fn computes_tab_strip_layout_with_top_left_bookmark_button_without_overlap() {
        for w in [460.0_f32, 800.0, 1280.0, 1920.0] {
            for cnt in [1usize, 3, 12] {
                let s = compute_tab_strip_layout(w, 38.0, cnt, 0.0);
                assert_eq!(s.bookmark_btn.x, 6.0);
                assert!(s.bookmark_btn.x + s.bookmark_btn.w < s.tabs_start_x);
                assert!(s.add_x + 26.0 <= w - 166.0 + 4.1);
                assert!(s.avail_tabs_w >= 60.0);
            }
        }
    }

    #[test]
    fn resolves_media_tab_icons_and_ignores_plain_web_or_html_urls() {
        assert_eq!(local_media_tab_kind("https://example.com/file.pdf"), None);
        assert_eq!(local_media_tab_kind("file:///C:/Docs/index.html"), None);
        assert_eq!(
            local_media_tab_kind("file:///C:/Docs/report.pdf"),
            Some(LocalMediaKind::Pdf)
        );
        assert_eq!(
            media_tab_icon(local_media_tab_kind("file:///C:/Docs/report.pdf").unwrap()),
            IconKind::FilePdf
        );
        assert_eq!(
            media_tab_icon(local_media_tab_kind("file:///C:/Pics/shot.webp").unwrap()),
            IconKind::Image
        );
        assert_eq!(
            media_tab_icon(local_media_tab_kind("file:///C:/Vids/demo.mp4").unwrap()),
            IconKind::Video
        );
        assert_eq!(
            media_tab_icon(local_media_tab_kind("file:///C:/Music/track.mp3").unwrap()),
            IconKind::Audio
        );
    }
}
