use super::wndproc::popup_wnd_proc;
use super::*;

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

    #[allow(clippy::too_many_arguments)]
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
