//! Misc remaining modals (history clear, adblock whitelist, sound volume, session restore, default-browser, notices, sync-click confirm).
//!
//! Child of `app_window::modal_dispatch`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

pub(super) fn modal_misc(bundle: &WindowBundle, modal: PendingModal, hwnd: HWND, factories: Rc<D2dFactorySet>, palette: ThemePalette, core: Arc<CoreContext>) {
    match modal {
        PendingModal::ClearHistory { profile_id, profile_name } => {
            if show_confirm_modal(
                hwnd,
                factories,
                palette,
                "Bersihkan Riwayat",
                &format!("Hapus seluruh riwayat penjelajahan profil \"{profile_name}\"?"),
                "Bersihkan",
            ) {
                core.history.clear(&profile_id, ClearRange::All, unix_now_ms());
                core.history.flush_dirty();
                let mut bw = bundle.state.borrow_mut();
                bw.reload_history_rows();
                bw.sync_drawer(false);
                bw.repaint();
            }
        }

        PendingModal::AddAdblockWhitelist(err) => {
            let mut cur_err = err;
            while let Some(raw_dom) =
                show_adblock_whitelist_modal(hwnd, factories.clone(), palette, cur_err.as_deref())
            {
                let res = {
                    let mut p = core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                    let r = add_whitelist(&mut p.adblock.whitelist, &raw_dom);
                    if r.is_ok() {
                        if let Err(persist_err) = save_preferences(&core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                    }
                    r
                };
                match res {
                    Ok(_) => {
                        let bw = bundle.state.borrow();
                        bw.sync_all_adblock_shields();
                        bw.reload_active_if_web();
                        bw.sync_drawer(false);
                        bw.repaint();
                        break;
                    }
                    Err(e) => {
                        cur_err = Some(e);
                    }
                }
            }
        }

        PendingModal::CustomSoundVolume { init_val, error } => {
            let mut cur_val = init_val;
            let mut cur_err = error;
            while let Some(raw) = show_custom_sound_volume_modal(
                hwnd,
                factories.clone(),
                palette,
                &cur_val,
                cur_err.as_deref(),
            ) {
                match parse_sound_volume_input(&raw) {
                    Ok(vol) => {
                        let mut bw = bundle.state.borrow_mut();
                        bw.handle_drawer_action(DrawerAction::SetSoundVolume(vol));
                        break;
                    }
                    Err(e) => {
                        cur_val = raw;
                        cur_err = Some(e);
                    }
                }
            }
        }

        PendingModal::ConfirmDeleteDownloadFromDisk {
            id,
            is_torrent,
            name,
            path,
        } => {
            let msg = format!(
                "Pindahkan berkas unduhan ini ke Recycle Bin dan hapus dari riwayat?\n\nNama: {name}\nLokasi: {path}"
            );
            if show_warning_confirm_modal(
                hwnd,
                factories.clone(),
                palette,
                "Hapus Unduhan ke Recycle Bin",
                &msg,
                "Hapus",
            ) {
                let mut delete_err: Option<String> = None;
                if is_torrent {
                    core.torrents.remove_task(&id, true);
                } else {
                    {
                        let bw = bundle.state.borrow();
                        if let Some(entry) = bw.downloads.iter().find(|d| d.id == id) {
                            if entry.engine == DownloadEngineKind::WebView
                                && matches!(entry.status, DownloadStatus::InProgress | DownloadStatus::Paused)
                            {
                                bw.env_cache.cancel_webview_download(&id);
                            }
                        }
                    }
                    if let Err(err) = core.downloads.try_remove_entry_with_disk(&id, true) {
                        delete_err = Some(err);
                    }
                }
                let mut bw = bundle.state.borrow_mut();
                bw.downloads = core.downloads.list();
                bw.torrents = core.torrents.snapshot_tasks();
                bw.sync_drawer(false);
                bw.repaint();
                drop(bw);
                if let Some(err) = delete_err {
                    let _ = show_confirm_modal(
                        hwnd,
                        factories,
                        palette,
                        "Gagal Memindahkan ke Recycle Bin",
                        &err,
                        "Tutup",
                    );
                }
            }
        }

        PendingModal::RestoreSession { session } => {
            // Audit item 15: opt-in restore prompt at startup.
            let count = session.tabs.len();
            let msg = if session.clean_shutdown {
                format!("Pulihkan {count} tab dari sesi sebelumnya?")
            } else {
                format!(
                    "Browserin tampaknya ditutup paksa pada sesi sebelumnya. Pulihkan {count} tab?"
                )
            };
            let restore = show_warning_confirm_modal(
                hwnd,
                factories,
                palette,
                "Pulihkan Sesi Sebelumnya?",
                &msg,
                "Pulihkan",
            );
            let mut bw = bundle.state.borrow_mut();
            if restore {
                bw.restore_session_tabs(&session);
            } else if bw.tabs.is_empty() {
                if let Some((pk, eph, u)) = bw.pending_startup_tab.take() {
                    bw.open_tab(pk, eph, u.as_deref());
                }
            }
            bw.layout_children();
            bw.repaint();
        }

        PendingModal::ConfirmDefaultBrowserUnregister => {
            let msg = concat!(
                "Hapus registrasi Browserin dari daftar Default Apps Windows?\n\n",
                "Asosiasi protokol HTTP/HTTPS serta berkas HTML dan PDF untuk akun ini akan dilepas dari Windows Settings."
            );
            if show_warning_confirm_modal(
                hwnd,
                factories,
                palette,
                "Hapus Registrasi Browser Default?",
                msg,
                "Hapus",
            ) {
                let mut bw = bundle.state.borrow_mut();
                match unregister_default_browser() {
                    Ok(()) => {
                        bw.default_browser_status = query_default_browser_status();
                        bw.default_browser_notice = Some("Registrasi Browser Default dihapus.".into());
                    }
                    Err(e) => {
                        bw.default_browser_notice = Some(e);
                    }
                }
                bw.sync_drawer(false);
                bw.repaint();
            }
        }

        PendingModal::InfoNotice { title, message } => {
            let _ = show_confirm_modal(hwnd, factories, palette, &title, &message, "Tutup");
        }

        PendingModal::ConfirmSyncClick(tid) => {
            let warning_msg = concat!(
                "Aktifkan Sync Click hanya saat menguji UI aman (tab, modal, drawer).\n\n",
                "Risiko jika tombol aksi diklik saat fitur ini aktif:\n",
                "- Double POST / mutasi API ganda (simpan, bayar, atau hapus terkirim 2 kali).\n",
                "- Double upload file / pemilih berkas (<input type=\"file\">) terbuka 2 kali.\n",
                "- Unduhan, tab baru, atau aksi DOM tidak sinkron jika struktur Mobile & Desktop berbeda.\n\n",
                "Matikan kembali Sync Click sebelum menekan tombol submit atau transaksi."
            );
            if show_warning_confirm_modal(
                hwnd,
                factories,
                palette,
                "Aktifkan Sync Click?",
                warning_msg,
                "Aktifkan",
            ) {
                let mut bw = bundle.state.borrow_mut();
                if let Some(t) = bw.tabs.iter_mut().find(|x| x.entry.id == tid) {
                    t.split.sync_click = true;
                }
                if bw.drawer == Some(DrawerTab::DeveloperToolbox) {
                    bw.sync_drawer(false);
                }
                bw.repaint();
            }
        }
        _ => {}
    }
}
