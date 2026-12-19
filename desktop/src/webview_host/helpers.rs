use super::*;

pub(super) fn read_webview_user_agent(wv: &ICoreWebView2) -> Option<String> {
    unsafe {
        let settings = wv.Settings().ok()?;
        let s2 = settings.cast::<ICoreWebView2Settings2>().ok()?;
        let mut raw_ua = PWSTR::null();
        if s2.UserAgent(&mut raw_ua).is_ok() && !raw_ua.is_null() {
            let s = take_pwstr(raw_ua);
            if !s.is_empty() { Some(s) } else { None }
        } else {
            None
        }
    }
}

pub(super) fn cookie_header_from_list(list_opt: Option<ICoreWebView2CookieList>) -> Option<String> {
    let list = list_opt?;
    unsafe {
        let mut cnt = 0_u32;
        if list.Count(&mut cnt).is_err() || cnt == 0 {
            return None;
        }
        let mut pairs = Vec::with_capacity(cnt as usize);
        for i in 0..cnt {
            if let Ok(ck) = list.GetValueAtIndex(i) {
                let mut r_n = PWSTR::null();
                let mut r_v = PWSTR::null();
                if ck.Name(&mut r_n).is_ok() && ck.Value(&mut r_v).is_ok() {
                    let n = take_pwstr(r_n);
                    let v = take_pwstr(r_v);
                    if !n.is_empty() {
                        pairs.push(format!("{n}={v}"));
                    }
                }
            }
        }
        if pairs.is_empty() { None } else { Some(pairs.join("; ")) }
    }
}

pub(crate) fn check_webview2_runtime() -> Result<String, String> {
    let mut raw = PWSTR::null();
    let hr = unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut raw) };
    if hr.is_err() || raw.is_null() {
        return Err(
            "Microsoft Edge WebView2 Runtime tidak ditemukan.\nSilakan pasang WebView2 Runtime dari Microsoft."
                .to_string(),
        );
    }
    let ver = take_pwstr(raw);
    roletab_core::runtime_check::validate_webview2_version(
        &ver,
        roletab_core::runtime_check::MIN_WEBVIEW2_MAJOR,
    )?;
    Ok(ver)
}

pub(crate) fn read_process_memory_mb(pid: u32) -> Option<u64> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut pmc = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        let ok = GetProcessMemoryInfo(handle, &mut pmc, pmc.cb).is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        if ok {
            Some((pmc.WorkingSetSize as u64) / (1024 * 1024))
        } else {
            None
        }
    }
}

pub(crate) fn map_accelerator_key(vk: u32, ctrl: bool, shift: bool, alt: bool) -> Option<&'static str> {
    // Audit item 14 keyboard audit additions: Alt+Arrow navigation and
    // Ctrl+PageUp/PageDown tab switching (work from page focus too).
    if alt && !ctrl {
        return match vk {
            0x25 => Some("nav_back"),    // Alt+Left
            0x27 => Some("nav_forward"), // Alt+Right
            _ => None,
        };
    }
    if vk == 0x74 && !ctrl && !shift {
        return Some("reload_tab");
    }
    if vk == 0x7A && !ctrl && !shift {
        return Some("toggle_fullscreen");
    }
    if vk == 0x7B && !ctrl && !shift {
        return Some("toggle_devtools");
    }
    if !ctrl {
        return None;
    }
    match (vk, shift) {
        (0x54, false) => Some("new_tab"),
        (0x54, true) => Some("reopen_closed_tab"),
        (0x57, false) => Some("close_tab"),
        (0x4E, false) => Some("new_window"),
        (0x4E, true) => Some("new_ephemeral_tab"),
        (0x4C, false) => Some("focus_address_bar"),
        (0x4C, true) => Some("lock_browser"),
        (0x52, false) => Some("reload_tab"),
        (0x46, false) => Some("find_in_page"),
        (0x48, false) => Some("open_history"),
        (0x44, false) => Some("toggle_bookmark_modal"),
        (0x42, true) => Some("toggle_bookmarks_drawer"),
        (0x4D, true) => Some("toggle_mobile_sim"),
        (0x09, false) => Some("next_tab"),
        (0x09, true) => Some("prev_tab"),
        (0x21, _) => Some("prev_tab"), // Ctrl+PageUp
        (0x22, _) => Some("next_tab"), // Ctrl+PageDown
        (0xBB, _) | (0x6B, _) => Some("zoom_in"),
        (0xBD, _) | (0x6D, _) => Some("zoom_out"),
        (0x30, false) | (0x60, false) => Some("zoom_reset"),
        _ => None,
    }
}

pub(super) fn classify_crash(code: i32) -> TabCrashKind {
    match code {
        0 => TabCrashKind::BrowserProcessExited,
        2 => TabCrashKind::RenderProcessUnresponsive,
        _ => TabCrashKind::RenderProcessExited,
    }
}
