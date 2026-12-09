//! Windows UI bridge for the release metadata check.

use std::sync::mpsc::Sender;

use roletab_core::updater::check_latest_windows_release;
use windows::Win32::Foundation::HWND;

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
