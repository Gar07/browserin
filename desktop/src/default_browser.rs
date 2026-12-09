//! Per-user Windows `HKCU` Default Browser registration (`RegisteredApplications`,
//! `Capabilities`, `BrowserinHTML` ProgId), live `UserChoice` status inspection,
//! and launcher for `ms-settings:defaultapps`.

use std::path::Path;

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE,
    KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::UI::Shell::{SHChangeNotify, ShellExecuteW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::{APP_NAME, FORK_PREVIEW};

const PROG_ID: &str = if FORK_PREVIEW { "Gar07BrowserinPreviewHTML" } else { "BrowserinHTML" };
const APP_KEY: &str = if FORK_PREVIEW { "Gar07BrowserinPreview" } else { "Browserin" };

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DefaultBrowserStatus {
    NotRegistered,
    RegisteredNotDefault,
    Default,
}

impl DefaultBrowserStatus {
    pub fn is_registered(self) -> bool {
        !matches!(self, Self::NotRegistered)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Browser Default",
            Self::RegisteredNotDefault => "Terdaftar (Belum Default)",
            Self::NotRegistered => "Belum Terdaftar",
        }
    }
}

struct RegistryLayout {
    registered_apps: String,
    app_root: String,
    capabilities: String,
    prog_id_class: String,
    url_user_choice_http: String,
    url_user_choice_https: String,
}

impl RegistryLayout {
    fn production() -> Self {
        Self {
            registered_apps: r"Software\RegisteredApplications".to_string(),
            app_root: format!(r"Software\{APP_KEY}"),
            capabilities: format!(r"Software\{APP_KEY}\Capabilities"),
            prog_id_class: format!(r"Software\Classes\{PROG_ID}"),
            url_user_choice_http:
                r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http\UserChoice"
                    .to_string(),
            url_user_choice_https:
                r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice"
                    .to_string(),
        }
    }

    #[cfg(test)]
    fn for_test(prefix: &str) -> Self {
        Self {
            registered_apps: format!(r"{prefix}\RegisteredApplications"),
            app_root: format!(r"{prefix}\Browserin"),
            capabilities: format!(r"{prefix}\Browserin\Capabilities"),
            prog_id_class: format!(r"{prefix}\Classes\{PROG_ID}"),
            url_user_choice_http: format!(r"{prefix}\UserChoice\http"),
            url_user_choice_https: format!(r"{prefix}\UserChoice\https"),
        }
    }
}

fn to_wide_sz_bytes(s: &str) -> Vec<u8> {
    let mut wide: Vec<u16> = s.encode_utf16().collect();
    wide.push(0);
    wide.into_iter().flat_map(u16::to_le_bytes).collect()
}

fn write_reg_sz(subkey: &str, value_name: Option<&str>, data: &str) -> Result<(), String> {
    let subkey_w = HSTRING::from(subkey);
    let mut hkey = HKEY::default();
    let err = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &subkey_w,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if err != ERROR_SUCCESS {
        return Err(format!("Gagal membuka kunci Registry {subkey}: {err:?}"));
    }
    let val_w = value_name.map(HSTRING::from);
    let bytes = to_wide_sz_bytes(data);
    let set_err = unsafe {
        RegSetValueExW(
            hkey,
            val_w.as_ref().map(|h| PCWSTR(h.as_ptr())).unwrap_or(PCWSTR::null()),
            None,
            REG_SZ,
            Some(&bytes),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if set_err != ERROR_SUCCESS {
        return Err(format!("Gagal menulis nilai Registry {subkey}: {set_err:?}"));
    }
    Ok(())
}

fn read_reg_sz(subkey: &str, value_name: Option<&str>) -> Option<String> {
    let subkey_w = HSTRING::from(subkey);
    let mut hkey = HKEY::default();
    let err = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &subkey_w, None, KEY_READ, &mut hkey) };
    if err != ERROR_SUCCESS {
        return None;
    }
    let val_w = value_name.map(HSTRING::from);
    let val_ptr = val_w.as_ref().map(|h| PCWSTR(h.as_ptr())).unwrap_or(PCWSTR::null());
    let mut bytes_len: u32 = 0;
    let q1 = unsafe { RegQueryValueExW(hkey, val_ptr, None, None, None, Some(&mut bytes_len)) };
    if q1 != ERROR_SUCCESS || bytes_len < 2 {
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        return None;
    }
    let mut buf = vec![0_u8; bytes_len as usize];
    let q2 = unsafe {
        RegQueryValueExW(
            hkey,
            val_ptr,
            None,
            None,
            Some(buf.as_mut_ptr()),
            Some(&mut bytes_len),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if q2 != ERROR_SUCCESS {
        return None;
    }
    let u16s: Vec<u16> = buf[..(bytes_len as usize).min(buf.len())]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&wch| wch != 0)
        .collect();
    Some(String::from_utf16_lossy(&u16s))
}

fn delete_reg_tree(subkey: &str) -> Result<(), String> {
    let subkey_w = HSTRING::from(subkey);
    let err = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &subkey_w) };
    if err != ERROR_SUCCESS && err != ERROR_FILE_NOT_FOUND {
        return Err(format!("Gagal menghapus kunci Registry {subkey}: {err:?}"));
    }
    Ok(())
}

fn delete_reg_value(subkey: &str, value_name: &str) -> Result<(), String> {
    let subkey_w = HSTRING::from(subkey);
    let mut hkey = HKEY::default();
    let err = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &subkey_w, None, KEY_SET_VALUE, &mut hkey) };
    if err == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    if err != ERROR_SUCCESS {
        return Err(format!("Gagal membuka Registry {subkey}: {err:?}"));
    }
    let val_w = HSTRING::from(value_name);
    let del_err = unsafe { RegDeleteValueW(hkey, &val_w) };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if del_err != ERROR_SUCCESS && del_err != ERROR_FILE_NOT_FOUND {
        return Err(format!("Gagal menghapus nilai Registry {value_name}: {del_err:?}"));
    }
    Ok(())
}

fn register_with_layout(layout: &RegistryLayout, exe_path: &Path) -> Result<(), String> {
    let exe_str = exe_path.display().to_string();
    let icon_val = format!("\"{exe_str}\",0");
    let open_cmd = format!("\"{exe_str}\" \"%1\"");

    write_reg_sz(&layout.registered_apps, Some(APP_NAME), &layout.capabilities)?;
    write_reg_sz(&layout.capabilities, Some("ApplicationName"), APP_NAME)?;
    write_reg_sz(
        &layout.capabilities,
        Some("ApplicationDescription"),
        "Browserin Multi-Role & Dual-View Browser",
    )?;
    write_reg_sz(&layout.capabilities, Some("ApplicationIcon"), &icon_val)?;

    let url_assoc = format!(r"{}\URLAssociations", layout.capabilities);
    write_reg_sz(&url_assoc, Some("http"), PROG_ID)?;
    write_reg_sz(&url_assoc, Some("https"), PROG_ID)?;

    let file_assoc = format!(r"{}\FileAssociations", layout.capabilities);
    write_reg_sz(&file_assoc, Some(".htm"), PROG_ID)?;
    write_reg_sz(&file_assoc, Some(".html"), PROG_ID)?;
    write_reg_sz(&file_assoc, Some(".pdf"), PROG_ID)?;

    write_reg_sz(&layout.prog_id_class, None, "Browserin HTML Document")?;
    write_reg_sz(&layout.prog_id_class, Some("URL Protocol"), "")?;
    write_reg_sz(&format!(r"{}\DefaultIcon", layout.prog_id_class), None, &icon_val)?;
    write_reg_sz(&format!(r"{}\shell\open\command", layout.prog_id_class), None, &open_cmd)?;
    Ok(())
}

fn unregister_with_layout(layout: &RegistryLayout) -> Result<(), String> {
    delete_reg_value(&layout.registered_apps, APP_NAME)?;
    delete_reg_tree(&layout.app_root)?;
    delete_reg_tree(&layout.prog_id_class)?;
    Ok(())
}

fn query_status_with_layout(layout: &RegistryLayout) -> DefaultBrowserStatus {
    let reg_cap = read_reg_sz(&layout.registered_apps, Some(APP_NAME));
    let cap_name = read_reg_sz(&layout.capabilities, Some("ApplicationName"));
    let cmd = read_reg_sz(&format!(r"{}\shell\open\command", layout.prog_id_class), None);
    let registered = reg_cap
        .as_deref()
        .is_some_and(|v| v.eq_ignore_ascii_case(&layout.capabilities))
        && cap_name.as_deref() == Some(APP_NAME)
        && cmd.as_deref().is_some_and(|c| !c.trim().is_empty());

    if !registered {
        return DefaultBrowserStatus::NotRegistered;
    }

    let https_prog = read_reg_sz(&layout.url_user_choice_https, Some("ProgId"));
    let http_prog = read_reg_sz(&layout.url_user_choice_http, Some("ProgId"));
    let is_https = https_prog
        .as_deref()
        .is_some_and(|p| p.eq_ignore_ascii_case(PROG_ID));
    let is_http = http_prog
        .as_deref()
        .is_some_and(|p| p.eq_ignore_ascii_case(PROG_ID));

    if is_https && is_http {
        DefaultBrowserStatus::Default
    } else {
        DefaultBrowserStatus::RegisteredNotDefault
    }
}

pub fn notify_shell_associations_changed() {
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}

pub fn register_default_browser(exe_path: &Path) -> Result<(), String> {
    register_with_layout(&RegistryLayout::production(), exe_path)?;
    notify_shell_associations_changed();
    Ok(())
}

pub fn unregister_default_browser() -> Result<(), String> {
    unregister_with_layout(&RegistryLayout::production())?;
    notify_shell_associations_changed();
    Ok(())
}

pub fn query_default_browser_status() -> DefaultBrowserStatus {
    query_status_with_layout(&RegistryLayout::production())
}

pub fn open_windows_default_apps_settings() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Gagal membaca lokasi aplikasi: {e}"))?;
    register_default_browser(&exe)?;
    let ret = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("ms-settings:defaultapps"),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if (ret.0 as isize) <= 32 {
        return Err("Gagal membuka Pengaturan Default Apps Windows.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn registers_updates_queries_and_unregisters_in_isolated_hkcu_tree() {
        let root = format!(r"Software\Browserin_UnitTest_{}", uuid::Uuid::new_v4().simple());
        let layout = RegistryLayout::for_test(&root);
        let _cleanup = scopeguard_cleanup(&root);

        assert_eq!(query_status_with_layout(&layout), DefaultBrowserStatus::NotRegistered);

        let exe1 = PathBuf::from(r"C:\Browserin\v1\browserin.exe");
        register_with_layout(&layout, &exe1).unwrap();
        assert_eq!(
            query_status_with_layout(&layout),
            DefaultBrowserStatus::RegisteredNotDefault
        );
        assert_eq!(
            read_reg_sz(&format!(r"{}\shell\open\command", layout.prog_id_class), None).as_deref(),
            Some("\"C:\\Browserin\\v1\\browserin.exe\" \"%1\"")
        );
        assert_eq!(
            read_reg_sz(&format!(r"{}\FileAssociations", layout.capabilities), Some(".pdf")).as_deref(),
            Some(PROG_ID)
        );

        let exe2 = PathBuf::from(r"D:\Portable\Browserin\browserin.exe");
        register_with_layout(&layout, &exe2).unwrap();
        assert_eq!(
            read_reg_sz(&format!(r"{}\shell\open\command", layout.prog_id_class), None).as_deref(),
            Some("\"D:\\Portable\\Browserin\\browserin.exe\" \"%1\"")
        );

        write_reg_sz(&layout.url_user_choice_http, Some("ProgId"), PROG_ID).unwrap();
        write_reg_sz(&layout.url_user_choice_https, Some("ProgId"), PROG_ID).unwrap();
        assert_eq!(query_status_with_layout(&layout), DefaultBrowserStatus::Default);

        unregister_with_layout(&layout).unwrap();
        assert_eq!(query_status_with_layout(&layout), DefaultBrowserStatus::NotRegistered);
    }

    struct TreeCleanup(String);
    impl Drop for TreeCleanup {
        fn drop(&mut self) {
            let _ = delete_reg_tree(&self.0);
        }
    }

    fn scopeguard_cleanup(root: &str) -> TreeCleanup {
        TreeCleanup(root.to_string())
    }
}
