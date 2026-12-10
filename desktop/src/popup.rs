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
pub struct MenuRow {
    pub id: String,
    pub label: String,
    pub badge_color: Option<String>,
    pub is_separator: bool,
}

#[derive(Clone)]
pub enum PopupContent {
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

pub struct FloatingPopup {
    inner: Rc<PopupInner>,
}

static REG_POPUP: OnceLock<()> = OnceLock::new();

impl FloatingPopup {
    pub fn new(
        parent_hwnd: HWND,
        tx: Sender<AppEvent>,
        factories: Rc<D2dFactorySet>,
        palette: ThemePalette,
    ) -> Rc<Self> {
        let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        REG_POPUP.get_or_init(|| unsafe {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(popup_wnd_proc),
                hInstance: hinst.into(),
                hCursor: arrow_cursor(),
                lpszClassName: w!("BrowserinPopupClass"),
                ..Default::default()
            };
            RegisterClassExW(&wc);
        });

        let inner = Rc::new(PopupInner {
            parent_hwnd,
            hwnd: HWND::default(),
            tx,
            factories,
            rt: RefCell::new(None),
            palette: RefCell::new(palette),
            content: RefCell::new(PopupContent::Menu { rows: vec![] }),
            hover_idx: RefCell::new(None),
            visible: RefCell::new(false),
        });

        let raw_ptr = Rc::into_raw(inner.clone()) as isize;
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("BrowserinPopupClass"),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                200,
                100,
                Some(parent_hwnd),
                None,
                Some(hinst.into()),
                None,
            )
            .unwrap_or_default()
        };

        let inner_mut = unsafe { &mut *(Rc::as_ptr(&inner) as *mut PopupInner) };
        inner_mut.hwnd = hwnd;
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_ptr);
        }

        Rc::new(Self { inner })
    }

    pub fn set_palette(&self, palette: ThemePalette) {
        *self.inner.palette.borrow_mut() = palette;
        if *self.inner.visible.borrow() {
            unsafe {
                let _ = InvalidateRect(Some(self.inner.hwnd), None, false);
            }
        }
    }

    pub fn is_visible(&self) -> bool {
        *self.inner.visible.borrow()
    }

    pub fn hide(&self) {
        if *self.inner.visible.borrow() {
            *self.inner.visible.borrow_mut() = false;
            *self.inner.hover_idx.borrow_mut() = None;
            unsafe {
                let _ = ShowWindow(self.inner.hwnd, SW_HIDE);
            }
        }
    }

    pub fn show_suggestions(
        &self,
        screen_x: i32,
        screen_y: i32,
        width_dip: f32,
        items: Vec<Suggestion>,
        selected: i32,
    ) {
        if items.is_empty() {
            self.hide();
            return;
        }
        let h_dip = items.len() as f32 * ROW_H + PAD * 2.0;
        *self.inner.content.borrow_mut() = PopupContent::Suggestions { items, selected };
        self.place_and_show(screen_x, screen_y, width_dip, h_dip);
    }

    pub fn show_menu(&self, screen_x: i32, screen_y: i32, width_dip: f32, rows: Vec<MenuRow>) {
        if rows.is_empty() {
            self.hide();
            return;
        }
        let h_dip: f32 = rows
            .iter()
            .map(|r| if r.is_separator { 9.0 } else { 32.0 })
            .sum::<f32>()
            + PAD * 2.0;
        *self.inner.content.borrow_mut() = PopupContent::Menu { rows };
        self.place_and_show(screen_x, screen_y, width_dip, h_dip);
    }

    pub fn handle_menu_key(&self, key: usize) -> bool {
        if !self.is_visible() {
            return false;
        }
        let content = self.inner.content.borrow();
        let PopupContent::Menu { rows } = &*content else { return false; };
        let choices: Vec<_> = rows.iter().enumerate().filter(|(_, row)| !row.is_separator).collect();
        if choices.is_empty() {
            return false;
        }
        let current = self.inner.hover_idx.borrow().and_then(|index| choices.iter().position(|(i, _)| *i == index));
        match key {
            0x0D | 0x20 => {
                let row = choices[current.unwrap_or(0)].1;
                post_event(self.inner.parent_hwnd, &self.inner.tx, AppEvent::MenuPicked { id: row.id.clone() });
            }
            0x26 | 0x28 => {
                let count = choices.len();
                let next = match (current, key) {
                    (Some(index), 0x26) => (index + count - 1) % count,
                    (Some(index), _) => (index + 1) % count,
                    (None, 0x26) => count - 1,
                    (None, _) => 0,
                };
                *self.inner.hover_idx.borrow_mut() = Some(choices[next].0);
                unsafe { let _ = InvalidateRect(Some(self.inner.hwnd), None, false); }
            }
            _ => return false,
        }
        true
    }

    pub fn show_save_password(
        &self,
        screen_x: i32,
        screen_y: i32,
        profile_name: String,
        profile_color: String,
        origin: String,
        username: String,
    ) {
        *self.inner.content.borrow_mut() = PopupContent::SavePassword {
            profile_name,
            profile_color,
            origin,
            username,
        };
        self.place_and_show(screen_x, screen_y, SAVE_PW_W, SAVE_PW_H);
    }

    pub fn show_tooltip(&self, screen_x: i32, screen_y: i32, width_dip: f32, text: String) {
        *self.inner.content.borrow_mut() = PopupContent::Tooltip { text };
        self.place_and_show(screen_x, screen_y, width_dip, 28.0);
    }

    pub fn show_warning_tooltip(
        &self,
        screen_x: i32,
        screen_y: i32,
        width_dip: f32,
        title: String,
        body: String,
    ) {
        let chars_per_line = ((width_dip - 48.0) / 6.3).max(20.0);
        let est_lines = (body.chars().count() as f32 / chars_per_line).ceil().clamp(1.0, 5.0);
        let h_dip = (36.0 + est_lines * 16.0).clamp(58.0, 130.0);
        *self.inner.content.borrow_mut() = PopupContent::WarningTooltip { title, body };
        self.place_and_show(screen_x, screen_y, width_dip, h_dip);
    }

    pub fn show_adblock_quick(
        &self,
        screen_x: i32,
        screen_y: i32,
        host: String,
        enabled: bool,
        whitelisted: bool,
        is_local_bypass: bool,
        tab_blocked: u64,
        session_blocked: u64,
        blocked_popups: Vec<String>,
    ) {
        let shown = blocked_popups.len().min(2);
        let h_dip = ADBLOCK_POPUP_H + if shown > 0 { 24.0 + (shown as f32) * 26.0 } else { 0.0 };
        *self.inner.content.borrow_mut() = PopupContent::AdblockQuick {
            host,
            enabled,
            whitelisted,
            is_local_bypass,
            tab_blocked,
            session_blocked,
            blocked_popups,
        };
        self.place_and_show(screen_x, screen_y, ADBLOCK_POPUP_W, h_dip);
    }

    fn place_and_show(&self, screen_x: i32, screen_y: i32, width_dip: f32, height_dip: f32) {
        let dpi = unsafe { GetDpiForWindow(self.inner.parent_hwnd) }.max(96);
        let w_px = dip_to_px(width_dip, dpi).max(40);
        let h_px = dip_to_px(height_dip, dpi).max(20);
        *self.inner.visible.borrow_mut() = true;
        unsafe {
            let _ = SetWindowPos(
                self.inner.hwnd,
                Some(HWND_TOPMOST),
                screen_x,
                screen_y,
                w_px,
                h_px,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = InvalidateRect(Some(self.inner.hwnd), None, false);
        }
    }
}

impl PopupInner {
    fn hit_at(&self, px: f32, py: f32) -> Option<usize> {
        let mut y = PAD;
        match &*self.content.borrow() {
            PopupContent::Suggestions { items, .. } => {
                for (idx, _) in items.iter().enumerate() {
                    if py >= y && py < y + ROW_H {
                        return Some(idx);
                    }
                    y += ROW_H;
                }
            }
            PopupContent::Menu { rows } => {
                for (idx, row) in rows.iter().enumerate() {
                    let h = if row.is_separator { 9.0 } else { 32.0 };
                    if !row.is_separator && py >= y && py < y + h {
                        return Some(idx);
                    }
                    y += h;
                }
            }
            PopupContent::SavePassword { .. } => {
                for idx in 0..3 {
                    if save_pw_btn_rect(idx).contains(px, py) {
                        return Some(idx);
                    }
                }
            }
            PopupContent::Tooltip { .. } | PopupContent::WarningTooltip { .. } => {}
            PopupContent::AdblockQuick {
                host,
                is_local_bypass,
                blocked_popups,
                ..
            } => {
                let can_site = !*is_local_bypass && !host.is_empty();
                for idx in 0..3 {
                    let r = adblock_btn_rect(idx, can_site);
                    if r.w > 0.0 && r.contains(px, py) {
                        return Some(idx);
                    }
                }
                for row_idx in 0..blocked_popups.len().min(2) {
                    if adblock_open_popup_btn_rect(row_idx).contains(px, py) {
                        return Some(3 + row_idx);
                    }
                }
            }
        }
        None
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
            if let Ok(new_rt) = self.factories.create_hwnd_target(self.hwnd, w_px, h_px) {
                *self.rt.borrow_mut() = Some(new_rt);
            }
        }
        let Some(rt) = self.rt.borrow().clone() else {
            return;
        };

        unsafe {
            rt.SetDpi(dpi as f32, dpi as f32);
            let _ = rt.Resize(&windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                width: w_px,
                height: h_px,
            });
            rt.BeginDraw();
        }

        let pal = *self.palette.borrow();
        let outer = LogicalRect::new(0.5, 0.5, w_dip - 1.0, h_dip - 1.0);
        fill_rect(&rt, LogicalRect::new(0.0, 0.0, w_dip, h_dip), pal.surface_bg);
        draw_rounded(&rt, outer, 8.0, 1.0, pal.border);

        let hover = *self.hover_idx.borrow();
        let mut y = PAD;
        match &*self.content.borrow() {
            PopupContent::Suggestions { items, selected } => {
                for (idx, item) in items.iter().enumerate() {
                    let r = LogicalRect::new(PAD, y, w_dip - PAD * 2.0, ROW_H);
                    if *selected == idx as i32 {
                        fill_rounded(&rt, r, 6.0, pal.selected_bg);
                    } else if hover == Some(idx) {
                        fill_rounded(&rt, r, 6.0, pal.hover_overlay);
                    }
                    let (icon, icon_col) = if item.kind == "search" || item.kind == "tab" {
                        (IconKind::Search, pal.text_muted)
                    } else if item.kind == "bookmark" {
                        (IconKind::StarFilled, pal.accent)
                    } else {
                        (IconKind::History, pal.text_muted)
                    };
                    draw_icon(
                        &self.factories,
                        &rt,
                        icon,
                        LogicalRect::new(r.x + 8.0, r.y, 18.0, ROW_H),
                        13.0,
                        icon_col,
                    );
                    let title = if item.kind == "search" {
                        item.title.clone()
                    } else if item.title.trim().is_empty() {
                        item.url.clone()
                    } else {
                        item.title.clone()
                    };
                    let secondary = if item.kind == "search" {
                        String::new()
                    } else {
                        item.url.clone()
                    };
                    let text_x = r.x + 32.0;
                    let avail = (r.w - 40.0).max(40.0);
                    let title_w = crate::d2d::measure_text_width(&self.factories.dwrite, &self.factories.ui_12, &title)
                        .min(avail * 0.55);
                    draw_text(
                        &rt,
                        &self.factories.ui_12,
                        &title,
                        LogicalRect::new(text_x, r.y, title_w + 4.0, ROW_H),
                        pal.text_main,
                        TextAlign::Left,
                    );
                    let sub_x = text_x + title_w + 8.0;
                    if sub_x + 20.0 < r.x + r.w {
                        draw_text(
                            &rt,
                            &self.factories.ui_11,
                            &format!("- {secondary}"),
                            LogicalRect::new(sub_x, r.y, (r.x + r.w - sub_x - 8.0).max(10.0), ROW_H),
                            pal.text_muted,
                            TextAlign::Left,
                        );
                    }
                    y += ROW_H;
                }
            }
            PopupContent::Menu { rows } => {
                for (idx, row) in rows.iter().enumerate() {
                    if row.is_separator {
                        crate::d2d::draw_line(&rt, PAD + 6.0, y + 4.5, w_dip - PAD - 6.0, y + 4.5, 1.0, pal.border);
                        y += 9.0;
                        continue;
                    }
                    let r = LogicalRect::new(PAD, y, w_dip - PAD * 2.0, 32.0);
                    if hover == Some(idx) {
                        fill_rounded(&rt, r, 6.0, pal.hover_overlay);
                    }
                    let mut text_x = r.x + 10.0;
                    if let Some(hex) = &row.badge_color {
                        let c = parse_hex_color(hex, pal.accent);
                        fill_rounded(&rt, LogicalRect::new(text_x, r.y + 10.0, 11.0, 11.0), 5.5, c);
                        text_x += 18.0;
                    }
                    draw_text(
                        &rt,
                        &self.factories.ui_12,
                        &row.label,
                        LogicalRect::new(text_x, r.y, (r.x + r.w - text_x - 8.0).max(20.0), 32.0),
                        pal.text_main,
                        TextAlign::Left,
                    );
                    y += 32.0;
                }
            }
            PopupContent::SavePassword {
                profile_name,
                profile_color,
                origin,
                username,
            } => {
                draw_text(
                    &rt,
                    &self.factories.ui_12_bold,
                    "Simpan kata sandi?",
                    LogicalRect::new(14.0, 12.0, 170.0, 20.0),
                    pal.text_main,
                    TextAlign::Left,
                );
                let col = parse_hex_color(profile_color, pal.accent);
                let pill_w = 132.0_f32;
                let pill_x = w_dip - pill_w - 14.0;
                fill_rounded(&rt, LogicalRect::new(pill_x, 15.0, 8.0, 8.0), 4.0, col);
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    profile_name,
                    LogicalRect::new(pill_x + 12.0, 11.0, pill_w - 12.0, 18.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    origin,
                    LogicalRect::new(14.0, 36.0, w_dip - 28.0, 16.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
                draw_text(
                    &rt,
                    &self.factories.ui_12,
                    &format!("{username} | ••••••••"),
                    LogicalRect::new(14.0, 56.0, w_dip - 28.0, 20.0),
                    pal.text_main,
                    TextAlign::Left,
                );

                let btns = [
                    ("Jangan Pernah", false),
                    ("Nanti", false),
                    ("Simpan", true),
                ];
                for (idx, (lbl, primary)) in btns.into_iter().enumerate() {
                    let r = save_pw_btn_rect(idx);
                    let bg = if primary {
                        pal.accent
                    } else if hover == Some(idx) {
                        pal.hover_overlay
                    } else {
                        pal.panel_bg
                    };
                    fill_rounded(&rt, r, 8.0, bg);
                    if !primary {
                        draw_rounded(&rt, r, 8.0, 1.0, pal.border);
                    }
                    let fg = if primary {
                        crate::theme::contrast_fg(pal.accent)
                    } else {
                        pal.text_main
                    };
                    draw_text(&rt, &self.factories.ui_11, lbl, r, fg, TextAlign::Center);
                }
            }
            PopupContent::Tooltip { text } => {
                draw_rounded(&rt, outer, 6.0, 1.0, pal.border);
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    text,
                    LogicalRect::new(8.0, 0.0, (w_dip - 16.0).max(24.0), h_dip),
                    pal.text_main,
                    TextAlign::Center,
                );
            }
            PopupContent::WarningTooltip { title, body } => {
                draw_rounded(&rt, outer, 8.0, 1.25, pal.warn);
                draw_icon(
                    &self.factories,
                    &rt,
                    IconKind::Warning,
                    LogicalRect::new(10.0, 10.0, 18.0, 18.0),
                    15.0,
                    pal.warn,
                );
                draw_text(
                    &rt,
                    &self.factories.ui_12_bold,
                    title,
                    LogicalRect::new(32.0, 9.0, (w_dip - 42.0).max(40.0), 18.0),
                    pal.text_main,
                    TextAlign::Left,
                );
                draw_text(
                    &rt,
                    &self.factories.ui_12_wrap,
                    body,
                    LogicalRect::new(32.0, 29.0, (w_dip - 42.0).max(40.0), (h_dip - 36.0).max(20.0)),
                    pal.text_muted,
                    TextAlign::Left,
                );
            }
            PopupContent::AdblockQuick {
                host,
                enabled,
                whitelisted,
                is_local_bypass,
                tab_blocked,
                session_blocked,
                blocked_popups,
            } => {
                let can_site = !*is_local_bypass && !host.is_empty();
                let (ico, ico_col, status_lbl) = if !*enabled {
                    (IconKind::ShieldOff, pal.text_muted, "Nonaktif")
                } else if *is_local_bypass {
                    (IconKind::ShieldOff, pal.text_muted, "Bypass Lokal")
                } else if *whitelisted {
                    (IconKind::ShieldOff, pal.warn, "Dijeda")
                } else {
                    (IconKind::ShieldCheck, pal.ok, "Aktif")
                };

                draw_icon(
                    &self.factories,
                    &rt,
                    ico,
                    LogicalRect::new(12.0, 11.0, 18.0, 18.0),
                    15.0,
                    ico_col,
                );
                let title = if host.is_empty() { "Halaman Internal" } else { host.as_str() };
                draw_text(
                    &rt,
                    &self.factories.ui_12_bold,
                    title,
                    LogicalRect::new(34.0, 10.0, w_dip - 134.0, 20.0),
                    pal.text_main,
                    TextAlign::Left,
                );
                let badge_r = LogicalRect::new(w_dip - 96.0, 10.0, 84.0, 20.0);
                fill_rounded(&rt, badge_r, 6.0, pal.panel_bg);
                draw_rounded(&rt, badge_r, 6.0, 1.0, pal.border);
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    status_lbl,
                    badge_r,
                    ico_col,
                    TextAlign::Center,
                );

                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    &format!("Tab ini: {tab_blocked} diblokir | Sesi: {session_blocked} diblokir"),
                    LogicalRect::new(12.0, 35.0, w_dip - 24.0, 18.0),
                    pal.text_main,
                    TextAlign::Left,
                );
                let hint = if !*enabled {
                    "Pemblokir iklan sedang dimatikan secara global."
                } else if *is_local_bypass {
                    "Host lokal otomatis dikecualikan untuk QA."
                } else if *whitelisted {
                    "Situs ini dikecualikan sementara dari filter."
                } else {
                    "Request iklan dan tracker diblokir otomatis."
                };
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    hint,
                    LogicalRect::new(12.0, 54.0, w_dip - 24.0, 18.0),
                    pal.text_muted,
                    TextAlign::Left,
                );

                let site_lbl = if *whitelisted { "Aktifkan Situs" } else { "Jeda di Situs" };
                let glob_lbl = if *enabled { "Matikan Global" } else { "Nyalakan Global" };
                let btns = [
                    (site_lbl, can_site && *whitelisted),
                    (glob_lbl, !*enabled),
                    ("Kelola Whitelist", false),
                ];
                for (idx, (lbl, primary)) in btns.into_iter().enumerate() {
                    let r = adblock_btn_rect(idx, can_site);
                    if r.w <= 0.0 {
                        continue;
                    }
                    let bg = if primary {
                        pal.accent
                    } else if hover == Some(idx) {
                        pal.hover_overlay
                    } else {
                        pal.panel_bg
                    };
                    fill_rounded(&rt, r, 8.0, bg);
                    if !primary {
                        draw_rounded(&rt, r, 8.0, 1.0, pal.border);
                    }
                    let fg = if primary {
                        crate::theme::contrast_fg(pal.accent)
                    } else {
                        pal.text_main
                    };
                    draw_text(&rt, &self.factories.ui_11, lbl, r, fg, TextAlign::Center);
                }

                if !blocked_popups.is_empty() {
                    crate::d2d::draw_line(&rt, 12.0, 146.0, w_dip - 12.0, 146.0, 1.0, pal.border);
                    draw_text(
                        &rt,
                        &self.factories.ui_11,
                        "Pop-up Diblokir Terbaru",
                        LogicalRect::new(12.0, 148.0, w_dip - 24.0, 18.0),
                        pal.text_muted,
                        TextAlign::Left,
                    );
                    for (r_idx, b_url) in blocked_popups.iter().take(2).enumerate() {
                        let btn_r = adblock_open_popup_btn_rect(r_idx);
                        let lbl_r = LogicalRect::new(12.0, btn_r.y, (btn_r.x - 18.0).max(60.0), btn_r.h);
                        let short_url = b_url
                            .strip_prefix("https://")
                            .or_else(|| b_url.strip_prefix("http://"))
                            .unwrap_or(b_url);
                        draw_text(&rt, &self.factories.ui_11, short_url, lbl_r, pal.text_main, TextAlign::Left);
                        let bg = if hover == Some(3 + r_idx) {
                            pal.hover_overlay
                        } else {
                            pal.panel_bg
                        };
                        fill_rounded(&rt, btn_r, 6.0, bg);
                        draw_rounded(&rt, btn_r, 6.0, 1.0, pal.border);
                        draw_text(&rt, &self.factories.ui_11, "Buka", btn_r, pal.text_main, TextAlign::Center);
                    }
                }
            }
        }

        unsafe {
            if rt.EndDraw(None, None).is_err() {
                *self.rt.borrow_mut() = None;
            }
        }
    }
}

unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const PopupInner;
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let inner = &*ptr;

    match msg {
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 != HTCLIENT {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = ScreenToClient(hwnd, &mut pt);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let clickable = inner
                .hit_at(px_to_dip(pt.x, dpi), px_to_dip(pt.y, dpi))
                .is_some();
            set_pointer_cursor(clickable);
            LRESULT(1)
        }
        WM_SIZE => {
            let _ = InvalidateRect(Some(hwnd), None, false);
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
            let pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let dpi = GetDpiForWindow(hwnd).max(96);
            let next = inner.hit_at(px_to_dip(pt.x, dpi), px_to_dip(pt.y, dpi));
            if *inner.hover_idx.borrow() != next {
                *inner.hover_idx.borrow_mut() = next;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            if inner.hover_idx.borrow().is_some() {
                *inner.hover_idx.borrow_mut() = None;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let px_px = (lparam.0 & 0xFFFF) as i16 as i32;
            let py_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let dpi = GetDpiForWindow(hwnd).max(96);
            if let Some(idx) = inner.hit_at(px_to_dip(px_px, dpi), px_to_dip(py_px, dpi)) {
                match &*inner.content.borrow() {
                    PopupContent::Suggestions { .. } => {
                        post_event(inner.parent_hwnd, &inner.tx, AppEvent::SuggestPicked { index: idx });
                    }
                    PopupContent::Menu { rows } => {
                        if let Some(r) = rows.get(idx) {
                            post_event(
                                inner.parent_hwnd,
                                &inner.tx,
                                AppEvent::MenuPicked { id: r.id.clone() },
                            );
                        }
                    }
                    PopupContent::SavePassword { .. } => {
                        let cmd = match idx {
                            0 => "pw:never",
                            1 => "pw:later",
                            _ => "pw:save",
                        };
                        post_event(
                            inner.parent_hwnd,
                            &inner.tx,
                            AppEvent::MenuPicked { id: cmd.into() },
                        );
                    }
                    PopupContent::Tooltip { .. } | PopupContent::WarningTooltip { .. } => {}
                    PopupContent::AdblockQuick { .. } => {
                        let cmd = match idx {
                            0 => "ab:site".to_string(),
                            1 => "ab:global".to_string(),
                            2 => "ab:manage".to_string(),
                            n => format!("ab:open_popup:{}", n - 3),
                        };
                        post_event(
                            inner.parent_hwnd,
                            &inner.tx,
                            AppEvent::AdblockQuickAction(cmd),
                        );
                    }
                }
            } else if !matches!(&*inner.content.borrow(), PopupContent::SavePassword { .. }) {
                post_event(inner.parent_hwnd, &inner.tx, AppEvent::PopupDismissed);
            }
            LRESULT(0)
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Rc::from_raw(ptr));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[allow(dead_code)]
fn _unused_pal() {
    let _ = palette_for;
}
