#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Browserin Multi-Role & Dual-View Browser — 100% Native Rust + Win32 + Direct2D + WebView2.

mod app_window;
mod audio;
mod d2d;
mod default_browser;
mod diagnostics;
mod dialog;
mod drawer;
mod drawer_win;
mod icons;
mod popup;
mod theme;
mod updater_win;
mod webview_host;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use roletab_core::profile::sync_profiles_store;
use roletab_core::session::load_session;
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
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_MESSAGE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_MESSAGE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MessageBoxW, PostThreadMessageW, TranslateMessage, MB_ICONERROR, MB_OK,
    MSG, WM_APP,
};
use windows::Win32::Foundation::{LPARAM, WPARAM};

use crate::d2d::D2dFactorySet;
use crate::webview_host::check_webview2_runtime;

pub const BUILD_VERSION: &str = env!("BROWSERIN_BUILD_VERSION");
pub const FORK_PREVIEW: bool = cfg!(feature = "gar07-preview");
pub const RELEASE_REPO: &str = if FORK_PREVIEW { "Gar07/browserin" } else { "insansimple/browserin" };
pub const APP_NAME: &str = if FORK_PREVIEW { "Browserin Preview" } else { "Browserin" };
const PIPE_NAME: &str = if FORK_PREVIEW {
    r"\\.\pipe\Gar07.Browserin.Preview.SingleInstance.v1"
} else {
    r"\\.\pipe\Browserin.Native.SingleInstance.v2"
};
const WM_EXTERNAL_LAUNCH: u32 = WM_APP + 74;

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
    let app_root = |root: &std::path::Path| {
        if FORK_PREVIEW {
            root.join("com.gar07.browserin.preview")
        } else {
            resolve_migrated_app_dir(root, "com.roletab.browser", "com.browserin.browser")
        }
    };
    let local = app_root(&local_root);
    let roaming = app_root(&roaming_root);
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

fn start_pipe_listener(thread: u32, tx: std::sync::mpsc::Sender<String>) {
    std::thread::spawn(move || loop {
        let pipe_w = HSTRING::from(PIPE_NAME);
        let pipe = unsafe {
            CreateNamedPipeW(
                &pipe_w,
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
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
            let mut reader = BufReader::new(file.take(16_385));
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok() && line.ends_with('\n') {
                let target = extract_cli_launch_target(&[String::new(), line]).unwrap_or_default();
                if tx.send(target).is_err() {
                    break;
                }
                let _ = PostThreadMessageW(thread, WM_EXTERNAL_LAUNCH, WPARAM(0), LPARAM(0));
            }
        }
    });
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let args: Vec<String> = std::env::args().collect();
    let mutex_name = if FORK_PREVIEW {
        w!("Local\\Gar07.Browserin.Preview.SingleInstance.Mutex")
    } else {
        w!("Local\\Browserin.Native.SingleInstance.Mutex")
    };
    let _mutex = unsafe { CreateMutexW(None, true, mutex_name) };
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

    let factories = Rc::new(D2dFactorySet::new().expect("Direct2D initialization failed"));

    let (profiles_dir, eph_dir, dl_dir, prefs_path, store_path, names_path) = app_dirs();
    let core = Arc::new(CoreContext::new(
        profiles_dir,
        eph_dir,
        dl_dir,
        prefs_path,
        store_path,
        names_path,
    ));

    let def = core.preferences.lock().unwrap().default_profile.clone();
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

    let ext_target = core.preferences.lock().unwrap().external_link_target;
    let start_url = extract_cli_launch_target(&args);
    let (launch_id, launch_eph) = if start_url.is_some() {
        resolve_external_link_profile(ext_target, (startup_id.clone(), startup_eph), None)
    } else {
        (startup_id.clone(), startup_eph)
    };
    let mut sessions = if core.preferences.lock().unwrap().restore_session {
        load_session(&core.prefs_path.with_file_name("session.json"))
    } else {
        Vec::new()
    };
    for window in &mut sessions {
        window.retain_profiles(|id| profiles.iter().any(|record| record.id == id));
    }
    let mut sessions = sessions.into_iter().filter(|window| !window.tabs.is_empty());
    let _ = app_window::create_browser_window(
        core.clone(),
        webview2_ver.clone(),
        factories.clone(),
        launch_id,
        launch_eph,
        start_url,
        sessions.next(),
    );
    for session in sessions {
        let _ = app_window::create_browser_window(
            core.clone(),
            webview2_ver.clone(),
            factories.clone(),
            startup_id.clone(),
            startup_eph,
            None,
            Some(session),
        );
    }
    let (external_tx, external_rx) = std::sync::mpsc::channel();
    start_pipe_listener(unsafe { GetCurrentThreadId() }, external_tx);

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_EXTERNAL_LAUNCH && msg.hwnd.0.is_null() {
                for target in external_rx.try_iter() {
                    app_window::dispatch_external_url(target);
                }
            } else {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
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
