use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use roletab_core::downloads::move_path_to_recycle_bin;
use roletab_core::downloads::reveal_in_explorer;
use roletab_core::passwords::PasswordVaultManager;

#[cfg(not(windows))]
use roletab_core::passwords::VaultKeyStore;
#[cfg(not(windows))]
use zeroize::Zeroizing;

#[cfg(any(test, target_os = "linux"))]
fn renderer_is_sandboxed(status: &str, parent_depth: usize) -> bool {
    let field = |key: &str| status.lines().find_map(|line| line.strip_prefix(key)).map(str::trim);
    parent_depth > 0
        && field("NoNewPrivs:") == Some("1")
        && field("Seccomp:") == Some("2")
        && field("NSpid:").is_some_and(|ids| ids.split_whitespace().count() > parent_depth)
}

// Smoke only. Follow this browser's children (including the zygote), never
// unrelated processes. A container's own seccomp filter is not proof of CEF isolation.
#[cfg(target_os = "linux")]
pub fn has_sandboxed_renderer() -> bool {
    find_sandboxed_renderer(Path::new("/proc"), std::process::id())
}

#[cfg(any(test, target_os = "linux"))]
fn find_sandboxed_renderer(proc_root: &Path, browser: u32) -> bool {
    use std::fs;
    let depth = fs::read_to_string(proc_root.join(browser.to_string()).join("status"))
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("NSpid:"))
        .map_or(0, |ids| ids.split_whitespace().count());
    let mut pending = vec![browser];
    let mut seen = std::collections::HashSet::new();
    while let Some(pid) = pending.pop() {
        if !seen.insert(pid) {
            continue;
        }
        let root = proc_root.join(pid.to_string());
        // A zygote child can retain its parent's argv. Chromium identifies
        // the renderer main thread independently of the process title.
        let name = fs::read_to_string(root.join("comm")).unwrap_or_default();
        let args = fs::read(root.join("cmdline")).unwrap_or_default();
        let renderer = name.trim() == "CrRendererMain"
            || args.split(|b| *b == 0 || b.is_ascii_whitespace()).any(|arg| arg == b"--type=renderer");
        if let Ok(status) = fs::read_to_string(root.join("status")) {
            if renderer && renderer_is_sandboxed(&status, depth) {
                println!("SHELL_SMOKE_SANDBOX: nested_pid=true no_new_privs=true seccomp=2");
                return true;
            }
            // Only process names and sandbox fields from this disposable probe.
            let fields: Vec<_> = status.lines().filter(|s| {
                s.starts_with("NSpid:") || s.starts_with("NoNewPrivs:") || s.starts_with("Seccomp:")
            }).collect();
            eprintln!("SHELL_SMOKE_SANDBOX: name={} {}", name.trim(), fields.join(" "));
        }
        if let Ok(tasks) = fs::read_dir(root.join("task")) {
            for task in tasks.flatten() {
                if let Ok(children) = fs::read_to_string(task.path().join("children")) {
                    pending.extend(children.split_whitespace().filter_map(|s| s.parse::<u32>().ok()));
                }
            }
        }
    }
    eprintln!("SHELL_SMOKE_SANDBOX: processes={} browser_depth={depth}", seen.len());
    false
}

#[test]
fn sandbox_probe_only_considers_this_browsers_renderers() {
    use std::fs;
    let proc_dir = tempfile::tempdir().unwrap();
    let root = proc_dir.path();
    fs::create_dir_all(root.join("11/task/12")).unwrap();
    fs::write(root.join("11/status"), "NSpid: 11").unwrap();
    fs::write(root.join("11/task/12/children"), "23 24").unwrap();
    fs::create_dir_all(root.join("23/task/23")).unwrap();
    fs::create_dir(root.join("42")).unwrap();
    fs::write(root.join("42/status"), "NSpid: 42 2\nNoNewPrivs: 1\nSeccomp: 2").unwrap();
    fs::write(root.join("42/cmdline"), b"browser\0--type=renderer\0").unwrap();
    assert!(!find_sandboxed_renderer(root, 11));
    fs::write(root.join("23/task/23/children"), "42").unwrap();
    assert!(find_sandboxed_renderer(root, 11));
    fs::write(root.join("42/cmdline"), b"browser --type=renderer --lang=id\0").unwrap();
    assert!(find_sandboxed_renderer(root, 11));
    fs::write(root.join("42/cmdline"), b"browser\0--type=zygote\0").unwrap();
    fs::write(root.join("42/comm"), "CrRendererMain\n").unwrap();
    assert!(find_sandboxed_renderer(root, 11));
    fs::write(root.join("42/comm"), "CrGpuMain\n").unwrap();
    fs::write(root.join("42/cmdline"), b"browser\0--type=gpu-process\0").unwrap();
    assert!(!find_sandboxed_renderer(root, 11));
}

#[test]
fn renderer_requires_a_nested_pid_namespace_and_syscall_filter() {
    let status = "NSpid:\t1120 3\nNoNewPrivs:\t1\nSeccomp:\t2\n";
    assert!(renderer_is_sandboxed(status, 1));
    assert!(!renderer_is_sandboxed(status, 2));
    assert!(!renderer_is_sandboxed(status, 0));
    assert!(!renderer_is_sandboxed(&status.replace("Privs:\t1", "Privs:\t0"), 1));
    assert!(!renderer_is_sandboxed(&status.replace("Seccomp:\t2", "Seccomp:\t0"), 1));
}

pub fn default_downloads_dir(custom_dir: Option<&str>) -> PathBuf {
    if let Some(custom) = custom_dir.map(str::trim).filter(|s| !s.is_empty()) {
        return PathBuf::from(custom);
    }
    #[cfg(windows)]
    {
        if let Some(home) = std::env::var_os("USERPROFILE") {
            return PathBuf::from(home).join("Downloads");
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DOWNLOAD_DIR") {
            let p = PathBuf::from(xdg);
            if !p.as_os_str().is_empty() {
                return p;
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join("Downloads");
        }
    }
    std::env::temp_dir().join("BrowserinDownloads")
}

pub fn move_to_os_trash(path: &Path) -> Result<(), String> {
    if path.as_os_str().is_empty() || !path.exists() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        move_path_to_recycle_bin(path)
    }
    #[cfg(target_os = "linux")]
    {
        let status = Command::new("gio")
            .arg("trash")
            .arg(path)
            .status()
            .map_err(|e| format!("Gagal menjalankan gio trash: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err("Gagal memindahkan berkas ke Trash.".to_owned())
        }
    }
    #[cfg(target_os = "macos")]
    {
        let status = Command::new("osascript")
            .args([
                "-e",
                "on run argv",
                "-e",
                "tell application \"Finder\" to delete POSIX file (item 1 of argv)",
                "-e",
                "end run",
            ])
            .arg(path)
            .status()
            .map_err(|e| format!("Gagal memindahkan ke Trash macOS: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err("Gagal memindahkan berkas ke Trash.".to_owned())
        }
    }
}

pub fn open_path_with_os(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err("Berkas atau folder tidak ditemukan di disk.".to_owned());
    }
    #[cfg(windows)]
    {
        Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Gagal membuka berkas: {e}"))
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Gagal membuka berkas: {e}"))
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Gagal membuka berkas: {e}"))
    }
}

pub fn reveal_path_in_os(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err("Lokasi berkas tidak ditemukan di disk.".to_owned());
    }
    reveal_in_explorer(path)
}

#[cfg(windows)]
pub fn initial_dark_mode() -> bool {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

    // Read once before the trusted top bar can report prefers-color-scheme.
    let mut light = 1u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the buffer is a writable DWORD and size is its capacity in bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::addr_of_mut!(light).cast()),
            Some(&mut size),
        )
    };
    status.is_ok() && size == size_of::<u32>() as u32 && light == 0
}

#[cfg(any(not(windows), test))]
pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(any(not(windows), test))]
pub fn hex_decode_32(raw: &str) -> Option<[u8; 32]> {
    let s = raw.trim();
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    let mut out = [0_u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

#[cfg(all(not(windows), not(test)))]
const VAULT_SERVICE: &str = "com.gar07.browserin.lab.vault";

#[cfg(all(not(windows), not(test)))]
struct OsKeyringStore;

#[cfg(all(not(windows), not(test)))]
impl VaultKeyStore for OsKeyringStore {
    fn load(&self) -> Result<Option<Zeroizing<[u8; 32]>>, String> {
        #[cfg(target_os = "macos")]
        {
            use security_framework::os::macos::keychain::SecKeychain;
            let keychain = SecKeychain::default()
                .map_err(|e| format!("Keychain macOS tidak tersedia: {e}"))?;
            let (password, _) = match keychain.find_generic_password(VAULT_SERVICE, "master-key") {
                Ok(item) => item,
                Err(e) if e.code() == security_framework_sys::base::errSecItemNotFound => return Ok(None),
                Err(e) => return Err(format!("Keychain tidak dapat membaca kunci brankas: {e}")),
            };
            let text = std::str::from_utf8(password.as_ref())
                .map_err(|_| "Format kunci brankas Keychain tidak valid.")?;
            let parsed = hex_decode_32(text)
                .ok_or_else(|| "Format kunci brankas Keychain tidak valid.".to_owned())?;
            Ok(Some(Zeroizing::new(parsed)))
        }
        #[cfg(target_os = "linux")]
        {
            let out = Command::new("secret-tool")
                .args(["lookup", "service", VAULT_SERVICE, "account", "master-key"])
                .output()
                .map_err(|e| format!("Secret Service Linux tidak tersedia: {e}"))?;
            let bytes = Zeroizing::new(out.stdout);
            if !out.status.success() {
                return if out.status.code() == Some(1) && out.stderr.is_empty() && bytes.is_empty() {
                    Ok(None)
                } else {
                    Err("Secret Service tidak dapat membaca kunci brankas.".to_owned())
                };
            }
            let text = std::str::from_utf8(&bytes)
                .map_err(|_| "Format kunci brankas Secret Service tidak valid.")?;
            let parsed = hex_decode_32(text)
                .ok_or_else(|| "Format kunci brankas Secret Service tidak valid.".to_owned())?;
            Ok(Some(Zeroizing::new(parsed)))
        }
    }

    fn store(&self, key: &[u8; 32]) -> Result<(), String> {
        let hex = Zeroizing::new(hex_encode(key));
        #[cfg(target_os = "macos")]
        {
            // Add only. A concurrent creator must never overwrite an existing vault key.
            security_framework::os::macos::keychain::SecKeychain::default()
                .and_then(|kc| kc.add_generic_password(VAULT_SERVICE, "master-key", hex.as_bytes()))
                .map_err(|e| format!("Keychain menolak penyimpanan kunci brankas: {e}"))
        }
        #[cfg(target_os = "linux")]
        {
            use std::io::Write;
            let mut child = Command::new("secret-tool")
                .args([
                    "store",
                    "--label=Browserin Lab Vault Key",
                    "service",
                    VAULT_SERVICE,
                    "account",
                    "master-key",
                ])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| format!("Gagal menjalankan secret-tool: {e}"))?;
            let write = child.stdin.take().expect("piped stdin").write_all(hex.as_bytes());
            let status = child
                .wait()
                .map_err(|e| format!("Gagal menunggu secret-tool: {e}"))?;
            write.map_err(|e| format!("Gagal mengirim kunci ke Secret Service: {e}"))?;
            if status.success() {
                Ok(())
            } else {
                Err("Secret Service gagal menyimpan kunci brankas.".to_owned())
            }
        }
    }
}

#[cfg(all(not(windows), test))]
#[derive(Default)]
struct InMemoryKeyStore {
    key: std::sync::Mutex<Option<Zeroizing<[u8; 32]>>>,
}

#[cfg(all(not(windows), test))]
impl VaultKeyStore for InMemoryKeyStore {
    fn load(&self) -> Result<Option<Zeroizing<[u8; 32]>>, String> {
        Ok(self.key.lock().unwrap().clone())
    }

    fn store(&self, key: &[u8; 32]) -> Result<(), String> {
        *self.key.lock().unwrap() = Some(Zeroizing::new(*key));
        Ok(())
    }
}

pub fn build_password_vault_manager(vault_dir: PathBuf) -> PasswordVaultManager {
    #[cfg(windows)]
    {
        PasswordVaultManager::new(vault_dir)
    }
    #[cfg(all(not(windows), not(test)))]
    {
        PasswordVaultManager::with_key_store(vault_dir, OsKeyringStore)
    }
    #[cfg(all(not(windows), test))]
    {
        PasswordVaultManager::with_key_store(vault_dir, InMemoryKeyStore::default())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NativeDialogKind {
    OpenFile,
    SaveFile,
    OpenFolder,
}

/// Membuka dialog pilih file/folder native OS secara aman tanpa bergantung pada Chromium Alloy `run_file_dialog`.
pub fn pick_native_path(
    kind: NativeDialogKind,
    title: &str,
    default_name: &str,
    filters: &[(&str, &str)],
) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        win_dialog::pick_native_path_win(kind, title, default_name, filters)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = (default_name, filters);
        let script = match kind {
            NativeDialogKind::OpenFile => format!(
                "POSIX path of (choose file with prompt \"{}\")",
                title.replace('"', "\\\"")
            ),
            NativeDialogKind::SaveFile => format!(
                "POSIX path of (choose file name with prompt \"{}\" default name \"{}\")",
                title.replace('"', "\\\""),
                default_name.replace('"', "\\\"")
            ),
            NativeDialogKind::OpenFolder => format!(
                "POSIX path of (choose folder with prompt \"{}\")",
                title.replace('"', "\\\"")
            ),
        };
        let out = Command::new("osascript").args(["-e", &script]).output().ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        (!s.is_empty()).then(|| PathBuf::from(s))
    }
    #[cfg(target_os = "linux")]
    {
        let _ = filters;
        let mut args = vec!["--file-selection", "--title", title];
        match kind {
            NativeDialogKind::OpenFile => {}
            NativeDialogKind::SaveFile => {
                args.push("--save");
                args.push("--confirm-overwrite");
                if !default_name.is_empty() {
                    args.push("--filename");
                    args.push(default_name);
                }
            }
            NativeDialogKind::OpenFolder => args.push("--directory"),
        }
        if let Ok(out) = Command::new("zenity").args(&args).output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                if !s.is_empty() {
                    return Some(PathBuf::from(s));
                }
            }
        }
        None
    }
}

/// Mendekode isi berkas HTML (UTF-8 BOM, UTF-16LE/BE BOM, atau fallback lossy).
pub fn decode_html_bytes(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// Memberikan sudut membulat + drop shadow native OS pada jendela popup/modal frameless.
pub fn style_rounded_popup_window(hwnd: isize, radius_dip: i32, no_activate: bool) {
    #[cfg(windows)]
    {
        win_dialog::style_rounded_popup_win(hwnd, radius_dip, no_activate);
    }
    #[cfg(not(windows))]
    {
        let _ = (hwnd, radius_dip, no_activate);
    }
}

/// Memastikan popup suggestion tampil tanpa mencuri fokus input URL bar di jendela utama.
pub fn keep_focus_on_owner_after_popup(owner_hwnd: isize, popup_hwnd: isize) {
    #[cfg(windows)]
    {
        win_dialog::keep_focus_on_owner_win(owner_hwnd, popup_hwnd);
    }
    #[cfg(not(windows))]
    {
        let _ = (owner_hwnd, popup_hwnd);
    }
}

/// Mengunci atau membuka kunci interaksi pada jendela utama saat Window Dialog modal tampil.
pub fn sync_modal_owner_lock(main_hwnd: isize, modal_hwnd: isize, open: bool) {
    #[cfg(windows)]
    {
        win_dialog::sync_modal_owner_lock_win(main_hwnd, modal_hwnd, open);
    }
    #[cfg(not(windows))]
    {
        let _ = (main_hwnd, modal_hwnd, open);
    }
}

#[cfg(windows)]
mod win_dialog {
    use super::NativeDialogKind;
    use std::path::PathBuf;

    #[repr(C)]
    #[allow(non_snake_case)]
    struct OpenFileNameW {
        lStructSize: u32,
        hwndOwner: isize,
        hInstance: isize,
        lpstrFilter: *const u16,
        lpstrCustomFilter: *mut u16,
        nMaxCustFilter: u32,
        nFilterIndex: u32,
        lpstrFile: *mut u16,
        nMaxFile: u32,
        lpstrFileTitle: *mut u16,
        nMaxFileTitle: u32,
        lpstrInitialDir: *const u16,
        lpstrTitle: *const u16,
        Flags: u32,
        nFileOffset: u16,
        nFileExtension: u16,
        lpstrDefExt: *const u16,
        lCustData: isize,
        lpfnHook: isize,
        lpTemplateName: *const u16,
        pvReserved: *const core::ffi::c_void,
        dwReserved: u32,
        FlagsEx: u32,
    }

    #[repr(C)]
    #[allow(non_snake_case)]
    struct BrowseInfoW {
        hwndOwner: isize,
        pidlRoot: *const core::ffi::c_void,
        pszDisplayName: *mut u16,
        lpszTitle: *const u16,
        ulFlags: u32,
        lpfn: isize,
        lParam: isize,
        iImage: i32,
    }

    #[repr(C)]
    struct RectW {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
        fn GetSaveFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHBrowseForFolderW(lpbi: *mut BrowseInfoW) -> *mut core::ffi::c_void;
        fn SHGetPathFromIDListW(pidl: *const core::ffi::c_void, psz_path: *mut u16) -> i32;
    }

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(pv_reserved: *const core::ffi::c_void, dw_co_init: u32) -> i32;
        fn CoUninitialize();
        fn CoTaskMemFree(pv: *mut core::ffi::c_void);
    }

    #[repr(C)]
    struct MarginsW {
        left: i32,
        right: i32,
        top: i32,
        bottom: i32,
    }

    static MODAL_DISABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    #[link(name = "user32")]
    extern "system" {
        fn GetClientRect(hwnd: isize, lp_rect: *mut RectW) -> i32;
        fn GetDpiForWindow(hwnd: isize) -> u32;
        fn SetWindowRgn(hwnd: isize, hrgn: isize, b_redraw: i32) -> i32;
        fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
        fn GetForegroundWindow() -> isize;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn EnableWindow(hwnd: isize, b_enable: i32) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> isize;
        fn DeleteObject(ho: isize) -> i32;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const core::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: isize, p_mar_inset: *const MarginsW) -> i32;
    }

    fn to_wide_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn build_filter_w(filters: &[(&str, &str)]) -> Vec<u16> {
        let mut out = Vec::new();
        for (desc, pat) in filters {
            out.extend(desc.encode_utf16());
            out.push(0);
            out.extend(pat.encode_utf16());
            out.push(0);
        }
        out.extend("Semua Berkas (*.*)".encode_utf16());
        out.push(0);
        out.extend("*.*".encode_utf16());
        out.push(0);
        out.push(0);
        out
    }

    pub fn pick_native_path_win(
        kind: NativeDialogKind,
        title: &str,
        default_name: &str,
        filters: &[(&str, &str)],
    ) -> Option<PathBuf> {
        let title_w = to_wide_nul(title);
        if kind == NativeDialogKind::OpenFolder {
            unsafe {
                let hr = CoInitializeEx(core::ptr::null(), 0x2);
                let mut disp = [0_u16; 520];
                let mut bi = BrowseInfoW {
                    hwndOwner: 0,
                    pidlRoot: core::ptr::null(),
                    pszDisplayName: disp.as_mut_ptr(),
                    lpszTitle: title_w.as_ptr(),
                    ulFlags: 0x0041, // BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE
                    lpfn: 0,
                    lParam: 0,
                    iImage: 0,
                };
                let pidl = SHBrowseForFolderW(&mut bi);
                let mut result = None;
                if !pidl.is_null() {
                    let mut path_buf = [0_u16; 1024];
                    if SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr()) != 0 {
                        let len = path_buf
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(path_buf.len());
                        let s = String::from_utf16_lossy(&path_buf[..len]);
                        if !s.is_empty() {
                            result = Some(PathBuf::from(s));
                        }
                    }
                    CoTaskMemFree(pidl);
                }
                if hr >= 0 {
                    CoUninitialize();
                }
                return result;
            }
        }

        let mut file_buf = vec![0_u16; 2048];
        if !default_name.is_empty() {
            let init: Vec<u16> = default_name.encode_utf16().collect();
            let n = init.len().min(file_buf.len() - 1);
            file_buf[..n].copy_from_slice(&init[..n]);
        }
        let filter_w = build_filter_w(filters);
        let def_ext = filters
            .first()
            .and_then(|(_, pat)| pat.split(';').next())
            .map(|p| p.trim_start_matches("*.").trim_start_matches('.'))
            .filter(|s| !s.is_empty() && *s != "*")
            .map(to_wide_nul);

        let flags = match kind {
            NativeDialogKind::OpenFile => 0x0008_1808, // OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
            NativeDialogKind::SaveFile => 0x0008_080A, // OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
            NativeDialogKind::OpenFolder => 0,
        };

        let mut ofn = OpenFileNameW {
            lStructSize: core::mem::size_of::<OpenFileNameW>() as u32,
            hwndOwner: 0,
            hInstance: 0,
            lpstrFilter: filter_w.as_ptr(),
            lpstrCustomFilter: core::ptr::null_mut(),
            nMaxCustFilter: 0,
            nFilterIndex: 1,
            lpstrFile: file_buf.as_mut_ptr(),
            nMaxFile: file_buf.len() as u32,
            lpstrFileTitle: core::ptr::null_mut(),
            nMaxFileTitle: 0,
            lpstrInitialDir: core::ptr::null(),
            lpstrTitle: title_w.as_ptr(),
            Flags: flags,
            nFileOffset: 0,
            nFileExtension: 0,
            lpstrDefExt: def_ext
                .as_ref()
                .map_or(core::ptr::null(), |v| v.as_ptr()),
            lCustData: 0,
            lpfnHook: 0,
            lpTemplateName: core::ptr::null(),
            pvReserved: core::ptr::null(),
            dwReserved: 0,
            FlagsEx: 0,
        };

        let ok = unsafe {
            match kind {
                NativeDialogKind::OpenFile => GetOpenFileNameW(&mut ofn),
                NativeDialogKind::SaveFile => GetSaveFileNameW(&mut ofn),
                NativeDialogKind::OpenFolder => 0,
            }
        };
        if ok != 0 {
            let len = file_buf
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(file_buf.len());
            let s = String::from_utf16_lossy(&file_buf[..len]);
            (!s.is_empty()).then(|| PathBuf::from(s))
        } else {
            None
        }
    }

    pub fn style_rounded_popup_win(hwnd: isize, radius_dip: i32, no_activate: bool) {
        if hwnd == 0 || radius_dip <= 0 {
            return;
        }
        unsafe {
            if no_activate {
                let ex = GetWindowLongPtrW(hwnd, -20); // GWL_EXSTYLE
                let wanted = ex | 0x0800_0000 | 0x0000_0080; // WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW
                if wanted != ex {
                    SetWindowLongPtrW(hwnd, -20, wanted);
                }
            }
            // DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_ROUND = 2 (Windows 11)
            let pref: u32 = 2;
            let hr = DwmSetWindowAttribute(
                hwnd,
                33,
                (&pref as *const u32).cast(),
                core::mem::size_of::<u32>() as u32,
            );
            // Memicu drop shadow native DWM pada popup frameless di Windows 11.
            let margins = MarginsW {
                left: 1,
                right: 1,
                top: 1,
                bottom: 1,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
            if hr == 0 {
                return;
            }
            let mut rc = RectW {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetClientRect(hwnd, &mut rc) == 0 {
                return;
            }
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            if w <= 8 || h <= 8 {
                return;
            }
            let dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
            let diam = ((radius_dip as f32 * dpi).round() as i32 * 2).max(2);
            let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, diam, diam);
            if rgn != 0 && SetWindowRgn(hwnd, rgn, 1) == 0 {
                DeleteObject(rgn);
            }
        }
    }

    pub fn keep_focus_on_owner_win(owner_hwnd: isize, popup_hwnd: isize) {
        if owner_hwnd == 0 || popup_hwnd == 0 {
            return;
        }
        unsafe {
            let ex = GetWindowLongPtrW(popup_hwnd, -20);
            let wanted = ex | 0x0800_0000 | 0x0000_0080;
            if wanted != ex {
                SetWindowLongPtrW(popup_hwnd, -20, wanted);
            }
            if GetForegroundWindow() == popup_hwnd {
                SetForegroundWindow(owner_hwnd);
            }
        }
    }

    pub fn sync_modal_owner_lock_win(main_hwnd: isize, modal_hwnd: isize, open: bool) {
        use std::sync::atomic::Ordering;
        if main_hwnd == 0 {
            return;
        }
        unsafe {
            if open {
                if !MODAL_DISABLED.swap(true, Ordering::Relaxed) {
                    EnableWindow(main_hwnd, 0);
                }
                if modal_hwnd != 0 && GetForegroundWindow() != modal_hwnd {
                    SetForegroundWindow(modal_hwnd);
                }
            } else if MODAL_DISABLED.swap(false, Ordering::Relaxed) {
                EnableWindow(main_hwnd, 1);
                SetForegroundWindow(main_hwnd);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip_and_rejects_invalid_key_lengths() {
        let key = [0xAB_u8; 32];
        let encoded = hex_encode(&key);
        assert_eq!(encoded.len(), 64);
        assert_eq!(hex_decode_32(&encoded), Some(key));
        assert_eq!(hex_decode_32("abcd"), None);
        assert_eq!(hex_decode_32(&format!("0é{}", "a".repeat(61))), None);
        assert_eq!(hex_decode_32(&"z".repeat(64)), None);
    }

    #[test]
    fn resolves_custom_or_default_downloads_dir() {
        assert_eq!(
            default_downloads_dir(Some("  /tmp/custom-dl  ")),
            PathBuf::from("/tmp/custom-dl")
        );
        let fallback = default_downloads_dir(None);
        assert!(!fallback.as_os_str().is_empty());
    }
}
