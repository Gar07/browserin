//! Non-activating (`WS_EX_NOACTIVATE`) Direct2D popup window for omnibox suggestions
//! and crisp themed dropdown menus that float above WebView2 without stealing focus.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::OnceLock;

use roletab_core::omnibox::Suggestion;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, ScreenToClient, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetCursorPos, GetWindowLongPtrW,
    RegisterClassExW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_USERDATA, HWND_TOPMOST,
    HTCLIENT, MA_NOACTIVATE, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, WM_LBUTTONDOWN,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WM_SETCURSOR, WM_SIZE, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const WM_MOUSELEAVE_MSG: u32 = 0x02A3;

use crate::icons::{draw_icon, IconKind};
use crate::d2d::{
    arrow_cursor, dip_to_px, draw_rounded, draw_text, fill_rect, fill_rounded, px_to_dip,
    set_pointer_cursor, D2dFactorySet, LogicalRect, TextAlign,
};
use crate::theme::{parse_hex_color, palette_for, ThemePalette};
use crate::webview_host::{post_event, AppEvent};

const ROW_H: f32 = 36.0;
const PAD: f32 = 4.0;

#[derive(Clone)]
pub(crate) struct MenuRow {
    pub id: String,
    pub label: String,
    pub badge_color: Option<String>,
    pub is_separator: bool,
}

#[derive(Clone)]
pub(crate) enum PopupContent {
    Suggestions {
        items: Vec<Suggestion>,
        selected: i32,
    },
    Menu {
        rows: Vec<MenuRow>,
    },
    SavePassword {
        profile_name: String,
        profile_color: String,
        origin: String,
        username: String,
    },
    Tooltip {
        text: String,
    },
    WarningTooltip {
        title: String,
        body: String,
    },
    AdblockQuick {
        host: String,
        enabled: bool,
        whitelisted: bool,
        is_local_bypass: bool,
        tab_blocked: u64,
        session_blocked: u64,
        blocked_popups: Vec<String>,
    },
}

const SAVE_PW_W: f32 = 344.0;
const SAVE_PW_H: f32 = 128.0;
const ADBLOCK_POPUP_W: f32 = 328.0;
const ADBLOCK_POPUP_H: f32 = 148.0;

fn adblock_open_popup_btn_rect(row_idx: usize) -> LogicalRect {
    let y = 168.0 + (row_idx as f32) * 26.0;
    LogicalRect::new(260.0, y, 56.0, 22.0)
}

fn adblock_btn_rect(idx: usize, can_toggle_site: bool) -> LogicalRect {
    match idx {
        0 => {
            if can_toggle_site {
                LogicalRect::new(12.0, 80.0, 148.0, 26.0)
            } else {
                LogicalRect::new(0.0, 0.0, 0.0, 0.0)
            }
        }
        1 => {
            if can_toggle_site {
                LogicalRect::new(168.0, 80.0, 148.0, 26.0)
            } else {
                LogicalRect::new(12.0, 80.0, 304.0, 26.0)
            }
        }
        _ => LogicalRect::new(12.0, 112.0, 304.0, 26.0),
    }
}

fn save_pw_btn_rect(idx: usize) -> LogicalRect {
    match idx {
        0 => LogicalRect::new(14.0, 88.0, 114.0, 28.0),  // Jangan Pernah
        1 => LogicalRect::new(152.0, 88.0, 78.0, 28.0),  // Nanti
        _ => LogicalRect::new(238.0, 88.0, 92.0, 28.0),  // Simpan
    }
}

struct PopupInner {
    parent_hwnd: HWND,
    hwnd: HWND,
    tx: Sender<AppEvent>,
    factories: Rc<D2dFactorySet>,
    rt: RefCell<Option<ID2D1HwndRenderTarget>>,
    palette: RefCell<ThemePalette>,
    content: RefCell<PopupContent>,
    hover_idx: RefCell<Option<usize>>,
    visible: RefCell<bool>,
}

pub(crate) struct FloatingPopup {
    inner: Rc<PopupInner>,
}

mod hit;
mod paint;
mod window;
mod wndproc;
