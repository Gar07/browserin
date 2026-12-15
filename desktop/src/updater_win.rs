//! Windows UI bridge for GitHub Releases updater & verified downloads.

use std::path::Path;
use std::sync::mpsc::Sender;

use roletab_core::updater::{
    check_latest_windows_release, compute_download_percent, download_windows_update,
};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::webview_host::{post_event, AppEvent};

pub fn check_github_release_async(hwnd: HWND, tx: Sender<AppEvent>) {
    let hwnd_raw = hwnd.0 as isize;
    std::thread::spawn(move || {
        let hwnd = HWND(hwnd_raw as *mut _);
        let event = match check_latest_windows_release(crate::BUILD_VERSION, crate::RELEASE_REPO) {
            Ok(result) => AppEvent::UpdateChecked(result),
            Err(error) => AppEvent::UpdateError(error),
        };
        post_event(hwnd, &tx, event);
    });
}

pub fn download_update_async(
    url: String,
    file_name: String,
    expected_sha256: Option<String>,
    hwnd: HWND,
    tx: Sender<AppEvent>,
) {
    let hwnd_raw = hwnd.0 as isize;
    std::thread::spawn(move || {
        let hwnd = HWND(hwnd_raw as *mut _);
        let safe_name = Path::new(&file_name)
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Browserin-update.zip");
        let dir = std::env::temp_dir().join("browserin-updates");
        let dest = dir.join(safe_name);

        let result = download_windows_update(
            &url,
            &dest,
            expected_sha256.as_deref(),
            crate::BUILD_VERSION,
            |bytes, total| {
                let percent = compute_download_percent(bytes, total);
                post_event(
                    hwnd,
                    &tx,
                    AppEvent::UpdateDownloadProgress {
                        bytes,
                        total,
                        percent,
                    },
                );
            },
        );

        match result {
            Ok(()) => post_event(hwnd, &tx, AppEvent::UpdateReadyToInstall(dest)),
            Err(err) => post_event(hwnd, &tx, AppEvent::UpdateError(err)),
        }
    });
}

pub fn launch_downloaded_update(path: &Path) {
    let target = if path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        path.parent().unwrap_or(path).to_path_buf()
    } else {
        path.to_path_buf()
    };
    let wide = HSTRING::from(target.display().to_string());
    unsafe {
        let _ = ShellExecuteW(None, w!("open"), &wide, None, None, SW_SHOWNORMAL);
    }
}
