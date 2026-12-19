#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Browserin Multi-Role & Dual-View Browser — 100% Native Rust + Win32 + Direct2D + WebView2.

mod app_window;
mod audio;
mod d2d;
mod default_browser;
mod dialog;
mod drawer;
mod drawer_win;
mod icons;
mod popup;
mod theme;
mod updater_win;
mod webview_host;

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use roletab_core::profile::{load_profiles_store_result, sync_profiles_store};
use roletab_core::state::{
    extract_cli_launch_target, resolve_external_link_profile, CoreContext,
};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_GENERIC_WRITE, FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_INBOUND,
};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_MESSAGE, PIPE_TYPE_MESSAGE, PIPE_WAIT,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MessageBoxW, ShowWindow, TranslateMessage, MB_ICONERROR, MB_OK,
    MSG, SW_RESTORE,
};

use crate::d2d::D2dFactorySet;
use crate::webview_host::{check_webview2_runtime, post_event, AppEvent};

const PIPE_NAME: &str = r"\\.\pipe\Browserin.Native.SingleInstance.v2";

fn os_default_downloads_dir(fallback_local: &std::path::Path) -> PathBuf {
    unsafe {
        if let Ok(pwstr) = SHGetKnownFolderPath(&FOLDERID_Downloads, Default::default(), None) {
            let s = pwstr.to_string().unwrap_or_default();
            CoTaskMemFree(Some(pwstr.0 as *const _));
            if !s.trim().is_empty() {
                return PathBuf::from(s);
            }
        }
    }
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .map(|p| p.join("Downloads"))
        .filter(|p| p.exists())
        .unwrap_or_else(|| fallback_local.join("downloads"))
}

fn resolve_migrated_app_dir(base: &std::path::Path, legacy_name: &str, new_name: &str) -> PathBuf {
    let target = base.join(new_name);
    let legacy = base.join(legacy_name);
    if !target.exists() && legacy.exists() {
        let _ = std::fs::rename(&legacy, &target);
    }
    target
}

fn app_dirs() -> (PathBuf, PathBuf, PathBuf, PathBuf, PathBuf, PathBuf) {
    let local_root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let roaming_root = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let local = resolve_migrated_app_dir(&local_root, "com.roletab.browser", "com.browserin.browser");
    let roaming = resolve_migrated_app_dir(&roaming_root, "com.roletab.browser", "com.browserin.browser");
    let downloads = os_default_downloads_dir(&local);

    (
        local.join("profiles"),
        local.join("ephemeral"),
        downloads,
        roaming.join("preferences.json"),
        roaming.join("profiles.json"),
        roaming.join("profile_names.json"),
    )
}

fn try_forward_to_running_instance(args: &[String]) {
    let url = extract_cli_launch_target(args).unwrap_or_default();
    let pipe_w = HSTRING::from(PIPE_NAME);
    unsafe {
        if let Ok(h) = CreateFileW(
            &pipe_w,
            FILE_GENERIC_WRITE.0,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            Default::default(),
            None,
        ) {
            let mut f = std::os::windows::io::FromRawHandle::from_raw_handle(h.0 as _);
            let _ = std::fs::File::write_all(&mut f, format!("{url}\n").as_bytes());
        }
    }
}

fn start_pipe_listener(
    hwnd: windows::Win32::Foundation::HWND,
    tx: std::sync::mpsc::Sender<AppEvent>,
) {
    let hwnd_raw = hwnd.0 as isize;
    std::thread::spawn(move || loop {
        let hwnd = windows::Win32::Foundation::HWND(hwnd_raw as *mut _);
        let pipe_w = HSTRING::from(PIPE_NAME);
        let pipe = unsafe {
            CreateNamedPipeW(
                &pipe_w,
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT,
                4,
                1024,
                1024,
                0,
                None,
            )
        };
        if pipe.is_invalid() {
            std::thread::sleep(std::time::Duration::from_millis(400));
            continue;
        }
        unsafe {
            let _ = ConnectNamedPipe(pipe, None);
            let file: std::fs::File = std::os::windows::io::FromRawHandle::from_raw_handle(pipe.0 as _);
            let mut reader = BufReader::new(file);
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let trimmed = line.trim().to_string();
                if !trimmed.is_empty() {
                    post_event(hwnd, &tx, AppEvent::ExternalLaunchTarget(trimmed));
                }
            }
        }
    });
}

fn main() {
    // Dipakai workflow rilis untuk memverifikasi versi binary == tag.
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("Browserin {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let args: Vec<String> = std::env::args().collect();
    let _mutex = unsafe { CreateMutexW(None, true, w!("Local\\Browserin.Native.SingleInstance.Mutex")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        try_forward_to_running_instance(&args);
        if let Ok(m) = _mutex {
            unsafe { let _ = CloseHandle(m); }
        }
        return;
    }

    let webview2_ver = match check_webview2_runtime() {
        Ok(v) => v,
        Err(msg) => {
            let body = HSTRING::from(msg);
            unsafe {
                let _ = MessageBoxW(None, &body, w!("Browserin - WebView2 Diperlukan"), MB_OK | MB_ICONERROR);
            }
            return;
        }
    };

    // Audit item 18: never panic on Direct2D init failure — tell the user.
    let factories = match D2dFactorySet::new() {
        Ok(f) => Rc::new(f),
        Err(e) => {
            let body = HSTRING::from(format!("Inisialisasi Direct2D gagal sehingga Browserin tidak dapat berjalan.\n\n{e}"));
            unsafe {
                let _ = MessageBoxW(None, &body, w!("Browserin - Direct2D"), MB_OK | MB_ICONERROR);
            }
            return;
        }
    };

    let (profiles_dir, eph_dir, dl_dir, prefs_path, store_path, names_path) = app_dirs();
    let core = Arc::new(CoreContext::new(
        profiles_dir,
        eph_dir,
        dl_dir,
        prefs_path,
        store_path,
        names_path,
    ));

    // Fail-closed startup notices: corrupt state files are quarantined by
    // the loaders in roletab_core, never silently reset to empty defaults.
    if let Some(lock_err) = &core.lock_load_error {
        let body = HSTRING::from(format!(
            "File pengunci sandi browser rusak dan sudah dikarantina, sehingga kunci sandi untuk sementara dinonaktifkan.\n\n{lock_err}\n\nAtur ulang sandi browser di Pengaturan bila perlu."
        ));
        unsafe {
            let _ = MessageBoxW(
                None,
                &body,
                w!("Browserin - Pengunci Sandi"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    if let Err(profiles_err) = load_profiles_store_result(&core.profiles_store_path) {
        let body = HSTRING::from(format!(
            "File daftar profil (profiles.json) rusak dan sudah dikarantina agar tidak tertimpa.\n\n{profiles_err}\n\nDaftar profil akan dibangun ulang dari folder profil yang ada."
        ));
        unsafe {
            let _ = MessageBoxW(
                None,
                &body,
                w!("Browserin - Profil"),
                MB_OK | MB_ICONERROR,
            );
        }
    }

    let def = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
    let profiles = sync_profiles_store(
        &core.profiles_dir,
        &core.profiles_store_path,
        &core.profile_names_path,
        def.as_deref(),
    );
    let (startup_id, startup_eph) = if let Some(d) = profiles.iter().find(|r| r.is_default) {
        (d.id.clone(), false)
    } else if let Some(first) = profiles.first() {
        (first.id.clone(), false)
    } else {
        ("ephemeral".to_string(), true)
    };

    let ext_target = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).external_link_target;
    let start_url = extract_cli_launch_target(&args);
    let (launch_id, launch_eph) = if start_url.is_some() {
        resolve_external_link_profile(ext_target, (startup_id.clone(), startup_eph), None)
    } else {
        (startup_id.clone(), startup_eph)
    };
    let bundle = app_window::create_browser_window(
        core,
        webview2_ver,
        factories,
        launch_id,
        launch_eph,
        start_url,
    );

    {
        let tx = bundle.state.borrow().tx.clone();
        start_pipe_listener(bundle.hwnd, tx);
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_roletab_app_dir_to_browserin_without_overwriting() {
        let root = std::env::temp_dir().join(format!("browserin_mig_{}", uuid::Uuid::new_v4().simple()));
        let legacy = root.join("com.roletab.browser");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("marker.txt"), b"ok").unwrap();

        let target = resolve_migrated_app_dir(&root, "com.roletab.browser", "com.browserin.browser");
        assert_eq!(target, root.join("com.browserin.browser"));
        assert!(target.join("marker.txt").exists());
        assert!(!legacy.exists());

        let _ = std::fs::remove_dir_all(&root);
    }
}
