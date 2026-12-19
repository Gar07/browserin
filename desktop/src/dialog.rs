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
use windows::Win32::UI::Controls::EM_SETSEL;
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
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WM_SETCURSOR, WM_SETFONT,
    WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_EX_DLGMODALFRAME, WS_POPUP, WS_SYSMENU, WS_TABSTOP,
    WS_VISIBLE,
};
use crate::d2d::{
    arrow_cursor, attach_silent_edit_subclass, dip_to_px, draw_line, draw_rounded, draw_text,
    fill_rect, fill_rounded, measure_wrapped_text_height, px_to_dip, set_pointer_cursor,
    D2dFactorySet, LogicalRect, TextAlign,
};
use crate::icons::{draw_icon, IconKind};
use crate::theme::{parse_hex_color, ThemePalette};

mod bookmark;
mod bookmark_show;
mod chip;
mod chip_run;
mod confirm;
mod confirm_forms;
mod credential;
mod credential_state;
mod file_picker;
mod modal;
mod modal_state;

pub use file_picker::{
    pick_folder, pick_open_html, pick_open_torrent, pick_open_zip, pick_save_html, pick_save_zip,
};
pub use confirm::{
    estimate_confirm_modal_size, show_confirm_modal, show_torrent_confirm_modal,
    show_warning_confirm_modal, ProfileFormResult, TorrentConfirmChoice,
};
pub use confirm_forms::{
    show_adblock_whitelist_modal, show_custom_sound_volume_modal,
    show_disable_browser_lock_modal, show_download_url_modal,
    show_export_profile_passphrase_modal, show_import_profile_passphrase_modal,
    show_profile_form_modal, show_setup_browser_lock_modal, show_torrent_prompt_modal,
    show_torrent_proxy_modal,
};
pub use credential::{
    show_change_browser_lock_modal, show_credential_modal, show_mobile_custom_coords_modal,
    show_mobile_custom_device_modal, CredentialModalResult,
};
pub use chip::{DnsModalResult, ProxyModalResult};
pub use chip_run::{show_profile_dns_modal, show_profile_proxy_modal};
pub use bookmark::{BookmarkModalOutcome, BookmarkTargetOption};
pub use bookmark_show::show_bookmark_modal;

#[cfg(test)]
use confirm::{compute_confirm_message_layout, confirm_modal_button_rects};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_confirm_modal_height_for_multiline_warnings() {
        assert_eq!(
            estimate_confirm_modal_size("Hapus permanen profil?"),
            (420.0, 152.0)
        );
        let (w, h) = estimate_confirm_modal_size(
            "Baris 1\nBaris 2\nBaris 3\nBaris 4\nBaris 5\nBaris 6\nBaris 7\nBaris 8",
        );
        assert_eq!(w, 450.0);
        assert!((180.0..=420.0).contains(&h));
    }

    #[test]
    fn confirm_message_layout_aligns_icon_and_text_optically_without_overlap() {
        let one_line = compute_confirm_message_layout(420.0, 152.0, 18.0);
        let icon_mid_y = one_line.icon_box.y + one_line.icon_box.h * 0.5;
        let text_mid_y = one_line.text_box.y + 9.0;
        assert!((icon_mid_y - text_mid_y).abs() <= 2.0);
        assert!(one_line.icon_box.x + one_line.icon_box.w + 12.0 <= one_line.text_box.x);
        assert!(one_line.text_box.y + one_line.text_box.h <= 152.0 - 60.0);

        let multi = compute_confirm_message_layout(456.0, 260.0, 96.0);
        assert_eq!(multi.text_box.y, multi.icon_box.y + 6.0);
        assert!(multi.text_box.h >= 96.0);
    }

    #[test]
    fn torrent_confirm_three_button_rects_never_overlap_and_fit_width() {
        let (cancel_r, sec_r, ok_r) = confirm_modal_button_rects(456.0, 220.0, true);
        let sec_r = sec_r.expect("3-button confirm modal must expose secondary rect");
        assert!(cancel_r.x >= 18.0);
        assert!(cancel_r.x + cancel_r.w + 8.0 <= sec_r.x + 0.01);
        assert!(sec_r.x + sec_r.w + 8.0 <= ok_r.x + 0.01);
        assert!(ok_r.x + ok_r.w <= 456.0 - 18.0 + 0.01);

        let (c2, s2, o2) = confirm_modal_button_rects(420.0, 152.0, false);
        assert!(s2.is_none());
        assert!(c2.x + c2.w + 7.9 < o2.x);
        assert!(o2.x + o2.w <= 420.0 - 18.0 + 0.01);
    }
}
