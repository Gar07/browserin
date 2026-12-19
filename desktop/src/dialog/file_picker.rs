use super::*;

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
    arrow_cursor, attach_silent_edit_subclass, dip_to_px, draw_line, draw_rounded, draw_text,
    fill_rect, fill_rounded, measure_wrapped_text_height, px_to_dip, set_pointer_cursor,
    D2dFactorySet, LogicalRect, TextAlign,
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

pub fn pick_open_html(owner: HWND) -> Option<PathBuf> {
    pick_open_file(
        owner,
        "Bookmark HTML (*.html;*.htm)\0*.html;*.htm\0All Files (*.*)\0*.*\0\0",
        "Impor Bookmark HTML\0",
    )
}

pub fn pick_open_torrent(owner: HWND) -> Option<PathBuf> {
    pick_open_file(
        owner,
        "Berkas Torrent (*.torrent)\0*.torrent\0All Files (*.*)\0*.*\0\0",
        "Pilih Berkas Torrent\0",
    )
}

fn pick_save_file(
    owner: HWND,
    default_name: &str,
    ext: &str,
    filter_str: &str,
    title_str: &str,
) -> Option<PathBuf> {
    let mut buf = vec![0_u16; 1024];
    let init: Vec<u16> = format!("{default_name}.{ext}").encode_utf16().collect();
    let copy_len = init.len().min(buf.len() - 1);
    buf[..copy_len].copy_from_slice(&init[..copy_len]);
    let filter: Vec<u16> = filter_str.encode_utf16().collect();
    let title: Vec<u16> = title_str.encode_utf16().collect();
    let def_ext: Vec<u16> = format!("{ext}\0").encode_utf16().collect();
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

pub fn pick_save_zip(owner: HWND, default_name: &str) -> Option<PathBuf> {
    pick_save_file(
        owner,
        default_name,
        "zip",
        "Browserin Profile (*.zip)\0*.zip\0\0",
        "Ekspor Profil Browserin\0",
    )
}

pub fn pick_save_html(owner: HWND, default_name: &str) -> Option<PathBuf> {
    pick_save_file(
        owner,
        default_name,
        "html",
        "Bookmark HTML (*.html)\0*.html\0\0",
        "Ekspor Bookmark HTML\0",
    )
}

