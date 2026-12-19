//! Owned floating `WS_POPUP` Direct2D sidebar window so History, Profiles,
//! Downloads, Workspaces, and Monitor/Settings float above WebView2 without
//! changing the browser viewport dimensions.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::OnceLock;

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint,
    InvalidateRect, ScreenToClient, SetBkColor, SetTextColor, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE, FONT_OUTPUT_PRECISION,
    HBRUSH, HDC, HFONT, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetCursorPos, GetWindowLongPtrW,
    GetWindowTextW, RegisterClassExW, SendMessageW, SetWindowLongPtrW, SetWindowPos,
    SetWindowTextW, ShowWindow, EN_CHANGE, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE,
    GWLP_USERDATA, HTCLIENT, SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, WM_CHAR,
    WM_COMMAND, WM_CTLCOLOREDIT,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT,
    WM_PARENTNOTIFY, WM_SETCURSOR, WM_SETFONT, WM_SIZE, HWND_TOP, WNDCLASSEXW, WS_CHILD,
    WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
};

use crate::d2d::{
    arrow_cursor, decode_png_bitmap, dip_to_px, px_to_dip, set_pointer_cursor, D2dFactorySet,
    LogicalRect,
};
use crate::drawer::{
    clamp_drawer_scroll, has_pinned_subbar, paint_drawer, AiImageBitmapCache, DrawerAction,
    DrawerHit, DrawerSnapshot, DrawerTab, DrawerTooltip, AI_PROMPT_BOX_H,
};
use crate::theme::ThemePalette;
use crate::webview_host::{post_event, AppEvent};

const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
static REG_DRAWER: OnceLock<()> = OnceLock::new();

pub(crate) struct FloatingDrawer {
    inner: Rc<DrawerInner>,
}

struct DrawerInner {
    parent_hwnd: HWND,
    hwnd: HWND,
    edit_hwnd: HWND,
    /// Dedicated multi-line EDIT for the AI prompt box. The search
    /// EDIT above stays single-line; switching an EDIT between
    /// single-/multi-line via GWL_STYLE after creation does not
    /// reliably change its internal behavior, so each gets its own
    /// control created with the right style from the start.
    prompt_hwnd: HWND,
    edit_font: HFONT,
    edit_brush: Cell<HBRUSH>,
    tx: Sender<AppEvent>,
    factories: Rc<D2dFactorySet>,
    rt: RefCell<Option<ID2D1HwndRenderTarget>>,
    palette: Cell<ThemePalette>,
    snapshot: RefCell<Option<DrawerSnapshot>>,
    scroll_y: Cell<f32>,
    max_scroll: Cell<f32>,
    bottom_scroll_y: Cell<f32>,
    bottom_max_scroll: Cell<f32>,
    split_y: Cell<Option<f32>>,
    hover_pt: Cell<Option<(f32, f32)>>,
    hits: RefCell<Vec<DrawerHit>>,
    ai_image_cache: RefCell<AiImageBitmapCache>,
    tooltips: RefCell<Vec<DrawerTooltip>>,
    tooltip_key: RefCell<Option<String>>,
    visible: Cell<bool>,
    suppress_edit: Cell<bool>,
}

mod edit;
mod paint;
mod window;
mod wndproc;
