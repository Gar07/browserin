//! Native Win32/Direct2D quick modal dialogs (<= 2 inputs) & Windows Open/Save Zip pickers.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;

use roletab_core::mobile_sim::{parse_custom_coords_inputs, parse_custom_device_inputs};
use roletab_core::passwords::normalize_manual_password_origin;
use roletab_core::profile::{
    build_profile_proxy_url, resolve_profile_dns_template, DnsMode, ProxyMode,
};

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
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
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
    arrow_cursor, attach_silent_edit_subclass, dip_to_px, draw_rounded, draw_text, fill_rect,
    fill_rounded, px_to_dip, set_pointer_cursor, D2dFactorySet, LogicalRect, TextAlign,
};
use crate::icons::{draw_icon, IconKind};
use crate::theme::{parse_hex_color, ThemePalette};

fn pick_open_file(owner: HWND, filter_str: &str, title_str: &str) -> Option<PathBuf> {
    let mut buf = vec![0_u16; 1024];
    let filter: Vec<u16> = filter_str.encode_utf16().collect();
    let title: Vec<u16> = title_str.encode_utf16().collect();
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

pub fn pick_open_zip(owner: HWND) -> Option<PathBuf> {
    pick_open_file(
        owner,
        "Browserin Profile (*.zip)\0*.zip\0All Files (*.*)\0*.*\0\0",
        "Impor Profil Browserin\0",
    )
}

pub fn pick_open_torrent(owner: HWND) -> Option<PathBuf> {
    pick_open_file(
        owner,
        "Berkas Torrent (*.torrent)\0*.torrent\0All Files (*.*)\0*.*\0\0",
        "Pilih Berkas Torrent\0",
    )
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

fn dialog_outer_size_px(client_w_dip: f32, client_h_dip: f32, dpi: u32) -> (i32, i32) {
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: dip_to_px(client_w_dip, dpi),
        bottom: dip_to_px(client_h_dip, dpi),
    };
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE;
    unsafe {
        let _ = AdjustWindowRectExForDpi(&mut rc, style, false, WS_EX_DLGMODALFRAME, dpi);
    }
    (rc.right - rc.left, rc.bottom - rc.top)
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
            single_input: false,
            mask_inputs: false,
            single_hint: None,
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: String::new(),
            second_label: String::new(),
            empty_error: String::new(),
            initial_name: String::new(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: None,
        },
    )
    .is_some()
}

pub fn show_download_url_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    initial_url: &str,
    error_msg: Option<&str>,
) -> Option<(String, Option<String>)> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Unduh dari URL".into(),
            message: None,
            is_warning: false,
            confirm_label: "Mulai Unduh".into(),
            show_name_input: true,
            single_input: false,
            mask_inputs: false,
            single_hint: None,
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: "URL Unduhan (http / https)".into(),
            second_label: "Nama File (opsional)".into(),
            empty_error: "URL unduhan tidak boleh kosong.".into(),
            initial_name: initial_url.into(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| {
        let fname = if r.default_url.trim().is_empty() {
            None
        } else {
            Some(r.default_url.trim().to_string())
        };
        (r.name, fname)
    })
}

pub fn show_torrent_prompt_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    initial_input: &str,
    error_msg: Option<&str>,
) -> Option<String> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Unduh Torrent".into(),
            message: None,
            is_warning: false,
            confirm_label: "Mulai Unduh".into(),
            show_name_input: true,
            single_input: true,
            mask_inputs: false,
            single_hint: None,
            allow_torrent_file: true,
            allow_empty_confirm: false,
            first_label: "Link magnet:? / URL .torrent / Path file".into(),
            second_label: String::new(),
            empty_error: "Masukkan tautan magnet, URL, atau pilih berkas .torrent.".into(),
            initial_name: initial_input.into(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| r.name)
}

/// Quick modal for adding a domain to the Ad Blocker whitelist (silent single input).
pub fn show_adblock_whitelist_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    error_msg: Option<&str>,
) -> Option<String> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Tambah Whitelist".into(),
            message: None,
            is_warning: false,
            confirm_label: "Simpan".into(),
            show_name_input: true,
            single_input: true,
            mask_inputs: false,
            single_hint: Some("Subdomain ikut dikecualikan (contoh: staging.company.com).".into()),
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: "Nama Domain (contoh: example.com)".into(),
            second_label: String::new(),
            empty_error: "Domain whitelist tidak boleh kosong.".into(),
            initial_name: String::new(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| r.name)
}

/// Quick modal for entering a custom universal audio volume percentage (`0` - `100`).
pub fn show_custom_sound_volume_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    initial_val: &str,
    error_msg: Option<&str>,
) -> Option<String> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Volume Suara Custom".into(),
            message: None,
            is_warning: false,
            confirm_label: "Simpan".into(),
            show_name_input: true,
            single_input: true,
            mask_inputs: false,
            single_hint: Some("Masukkan angka bulat antara 0 (bisu) hingga 100 (%).".into()),
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: "Persentase Volume (0 - 100)".into(),
            second_label: String::new(),
            empty_error: "Volume suara wajib diisi (0-100).".into(),
            initial_name: initial_val.to_string(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| r.name)
}

/// Quick modal for configuring the global Torrent SOCKS5 proxy (empty saves as Direct).
pub fn show_torrent_proxy_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    initial_proxy: &str,
    error_msg: Option<&str>,
) -> Option<String> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Proxy Torrent (SOCKS5)".into(),
            message: None,
            is_warning: false,
            confirm_label: "Simpan".into(),
            show_name_input: true,
            single_input: true,
            mask_inputs: false,
            single_hint: Some("Saat SOCKS5 aktif, DHT torrent otomatis dimatikan.".into()),
            allow_torrent_file: false,
            allow_empty_confirm: true,
            first_label: "Alamat SOCKS5 (contoh: 127.0.0.1:1080, kosong = Direct)".into(),
            second_label: String::new(),
            empty_error: String::new(),
            initial_name: initial_proxy.into(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| r.name)
}

pub fn show_setup_browser_lock_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    error_msg: Option<&str>,
) -> Option<(String, String)> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Atur Sandi Browser".into(),
            message: None,
            is_warning: false,
            confirm_label: "Simpan".into(),
            show_name_input: true,
            single_input: false,
            mask_inputs: true,
            single_hint: None,
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: "Sandi Baru (min. 4 karakter)".into(),
            second_label: "Konfirmasi Sandi Baru".into(),
            empty_error: "Sandi browser tidak boleh kosong.".into(),
            initial_name: String::new(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| (r.name, r.default_url))
}

pub fn show_disable_browser_lock_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    error_msg: Option<&str>,
) -> Option<String> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Hapus Sandi Browser".into(),
            message: None,
            is_warning: false,
            confirm_label: "Hapus Sandi".into(),
            show_name_input: true,
            single_input: true,
            mask_inputs: true,
            single_hint: Some("Menonaktifkan kunci tidak menghapus kata sandi situs tersimpan.".into()),
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: "Masukkan Sandi Browser Saat Ini".into(),
            second_label: String::new(),
            empty_error: "Masukkan sandi browser saat ini.".into(),
            initial_name: String::new(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| r.name)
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
            single_input: false,
            mask_inputs: false,
            single_hint: None,
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: "Nama Profil".into(),
            second_label: "URL Default (opsional)".into(),
            empty_error: "Nama profil tidak boleh kosong.".into(),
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
    single_input: bool,
    mask_inputs: bool,
    single_hint: Option<String>,
    allow_torrent_file: bool,
    allow_empty_confirm: bool,
    first_label: String,
    second_label: String,
    empty_error: String,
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
        if spec.presets.is_empty() {
            (430.0_f32, 232.0_f32)
        } else {
            (400.0_f32, 320.0_f32)
        }
    } else if let Some(msg) = &spec.message {
        estimate_confirm_modal_size(msg)
    } else {
        (400.0_f32, 175.0_f32)
    };
    let (w_px, h_px) = dialog_outer_size_px(w_dip, h_dip, dpi);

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
        let mask_inputs = state.spec.borrow().mask_inputs;
        let mut style = WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32);
        if mask_inputs {
            style |= windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_PASSWORD as u32);
        }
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
        let single_input = state.spec.borrow().single_input;
        let url_edit = if single_input {
            HWND::default()
        } else {
            let url_w = HSTRING::from(state.spec.borrow().initial_default_url.as_str());
            unsafe {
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
            }
        };
        state_mut.edit_hwnd = edit;
        state_mut.url_edit_hwnd = url_edit;
        unsafe {
            SendMessageW(edit, WM_SETFONT, Some(WPARAM(edit_font.0 as usize)), Some(LPARAM(1)));
            attach_silent_edit_subclass(edit);
            if !url_edit.is_invalid() {
                SendMessageW(url_edit, WM_SETFONT, Some(WPARAM(edit_font.0 as usize)), Some(LPARAM(1)));
                attach_silent_edit_subclass(url_edit);
            }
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
        let trim_out = !state.spec.borrow().mask_inputs;
        let name_val = state.result_name.borrow().clone();
        let url_val = state.result_url.borrow().clone();
        Some(ProfileFormResult {
            name: if trim_out { name_val.trim().to_string() } else { name_val },
            color: state.spec.borrow().selected_color.clone(),
            default_url: if trim_out { url_val.trim().to_string() } else { url_val },
        })
    } else {
        None
    }
}

impl ModalState {
    fn accept(&self) {
        let mask_inputs = self.spec.borrow().mask_inputs;
        if !self.edit_hwnd.is_invalid() {
            let mut buf = [0_u16; 4096];
            let len = unsafe { GetWindowTextW(self.edit_hwnd, &mut buf) } as usize;
            let raw = String::from_utf16_lossy(&buf[..len]);
            let text = if mask_inputs { raw } else { raw.trim().to_string() };
            if text.trim().is_empty() && !self.spec.borrow().allow_empty_confirm {
                let err_txt = self.spec.borrow().empty_error.clone();
                self.spec.borrow_mut().error_msg = Some(err_txt);
                unsafe {
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
                return;
            }
            *self.result_name.borrow_mut() = text;
        }
        if !self.url_edit_hwnd.is_invalid() {
            let mut ubuf = [0_u16; 4096];
            let ulen = unsafe { GetWindowTextW(self.url_edit_hwnd, &mut ubuf) } as usize;
            let raw_u = String::from_utf16_lossy(&ubuf[..ulen]);
            *self.result_url.borrow_mut() = if mask_inputs { raw_u } else { raw_u.trim().to_string() };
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
                &spec.first_label,
                LogicalRect::new(18.0, 14.0, w_dip - 36.0, 20.0),
                pal.text_muted,
                TextAlign::Left,
            );
            let box_r = LogicalRect::new(18.0, 38.0, w_dip - 36.0, 34.0);
            fill_rounded(&rt, box_r, 8.0, pal.omnibox_bg);
            draw_rounded(&rt, box_r, 8.0, 1.0, pal.border);

            if spec.allow_torrent_file {
                let pick_r = LogicalRect::new(18.0, 88.0, 96.0, 30.0);
                fill_rounded(&rt, pick_r, 8.0, pal.panel_bg);
                draw_rounded(&rt, pick_r, 8.0, 1.0, pal.border);
                draw_text(&rt, &self.factories.ui_12, "Pilih File", pick_r, pal.text_main, TextAlign::Center);
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    "Atau pilih berkas .torrent lokal",
                    LogicalRect::new(124.0, 88.0, w_dip - 142.0, 30.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
            } else if spec.single_input {
                if let Some(hint) = &spec.single_hint {
                    draw_text(
                        &rt,
                        &self.factories.ui_11,
                        hint,
                        LogicalRect::new(18.0, 84.0, w_dip - 36.0, 22.0),
                        pal.text_muted,
                        TextAlign::Left,
                    );
                }
            } else {
                draw_text(
                    &rt,
                    &self.factories.ui_11,
                    &spec.second_label,
                    LogicalRect::new(18.0, 79.0, w_dip - 36.0, 20.0),
                    pal.text_muted,
                    TextAlign::Left,
                );
                let url_r = LogicalRect::new(18.0, 102.0, w_dip - 36.0, 34.0);
                fill_rounded(&rt, url_r, 8.0, pal.omnibox_bg);
                draw_rounded(&rt, url_r, 8.0, 1.0, pal.border);
            }

            if !spec.presets.is_empty() {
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
            crate::theme::contrast_fg(pal.accent),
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
            let on_pick = st.spec.borrow().allow_torrent_file
                && LogicalRect::new(18.0, 88.0, 96.0, 30.0).contains(px, py);
            set_pointer_cursor(on_btns || on_swatch || on_pick);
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
            if st.spec.borrow().allow_torrent_file
                && LogicalRect::new(18.0, 88.0, 96.0, 30.0).contains(px, py)
            {
                if let Some(p) = pick_open_torrent(hwnd) {
                    let path_w = HSTRING::from(p.display().to_string());
                    unsafe {
                        let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(
                            st.edit_hwnd,
                            &path_w,
                        );
                        let _ = SetFocus(Some(st.edit_hwnd));
                    }
                    st.spec.borrow_mut().error_msg = None;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                return LRESULT(0);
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

#[derive(Clone, PartialEq, Eq)]
enum ThreeFieldMode {
    Credential { profile_name: String },
    ChangeBrowserLock,
    MobileCustomDevice,
    MobileCustomCoords,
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
    mode: ThreeFieldMode,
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
    run_three_field_modal(
        owner,
        factories,
        palette,
        ThreeFieldMode::Credential {
            profile_name: profile_name.to_string(),
        },
        &format!("Tambah Akun - {profile_name}"),
        initial_origin,
        initial_user,
        "",
        error_msg,
    )
}

/// Focused 3-input dialog (`Sandi Lama`, `Sandi Baru`, `Konfirmasi`) for changing Browser Password.
pub fn show_change_browser_lock_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    error_msg: Option<&str>,
) -> Option<(String, String, String)> {
    run_three_field_modal(
        owner,
        factories,
        palette,
        ThreeFieldMode::ChangeBrowserLock,
        "Ubah Sandi Browser",
        "",
        "",
        "",
        error_msg,
    )
    .map(|r| (r.origin, r.username, r.password))
}

/// Focused 3-input dialog (`Width`, `Height`, `DPR`) for Custom Mobile Device viewport.
pub fn show_mobile_custom_device_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    init_w: u32,
    init_h: u32,
    init_dpr: f32,
) -> Option<(u32, u32, f32)> {
    let res = run_three_field_modal(
        owner,
        factories,
        palette,
        ThreeFieldMode::MobileCustomDevice,
        "Ukuran Perangkat Custom",
        &init_w.to_string(),
        &init_h.to_string(),
        &format!("{init_dpr:.2}"),
        None,
    )?;
    parse_custom_device_inputs(&res.origin, &res.username, &res.password).ok()
}

/// Focused 3-input dialog (`Latitude`, `Longitude`, `Accuracy`) for Custom GPS Coordinates.
pub fn show_mobile_custom_coords_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    init_lat: f64,
    init_lon: f64,
    init_acc: f64,
) -> Option<(f64, f64, f64)> {
    let res = run_three_field_modal(
        owner,
        factories,
        palette,
        ThreeFieldMode::MobileCustomCoords,
        "Koordinat GPS Custom",
        &format!("{init_lat:.6}"),
        &format!("{init_lon:.6}"),
        &format!("{}", init_acc.round() as i64),
        None,
    )?;
    parse_custom_coords_inputs(&res.origin, &res.username, &res.password).ok()
}

#[allow(clippy::too_many_arguments)]
fn run_three_field_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    mode: ThreeFieldMode,
    window_title: &str,
    initial_origin: &str,
    initial_user: &str,
    initial_pass: &str,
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
    let (w_px, h_px) = dialog_outer_size_px(w_dip, h_dip, dpi);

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
        mode: mode.clone(),
        error_msg: RefCell::new(error_msg.map(str::to_string)),
        done: RefCell::new(false),
        accepted: RefCell::new(false),
        out_origin: RefCell::new(String::new()),
        out_user: RefCell::new(String::new()),
        out_pass: RefCell::new(String::new()),
    });

    let title_w = HSTRING::from(window_title);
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
    let mask_all = mode == ThreeFieldMode::ChangeBrowserLock;
    let first_style = if mask_all { pw_style } else { base_style };
    let third_style = match mode {
        ThreeFieldMode::Credential { .. } | ThreeFieldMode::ChangeBrowserLock => pw_style,
        ThreeFieldMode::MobileCustomDevice | ThreeFieldMode::MobileCustomCoords => base_style,
    };
    let orig_w = HSTRING::from(initial_origin);
    let user_w = HSTRING::from(initial_user);
    let pass_w = HSTRING::from(initial_pass);
    let orig_h = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            &orig_w,
            first_style,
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
            first_style,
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
            &pass_w,
            third_style,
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
            attach_silent_edit_subclass(ed);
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
        if self.mode == ThreeFieldMode::MobileCustomDevice {
            let f1 = raw_origin;
            let f2 = read_cred_edit(self.user_hwnd);
            let f3 = read_cred_edit(self.pass_hwnd);
            if let Err(err) = parse_custom_device_inputs(&f1, &f2, &f3) {
                *self.error_msg.borrow_mut() = Some(err);
                unsafe {
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
                return;
            }
            *self.out_origin.borrow_mut() = f1;
            *self.out_user.borrow_mut() = f2;
            *self.out_pass.borrow_mut() = f3;
            *self.accepted.borrow_mut() = true;
            *self.done.borrow_mut() = true;
            return;
        }
        if self.mode == ThreeFieldMode::MobileCustomCoords {
            let f1 = raw_origin;
            let f2 = read_cred_edit(self.user_hwnd);
            let f3 = read_cred_edit(self.pass_hwnd);
            if let Err(err) = parse_custom_coords_inputs(&f1, &f2, &f3) {
                *self.error_msg.borrow_mut() = Some(err);
                unsafe {
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
                return;
            }
            *self.out_origin.borrow_mut() = f1;
            *self.out_user.borrow_mut() = f2;
            *self.out_pass.borrow_mut() = f3;
            *self.accepted.borrow_mut() = true;
            *self.done.borrow_mut() = true;
            return;
        }
        if self.mode == ThreeFieldMode::ChangeBrowserLock {
            let new_pw = read_cred_edit(self.user_hwnd);
            let confirm_pw = read_cred_edit(self.pass_hwnd);
            if raw_origin.trim().is_empty() || new_pw.trim().is_empty() || confirm_pw.trim().is_empty() {
                *self.error_msg.borrow_mut() = Some("Semua kolom sandi wajib diisi.".into());
                unsafe {
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
                return;
            }
            *self.out_origin.borrow_mut() = raw_origin;
            *self.out_user.borrow_mut() = new_pw;
            *self.out_pass.borrow_mut() = confirm_pw;
            *self.accepted.borrow_mut() = true;
            *self.done.borrow_mut() = true;
            return;
        }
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
        let (header_lbl, fields) = match &self.mode {
            ThreeFieldMode::Credential { profile_name } => (
                format!("Profil: {profile_name}"),
                [
                    ("URL Situs (https://...)", 32.0_f32, 52.0_f32),
                    ("Username / Email", 92.0, 112.0),
                    ("Kata Sandi", 152.0, 172.0),
                ],
            ),
            ThreeFieldMode::ChangeBrowserLock => (
                "Verifikasi sandi lama untuk memperbarui".to_string(),
                [
                    ("Sandi Saat Ini", 32.0_f32, 52.0_f32),
                    ("Sandi Baru (min. 4 karakter)", 92.0, 112.0),
                    ("Konfirmasi Sandi Baru", 152.0, 172.0),
                ],
            ),
            ThreeFieldMode::MobileCustomDevice => (
                "Dimensi logis viewport mobile".to_string(),
                [
                    ("Width (240..1600 px)", 32.0_f32, 52.0_f32),
                    ("Height (320..2400 px)", 92.0, 112.0),
                    ("Device Pixel Ratio (1.0..4.0)", 152.0, 172.0),
                ],
            ),
            ThreeFieldMode::MobileCustomCoords => (
                "Koordinat GPS Web Geolocation API".to_string(),
                [
                    ("Latitude (-90.0..90.0)", 32.0_f32, 52.0_f32),
                    ("Longitude (-180.0..180.0)", 92.0, 112.0),
                    ("Accuracy (1..5000 meter)", 152.0, 172.0),
                ],
            ),
        };
        draw_text(
            &rt,
            &self.factories.ui_12_bold,
            &header_lbl,
            LogicalRect::new(18.0, 10.0, w_dip - 36.0, 20.0),
            pal.text_main,
            TextAlign::Left,
        );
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
            crate::theme::contrast_fg(pal.accent),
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

#[derive(Clone, Debug)]
pub struct ProxyModalResult {
    pub mode: ProxyMode,
    pub address: String,
}

const DNS_MODES: [DnsMode; 6] = [
    DnsMode::System,
    DnsMode::Cloudflare,
    DnsMode::Google,
    DnsMode::Quad9,
    DnsMode::AdGuard,
    DnsMode::Custom,
];

const PROXY_MODES: [ProxyMode; 3] = [ProxyMode::Direct, ProxyMode::Http, ProxyMode::Socks5];

struct ChipOption {
    label: String,
    preview: Option<String>,
    shows_edit: bool,
}

struct ChipModalSpec {
    title: String,
    profile_name: String,
    mode_heading: String,
    input_heading: String,
    hint_text: String,
    options: Vec<ChipOption>,
    as_radio: bool,
    initial_selected: usize,
    initial_input: String,
    error_msg: Option<String>,
    validate: Box<dyn Fn(usize, &str) -> Result<(), String>>,
}

fn chip_item_rect(idx: usize, w_dip: f32) -> LogicalRect {
    let col = (idx % 3) as f32;
    let row = (idx / 3) as f32;
    let col_gap = 12.0_f32;
    let col_w = ((w_dip - 36.0 - 2.0 * col_gap) / 3.0).max(80.0);
    LogicalRect::new(18.0 + col * (col_w + col_gap), 62.0 + row * 36.0, col_w, 28.0)
}

struct ChipModalState {
    hwnd: HWND,
    url_edit_hwnd: HWND,
    edit_brush: HBRUSH,
    factories: Rc<D2dFactorySet>,
    rt: RefCell<Option<ID2D1HwndRenderTarget>>,
    palette: ThemePalette,
    spec: ChipModalSpec,
    selected_idx: RefCell<usize>,
    input_value: RefCell<String>,
    error_msg: RefCell<Option<String>>,
    done: RefCell<bool>,
    accepted: RefCell<bool>,
}

static REG_CHIP_MODAL: OnceLock<()> = OnceLock::new();

impl ChipModalState {
    fn input_top(&self) -> f32 {
        let rows = ((self.spec.options.len() + 2) / 3).max(1) as f32;
        62.0 + rows * 36.0 + 24.0
    }

    fn sync_edit_visibility(&self) {
        let idx = *self.selected_idx.borrow();
        let show = self.spec.options.get(idx).is_some_and(|o| o.shows_edit);
        unsafe {
            let _ = ShowWindow(
                self.url_edit_hwnd,
                if show {
                    SW_SHOW
                } else {
                    windows::Win32::UI::WindowsAndMessaging::SW_HIDE
                },
            );
            if show {
                let _ = SetFocus(Some(self.url_edit_hwnd));
            }
        }
    }

    fn accept(&self) {
        let idx = *self.selected_idx.borrow();
        let show = self.spec.options.get(idx).is_some_and(|o| o.shows_edit);
        let raw_val = if show && !self.url_edit_hwnd.is_invalid() {
            let mut ubuf = [0_u16; 1024];
            let ulen = unsafe { GetWindowTextW(self.url_edit_hwnd, &mut ubuf) } as usize;
            String::from_utf16_lossy(&ubuf[..ulen]).trim().to_string()
        } else {
            String::new()
        };
        if let Err(err) = (self.spec.validate)(idx, &raw_val) {
            *self.error_msg.borrow_mut() = Some(err);
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
            return;
        }
        *self.input_value.borrow_mut() = raw_val;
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
        let cur_idx = *self.selected_idx.borrow();
        fill_rect(&rt, LogicalRect::new(0.0, 0.0, w_dip, h_dip), pal.surface_bg);

        draw_text(
            &rt,
            &self.factories.ui_12_bold,
            &format!("Profil: {}", self.spec.profile_name),
            LogicalRect::new(18.0, 12.0, w_dip - 36.0, 20.0),
            pal.text_main,
            TextAlign::Left,
        );
        draw_text(
            &rt,
            &self.factories.ui_11,
            &self.spec.mode_heading,
            LogicalRect::new(18.0, 40.0, w_dip - 36.0, 18.0),
            pal.text_muted,
            TextAlign::Left,
        );

        for (idx, opt) in self.spec.options.iter().enumerate() {
            let r = chip_item_rect(idx, w_dip);
            let active = idx == cur_idx;
            if self.spec.as_radio {
                let circle_r = LogicalRect::new(r.x, r.y + (r.h - 16.0) * 0.5, 16.0, 16.0);
                draw_rounded(
                    &rt,
                    circle_r,
                    8.0,
                    1.5,
                    if active { pal.accent } else { pal.border },
                );
                if active {
                    let dot_r = LogicalRect::new(circle_r.x + 4.0, circle_r.y + 4.0, 8.0, 8.0);
                    fill_rounded(&rt, dot_r, 4.0, pal.accent);
                }
                let lbl_r = LogicalRect::new(circle_r.x + 24.0, r.y, (r.w - 24.0).max(20.0), r.h);
                let fmt = if active {
                    &self.factories.ui_12_bold
                } else {
                    &self.factories.ui_12
                };
                draw_text(&rt, fmt, &opt.label, lbl_r, pal.text_main, TextAlign::Left);
            } else {
                fill_rounded(&rt, r, 8.0, if active { pal.accent } else { pal.panel_bg });
                if !active {
                    draw_rounded(&rt, r, 8.0, 1.0, pal.border);
                }
                let fg = if active {
                    crate::theme::contrast_fg(pal.accent)
                } else {
                    pal.text_main
                };
                draw_text(&rt, &self.factories.ui_11, &opt.label, r, fg, TextAlign::Center);
            }
        }

        let inp_y = self.input_top();
        draw_text(
            &rt,
            &self.factories.ui_11,
            &self.spec.input_heading,
            LogicalRect::new(18.0, inp_y - 22.0, w_dip - 36.0, 18.0),
            pal.text_muted,
            TextAlign::Left,
        );
        let url_r = LogicalRect::new(18.0, inp_y, w_dip - 36.0, 34.0);
        fill_rounded(&rt, url_r, 8.0, pal.omnibox_bg);
        draw_rounded(&rt, url_r, 8.0, 1.0, pal.border);
        if let Some(opt) = self.spec.options.get(cur_idx) {
            if !opt.shows_edit {
                if let Some(preview) = opt.preview.as_deref() {
                    draw_text(
                        &rt,
                        &self.factories.ui_11,
                        preview,
                        LogicalRect::new(url_r.x + 10.0, url_r.y, url_r.w - 20.0, url_r.h),
                        pal.text_muted,
                        TextAlign::Left,
                    );
                }
            }
        }

        draw_text(
            &rt,
            &self.factories.ui_11,
            &self.spec.hint_text,
            LogicalRect::new(18.0, inp_y + 42.0, w_dip - 36.0, 18.0),
            pal.text_muted,
            TextAlign::Left,
        );

        if let Some(err) = self.error_msg.borrow().as_deref() {
            draw_text(
                &rt,
                &self.factories.ui_11,
                err,
                LogicalRect::new(18.0, inp_y + 62.0, w_dip - 36.0, 20.0),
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
            crate::theme::contrast_fg(pal.accent),
            TextAlign::Center,
        );

        unsafe {
            if rt.EndDraw(None, None).is_err() {
                *self.rt.borrow_mut() = None;
            }
        }
    }
}

fn run_chip_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    spec: ChipModalSpec,
) -> Option<(usize, String)> {
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None).unwrap_or_default().into() };
    REG_CHIP_MODAL.get_or_init(|| unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(chip_modal_wnd_proc),
            hInstance: hinst,
            hCursor: arrow_cursor(),
            lpszClassName: w!("BrowserinChipModalClass"),
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });

    let rows = ((spec.options.len() + 2) / 3).max(1) as f32;
    let dpi = unsafe { GetDpiForWindow(owner) }.max(96);
    let w_dip = 420.0_f32;
    let h_dip = 62.0 + rows * 36.0 + 166.0;
    let (w_px, h_px) = dialog_outer_size_px(w_dip, h_dip, dpi);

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

    let init_idx = spec.initial_selected.min(spec.options.len().saturating_sub(1));
    let init_show = spec.options.get(init_idx).is_some_and(|o| o.shows_edit);
    let init_input = spec.initial_input.clone();
    let title_w = HSTRING::from(spec.title.as_str());
    let init_err = spec.error_msg.clone();

    let state = Rc::new(ChipModalState {
        hwnd: HWND::default(),
        url_edit_hwnd: HWND::default(),
        edit_brush,
        factories,
        rt: RefCell::new(None),
        palette,
        spec,
        selected_idx: RefCell::new(init_idx),
        input_value: RefCell::new(init_input.clone()),
        error_msg: RefCell::new(init_err),
        done: RefCell::new(false),
        accepted: RefCell::new(false),
    });

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            w!("BrowserinChipModalClass"),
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
    let state_mut = unsafe { &mut *(raw_ptr as *mut ChipModalState) };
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
    let inp_y = state.input_top();
    let init_w = HSTRING::from(init_input.as_str());
    let url_edit = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            &init_w,
            style,
            dip_to_px(26.0, dpi),
            dip_to_px(inp_y + 8.0, dpi),
            dip_to_px(w_dip - 52.0, dpi),
            dip_to_px(18.0, dpi),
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
        attach_silent_edit_subclass(url_edit);
        if init_show {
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
        Some((*state.selected_idx.borrow(), state.input_value.borrow().clone()))
    } else {
        None
    }
}

unsafe extern "system" fn chip_modal_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const ChipModalState;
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
            let on_chip = (0..st.spec.options.len()).any(|i| chip_item_rect(i, w_dip).contains(px, py));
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
            for idx in 0..st.spec.options.len() {
                if chip_item_rect(idx, w_dip).contains(px, py) {
                    *st.selected_idx.borrow_mut() = idx;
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
    let init_idx = DNS_MODES.iter().position(|m| *m == initial_mode).unwrap_or(0);
    let options = DNS_MODES
        .iter()
        .map(|m| ChipOption {
            label: m.label().to_string(),
            preview: Some(
                m.preset_template()
                    .unwrap_or("Mengikuti DNS sistem (Windows)")
                    .to_string(),
            ),
            shows_edit: *m == DnsMode::Custom,
        })
        .collect();
    let spec = ChipModalSpec {
        title: format!("Atur DNS - {profile_name}"),
        profile_name: profile_name.to_string(),
        mode_heading: "Mode DNS".into(),
        input_heading: "Server DoH (https://...)".into(),
        hint_text: "Berlaku pada tab baru atau saat refresh manual.".into(),
        options,
        as_radio: false,
        initial_selected: init_idx,
        initial_input: initial_template.to_string(),
        error_msg: error_msg.map(str::to_string),
        validate: Box::new(|idx, txt| {
            resolve_profile_dns_template(&DNS_MODES[idx], Some(txt)).map(|_| ())
        }),
    };
    run_chip_modal(owner, factories, palette, spec).map(|(idx, template)| DnsModalResult {
        mode: DNS_MODES[idx].clone(),
        template,
    })
}

/// Displays a focused per-profile Proxy configuration dialog (`Direct`, `HTTP`, `SOCKS5`).
pub fn show_profile_proxy_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    profile_name: &str,
    initial_mode: ProxyMode,
    initial_address: &str,
    error_msg: Option<&str>,
) -> Option<ProxyModalResult> {
    let init_idx = PROXY_MODES.iter().position(|m| *m == initial_mode).unwrap_or(0);
    let options = vec![
        ChipOption {
            label: "Direct".into(),
            preview: Some("Koneksi langsung tanpa proxy".into()),
            shows_edit: false,
        },
        ChipOption {
            label: "HTTP".into(),
            preview: None,
            shows_edit: true,
        },
        ChipOption {
            label: "SOCKS5".into(),
            preview: None,
            shows_edit: true,
        },
    ];
    let spec = ChipModalSpec {
        title: format!("Atur Proxy - {profile_name}"),
        profile_name: profile_name.to_string(),
        mode_heading: "Mode Proxy".into(),
        input_heading: "Alamat Proxy (host:port)".into(),
        hint_text: "Berlaku pada tab baru atau saat refresh manual.".into(),
        options,
        as_radio: true,
        initial_selected: init_idx,
        initial_input: initial_address.to_string(),
        error_msg: error_msg.map(str::to_string),
        validate: Box::new(|idx, txt| {
            build_profile_proxy_url(&PROXY_MODES[idx], Some(txt)).map(|_| ())
        }),
    };
    run_chip_modal(owner, factories, palette, spec).map(|(idx, address)| ProxyModalResult {
        mode: PROXY_MODES[idx].clone(),
        address,
    })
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
