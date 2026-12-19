use super::*;
use super::download_ops::{attach_webview_download_op, spawn_fetch_torrent_with_cookies};
use super::helpers::{cookie_header_from_list, read_webview_user_agent};

pub(super) fn wire_download_starting(
    parent_hwnd: HWND,
    core: &ICoreWebView2,
    token: &mut i64,
    tx: &Sender<AppEvent>,
    params: &TabSpawnParams,
    env_cache: &Rc<EnvCache>,
) {
    // DownloadStarting (smart probe: upgrades Range-capable HTTP/S files to Level 2 segmented engine)
    let tx_dl = tx.clone();
    let tid_dl = params.tab_id.clone();
    let pid_dl = params.profile_id.clone();
    let pname_dl = params.profile_name.clone();
    let pcol_dl = params.profile_color.clone();
    let eph_dl = params.is_ephemeral;
    let proxy_dl = params.proxy_url.clone();
    let dl_provider = params.download_prefs_provider.clone();
    let ec_dl = env_cache.clone();
    let dl_h = DownloadStartingEventHandler::create(Box::new(move |wv_opt, args| unsafe {
        let Some(args) = args else { return Ok(()) };
        let Ok(op) = args.DownloadOperation() else { return Ok(()) };

        let mut raw_path = PWSTR::null();
        let mut raw_uri = PWSTR::null();
        let orig_path = if args.ResultFilePath(&mut raw_path).is_ok() {
            take_pwstr(raw_path)
        } else {
            "download.bin".into()
        };
        let dl_url = if op.Uri(&mut raw_uri).is_ok() {
            take_pwstr(raw_uri)
        } else {
            String::new()
        };
        let raw_name = std::path::Path::new(&orig_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("download.bin")
            .to_string();
        let dp = dl_provider(&pname_dl);
        let mut raw_mime = PWSTR::null();
        let mime_opt = if op.MimeType(&mut raw_mime).is_ok() {
            let m = take_pwstr(raw_mime);
            if m.trim().is_empty() { None } else { Some(m) }
        } else {
            None
        };
        if dp.torrent_enabled
            && (dl_url.starts_with("http://") || dl_url.starts_with("https://"))
            && roletab_core::torrent::is_torrent_mime_or_path(&dl_url, mime_opt.as_deref())
        {
            let _ = args.SetCancel(true);
            let _ = args.SetHandled(true);
            spawn_fetch_torrent_with_cookies(
                wv_opt.as_ref(),
                parent_hwnd,
                tx_dl.clone(),
                tid_dl.clone(),
                pid_dl.clone(),
                pname_dl.clone(),
                pcol_dl.clone(),
                eph_dl,
                dl_url,
                dp.target_dir,
                proxy_dl.clone(),
                true,
            );
            return Ok(());
        }
        let mut total = 0_i64;
        let _ = op.TotalBytesToReceive(&mut total);
        let total_opt = if total > 0 { Some(total as u64) } else { None };
        let dl_id = format!("dl-{}", uuid::Uuid::new_v4().simple());

        let can_try_segmented = dp.segmented_enabled
            && (dl_url.starts_with("http://") || dl_url.starts_with("https://"));

        if can_try_segmented {
            if let Ok(def) = args.GetDeferral() {
                let ua_opt = wv_opt.as_ref().and_then(read_webview_user_agent);

                ec_dl.pending_downloads.borrow_mut().insert(
                    dl_id.clone(),
                    PendingWebViewDownload {
                        args,
                        def,
                        op,
                        tab_id: tid_dl.clone(),
                        profile_id: pid_dl.clone(),
                        profile_name: pname_dl.clone(),
                        profile_color: pcol_dl.clone(),
                        is_ephemeral: eph_dl,
                        proxy_url: proxy_dl.clone(),
                        dl_url: dl_url.clone(),
                        target_dir: dp.target_dir,
                        raw_name,
                        threads: dp.threads,
                        total_bytes: total_opt,
                    },
                );

                let hwnd_raw = parent_hwnd.0 as isize;
                let spawn_probe = move |cookie_hdr: Option<String>,
                                        tx_probe: Sender<AppEvent>,
                                        id_probe: String,
                                        url_probe: String,
                                        ua_probe: Option<String>,
                                        px_probe: Option<String>| {
                    std::thread::spawn(move || {
                        let probe = probe_http_download(
                            &url_probe,
                            cookie_hdr.as_deref(),
                            ua_probe.as_deref(),
                            px_probe.as_deref(),
                        );
                        post_event(
                            HWND(hwnd_raw as *mut _),
                            &tx_probe,
                            AppEvent::DownloadProbeFinished {
                                dl_id: id_probe,
                                probe,
                                cookie_header: cookie_hdr,
                                user_agent: ua_probe,
                            },
                        );
                    });
                };

                let cookie_dispatched = wv_opt
                    .as_ref()
                    .and_then(|wv| wv.cast::<ICoreWebView2_2>().ok())
                    .and_then(|wv2| wv2.CookieManager().ok())
                    .is_some_and(|cm| {
                        let tx_c = tx_dl.clone();
                        let id_c = dl_id.clone();
                        let url_c = dl_url.clone();
                        let ua_c = ua_opt.clone();
                        let px_c = proxy_dl.clone();
                        let sp = spawn_probe;
                        let handler = GetCookiesCompletedHandler::create(Box::new(move |_, list_opt| {
                            let cookie_hdr = cookie_header_from_list(list_opt);
                            sp(cookie_hdr, tx_c.clone(), id_c.clone(), url_c.clone(), ua_c.clone(), px_c.clone());
                            Ok(())
                        }));
                        let url_w = windows::core::HSTRING::from(dl_url.as_str());
                        cm.GetCookies(&url_w, &handler).is_ok()
                    });

                if !cookie_dispatched {
                    spawn_probe(None, tx_dl.clone(), dl_id, dl_url, ua_opt, proxy_dl.clone());
                }
                return Ok(());
            }
        }

        let _ = std::fs::create_dir_all(&dp.target_dir);
        let target = resolve_unique_download_path(&dp.target_dir, &raw_name);
        let target_str = target.display().to_string();
        let target_w = windows::core::HSTRING::from(target_str.as_str());
        let _ = args.SetResultFilePath(&target_w);
        let _ = args.SetHandled(true);

        post_event(
            parent_hwnd,
            &tx_dl,
            AppEvent::DownloadStarted {
                dl_id: dl_id.clone(),
                tab_id: tid_dl.clone(),
                profile_id: pid_dl.clone(),
                profile_name: pname_dl.clone(),
                profile_color: pcol_dl.clone(),
                is_ephemeral: eph_dl,
                url: dl_url,
                file_name: target
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("download.bin")
                    .to_string(),
                path: target_str,
                total_bytes: total_opt,
            },
        );
        attach_webview_download_op(parent_hwnd, tx_dl.clone(), &ec_dl, dl_id, op);
        Ok(())
    }));
    if let Ok(wv4) = core.cast::<ICoreWebView2_4>() {
        unsafe {
            let _ = wv4.add_DownloadStarting(&dl_h, token);
        }
    }
}
