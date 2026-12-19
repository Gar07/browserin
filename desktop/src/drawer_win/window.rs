use super::edit::get_edit_text;
use super::wndproc::{drawer_edit_subclass_proc, drawer_wnd_proc};
use super::*;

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
