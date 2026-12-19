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

pub struct FloatingDrawer {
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

impl FloatingDrawer {
    pub fn new(
        parent_hwnd: HWND,
        tx: Sender<AppEvent>,
        factories: Rc<D2dFactorySet>,
        palette: ThemePalette,
    ) -> Rc<Self> {
        let hinst: HINSTANCE = unsafe { GetModuleHandleW(None).unwrap_or_default().into() };
        REG_DRAWER.get_or_init(|| unsafe {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(drawer_wnd_proc),
                hInstance: hinst,
                hCursor: arrow_cursor(),
                lpszClassName: w!("BrowserinDrawerClass"),
                ..Default::default()
            };
            RegisterClassExW(&wc);
        });

        let dpi = unsafe { GetDpiForWindow(parent_hwnd) }.max(96);
        let edit_brush = unsafe { CreateSolidBrush(palette.omnibox_bg_ref) };
        let edit_font = unsafe {
            CreateFontW(
                -dip_to_px(13.0, dpi),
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
        };

        let inner = Rc::new(DrawerInner {
            parent_hwnd,
            hwnd: HWND::default(),
            edit_hwnd: HWND::default(),
            prompt_hwnd: HWND::default(),
            edit_font,
            edit_brush: Cell::new(edit_brush),
            tx,
            factories,
            rt: RefCell::new(None),
            palette: Cell::new(palette),
            snapshot: RefCell::new(None),
            scroll_y: Cell::new(0.0),
            max_scroll: Cell::new(0.0),
            bottom_scroll_y: Cell::new(0.0),
            bottom_max_scroll: Cell::new(0.0),
            split_y: Cell::new(None),
            hover_pt: Cell::new(None),
            hits: RefCell::new(Vec::new()),
            ai_image_cache: RefCell::new(HashMap::new()),
            tooltips: RefCell::new(Vec::new()),
            tooltip_key: RefCell::new(None),
            visible: Cell::new(false),
            suppress_edit: Cell::new(false),
        });

        let raw_ptr = Rc::into_raw(inner.clone()) as isize;
        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("BrowserinDrawerClass"),
                PCWSTR::null(),
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0,
                0,
                390,
                500,
                Some(parent_hwnd),
                None,
                Some(hinst),
                None,
            )
            .unwrap_or_default()
        };

        let edit_hwnd = unsafe {
            let ed = CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                w!(""),
                WS_CHILD | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                12,
                60,
                220,
                20,
                Some(hwnd),
                None,
                Some(hinst),
                None,
            )
            .unwrap_or_default();
            SendMessageW(ed, WM_SETFONT, Some(WPARAM(edit_font.0 as usize)), Some(LPARAM(1)));
            let _ = SetWindowSubclass(ed, Some(drawer_edit_subclass_proc), 1, hwnd.0 as usize);
            ed
        };

        let prompt_hwnd = unsafe {
            let ed = CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                w!(""),
                WS_CHILD
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                        ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32,
                    ),
                12,
                96,
                220,
                70,
                Some(hwnd),
                None,
                Some(hinst),
                None,
            )
            .unwrap_or_default();
            SendMessageW(ed, WM_SETFONT, Some(WPARAM(edit_font.0 as usize)), Some(LPARAM(1)));
            let _ = SetWindowSubclass(ed, Some(drawer_edit_subclass_proc), 1, hwnd.0 as usize);
            ed
        };

        let inner_mut = unsafe { &mut *(Rc::as_ptr(&inner) as *mut DrawerInner) };
        inner_mut.hwnd = hwnd;
        inner_mut.edit_hwnd = edit_hwnd;
        inner_mut.prompt_hwnd = prompt_hwnd;
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_ptr);
        }

        Rc::new(Self { inner })
    }

    pub fn set_palette(&self, palette: ThemePalette) {
        self.inner.palette.set(palette);
        unsafe {
            let _ = DeleteObject(self.inner.edit_brush.get().into());
            self.inner.edit_brush.set(CreateSolidBrush(palette.omnibox_bg_ref));
            let _ = InvalidateRect(Some(self.inner.edit_hwnd), None, true);
            let _ = InvalidateRect(Some(self.inner.prompt_hwnd), None, true);
        }
        if self.inner.visible.get() {
            unsafe {
                let _ = InvalidateRect(Some(self.inner.hwnd), None, false);
            }
        }
    }

    pub fn clear_edit(&self) {
        self.inner.suppress_edit.set(true);
        unsafe {
            let _ = SetWindowTextW(self.inner.edit_hwnd, w!(""));
            let _ = SetWindowTextW(self.inner.prompt_hwnd, w!(""));
        }
        self.inner.suppress_edit.set(false);
    }

    pub fn read_edit_text(&self) -> String {
        let is_ai = self
            .inner
            .snapshot
            .borrow()
            .as_ref()
            .is_some_and(|s| s.active == DrawerTab::AiAssistant);
        let hwnd = if is_ai {
            self.inner.prompt_hwnd
        } else {
            self.inner.edit_hwnd
        };
        get_edit_text(hwnd)
    }

    pub fn hide(&self) {
        if self.inner.visible.get() {
            self.inner.visible.set(false);
            self.inner.hover_pt.set(None);
            if self.inner.tooltip_key.borrow_mut().take().is_some() {
                post_event(
                    self.inner.parent_hwnd,
                    &self.inner.tx,
                    AppEvent::DrawerTooltipChanged { tooltip: None },
                );
            }
            unsafe {
                let _ = ShowWindow(self.inner.hwnd, SW_HIDE);
            }
        }
    }

    pub fn show_or_update(
        &self,
        local_x: i32,
        local_y: i32,
        w_px: i32,
        h_px: i32,
        reset_scroll: bool,
        snapshot: DrawerSnapshot,
    ) {
        let prev_tab = self.inner.snapshot.borrow().as_ref().map(|s| s.active);
        let prev_sub = self
            .inner
            .snapshot
            .borrow()
            .as_ref()
            .map(|s| s.monitor_subtab);
        let tab_changed = prev_tab != Some(snapshot.active);
        let sub_changed =
            snapshot.active == DrawerTab::Monitor && prev_sub != Some(snapshot.monitor_subtab);
        if reset_scroll || tab_changed || sub_changed {
            self.inner.scroll_y.set(0.0);
            self.inner.bottom_scroll_y.set(0.0);
        }
        if tab_changed {
            self.clear_edit();
            let cue = match snapshot.active {
                DrawerTab::Bookmarks => "Cari bookmark...",
                DrawerTab::History => "Cari riwayat...",
                DrawerTab::Profiles => "Cari profil...",
                DrawerTab::Downloads => "Cari file unduhan...",
                DrawerTab::Workspaces => "Nama workspace...",
                DrawerTab::DeveloperToolbox => "Cari developer tool...",
                DrawerTab::AiAssistant => "Tulis prompt AI di sini... (Ctrl+Enter untuk Kirim)",
                _ => "",
            };
            let cue_w = HSTRING::from(cue);
            let cue_target = if snapshot.active == DrawerTab::AiAssistant {
                self.inner.prompt_hwnd
            } else {
                self.inner.edit_hwnd
            };
            unsafe {
                let _ = SendMessageW(
                    cue_target,
                    0x1501,
                    Some(WPARAM(1)),
                    Some(LPARAM(cue_w.as_ptr() as isize)),
                );
            }
        }
        *self.inner.snapshot.borrow_mut() = Some(snapshot);
        self.inner.visible.set(true);
        self.reposition(local_x, local_y, w_px, h_px);
    }

    pub fn reposition(&self, local_x: i32, local_y: i32, w_px: i32, h_px: i32) {
        if !self.inner.visible.get() {
            return;
        }
        unsafe {
            let _ = SetWindowPos(
                self.inner.hwnd,
                Some(HWND_TOP),
                local_x,
                local_y,
                w_px.max(200),
                h_px.max(120),
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        self.inner.layout_edit();
        unsafe {
            let _ = InvalidateRect(Some(self.inner.hwnd), None, false);
        }
    }
}

fn get_edit_text(ed: HWND) -> String {
    let mut buf = [0_u16; 8192];
    let len = unsafe { GetWindowTextW(ed, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..len])
}

impl DrawerInner {
    fn layout_edit(&self) {
        let tab = self.snapshot.borrow().as_ref().map(|s| s.active);
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let w_dip = px_to_dip((rc.right - rc.left).max(1), dpi);
        let card_w = (w_dip - 28.0).max(120.0);
        let sub_y = 44.0 + 15.0;
        unsafe {
            match tab {
                Some(DrawerTab::Bookmarks)
                | Some(DrawerTab::History)
                | Some(DrawerTab::Profiles)
                | Some(DrawerTab::Downloads)
                | Some(DrawerTab::DeveloperToolbox) => {
                    let _ = ShowWindow(self.prompt_hwnd, SW_HIDE);
                    let _ = SetWindowPos(
                        self.edit_hwnd,
                        None,
                        dip_to_px(40.0, dpi),
                        dip_to_px(sub_y, dpi),
                        dip_to_px((card_w - 64.0).max(60.0), dpi),
                        dip_to_px(20.0, dpi),
                        SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
                Some(DrawerTab::AiAssistant) => {
                    // Multi-line prompt box below the Chat/Image subtab
                    // strip (header 44 + strip 36 + box top padding 9 +
                    // inset 7), sized to the backdrop in drawer.rs.
                    let _ = ShowWindow(self.edit_hwnd, SW_HIDE);
                    let _ = SetWindowPos(
                        self.prompt_hwnd,
                        None,
                        dip_to_px(20.0, dpi),
                        dip_to_px(96.0, dpi),
                        dip_to_px((card_w - 12.0).max(60.0), dpi),
                        dip_to_px((AI_PROMPT_BOX_H - 14.0).max(20.0), dpi),
                        SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
                Some(DrawerTab::Workspaces) => {
                    let _ = ShowWindow(self.prompt_hwnd, SW_HIDE);
                    let _ = SetWindowPos(
                        self.edit_hwnd,
                        None,
                        dip_to_px(20.0, dpi),
                        dip_to_px(sub_y, dpi),
                        dip_to_px((card_w - 114.0).max(60.0), dpi),
                        dip_to_px(20.0, dpi),
                        SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
                _ => {
                    let _ = ShowWindow(self.edit_hwnd, SW_HIDE);
                    let _ = ShowWindow(self.prompt_hwnd, SW_HIDE);
                }
            }
        }
    }

    fn paint(&self) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let w_px = (rc.right - rc.left).max(1) as u32;
        let h_px = (rc.bottom - rc.top).max(1) as u32;
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let w_dip = px_to_dip(w_px as i32, dpi);
        let h_dip = px_to_dip(h_px as i32, dpi);

        if self.rt.borrow().is_none() {
            if let Ok(rt) = self.factories.create_hwnd_target(self.hwnd, w_px, h_px) {
                *self.rt.borrow_mut() = Some(rt);
            }
        }
        let Some(rt) = self.rt.borrow().clone() else {
            return;
        };
        let Ok(snap_guard) = self.snapshot.try_borrow() else {
            return;
        };
        let Some(snap) = snap_guard.as_ref() else {
            return;
        };

        // Clamp scroll before painting so items cannot remain off-screen after deletes/resizes
        let prev_max = self.max_scroll.get();
        let clamped_pre = self.scroll_y.get().clamp(0.0, prev_max.max(0.0));
        self.scroll_y.set(clamped_pre);
        let prev_bmax = self.bottom_max_scroll.get();
        let clamped_bpre = self.bottom_scroll_y.get().clamp(0.0, prev_bmax.max(0.0));
        self.bottom_scroll_y.set(clamped_bpre);

        // Decode AI result images before BeginDraw so the first
        // paint that shows a new image does no file I/O or WIC
        // work mid-draw; paint_drawer then only hits the cache.
        if snap.active == DrawerTab::AiAssistant {
            let mut cache = self.ai_image_cache.borrow_mut();
            for img in &snap.ai_images {
                if let Some(path) = &img.file_path {
                    if !cache.contains_key(path) {
                        let decoded = std::fs::read(path)
                            .ok()
                            .and_then(|bytes| decode_png_bitmap(&self.factories, &rt, &bytes));
                        cache.insert(path.clone(), decoded);
                    }
                }
            }
        }

        unsafe {
            rt.SetDpi(dpi as f32, dpi as f32);
            let _ = rt.Resize(&windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                width: w_px,
                height: h_px,
            });
            rt.BeginDraw();
        }

        let mut ai_cache = self.ai_image_cache.borrow_mut();
        let out = paint_drawer(
            &rt,
            &self.factories,
            self.palette.get(),
            LogicalRect::new(0.0, 0.0, w_dip, h_dip),
            self.hover_pt.get(),
            self.scroll_y.get(),
            self.bottom_scroll_y.get(),
            snap,
            &mut ai_cache,
        );
        self.max_scroll.set(out.max_scroll);
        self.bottom_max_scroll.set(out.bottom_max_scroll);
        self.split_y.set(out.split_y);
        *self.hits.borrow_mut() = out.hits;
        *self.tooltips.borrow_mut() = out.tooltips;

        unsafe {
            if rt.EndDraw(None, None).is_err() {
                *self.rt.borrow_mut() = None;
            }
        }

        // If content height just shrank (e.g. deleted last history rows), clamp & schedule 1 repaint
        let clamped_post = self.scroll_y.get().clamp(0.0, out.max_scroll);
        let clamped_bpost = self.bottom_scroll_y.get().clamp(0.0, out.bottom_max_scroll);
        if (clamped_post - self.scroll_y.get()).abs() > 0.5
            || (clamped_bpost - self.bottom_scroll_y.get()).abs() > 0.5
        {
            self.scroll_y.set(clamped_post);
            self.bottom_scroll_y.set(clamped_bpost);
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
        self.sync_hover_tooltip();
    }

    fn sync_hover_tooltip(&self) {
        let target = self
            .hover_pt
            .get()
            .and_then(|(hx, hy)| self.tooltips.borrow().iter().find(|tz| tz.rect.contains(hx, hy)).cloned());
        if let Some(tz) = target {
            if self.tooltip_key.borrow().as_deref() == Some(tz.key) {
                return;
            }
            let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
            let mut pt = POINT {
                x: dip_to_px(tz.rect.x + tz.rect.w * 0.5, dpi),
                y: dip_to_px(tz.rect.y + tz.rect.h + 4.0, dpi),
            };
            unsafe {
                let _ = ClientToScreen(self.hwnd, &mut pt);
            }
            *self.tooltip_key.borrow_mut() = Some(tz.key.to_string());
            post_event(
                self.parent_hwnd,
                &self.tx,
                AppEvent::DrawerTooltipChanged {
                    tooltip: Some((tz.key.to_string(), tz.text, pt.x, pt.y)),
                },
            );
        } else if self.tooltip_key.borrow_mut().take().is_some() {
            post_event(
                self.parent_hwnd,
                &self.tx,
                AppEvent::DrawerTooltipChanged { tooltip: None },
            );
        }
    }
}

unsafe extern "system" fn drawer_edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _subclass_id: usize,
    ref_data: usize,
) -> LRESULT {
    let drawer_hwnd = HWND(ref_data as *mut _);
    let ptr = GetWindowLongPtrW(drawer_hwnd, GWLP_USERDATA) as *const DrawerInner;
    // The dedicated multi-line EDIT is the AI prompt box; that
    // alone (by window handle, no snapshot borrow) decides the
    // Enter behavior in the subclass below.
    let is_ai = !ptr.is_null() && unsafe { hwnd == (*ptr).prompt_hwnd };
    if msg == WM_CHAR && matches!(wparam.0, 0x09 | 0x1B) {
        return LRESULT(0);
    }
    // Enter inserts a newline in the multi-line AI prompt box
    // (Ctrl+Enter sends, handled on WM_KEYDOWN below); on the
    // single-line search tabs it stays swallowed.
    if msg == WM_CHAR && wparam.0 == 0x0D && !is_ai {
        return LRESULT(0);
    }
    if !ptr.is_null() && msg == WM_KEYDOWN {
        let inner = &*ptr;
        if wparam.0 == 0x0D {
            if is_ai {
                let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
                if ctrl {
                    post_event(
                        inner.parent_hwnd,
                        &inner.tx,
                        AppEvent::DrawerAction {
                            action: DrawerAction::AiSendCurrent,
                            anchor_x: 0,
                            anchor_y: 0,
                        },
                    );
                    return LRESULT(0);
                }
                // Plain Enter: new line in the prompt box.
                return DefSubclassProc(hwnd, msg, wparam, lparam);
            }
            if inner
                .snapshot
                .borrow()
                .as_ref()
                .is_some_and(|s| s.active == DrawerTab::Workspaces)
            {
                post_event(
                    inner.parent_hwnd,
                    &inner.tx,
                    AppEvent::DrawerAction {
                        action: DrawerAction::WorkspaceCreate,
                        anchor_x: 0,
                        anchor_y: 0,
                    },
                );
            }
            return LRESULT(0);
        }
        if wparam.0 == 0x1B {
            if !get_edit_text(hwnd).is_empty() {
                let _ = SetWindowTextW(hwnd, w!(""));
            } else {
                post_event(
                    inner.parent_hwnd,
                    &inner.tx,
                    AppEvent::DrawerAction {
                        action: DrawerAction::Close,
                        anchor_x: 0,
                        anchor_y: 0,
                    },
                );
            }
            return LRESULT(0);
        }
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn drawer_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const DrawerInner;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let inner = &*ptr;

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
            let clickable = inner.hits.borrow().iter().any(|h| h.rect.contains(px, py));
            set_pointer_cursor(clickable);
            LRESULT(1)
        }
        WM_PARENTNOTIFY => {
            if (wparam.0 & 0xFFFF) as u32 == WM_LBUTTONDOWN {
                post_event(inner.parent_hwnd, &inner.tx, AppEvent::PopupDismissed);
            }
            LRESULT(0)
        }
        WM_SIZE => {
            inner.layout_edit();
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut _);
            let pal = inner.palette.get();
            SetBkColor(hdc, pal.omnibox_bg_ref);
            SetTextColor(hdc, pal.text_main_ref);
            LRESULT(inner.edit_brush.get().0 as isize)
        }
        WM_COMMAND => {
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let ctrl = HWND(lparam.0 as *mut _);
            if code == EN_CHANGE && ctrl == inner.edit_hwnd && !inner.suppress_edit.get() {
                if let Some(tab) = inner.snapshot.borrow().as_ref().map(|s| s.active) {
                    let q = get_edit_text(inner.edit_hwnd);
                    match tab {
                        DrawerTab::Bookmarks => {
                            inner.scroll_y.set(0.0);
                            post_event(inner.parent_hwnd, &inner.tx, AppEvent::DrawerBookmarkQuery(q));
                        }
                        DrawerTab::History => {
                            inner.scroll_y.set(0.0);
                            post_event(inner.parent_hwnd, &inner.tx, AppEvent::DrawerHistoryQuery(q));
                        }
                        DrawerTab::Profiles => {
                            inner.scroll_y.set(0.0);
                            post_event(inner.parent_hwnd, &inner.tx, AppEvent::DrawerProfileQuery(q));
                        }
                        DrawerTab::Downloads => {
                            inner.scroll_y.set(0.0);
                            post_event(inner.parent_hwnd, &inner.tx, AppEvent::DrawerDownloadQuery(q));
                        }
                        DrawerTab::DeveloperToolbox => {
                            inner.scroll_y.set(0.0);
                            post_event(inner.parent_hwnd, &inner.tx, AppEvent::DrawerDevToolsQuery(q));
                        }
                        _ => {}
                    }
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            inner.paint();
            let _ = EndPaint(hwnd, &ps);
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
            inner.hover_pt.set(Some((px, py)));
            inner.sync_hover_tooltip();
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            inner.hover_pt.set(None);
            inner.sync_hover_tooltip();
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let _ = ScreenToClient(hwnd, &mut pt);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let py_dip = px_to_dip(pt.y, dpi);
            let in_bottom = inner.split_y.get().is_some_and(|sy| py_dip >= sy);
            let (cell_cur, max_s) = if in_bottom {
                (&inner.bottom_scroll_y, inner.bottom_max_scroll.get())
            } else {
                (&inner.scroll_y, inner.max_scroll.get())
            };
            let cur = cell_cur.get();
            let next = clamp_drawer_scroll(cur - delta * 0.35, max_s + 1.0, 1.0);
            if (next - cur).abs() > 0.1 {
                cell_cur.set(next);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let dpi = GetDpiForWindow(hwnd).max(96);
            let px = px_to_dip((lparam.0 & 0xFFFF) as i16 as i32, dpi);
            let py = px_to_dip(((lparam.0 >> 16) & 0xFFFF) as i16 as i32, dpi);
            let hit = inner
                .hits
                .borrow()
                .iter()
                .rev()
                .find(|h| h.rect.contains(px, py))
                .cloned();
            if let Some(h) = hit {
                *inner.tooltip_key.borrow_mut() = None;
                let mut pt = POINT {
                    x: dip_to_px(h.rect.x, dpi),
                    y: dip_to_px(h.rect.y + h.rect.h + 2.0, dpi),
                };
                match &h.action {
                    DrawerAction::ProfileMenu(_) | DrawerAction::DownloadItemMenu { .. } => {
                        pt.x = dip_to_px((h.rect.x + h.rect.w - 190.0).max(8.0), dpi);
                    }
                    DrawerAction::OpenDropdown(_) => {
                        pt.x = dip_to_px(h.rect.x + h.rect.w, dpi);
                    }
                    _ => {}
                }
                let _ = ClientToScreen(hwnd, &mut pt);
                post_event(
                    inner.parent_hwnd,
                    &inner.tx,
                    AppEvent::DrawerAction {
                        action: h.action,
                        anchor_x: pt.x,
                        anchor_y: pt.y,
                    },
                );
            } else {
                post_event(inner.parent_hwnd, &inner.tx, AppEvent::PopupDismissed);
            }
            let _ = HSTRING::new();
            let _ = has_pinned_subbar;
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == 0x1B {
                post_event(
                    inner.parent_hwnd,
                    &inner.tx,
                    AppEvent::DrawerAction {
                        action: DrawerAction::Close,
                        anchor_x: 0,
                        anchor_y: 0,
                    },
                );
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_NCDESTROY => {
            let _ = DeleteObject(inner.edit_brush.get().into());
            let _ = DeleteObject(inner.edit_font.into());
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Rc::from_raw(ptr));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
