//! Native Win32/Direct2D quick modal dialogs (<= 2 inputs) & Windows Open/Save Zip pickers.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;

use roletab_core::passwords::normalize_manual_password_origin;
use roletab_core::profile::{resolve_profile_dns_template, DnsMode};

use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, InvalidateRect,
    ScreenToClient, SetBkColor, SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE, FONT_OUTPUT_PRECISION, HBRUSH, HDC, PAINTSTRUCT,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT,
    OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName,
    FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos,
    GetMessageW, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, IsDialogMessageW,
    RegisterClassExW, SendMessageW, SetWindowLongPtrW, ShowWindow, TranslateMessage,
    ES_AUTOHSCROLL, ES_PASSWORD, GWLP_USERDATA, HTCLIENT, MSG, SW_SHOW, WM_CLOSE, WM_CTLCOLOREDIT,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_PAINT, WM_SETCURSOR, WM_SETFONT, WNDCLASSEXW, WS_CAPTION,
    WS_CHILD, WS_EX_DLGMODALFRAME, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

pub fn pick_folder(owner: HWND, initial_dir: Option<&Path>) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        let opts = dialog.GetOptions().ok()?;
        dialog
            .SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR)
            .ok()?;
        let _ = dialog.SetTitle(w!("Pilih Folder Unduhan"));
        if let Some(dir) = initial_dir.filter(|p| p.exists()) {
            let dir_w = HSTRING::from(dir.display().to_string());
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&dir_w, None) {
                let _ = dialog.SetFolder(&item);
            }
        }
        if dialog.Show(Some(owner)).is_err() {
            return None;
        }
        let item = dialog.GetResult().ok()?;
        let raw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path_str = raw.to_string().unwrap_or_default();
        CoTaskMemFree(Some(raw.0 as *const _));
        if path_str.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(path_str))
        }
    }
}

use crate::d2d::{
    arrow_cursor, dip_to_px, draw_rounded, draw_text, fill_rect, fill_rounded, px_to_dip,
    set_pointer_cursor, D2dFactorySet, LogicalRect, TextAlign,
};
use crate::icons::{draw_icon, IconKind};
use crate::theme::{parse_hex_color, ThemePalette};

pub fn pick_open_zip(owner: HWND) -> Option<PathBuf> {
    let mut buf = vec![0_u16; 1024];
    let filter: Vec<u16> = "Browserin Profile (*.zip)\0*.zip\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Impor Profil Browserin\0".encode_utf16().collect();
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut ofn).as_bool() } {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    } else {
        None
    }
}

pub fn pick_save_zip(owner: HWND, default_name: &str) -> Option<PathBuf> {
    let mut buf = vec![0_u16; 1024];
    let init: Vec<u16> = format!("{default_name}.zip").encode_utf16().collect();
    let copy_len = init.len().min(buf.len() - 1);
    buf[..copy_len].copy_from_slice(&init[..copy_len]);
    let filter: Vec<u16> = "Browserin Profile (*.zip)\0*.zip\0\0".encode_utf16().collect();
    let title: Vec<u16> = "Ekspor Profil Browserin\0".encode_utf16().collect();
    let def_ext: Vec<u16> = "zip\0".encode_utf16().collect();
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: PCWSTR(def_ext.as_ptr()),
        Flags: OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if unsafe { GetSaveFileNameW(&mut ofn).as_bool() } {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    } else {
        None
    }
}

#[derive(Clone, Debug)]
pub struct ProfileFormResult {
    pub name: String,
    pub color: String,
    pub default_url: String,
}

pub fn estimate_confirm_modal_size(msg: &str) -> (f32, f32) {
    if !msg.contains('\n') && msg.chars().count() < 120 {
        return (400.0, 175.0);
    }
    let lines: f32 = msg
        .split('\n')
        .map(|para| {
            if para.trim().is_empty() {
                0.7
            } else {
                (para.chars().count() as f32 / 48.0).ceil()
            }
        })
        .sum();
    let h = (92.0 + lines * 18.0).clamp(210.0, 380.0);
    (450.0, h)
}

pub fn show_confirm_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    title: &str,
    message: &str,
    confirm_label: &str,
) -> bool {
    show_confirm_modal_impl(owner, factories, palette, title, message, confirm_label, false)
}

pub fn show_warning_confirm_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    title: &str,
    message: &str,
    confirm_label: &str,
) -> bool {
    show_confirm_modal_impl(owner, factories, palette, title, message, confirm_label, true)
}

fn show_confirm_modal_impl(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    title: &str,
    message: &str,
    confirm_label: &str,
    is_warning: bool,
) -> bool {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: title.into(),
            message: Some(message.into()),
            is_warning,
            confirm_label: confirm_label.into(),
            show_name_input: false,
            initial_name: String::new(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: None,
        },
    )
    .is_some()
}

pub fn show_profile_form_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    title: &str,
    confirm_label: &str,
    presets: Vec<String>,
    initial_name: &str,
    initial_color: &str,
    initial_default_url: &str,
    error_msg: Option<&str>,
) -> Option<ProfileFormResult> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: title.into(),
            message: None,
            is_warning: false,
            confirm_label: confirm_label.into(),
            show_name_input: true,
            initial_name: initial_name.into(),
            initial_default_url: initial_default_url.into(),
            presets,
            selected_color: initial_color.into(),
            error_msg: error_msg.map(str::to_string),
        },
    )
}

struct ModalSpec {
    title: String,
    message: Option<String>,
    is_warning: bool,
    confirm_label: String,
    show_name_input: bool,
    initial_name: String,
    initial_default_url: String,
    presets: Vec<String>,
    selected_color: String,
    error_msg: Option<String>,
}

struct ModalState {
    hwnd: HWND,
    edit_hwnd: HWND,
    url_edit_hwnd: HWND,
    edit_brush: HBRUSH,
    factories: Rc<D2dFactorySet>,
    rt: RefCell<Option<ID2D1HwndRenderTarget>>,
    palette: ThemePalette,
    spec: RefCell<ModalSpec>,
    done: RefCell<bool>,
    accepted: RefCell<bool>,
    result_name: RefCell<String>,
    result_url: RefCell<String>,
}

static REG_MODAL: OnceLock<()> = OnceLock::new();

fn run_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    spec: ModalSpec,
) -> Option<ProfileFormResult> {
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None).unwrap_or_default().into() };
    REG_MODAL.get_or_init(|| unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(modal_wnd_proc),
            hInstance: hinst,
            hCursor: arrow_cursor(),
            lpszClassName: w!("BrowserinModalClass"),
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });

    let dpi = unsafe { GetDpiForWindow(owner) }.max(96);
    let (w_dip, h_dip) = if spec.show_name_input {
        (400.0_f32, 320.0_f32)
    } else if let Some(msg) = &spec.message {
        estimate_confirm_modal_size(msg)
    } else {
        (400.0_f32, 175.0_f32)
    };
    let w_px = dip_to_px(w_dip, dpi);
    let h_px = dip_to_px(h_dip, dpi);

    let mut owner_rc = RECT::default();
    unsafe {
        let _ = GetWindowRect(owner, &mut owner_rc);
    }
    let x = owner_rc.left + ((owner_rc.right - owner_rc.left) - w_px) / 2;
    let y = owner_rc.top + ((owner_rc.bottom - owner_rc.top) - h_px) / 2;

    let edit_brush = unsafe { CreateSolidBrush(palette.omnibox_bg_ref) };
    let font_h = -dip_to_px(13.0, dpi);
    let edit_font = unsafe {
        CreateFontW(
            font_h,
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

    let state = Rc::new(ModalState {
        hwnd: HWND::default(),
        edit_hwnd: HWND::default(),
        url_edit_hwnd: HWND::default(),
        edit_brush,
        factories,
        rt: RefCell::new(None),
        palette,
        spec: RefCell::new(spec),
        done: RefCell::new(false),
        accepted: RefCell::new(false),
        result_name: RefCell::new(String::new()),
        result_url: RefCell::new(String::new()),
    });

    let title_w = HSTRING::from(state.spec.borrow().title.as_str());
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            w!("BrowserinModalClass"),
            &title_w,
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            w_px,
            h_px,
            Some(owner),
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default()
    };

    let raw_ptr = Rc::as_ptr(&state) as isize;
    let state_mut = unsafe { &mut *(raw_ptr as *mut ModalState) };
    state_mut.hwnd = hwnd;

    unsafe {
        let dark_val: i32 = if palette.is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_ptr);
    }

    if state.spec.borrow().show_name_input {
        let init_w = HSTRING::from(state.spec.borrow().initial_name.as_str());
        let style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32);
        let edit = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                &init_w,
                style,
                dip_to_px(24.0, dpi),
                dip_to_px(46.0, dpi),
                dip_to_px(w_dip - 48.0, dpi),
                dip_to_px(22.0, dpi),
                Some(hwnd),
                None,
                Some(hinst),
                None,
            )
            .unwrap_or_default()
        };
        let url_w = HSTRING::from(state.spec.borrow().initial_default_url.as_str());
        let url_edit = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                &url_w,
                style,
                dip_to_px(24.0, dpi),
                dip_to_px(110.0, dpi),
                dip_to_px(w_dip - 48.0, dpi),
                dip_to_px(22.0, dpi),
                Some(hwnd),
                None,
                Some(hinst),
                None,
            )
            .unwrap_or_default()
        };
        state_mut.edit_hwnd = edit;
        state_mut.url_edit_hwnd = url_edit;
        unsafe {
            SendMessageW(edit, WM_SETFONT, Some(WPARAM(edit_font.0 as usize)), Some(LPARAM(1)));
            SendMessageW(url_edit, WM_SETFONT, Some(WPARAM(edit_font.0 as usize)), Some(LPARAM(1)));
            let _ = SetFocus(Some(edit));
        }
    }

    unsafe {
        let _ = EnableWindow(owner, false);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }

    let mut msg = MSG::default();
    while !*state.done.borrow() {
        let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if ret.0 <= 0 {
            break;
        }
        if msg.message == WM_KEYDOWN && msg.wParam.0 == 0x0D {
            state.accept();
            continue;
        }
        if msg.message == WM_KEYDOWN && msg.wParam.0 == 0x1B {
            *state.done.borrow_mut() = true;
            break;
        }
        unsafe {
            if !IsDialogMessageW(hwnd, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    unsafe {
        let _ = EnableWindow(owner, true);
        let _ = DestroyWindow(hwnd);
        let _ = DeleteObject(edit_brush.into());
        let _ = DeleteObject(edit_font.into());
        let _ = SetFocus(Some(owner));
    }

    if *state.accepted.borrow() {
        Some(ProfileFormResult {
            name: state.result_name.borrow().trim().to_string(),
            color: state.spec.borrow().selected_color.clone(),
            default_url: state.result_url.borrow().trim().to_string(),
        })
    } else {
        None
    }
}

impl ModalState {
    fn accept(&self) {
        if !self.edit_hwnd.is_invalid() {
            let mut buf = [0_u16; 256];
            let len = unsafe { GetWindowTextW(self.edit_hwnd, &mut buf) } as usize;
            let text = String::from_utf16_lossy(&buf[..len]).trim().to_string();
            if text.is_empty() {
                self.spec.borrow_mut().error_msg = Some("Nama profil tidak boleh kosong.".into());
                unsafe {
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
                return;
            }
            *self.result_name.borrow_mut() = text;
        }
        if !self.url_edit_hwnd.is_invalid() {
            let mut ubuf = [0_u16; 1024];
            let ulen = unsafe { GetWindowTextW(self.url_edit_hwnd, &mut ubuf) } as usize;
            *self.result_url.borrow_mut() = String::from_utf16_lossy(&ubuf[..ulen]).trim().to_string();
        }
        *self.accepted.borrow_mut() = true;
        *self.done.borrow_mut() = true;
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

        unsafe {
            rt.SetDpi(dpi as f32, dpi as f32);
            let _ = rt.Resize(&windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                width: w_px,
                height: h_px,
            });
            rt.BeginDraw();
        }

        let pal = self.palette;
        let spec = self.spec.borrow();
        fill_rect(&rt, LogicalRect::new(0.0, 0.0, w_dip, h_dip), pal.surface_bg);

        if spec.show_name_input {
            draw_text(
                &rt,
                &self.factories.ui_11,
                "Nama Profil",
                LogicalRect::new(18.0, 14.0, 200.0, 20.0),
                pal.text_muted,
                TextAlign::Left,
            );
            let box_r = LogicalRect::new(18.0, 38.0, w_dip - 36.0, 34.0);
            fill_rounded(&rt, box_r, 8.0, pal.omnibox_bg);
            draw_rounded(&rt, box_r, 8.0, 1.0, pal.border);

            draw_text(
                &rt,
                &self.factories.ui_11,
                "URL Default (opsional)",
                LogicalRect::new(18.0, 79.0, 240.0, 20.0),
                pal.text_muted,
                TextAlign::Left,
            );
            let url_r = LogicalRect::new(18.0, 102.0, w_dip - 36.0, 34.0);
            fill_rounded(&rt, url_r, 8.0, pal.omnibox_bg);
            draw_rounded(&rt, url_r, 8.0, 1.0, pal.border);

            draw_text(
                &rt,
                &self.factories.ui_11,
                "Warna Role",
                LogicalRect::new(18.0, 146.0, 200.0, 20.0),
                pal.text_muted,
                TextAlign::Left,
            );
            for (i, hex) in spec.presets.iter().enumerate() {
                let sx = 18.0 + i as f32 * 34.0;
                let sr = LogicalRect::new(sx, 172.0, 26.0, 26.0);
                fill_rounded(&rt, sr, 13.0, parse_hex_color(hex, pal.accent));
                if hex.eq_ignore_ascii_case(&spec.selected_color) {
                    draw_rounded(&rt, sr, 13.0, 2.0, pal.text_main);
                }
            }
        } else if let Some(msg) = &spec.message {
            let msg_x = if spec.is_warning {
                draw_icon(
                    &self.factories,
                    &rt,
                    IconKind::Warning,
                    LogicalRect::new(18.0, 18.0, 24.0, 24.0),
                    20.0,
                    pal.warn,
                );
                50.0
            } else {
                18.0
            };
            draw_text(
                &rt,
                &self.factories.ui_12_wrap,
                msg,
                LogicalRect::new(msg_x, 16.0, w_dip - msg_x - 18.0, (h_dip - 76.0).max(72.0)),
                pal.text_main,
                TextAlign::Left,
            );
        }

        if let Some(err) = &spec.error_msg {
            draw_text(
                &rt,
                &self.factories.ui_11,
                err,
                LogicalRect::new(18.0, h_dip - 80.0, w_dip - 36.0, 22.0),
                pal.danger,
                TextAlign::Left,
            );
        }

        let cancel_r = LogicalRect::new(w_dip - 194.0, h_dip - 48.0, 80.0, 32.0);
        let ok_r = LogicalRect::new(w_dip - 106.0, h_dip - 48.0, 88.0, 32.0);
        fill_rounded(&rt, cancel_r, 8.0, pal.panel_bg);
        draw_rounded(&rt, cancel_r, 8.0, 1.0, pal.border);
        draw_text(&rt, &self.factories.ui_12, "Batal", cancel_r, pal.text_main, TextAlign::Center);

        fill_rounded(&rt, ok_r, 8.0, pal.accent);
        draw_text(
            &rt,
            &self.factories.ui_12_bold,
            &spec.confirm_label,
            ok_r,
            crate::theme::d2d_rgb(17, 24, 39),
            TextAlign::Center,
        );

        unsafe {
            if rt.EndDraw(None, None).is_err() {
                *self.rt.borrow_mut() = None;
            }
        }
    }
}

unsafe extern "system" fn modal_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const ModalState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &*ptr;
    match msg {
        WM_CLOSE => {
            *st.done.borrow_mut() = true;
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut _);
            SetBkColor(hdc, st.palette.omnibox_bg_ref);
            SetTextColor(hdc, st.palette.text_main_ref);
            LRESULT(st.edit_brush.0 as isize)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            st.paint();
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if wparam.0 != hwnd.0 as usize || (lparam.0 & 0xFFFF) as u32 != HTCLIENT {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let w_dip = px_to_dip(rc.right - rc.left, dpi);
            let h_dip = px_to_dip(rc.bottom - rc.top, dpi);
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = ScreenToClient(hwnd, &mut pt);
            let px = px_to_dip(pt.x, dpi);
            let py = px_to_dip(pt.y, dpi);
            let on_btns = LogicalRect::new(w_dip - 194.0, h_dip - 48.0, 80.0, 32.0).contains(px, py)
                || LogicalRect::new(w_dip - 106.0, h_dip - 48.0, 88.0, 32.0).contains(px, py);
            let on_swatch = st.spec.borrow().presets.iter().enumerate().any(|(i, _)| {
                LogicalRect::new(18.0 + i as f32 * 34.0, 172.0, 26.0, 26.0).contains(px, py)
            });
            set_pointer_cursor(on_btns || on_swatch);
            LRESULT(1)
        }
        WM_LBUTTONDOWN => {
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let w_dip = px_to_dip(rc.right - rc.left, dpi);
            let h_dip = px_to_dip(rc.bottom - rc.top, dpi);
            let pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let px = px_to_dip(pt.x, dpi);
            let py = px_to_dip(pt.y, dpi);

            if LogicalRect::new(w_dip - 194.0, h_dip - 48.0, 80.0, 32.0).contains(px, py) {
                *st.done.borrow_mut() = true;
                return LRESULT(0);
            }
            if LogicalRect::new(w_dip - 106.0, h_dip - 48.0, 88.0, 32.0).contains(px, py) {
                st.accept();
                return LRESULT(0);
            }
            let picked_hex = {
                let spec = st.spec.borrow();
                spec.presets.iter().enumerate().find_map(|(i, hex)| {
                    let sr = LogicalRect::new(18.0 + i as f32 * 34.0, 172.0, 26.0, 26.0);
                    sr.contains(px, py).then(|| hex.clone())
                })
            };
            if let Some(hex) = picked_hex {
                st.spec.borrow_mut().selected_color = hex;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[derive(Clone, Debug)]
pub struct CredentialModalResult {
    pub origin: String,
    pub username: String,
    pub password: String,
}

struct CredModalState {
    hwnd: HWND,
    origin_hwnd: HWND,
    user_hwnd: HWND,
    pass_hwnd: HWND,
    edit_brush: HBRUSH,
    factories: Rc<D2dFactorySet>,
    rt: RefCell<Option<ID2D1HwndRenderTarget>>,
    palette: ThemePalette,
    profile_name: String,
    error_msg: RefCell<Option<String>>,
    done: RefCell<bool>,
    accepted: RefCell<bool>,
    out_origin: RefCell<String>,
    out_user: RefCell<String>,
    out_pass: RefCell<String>,
}

static REG_CRED_MODAL: OnceLock<()> = OnceLock::new();

/// Focused 3-input dialog (`URL Situs`, `Username`, `Kata Sandi`) for manual vault entry (`<= 3` inputs).
pub fn show_credential_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    profile_name: &str,
    initial_origin: &str,
    initial_user: &str,
    error_msg: Option<&str>,
) -> Option<CredentialModalResult> {
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None).unwrap_or_default().into() };
    REG_CRED_MODAL.get_or_init(|| unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(cred_modal_wnd_proc),
            hInstance: hinst,
            hCursor: arrow_cursor(),
            lpszClassName: w!("BrowserinCredModalClass"),
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });

    let dpi = unsafe { GetDpiForWindow(owner) }.max(96);
    let w_dip = 400.0_f32;
    let h_dip = 304.0_f32;
    let w_px = dip_to_px(w_dip, dpi);
    let h_px = dip_to_px(h_dip, dpi);

    let mut owner_rc = RECT::default();
    unsafe {
        let _ = GetWindowRect(owner, &mut owner_rc);
    }
    let x = owner_rc.left + ((owner_rc.right - owner_rc.left) - w_px) / 2;
    let y = owner_rc.top + ((owner_rc.bottom - owner_rc.top) - h_px) / 2;

    let edit_brush = unsafe { CreateSolidBrush(palette.omnibox_bg_ref) };
    let font_h = -dip_to_px(13.0, dpi);
    let edit_font = unsafe {
        CreateFontW(
            font_h,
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

    let state = Rc::new(CredModalState {
        hwnd: HWND::default(),
        origin_hwnd: HWND::default(),
        user_hwnd: HWND::default(),
        pass_hwnd: HWND::default(),
        edit_brush,
        factories,
        rt: RefCell::new(None),
        palette,
        profile_name: profile_name.to_string(),
        error_msg: RefCell::new(error_msg.map(str::to_string)),
        done: RefCell::new(false),
        accepted: RefCell::new(false),
        out_origin: RefCell::new(String::new()),
        out_user: RefCell::new(String::new()),
        out_pass: RefCell::new(String::new()),
    });

    let title_w = HSTRING::from(format!("Tambah Akun - {profile_name}"));
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            w!("BrowserinCredModalClass"),
            &title_w,
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            w_px,
            h_px,
            Some(owner),
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default()
    };

    let raw_ptr = Rc::as_ptr(&state) as isize;
    let state_mut = unsafe { &mut *(raw_ptr as *mut CredModalState) };
    state_mut.hwnd = hwnd;

    unsafe {
        let dark_val: i32 = if palette.is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_ptr);
    }

    let base_style = WS_CHILD
        | WS_VISIBLE
        | WS_TABSTOP
        | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32);
    let pw_style = base_style
        | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_PASSWORD as u32);
    let orig_w = HSTRING::from(initial_origin);
    let user_w = HSTRING::from(initial_user);
    let orig_h = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            &orig_w,
            base_style,
            dip_to_px(24.0, dpi),
            dip_to_px(58.0, dpi),
            dip_to_px(w_dip - 48.0, dpi),
            dip_to_px(22.0, dpi),
            Some(hwnd),
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default()
    };
    let user_h = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            &user_w,
            base_style,
            dip_to_px(24.0, dpi),
            dip_to_px(118.0, dpi),
            dip_to_px(w_dip - 48.0, dpi),
            dip_to_px(22.0, dpi),
            Some(hwnd),
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default()
    };
    let pass_h = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            pw_style,
            dip_to_px(24.0, dpi),
            dip_to_px(178.0, dpi),
            dip_to_px(w_dip - 48.0, dpi),
            dip_to_px(22.0, dpi),
            Some(hwnd),
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default()
    };
    state_mut.origin_hwnd = orig_h;
    state_mut.user_hwnd = user_h;
    state_mut.pass_hwnd = pass_h;

    unsafe {
        for ed in [orig_h, user_h, pass_h] {
            SendMessageW(
                ed,
                WM_SETFONT,
                Some(WPARAM(edit_font.0 as usize)),
                Some(LPARAM(1)),
            );
        }
        let _ = SetFocus(Some(if initial_origin.is_empty() { orig_h } else { user_h }));
        let _ = EnableWindow(owner, false);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }

    let mut msg = MSG::default();
    while !*state.done.borrow() {
        let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if ret.0 <= 0 {
            break;
        }
        if msg.message == WM_KEYDOWN && msg.wParam.0 == 0x0D {
            state.accept();
            continue;
        }
        if msg.message == WM_KEYDOWN && msg.wParam.0 == 0x1B {
            *state.done.borrow_mut() = true;
            break;
        }
        unsafe {
            if !IsDialogMessageW(hwnd, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    unsafe {
        let _ = EnableWindow(owner, true);
        let _ = DestroyWindow(hwnd);
        let _ = DeleteObject(edit_brush.into());
        let _ = DeleteObject(edit_font.into());
        let _ = SetFocus(Some(owner));
    }

    if *state.accepted.borrow() {
        Some(CredentialModalResult {
            origin: state.out_origin.borrow().clone(),
            username: state.out_user.borrow().clone(),
            password: state.out_pass.borrow().clone(),
        })
    } else {
        None
    }
}

fn read_cred_edit(hwnd: HWND) -> String {
    if hwnd.is_invalid() {
        return String::new();
    }
    let mut buf = [0_u16; 1024];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..len])
}

impl CredModalState {
    fn accept(&self) {
        let raw_origin = read_cred_edit(self.origin_hwnd);
        let user = read_cred_edit(self.user_hwnd).trim().to_string();
        let pass = read_cred_edit(self.pass_hwnd);
        let origin = match normalize_manual_password_origin(&raw_origin) {
            Ok(o) => o,
            Err(err) => {
                *self.error_msg.borrow_mut() = Some(err);
                unsafe {
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
                return;
            }
        };
        if user.is_empty() {
            *self.error_msg.borrow_mut() = Some("Username / email wajib diisi.".into());
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
            return;
        }
        if pass.is_empty() {
            *self.error_msg.borrow_mut() = Some("Kata sandi wajib diisi.".into());
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
            return;
        }
        *self.out_origin.borrow_mut() = origin;
        *self.out_user.borrow_mut() = user;
        *self.out_pass.borrow_mut() = pass;
        *self.accepted.borrow_mut() = true;
        *self.done.borrow_mut() = true;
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

        unsafe {
            rt.SetDpi(dpi as f32, dpi as f32);
            let _ = rt.Resize(&windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                width: w_px,
                height: h_px,
            });
            rt.BeginDraw();
        }

        let pal = self.palette;
        fill_rect(&rt, LogicalRect::new(0.0, 0.0, w_dip, h_dip), pal.surface_bg);
        draw_text(
            &rt,
            &self.factories.ui_12_bold,
            &format!("Profil: {}", self.profile_name),
            LogicalRect::new(18.0, 10.0, w_dip - 36.0, 20.0),
            pal.text_main,
            TextAlign::Left,
        );

        let fields = [
            ("URL Situs (https://...)", 32.0_f32, 52.0_f32),
            ("Username / Email", 92.0, 112.0),
            ("Kata Sandi", 152.0, 172.0),
        ];
        for (lbl, ly, by) in fields {
            draw_text(
                &rt,
                &self.factories.ui_11,
                lbl,
                LogicalRect::new(18.0, ly, w_dip - 36.0, 18.0),
                pal.text_muted,
                TextAlign::Left,
            );
            let box_r = LogicalRect::new(18.0, by, w_dip - 36.0, 32.0);
            fill_rounded(&rt, box_r, 8.0, pal.omnibox_bg);
            draw_rounded(&rt, box_r, 8.0, 1.0, pal.border);
        }

        if let Some(err) = self.error_msg.borrow().as_deref() {
            draw_text(
                &rt,
                &self.factories.ui_11,
                err,
                LogicalRect::new(18.0, 212.0, w_dip - 36.0, 20.0),
                pal.danger,
                TextAlign::Left,
            );
        }

        let cancel_r = LogicalRect::new(w_dip - 194.0, h_dip - 48.0, 80.0, 32.0);
        let ok_r = LogicalRect::new(w_dip - 106.0, h_dip - 48.0, 88.0, 32.0);
        fill_rounded(&rt, cancel_r, 8.0, pal.panel_bg);
        draw_rounded(&rt, cancel_r, 8.0, 1.0, pal.border);
        draw_text(&rt, &self.factories.ui_12, "Batal", cancel_r, pal.text_main, TextAlign::Center);

        fill_rounded(&rt, ok_r, 8.0, pal.accent);
        draw_text(
            &rt,
            &self.factories.ui_12_bold,
            "Simpan",
            ok_r,
            crate::theme::d2d_rgb(17, 24, 39),
            TextAlign::Center,
        );

        unsafe {
            if rt.EndDraw(None, None).is_err() {
                *self.rt.borrow_mut() = None;
            }
        }
    }
}

unsafe extern "system" fn cred_modal_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const CredModalState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &*ptr;
    match msg {
        WM_CLOSE => {
            *st.done.borrow_mut() = true;
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut _);
            SetBkColor(hdc, st.palette.omnibox_bg_ref);
            SetTextColor(hdc, st.palette.text_main_ref);
            LRESULT(st.edit_brush.0 as isize)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            st.paint();
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if wparam.0 != hwnd.0 as usize || (lparam.0 & 0xFFFF) as u32 != HTCLIENT {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let w_dip = px_to_dip(rc.right - rc.left, dpi);
            let h_dip = px_to_dip(rc.bottom - rc.top, dpi);
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = ScreenToClient(hwnd, &mut pt);
            let px = px_to_dip(pt.x, dpi);
            let py = px_to_dip(pt.y, dpi);
            let on_btns = LogicalRect::new(w_dip - 194.0, h_dip - 48.0, 80.0, 32.0).contains(px, py)
                || LogicalRect::new(w_dip - 106.0, h_dip - 48.0, 88.0, 32.0).contains(px, py);
            set_pointer_cursor(on_btns);
            LRESULT(1)
        }
        WM_LBUTTONDOWN => {
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let w_dip = px_to_dip(rc.right - rc.left, dpi);
            let h_dip = px_to_dip(rc.bottom - rc.top, dpi);
            let pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let px = px_to_dip(pt.x, dpi);
            let py = px_to_dip(pt.y, dpi);
            if LogicalRect::new(w_dip - 194.0, h_dip - 48.0, 80.0, 32.0).contains(px, py) {
                *st.done.borrow_mut() = true;
                return LRESULT(0);
            }
            if LogicalRect::new(w_dip - 106.0, h_dip - 48.0, 88.0, 32.0).contains(px, py) {
                st.accept();
                return LRESULT(0);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[derive(Clone, Debug)]
pub struct DnsModalResult {
    pub mode: DnsMode,
    pub template: String,
}

const DNS_MODES: [DnsMode; 6] = [
    DnsMode::System,
    DnsMode::Cloudflare,
    DnsMode::Google,
    DnsMode::Quad9,
    DnsMode::AdGuard,
    DnsMode::Custom,
];

fn dns_chip_rect(idx: usize) -> LogicalRect {
    let col = (idx % 3) as f32;
    let row = (idx / 3) as f32;
    LogicalRect::new(18.0 + col * 132.0, 62.0 + row * 36.0, 120.0, 28.0)
}

struct DnsModalState {
    hwnd: HWND,
    url_edit_hwnd: HWND,
    edit_brush: HBRUSH,
    factories: Rc<D2dFactorySet>,
    rt: RefCell<Option<ID2D1HwndRenderTarget>>,
    palette: ThemePalette,
    profile_name: String,
    mode: RefCell<DnsMode>,
    template: RefCell<String>,
    error_msg: RefCell<Option<String>>,
    done: RefCell<bool>,
    accepted: RefCell<bool>,
}

static REG_DNS_MODAL: OnceLock<()> = OnceLock::new();

/// Displays a focused per-profile DNS configuration dialog (`<= 2` inputs per `modal-usage.md`).
pub fn show_profile_dns_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    profile_name: &str,
    initial_mode: DnsMode,
    initial_template: &str,
    error_msg: Option<&str>,
) -> Option<DnsModalResult> {
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None).unwrap_or_default().into() };
    REG_DNS_MODAL.get_or_init(|| unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(dns_modal_wnd_proc),
            hInstance: hinst,
            hCursor: arrow_cursor(),
            lpszClassName: w!("BrowserinDnsModalClass"),
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });

    let dpi = unsafe { GetDpiForWindow(owner) }.max(96);
    let w_dip = 420.0_f32;
    let h_dip = 300.0_f32;
    let w_px = dip_to_px(w_dip, dpi);
    let h_px = dip_to_px(h_dip, dpi);

    let mut owner_rc = RECT::default();
    unsafe {
        let _ = GetWindowRect(owner, &mut owner_rc);
    }
    let x = owner_rc.left + ((owner_rc.right - owner_rc.left) - w_px) / 2;
    let y = owner_rc.top + ((owner_rc.bottom - owner_rc.top) - h_px) / 2;

    let edit_brush = unsafe { CreateSolidBrush(palette.omnibox_bg_ref) };
    let font_h = -dip_to_px(13.0, dpi);
    let edit_font = unsafe {
        CreateFontW(
            font_h,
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

    let state = Rc::new(DnsModalState {
        hwnd: HWND::default(),
        url_edit_hwnd: HWND::default(),
        edit_brush,
        factories,
        rt: RefCell::new(None),
        palette,
        profile_name: profile_name.to_string(),
        mode: RefCell::new(initial_mode.clone()),
        template: RefCell::new(initial_template.to_string()),
        error_msg: RefCell::new(error_msg.map(str::to_string)),
        done: RefCell::new(false),
        accepted: RefCell::new(false),
    });

    let title_w = HSTRING::from(format!("Atur DNS - {profile_name}"));
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            w!("BrowserinDnsModalClass"),
            &title_w,
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            w_px,
            h_px,
            Some(owner),
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default()
    };

    let raw_ptr = Rc::as_ptr(&state) as isize;
    let state_mut = unsafe { &mut *(raw_ptr as *mut DnsModalState) };
    state_mut.hwnd = hwnd;

    unsafe {
        let dark_val: i32 = if palette.is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_ptr);
    }

    let style = WS_CHILD
        | WS_TABSTOP
        | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32);
    let tpl_w = HSTRING::from(initial_template);
    let url_edit = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            &tpl_w,
            style,
            dip_to_px(24.0, dpi),
            dip_to_px(164.0, dpi),
            dip_to_px(w_dip - 48.0, dpi),
            dip_to_px(22.0, dpi),
            Some(hwnd),
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default()
    };
    state_mut.url_edit_hwnd = url_edit;
    unsafe {
        SendMessageW(
            url_edit,
            WM_SETFONT,
            Some(WPARAM(edit_font.0 as usize)),
            Some(LPARAM(1)),
        );
        if initial_mode == DnsMode::Custom {
            let _ = ShowWindow(url_edit, SW_SHOW);
            let _ = SetFocus(Some(url_edit));
        }
        let _ = EnableWindow(owner, false);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }

    let mut msg = MSG::default();
    while !*state.done.borrow() {
        let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if ret.0 <= 0 {
            break;
        }
        if msg.message == WM_KEYDOWN && msg.wParam.0 == 0x0D {
            state.accept();
            continue;
        }
        if msg.message == WM_KEYDOWN && msg.wParam.0 == 0x1B {
            *state.done.borrow_mut() = true;
            break;
        }
        unsafe {
            if !IsDialogMessageW(hwnd, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    unsafe {
        let _ = EnableWindow(owner, true);
        let _ = DestroyWindow(hwnd);
        let _ = DeleteObject(edit_brush.into());
        let _ = DeleteObject(edit_font.into());
        let _ = SetFocus(Some(owner));
    }

    if *state.accepted.borrow() {
        Some(DnsModalResult {
            mode: state.mode.borrow().clone(),
            template: state.template.borrow().clone(),
        })
    } else {
        None
    }
}

impl DnsModalState {
    fn sync_edit_visibility(&self) {
        let is_custom = *self.mode.borrow() == DnsMode::Custom;
        unsafe {
            let _ = ShowWindow(
                self.url_edit_hwnd,
                if is_custom {
                    SW_SHOW
                } else {
                    windows::Win32::UI::WindowsAndMessaging::SW_HIDE
                },
            );
            if is_custom {
                let _ = SetFocus(Some(self.url_edit_hwnd));
            }
        }
    }

    fn accept(&self) {
        let mode = self.mode.borrow().clone();
        let raw_tpl = if mode == DnsMode::Custom && !self.url_edit_hwnd.is_invalid() {
            let mut ubuf = [0_u16; 1024];
            let ulen = unsafe { GetWindowTextW(self.url_edit_hwnd, &mut ubuf) } as usize;
            String::from_utf16_lossy(&ubuf[..ulen]).trim().to_string()
        } else {
            String::new()
        };
        if let Err(err) = resolve_profile_dns_template(&mode, Some(&raw_tpl)) {
            *self.error_msg.borrow_mut() = Some(err);
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
            return;
        }
        *self.template.borrow_mut() = raw_tpl;
        *self.accepted.borrow_mut() = true;
        *self.done.borrow_mut() = true;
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

        unsafe {
            rt.SetDpi(dpi as f32, dpi as f32);
            let _ = rt.Resize(&windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                width: w_px,
                height: h_px,
            });
            rt.BeginDraw();
        }

        let pal = self.palette;
        let cur_mode = self.mode.borrow().clone();
        fill_rect(&rt, LogicalRect::new(0.0, 0.0, w_dip, h_dip), pal.surface_bg);

        draw_text(
            &rt,
            &self.factories.ui_12_bold,
            &format!("Profil: {}", self.profile_name),
            LogicalRect::new(18.0, 12.0, w_dip - 36.0, 20.0),
            pal.text_main,
            TextAlign::Left,
        );
        draw_text(
            &rt,
            &self.factories.ui_11,
            "Mode DNS",
            LogicalRect::new(18.0, 40.0, w_dip - 36.0, 18.0),
            pal.text_muted,
            TextAlign::Left,
        );

        for (idx, m) in DNS_MODES.iter().enumerate() {
            let r = dns_chip_rect(idx);
            let active = *m == cur_mode;
            fill_rounded(&rt, r, 8.0, if active { pal.accent } else { pal.panel_bg });
            if !active {
                draw_rounded(&rt, r, 8.0, 1.0, pal.border);
            }
            let fg = if active {
                if pal.is_dark {
                    crate::theme::d2d_rgb(17, 24, 39)
                } else {
                    crate::theme::d2d_rgb(255, 255, 255)
                }
            } else {
                pal.text_main
            };
            draw_text(&rt, &self.factories.ui_11, m.label(), r, fg, TextAlign::Center);
        }

        draw_text(
            &rt,
            &self.factories.ui_11,
            "Server DoH (https://...)",
            LogicalRect::new(18.0, 136.0, w_dip - 36.0, 18.0),
            pal.text_muted,
            TextAlign::Left,
        );
        let url_r = LogicalRect::new(18.0, 158.0, w_dip - 36.0, 34.0);
        fill_rounded(&rt, url_r, 8.0, pal.omnibox_bg);
        draw_rounded(&rt, url_r, 8.0, 1.0, pal.border);
        if cur_mode != DnsMode::Custom {
            let preview = cur_mode
                .preset_template()
                .unwrap_or("Mengikuti DNS sistem (Windows)");
            draw_text(
                &rt,
                &self.factories.ui_11,
                preview,
                LogicalRect::new(url_r.x + 8.0, url_r.y, url_r.w - 16.0, url_r.h),
                pal.text_muted,
                TextAlign::Left,
            );
        }

        draw_text(
            &rt,
            &self.factories.ui_11,
            "Berlaku pada tab baru atau saat refresh manual.",
            LogicalRect::new(18.0, 198.0, w_dip - 36.0, 18.0),
            pal.text_muted,
            TextAlign::Left,
        );

        if let Some(err) = self.error_msg.borrow().as_deref() {
            draw_text(
                &rt,
                &self.factories.ui_11,
                err,
                LogicalRect::new(18.0, 218.0, w_dip - 36.0, 20.0),
                pal.danger,
                TextAlign::Left,
            );
        }

        let cancel_r = LogicalRect::new(w_dip - 194.0, h_dip - 48.0, 80.0, 32.0);
        let ok_r = LogicalRect::new(w_dip - 106.0, h_dip - 48.0, 88.0, 32.0);
        fill_rounded(&rt, cancel_r, 8.0, pal.panel_bg);
        draw_rounded(&rt, cancel_r, 8.0, 1.0, pal.border);
        draw_text(&rt, &self.factories.ui_12, "Batal", cancel_r, pal.text_main, TextAlign::Center);

        fill_rounded(&rt, ok_r, 8.0, pal.accent);
        draw_text(
            &rt,
            &self.factories.ui_12_bold,
            "Simpan",
            ok_r,
            crate::theme::d2d_rgb(17, 24, 39),
            TextAlign::Center,
        );

        unsafe {
            if rt.EndDraw(None, None).is_err() {
                *self.rt.borrow_mut() = None;
            }
        }
    }
}

unsafe extern "system" fn dns_modal_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const DnsModalState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &*ptr;
    match msg {
        WM_CLOSE => {
            *st.done.borrow_mut() = true;
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut _);
            SetBkColor(hdc, st.palette.omnibox_bg_ref);
            SetTextColor(hdc, st.palette.text_main_ref);
            LRESULT(st.edit_brush.0 as isize)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            st.paint();
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if wparam.0 != hwnd.0 as usize || (lparam.0 & 0xFFFF) as u32 != HTCLIENT {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let w_dip = px_to_dip(rc.right - rc.left, dpi);
            let h_dip = px_to_dip(rc.bottom - rc.top, dpi);
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = ScreenToClient(hwnd, &mut pt);
            let px = px_to_dip(pt.x, dpi);
            let py = px_to_dip(pt.y, dpi);
            let on_btns = LogicalRect::new(w_dip - 194.0, h_dip - 48.0, 80.0, 32.0).contains(px, py)
                || LogicalRect::new(w_dip - 106.0, h_dip - 48.0, 88.0, 32.0).contains(px, py);
            let on_chip = (0..DNS_MODES.len()).any(|i| dns_chip_rect(i).contains(px, py));
            set_pointer_cursor(on_btns || on_chip);
            LRESULT(1)
        }
        WM_LBUTTONDOWN => {
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let w_dip = px_to_dip(rc.right - rc.left, dpi);
            let h_dip = px_to_dip(rc.bottom - rc.top, dpi);
            let pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let px = px_to_dip(pt.x, dpi);
            let py = px_to_dip(pt.y, dpi);

            if LogicalRect::new(w_dip - 194.0, h_dip - 48.0, 80.0, 32.0).contains(px, py) {
                *st.done.borrow_mut() = true;
                return LRESULT(0);
            }
            if LogicalRect::new(w_dip - 106.0, h_dip - 48.0, 88.0, 32.0).contains(px, py) {
                st.accept();
                return LRESULT(0);
            }
            for (idx, m) in DNS_MODES.iter().enumerate() {
                if dns_chip_rect(idx).contains(px, py) {
                    *st.mode.borrow_mut() = m.clone();
                    *st.error_msg.borrow_mut() = None;
                    st.sync_edit_visibility();
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_confirm_modal_height_for_multiline_warnings() {
        assert_eq!(
            estimate_confirm_modal_size("Hapus permanen profil?"),
            (400.0, 175.0)
        );
        let (w, h) = estimate_confirm_modal_size(
            "Baris 1\nBaris 2\nBaris 3\nBaris 4\nBaris 5\nBaris 6\nBaris 7\nBaris 8",
        );
        assert_eq!(w, 450.0);
        assert!(h >= 210.0 && h <= 380.0);
    }
}
