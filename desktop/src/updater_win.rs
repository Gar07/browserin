//! Native Windows WinHttp client for GitHub Releases updater & progress-tracked downloads.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use roletab_core::updater::{
    compute_download_percent, evaluate_github_release, expected_sha256_for_asset,
    sanitize_asset_file_name, Sha256,
};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::HWND;
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_CONTENT_LENGTH,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::webview_host::{post_event, AppEvent};

pub(crate) fn check_github_release_async(current_version: String, hwnd: HWND, tx: Sender<AppEvent>) {
    let hwnd_raw = hwnd.0 as isize;
    std::thread::spawn(move || {
        let hwnd = HWND(hwnd_raw as *mut _);
        match fetch_https_bytes(
            "https://api.github.com/repos/insansimple/browserin/releases/latest",
            None,
        ) {
            Ok(bytes) => {
                let json = String::from_utf8_lossy(&bytes);
                let res = evaluate_github_release(&current_version, &json);
                post_event(hwnd, &tx, AppEvent::UpdateChecked(res));
            }
            Err(err) => {
                post_event(hwnd, &tx, AppEvent::UpdateError(err));
            }
        }
    });
}

pub(crate) fn download_update_async(
    url: String,
    file_name: String,
    checksums_url: Option<String>,
    hwnd: HWND,
    tx: Sender<AppEvent>,
) {
    let hwnd_raw = hwnd.0 as isize;
    std::thread::spawn(move || {
        let hwnd = HWND(hwnd_raw as *mut _);
        let sanitized = sanitize_asset_file_name(&file_name);
        let dir = std::env::temp_dir().join("browserin-updates");
        let _ = std::fs::create_dir_all(&dir);
        // Nama sementara acak: file unduhan tidak pernah ditulis ke nama
        // yang ditentukan server secara langsung.
        let unique = uuid::Uuid::new_v4().simple().to_string();
        let dest = dir.join(format!("{}-{}", &unique[..8], sanitized));

        let result = stream_https_to_file(&url, &dest, |bytes, total| {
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
        })
        .and_then(|()| verify_downloaded_update(&dest, &sanitized, checksums_url.as_deref()));

        match result {
            Ok(()) => post_event(hwnd, &tx, AppEvent::UpdateReadyToInstall(dest)),
            Err(err) => {
                // Fail closed: file yang gagal verifikasi tidak boleh tertinggal
                // dan tidak boleh pernah mencapai jalur peluncuran installer.
                let _ = std::fs::remove_file(&dest);
                post_event(hwnd, &tx, AppEvent::UpdateError(err));
            }
        }
    });
}

fn verify_downloaded_update(
    dest: &PathBuf,
    asset_name: &str,
    checksums_url: Option<&str>,
) -> Result<(), String> {
    let sums_url = checksums_url.ok_or_else(|| {
        "SHA256SUMS.txt tidak tersedia pada rilis ini; pembaruan ditolak".to_string()
    })?;
    let bytes = fetch_https_bytes(sums_url, None)?;
    let sums_text = String::from_utf8_lossy(&bytes);
    let expected = expected_sha256_for_asset(&sums_text, asset_name).ok_or_else(|| {
        format!("Entri SHA-256 untuk {asset_name} tidak ditemukan pada SHA256SUMS.txt")
    })?;
    let mut file = File::open(dest).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buf).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    let actual = hasher.finalize_hex();
    if actual.eq_ignore_ascii_case(&expected) {
        Ok(())
    } else {
        Err(format!(
            "Verifikasi SHA-256 gagal (diharapkan {expected}, diterima {actual})"
        ))
    }
}

pub(crate) fn launch_downloaded_update(path: &Path) {
    let target = if path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        // Reveal or open folder for portable zip update cleanly
        path.parent().unwrap_or(path).to_path_buf()
    } else {
        path.to_path_buf()
    };
    let wide = HSTRING::from(target.display().to_string());
    unsafe {
        let _ = ShellExecuteW(None, w!("open"), &wide, None, None, SW_SHOWNORMAL);
    }
}

#[allow(clippy::type_complexity)]
fn fetch_https_bytes(url_str: &str, on_chunk: Option<&dyn Fn(&[u8], Option<u64>)>) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    stream_https_internal(url_str, |chunk, total| {
        if let Some(cb) = on_chunk {
            cb(chunk, total);
        }
        out.extend_from_slice(chunk);
        Ok(())
    })?;
    Ok(out)
}

fn stream_https_to_file(
    url_str: &str,
    dest: &PathBuf,
    mut on_prog: impl FnMut(u64, Option<u64>),
) -> Result<(), String> {
    let mut file = File::create(dest).map_err(|e| e.to_string())?;
    let mut written = 0_u64;
    let mut last_report = 0_u64;
    let result = stream_https_internal(url_str, |chunk, total| {
        file.write_all(chunk).map_err(|e| e.to_string())?;
        written = written.saturating_add(chunk.len() as u64);
        if written - last_report >= 65_536 || total == Some(written) {
            last_report = written;
            on_prog(written, total);
        }
        Ok(())
    });
    drop(file);
    result
}

fn stream_https_internal(
    url_str: &str,
    mut on_chunk: impl FnMut(&[u8], Option<u64>) -> Result<(), String>,
) -> Result<(), String> {
    let parsed = url::Url::parse(url_str).map_err(|e| e.to_string())?;
    let host = parsed.host_str().ok_or("Host URL kosong")?;
    let port = parsed.port_or_known_default().unwrap_or(443);
    let path = match parsed.query() {
        Some(q) => format!("{}?{}", parsed.path(), q),
        None => parsed.path().to_string(),
    };

    unsafe {
        let ua_w = HSTRING::from(format!("Browserin/{}", env!("CARGO_PKG_VERSION")));
        let session = WinHttpOpen(
            &ua_w,
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            None,
            None,
            0,
        );
        if session.is_null() {
            return Err("WinHttpOpen gagal".into());
        }

        let host_w = HSTRING::from(host);
        let conn = WinHttpConnect(session, &host_w, port, 0);
        if conn.is_null() {
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpConnect gagal".into());
        }

        let path_w = HSTRING::from(path);
        let flags = if parsed.scheme() == "https" {
            WINHTTP_FLAG_SECURE
        } else {
            Default::default()
        };
        let req = WinHttpOpenRequest(conn, w!("GET"), &path_w, None, None, std::ptr::null(), flags);
        if req.is_null() {
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpOpenRequest gagal".into());
        }

        let headers = w!("Accept: application/vnd.github+json\r\n");
        let send_ok = WinHttpSendRequest(req, Some(headers.as_wide()), None, 0, 0, 0).is_ok()
            && WinHttpReceiveResponse(req, std::ptr::null_mut()).is_ok();
        if !send_ok {
            let _ = WinHttpCloseHandle(req);
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return Err("Gagal menghubungi server pembaruan".into());
        }

        let mut status_code = 0_u32;
        let mut status_sz = std::mem::size_of::<u32>() as u32;
        let status_ok = WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some(&mut status_code as *mut u32 as *mut _),
            &mut status_sz,
            std::ptr::null_mut(),
        )
        .is_ok();
        if !status_ok || status_code != 200 {
            let _ = WinHttpCloseHandle(req);
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return Err(format!("Server pembaruan menjawab HTTP {status_code}"));
        }

        let mut content_len = 0_u32;
        let mut len_sz = std::mem::size_of::<u32>() as u32;
        let total = if WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some(&mut content_len as *mut u32 as *mut _),
            &mut len_sz,
            std::ptr::null_mut(),
        )
        .is_ok()
            && content_len > 0
        {
            Some(u64::from(content_len))
        } else {
            None
        };

        let mut buf = vec![0_u8; 32 * 1024];
        let mut received = 0_u64;
        loop {
            let mut avail = 0_u32;
            if WinHttpQueryDataAvailable(req, &mut avail).is_err() || avail == 0 {
                break;
            }
            let want = (avail as usize).min(buf.len()) as u32;
            let mut read = 0_u32;
            if WinHttpReadData(req, buf.as_mut_ptr() as *mut _, want, &mut read).is_err()
                || read == 0
            {
                break;
            }
            received = received.saturating_add(u64::from(read));
            if let Err(e) = on_chunk(&buf[..read as usize], total) {
                let _ = WinHttpCloseHandle(req);
                let _ = WinHttpCloseHandle(conn);
                let _ = WinHttpCloseHandle(session);
                return Err(e);
            }
        }

        if let Some(total) = total {
            if received != total {
                let _ = WinHttpCloseHandle(req);
                let _ = WinHttpCloseHandle(conn);
                let _ = WinHttpCloseHandle(session);
                return Err(format!(
                    "Unduhan terpotong: {received}/{total} byte diterima"
                ));
            }
        }

        let _ = WinHttpCloseHandle(req);
        let _ = WinHttpCloseHandle(conn);
        let _ = WinHttpCloseHandle(session);
    }
    Ok(())
}
