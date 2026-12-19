//! Download-related modals (clear, dir pick, URL/torrent add, torrent confirms).
//!
//! Child of `app_window::modal_dispatch`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

pub(super) fn modal_downloads(bundle: &WindowBundle, modal: PendingModal, hwnd: HWND, factories: Rc<D2dFactorySet>, palette: ThemePalette, core: Arc<CoreContext>) {
    match modal {
        PendingModal::ClearDownloads => {
            if show_confirm_modal(
                hwnd,
                factories,
                palette,
                "Bersihkan Riwayat Unduhan",
                "Hapus seluruh riwayat unduhan yang selesai, gagal, atau dibatalkan?",
                "Bersihkan",
            ) {
                core.downloads.clear_finished();
                core.torrents.clear_finished();
                let mut bw = bundle.state.borrow_mut();
                bw.downloads = core.downloads.list();
                bw.torrents = core.torrents.snapshot_tasks();
                bw.sync_drawer(false);
                bw.repaint();
            }
        }

        PendingModal::PickDownloadsDir => {
            let cur = core.effective_downloads_dir();
            if let Some(dir) = pick_folder(hwnd, Some(&cur)) {
                {
                    let mut p = core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    p.downloads_dir = Some(dir.display().to_string());
                    p.group_downloads_by_profile = false;
                    if let Err(persist_err) = save_preferences(&core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                }
                bundle.state.borrow().sync_drawer(false);
            }
        }

        PendingModal::DownloadUrl { init_url, error } => {
            let mut cur_init = init_url;
            let mut cur_err = error;
            while let Some((raw_url, file_opt)) = show_download_url_modal(
                hwnd,
                factories.clone(),
                palette,
                &cur_init,
                cur_err.as_deref(),
            ) {
                let trimmed = raw_url.trim();
                let candidate = if trimmed.starts_with("http://") || trimmed.starts_with("https://")
                {
                    trimmed.replace(' ', "%20")
                } else {
                    format!("https://{}", trimmed.replace(' ', "%20"))
                };
                let after_scheme = candidate
                    .strip_prefix("https://")
                    .or_else(|| candidate.strip_prefix("http://"))
                    .unwrap_or("");
                let host = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
                if trimmed.is_empty()
                    || host.is_empty()
                    || (!trimmed.starts_with("http://")
                        && !trimmed.starts_with("https://")
                        && (trimmed.contains(char::is_whitespace)
                            || (!host.contains('.') && !host.starts_with("localhost"))))
                {
                    cur_init = raw_url;
                    cur_err = Some("Masukkan URL http:// atau https:// yang valid.".into());
                    continue;
                }
                let bw = bundle.state.borrow_mut();
                let (
                    tab_id,
                    profile_id,
                    profile_name,
                    profile_color,
                    is_ephemeral,
                    proxy_url,
                    target_dir,
                    threads,
                ) = bw.resolve_download_target_context(None);
                if !tab_id.is_empty() {
                    if let Some(ctrl) = bw.controllers.borrow().get(&tab_id) {
                        ctrl.request_manual_download_with_session(
                            bw.hwnd,
                            bw.tx.clone(),
                            tab_id,
                            profile_id,
                            profile_name,
                            profile_color,
                            is_ephemeral,
                            candidate,
                            target_dir,
                            file_opt,
                            threads,
                            proxy_url,
                        );
                        break;
                    }
                }
                let tx_m = bw.tx.clone();
                post_event(
                    bw.hwnd,
                    &tx_m,
                    AppEvent::ManualDownloadReady {
                        tab_id,
                        profile_id,
                        profile_name,
                        profile_color,
                        is_ephemeral,
                        url: candidate,
                        target_dir,
                        file_name_override: file_opt,
                        threads,
                        cookie_header: None,
                        user_agent: None,
                        proxy_url,
                    },
                );
                break;
            }
        }

        PendingModal::AddTorrent { init_input, error } => {
            let mut cur_init = init_input;
            let mut cur_err = error;
            while let Some(raw_input) = show_torrent_prompt_modal(
                hwnd,
                factories.clone(),
                palette,
                &cur_init,
                cur_err.as_deref(),
            ) {
                let trimmed = raw_input.trim();
                let (
                    tab_id,
                    profile_id,
                    profile_name,
                    profile_color,
                    is_ephemeral,
                    proxy_url,
                    save_dir,
                    _,
                ) = {
                    let bw = bundle.state.borrow();
                    bw.resolve_download_target_context(None)
                };

                if is_magnet_uri(trimmed) {
                    if let Err(e) = parse_magnet_info(trimmed) {
                        cur_init = raw_input;
                        cur_err = Some(e);
                        continue;
                    }
                    let tor_socks = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).torrent.socks5_proxy.clone();
                    if proxy_url.is_some() && tor_socks.is_none() {
                        let mut bw = bundle.state.borrow_mut();
                        bw.pending_modal = Some(PendingModal::ConfirmTorrentMagnet {
                            uri: trimmed.to_string(),
                            profile_id,
                            profile_name,
                            profile_color,
                            is_ephemeral,
                            save_dir,
                            proxy_url,
                        });
                        break;
                    }
                    if let Err(e) = core.torrents.add_magnet(
                        trimmed,
                        &profile_id,
                        &profile_name,
                        &profile_color,
                        is_ephemeral,
                        &save_dir,
                    ) {
                        cur_init = raw_input;
                        cur_err = Some(e);
                        continue;
                    }
                    let mut bw = bundle.state.borrow_mut();
                    bw.torrents = core.torrents.snapshot_tasks();
                    bw.drawer = Some(DrawerTab::Downloads);
                    bw.sync_drawer(true);
                    bw.repaint();
                    break;
                }

                if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                    let bw = bundle.state.borrow();
                    if !tab_id.is_empty() {
                        if let Some(ctrl) = bw.controllers.borrow().get(&tab_id) {
                            ctrl.request_manual_torrent_with_session(
                                bw.hwnd,
                                bw.tx.clone(),
                                tab_id,
                                profile_id,
                                profile_name,
                                profile_color,
                                is_ephemeral,
                                trimmed.to_string(),
                                save_dir,
                                proxy_url,
                                false,
                            );
                            break;
                        }
                    }
                    spawn_fetch_torrent_with_cookies(
                        None,
                        bw.hwnd,
                        bw.tx.clone(),
                        tab_id,
                        profile_id,
                        profile_name,
                        profile_color,
                        is_ephemeral,
                        trimmed.to_string(),
                        save_dir,
                        proxy_url,
                        false,
                    );
                    break;
                }

                let local_path = std::path::Path::new(trimmed.trim_matches('"'));
                let bytes = match std::fs::read(local_path) {
                    Ok(b) => b,
                    Err(e) => {
                        cur_init = raw_input;
                        cur_err = Some(format!("Masukkan link magnet:?, URL .torrent, atau file .torrent valid ({e})."));
                        continue;
                    }
                };
                if let Err(e) = parse_torrent_file_info(&bytes) {
                    cur_init = raw_input;
                    cur_err = Some(e);
                    continue;
                }
                let tor_socks = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).torrent.socks5_proxy.clone();
                if proxy_url.is_some() && tor_socks.is_none() {
                    let mut bw = bundle.state.borrow_mut();
                    bw.pending_modal = Some(PendingModal::ConfirmTorrentBytes {
                        bytes,
                        source_url: local_path.display().to_string(),
                        profile_id,
                        profile_name,
                        profile_color,
                        is_ephemeral,
                        save_dir,
                        proxy_url,
                    });
                    break;
                }
                if let Err(e) = core.torrents.add_torrent_bytes(
                    bytes,
                    &local_path.display().to_string(),
                    &profile_id,
                    &profile_name,
                    &profile_color,
                    is_ephemeral,
                    &save_dir,
                ) {
                    cur_init = raw_input;
                    cur_err = Some(e);
                    continue;
                }
                let mut bw = bundle.state.borrow_mut();
                bw.torrents = core.torrents.snapshot_tasks();
                bw.drawer = Some(DrawerTab::Downloads);
                bw.sync_drawer(true);
                bw.repaint();
                break;
            }
        }

        PendingModal::ConfirmTorrentMagnet {
            uri,
            profile_id,
            profile_name,
            profile_color,
            is_ephemeral,
            save_dir,
            proxy_url,
        } => {
            if let Ok(parsed) = parse_magnet_info(&uri) {
                let title_disp = parsed
                    .display_name
                    .unwrap_or_else(|| format!("magnet-{}", &parsed.info_hash[..parsed.info_hash.len().min(12)]));
                let tor_socks = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).torrent.socks5_proxy.clone();
                let mut msg = format!(
                    "Nama: {title_disp}\nProfil: {profile_name}\nFolder: {}",
                    save_dir.display()
                );
                let is_warn = proxy_url.is_some() && tor_socks.is_none();
                if let Some(socks) = tor_socks.as_deref() {
                    msg.push_str(&format!("\nJalur Torrent: {socks}"));
                } else if is_warn {
                    msg.push_str("\n\nPeringatan Proxy: Profil ini memakai Proxy, namun lalu lintas P2P/DHT torrent berjalan langsung (Direct).");
                }
                let accepted = if is_warn {
                    show_warning_confirm_modal(hwnd, factories, palette, "Konfirmasi Unduh Torrent", &msg, "Mulai Unduh")
                } else {
                    show_confirm_modal(hwnd, factories, palette, "Konfirmasi Unduh Torrent", &msg, "Mulai Unduh")
                };
                if accepted {
                    let add_result = core.torrents.add_magnet(
                        &uri,
                        &profile_id,
                        &profile_name,
                        &profile_color,
                        is_ephemeral,
                        &save_dir,
                    );
                    let mut bw = bundle.state.borrow_mut();
                    if let Err(e) = add_result {
                        bw.action_notice = Some(format!("Gagal memulai torrent: {e}"));
                    }
                    bw.torrents = core.torrents.snapshot_tasks();
                    bw.drawer = Some(DrawerTab::Downloads);
                    bw.sync_drawer(true);
                    bw.repaint();
                }
            }
        }

        PendingModal::ConfirmTorrentBytes {
            bytes,
            source_url,
            profile_id,
            profile_name,
            profile_color,
            is_ephemeral,
            save_dir,
            proxy_url,
        } => {
            if let Ok(meta) = parse_torrent_file_info(&bytes) {
                let size_s = format_bytes_human(meta.total_bytes);
                let tor_socks = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).torrent.socks5_proxy.clone();
                let mut msg = format!(
                    "Nama: {}\nUkuran: {size_s} | Profil: {profile_name}\nFolder: {}",
                    meta.name,
                    save_dir.display()
                );
                let is_warn = proxy_url.is_some() && tor_socks.is_none();
                if let Some(socks) = tor_socks.as_deref() {
                    msg.push_str(&format!("\nJalur Torrent: {socks}"));
                } else if is_warn {
                    msg.push_str("\n\nPeringatan Proxy: Profil ini memakai Proxy, namun lalu lintas P2P/DHT torrent berjalan langsung (Direct).");
                }
                let allow_save_file =
                    source_url.starts_with("http://") || source_url.starts_with("https://");
                match show_torrent_confirm_modal(
                    hwnd,
                    factories.clone(),
                    palette,
                    &msg,
                    is_warn,
                    allow_save_file,
                ) {
                    TorrentConfirmChoice::StartTorrent => {
                        let add_result = core.torrents.add_torrent_bytes(
                            bytes,
                            &source_url,
                            &profile_id,
                            &profile_name,
                            &profile_color,
                            is_ephemeral,
                            &save_dir,
                        );
                        let mut bw = bundle.state.borrow_mut();
                        if let Err(e) = add_result {
                            bw.action_notice = Some(format!("Gagal memulai torrent: {e}"));
                        }
                        bw.torrents = core.torrents.snapshot_tasks();
                        bw.drawer = Some(DrawerTab::Downloads);
                        bw.sync_drawer(true);
                        bw.repaint();
                    }
                    TorrentConfirmChoice::SaveTorrentFile => {
                        let raw_name = infer_torrent_save_filename(&source_url, &meta.name);
                        match core.downloads.save_completed_bytes_file(
                            &bytes,
                            &raw_name,
                            &source_url,
                            &profile_id,
                            &profile_name,
                            &profile_color,
                            is_ephemeral,
                            &save_dir,
                        ) {
                            Ok(_) => {
                                let mut bw = bundle.state.borrow_mut();
                                bw.downloads = core.downloads.list();
                                bw.drawer = Some(DrawerTab::Downloads);
                                bw.sync_drawer(true);
                                bw.repaint();
                            }
                            Err(err) => {
                                let _ = show_confirm_modal(
                                    hwnd,
                                    factories,
                                    palette,
                                    "Gagal Simpan Torrent",
                                    &err,
                                    "Tutup",
                                );
                            }
                        }
                    }
                    TorrentConfirmChoice::Cancel => {}
                }
            }
        }
        _ => {}
    }
}
