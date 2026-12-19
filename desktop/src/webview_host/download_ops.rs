use super::*;
use super::helpers::{cookie_header_from_list, read_webview_user_agent};

#[derive(Clone)]
pub(crate) struct DownloadDispatchPrefs {
    pub target_dir: PathBuf,
    pub segmented_enabled: bool,
    pub threads: u8,
    pub torrent_enabled: bool,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_fetch_torrent_with_cookies(
    core_opt: Option<&ICoreWebView2>,
    parent_hwnd: HWND,
    tx: Sender<AppEvent>,
    tab_id: String,
    profile_id: String,
    profile_name: String,
    profile_color: String,
    is_ephemeral: bool,
    url: String,
    target_dir: PathBuf,
    proxy_url: Option<String>,
    confirm_before_start: bool,
) {
    let ua_opt = core_opt.and_then(read_webview_user_agent);
    let hwnd_raw = parent_hwnd.0 as isize;
    let launch_bg = move |cookie_hdr: Option<String>,
                          tx_bg: Sender<AppEvent>,
                          _tid_bg: String,
                          pid_bg: String,
                          pname_bg: String,
                          pcol_bg: String,
                          url_bg: String,
                          dir_bg: PathBuf,
                          ua_bg: Option<String>,
                          px_bg: Option<String>| {
        std::thread::spawn(move || {
            let res = roletab_core::torrent::fetch_torrent_url_bytes(
                &url_bg,
                cookie_hdr.as_deref(),
                ua_bg.as_deref(),
                px_bg.as_deref(),
            );
            post_event(
                HWND(hwnd_raw as *mut _),
                &tx_bg,
                AppEvent::TorrentUrlFetched {
                    profile_id: pid_bg,
                    profile_name: pname_bg,
                    profile_color: pcol_bg,
                    is_ephemeral,
                    url: url_bg,
                    target_dir: dir_bg,
                    confirm_before_start,
                    proxy_url: px_bg,
                    result: res,
                },
            );
        });
    };

    let cookie_dispatched = core_opt
        .and_then(|wv| wv.cast::<ICoreWebView2_2>().ok())
        .and_then(|wv2| unsafe { wv2.CookieManager().ok() })
        .is_some_and(|cm| {
            let tx_c = tx.clone();
            let tid_c = tab_id.clone();
            let pid_c = profile_id.clone();
            let pname_c = profile_name.clone();
            let pcol_c = profile_color.clone();
            let url_c = url.clone();
            let dir_c = target_dir.clone();
            let ua_c = ua_opt.clone();
            let px_c = proxy_url.clone();
            let lb = launch_bg;
            let handler = GetCookiesCompletedHandler::create(Box::new(move |_, list_opt| {
                let cookie_hdr = cookie_header_from_list(list_opt);
                lb(
                    cookie_hdr,
                    tx_c.clone(),
                    tid_c.clone(),
                    pid_c.clone(),
                    pname_c.clone(),
                    pcol_c.clone(),
                    url_c.clone(),
                    dir_c.clone(),
                    ua_c.clone(),
                    px_c.clone(),
                );
                Ok(())
            }));
            let url_w = windows::core::HSTRING::from(url.as_str());
            unsafe { cm.GetCookies(&url_w, &handler).is_ok() }
        });

    if !cookie_dispatched {
        launch_bg(
            None,
            tx,
            tab_id,
            profile_id,
            profile_name,
            profile_color,
            url,
            target_dir,
            ua_opt,
            proxy_url,
        );
    }
}

pub(crate) struct PendingWebViewDownload {
    pub args: ICoreWebView2DownloadStartingEventArgs,
    pub def: ICoreWebView2Deferral,
    pub op: ICoreWebView2DownloadOperation,
    pub tab_id: String,
    pub profile_id: String,
    pub profile_name: String,
    pub profile_color: String,
    pub is_ephemeral: bool,
    pub proxy_url: Option<String>,
    pub dl_url: String,
    pub target_dir: PathBuf,
    pub raw_name: String,
    pub threads: u8,
    pub total_bytes: Option<u64>,
}

fn emit_webview_download_state(
    parent_hwnd: HWND,
    tx: &Sender<AppEvent>,
    ec_weak: &std::rc::Weak<EnvCache>,
    dl_id: &str,
    op: &ICoreWebView2DownloadOperation,
) {
    let mut st = COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED;
    unsafe {
        let _ = op.State(&mut st);
    }
    if st == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
        post_event(
            parent_hwnd,
            tx,
            AppEvent::DownloadFinished {
                dl_id: dl_id.to_string(),
                status: DownloadStatus::InProgress,
                error: None,
            },
        );
    } else if st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
        let mut rec = 0_i64;
        let mut tot = 0_i64;
        unsafe {
            let _ = op.BytesReceived(&mut rec);
            let _ = op.TotalBytesToReceive(&mut tot);
        }
        if rec > 0 || tot > 0 {
            post_event(
                parent_hwnd,
                tx,
                AppEvent::DownloadProgress {
                    dl_id: dl_id.to_string(),
                    received: rec.max(0) as u64,
                    total: if tot > 0 { Some(tot as u64) } else { None },
                },
            );
        }
        if let Some(ec) = ec_weak.upgrade() {
            ec.webview_dl_ops.borrow_mut().remove(dl_id);
        }
        post_event(
            parent_hwnd,
            tx,
            AppEvent::DownloadFinished {
                dl_id: dl_id.to_string(),
                status: DownloadStatus::Completed,
                error: None,
            },
        );
    } else if st == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
        let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED;
        unsafe {
            let _ = op.InterruptReason(&mut reason);
        }
        if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED {
            post_event(
                parent_hwnd,
                tx,
                AppEvent::DownloadFinished {
                    dl_id: dl_id.to_string(),
                    status: DownloadStatus::Paused,
                    error: None,
                },
            );
        } else {
            if let Some(ec) = ec_weak.upgrade() {
                ec.webview_dl_ops.borrow_mut().remove(dl_id);
            }
            let (status, err) = if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                (DownloadStatus::Cancelled, None)
            } else {
                (DownloadStatus::Failed, Some("Koneksi terputus".into()))
            };
            post_event(
                parent_hwnd,
                tx,
                AppEvent::DownloadFinished {
                    dl_id: dl_id.to_string(),
                    status,
                    error: err,
                },
            );
        }
    }
}

pub(crate) fn attach_webview_download_op(
    parent_hwnd: HWND,
    tx: Sender<AppEvent>,
    env_cache: &Rc<EnvCache>,
    dl_id: String,
    op: ICoreWebView2DownloadOperation,
) {
    env_cache
        .webview_dl_ops
        .borrow_mut()
        .insert(dl_id.clone(), op.clone());

    let mut t2: i64 = 0;
    let tx_p = tx.clone();
    let id_p = dl_id.clone();
    let prog_h = BytesReceivedChangedEventHandler::create(Box::new(move |op_opt, _| {
        if let Some(op) = op_opt {
            let mut rec = 0_i64;
            let mut tot = 0_i64;
            unsafe {
                let _ = op.BytesReceived(&mut rec);
                let _ = op.TotalBytesToReceive(&mut tot);
            }
            post_event(
                parent_hwnd,
                &tx_p,
                AppEvent::DownloadProgress {
                    dl_id: id_p.clone(),
                    received: rec.max(0) as u64,
                    total: if tot > 0 { Some(tot as u64) } else { None },
                },
            );
        }
        Ok(())
    }));
    unsafe {
        let _ = op.add_BytesReceivedChanged(&prog_h, &mut t2);
    }

    let ec_weak = Rc::downgrade(env_cache);
    let tx_s = tx.clone();
    let id_s = dl_id.clone();
    let state_h = StateChangedEventHandler::create(Box::new(move |op_opt, _| {
        if let Some(op) = op_opt {
            emit_webview_download_state(parent_hwnd, &tx_s, &ec_weak, &id_s, &op);
        }
        Ok(())
    }));
    unsafe {
        let _ = op.add_StateChanged(&state_h, &mut t2);
    }

    // Check synchronous completion race if op already finished before handlers attached
    let mut init_st = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
    unsafe {
        let _ = op.State(&mut init_st);
    }
    if init_st != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
        let ec_now = Rc::downgrade(env_cache);
        emit_webview_download_state(parent_hwnd, &tx, &ec_now, &dl_id, &op);
    }
}
