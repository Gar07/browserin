use super::*;

pub(crate) fn create_browser_window(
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
        let session_candidate = if !init_ephemeral && init_url.is_none()
            && bw
                .core
                .preferences
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .session_restore_enabled
        {
            match load_session(&session_path_for(&bw.core.profiles_store_path)) {
                Ok(Some(mut s)) => {
                    let profiles = bw.session_profiles();
                    s.retain_profiles(|id| profiles.contains_key(id));
                    (!s.tabs.is_empty()).then_some(s)
                }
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

pub(super) fn create_ui_font(dpi: u32, pt: f32) -> HFONT {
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

pub(super) fn get_edit_text(ed: HWND) -> String {
    // Audit item 19: size the buffer from the control's actual text length
    // instead of truncating at a fixed 2048 UTF-16 units.
    unsafe {
        let len = GetWindowTextLengthW(ed).max(0) as usize;
        let mut buf = vec![0_u16; len + 1];
        let copied = GetWindowTextW(ed, &mut buf).max(0) as usize;
        String::from_utf16_lossy(&buf[..copied.min(len)])
    }
}

