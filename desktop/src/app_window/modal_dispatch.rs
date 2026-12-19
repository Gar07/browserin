//! Pending-modal dispatch extracted from `app_window` (audit item 18).
//!
//! This is a child module of `app_window`, so it intentionally uses
//! `super::*` to reach the shell state, palette, and dialog helpers the
//! modal arms already depended on. Behavior is unchanged by the move.

use super::*;

pub(super) enum PendingModal {
    ClearHistory { profile_id: String, profile_name: String },
    ClearDownloads,
    CreateProfile,
    EditProfile(String),
    EditProfileDns { profile_id: String, force_custom: bool },
    EditProfileProxy { profile_id: String, force_mode: Option<ProxyMode> },
    EditTorrentProxy,
    LockSetup(Option<String>),
    LockChange(Option<String>),
    LockDisable(Option<String>),
    AddAdblockWhitelist(Option<String>),
    CustomSoundVolume { init_val: String, error: Option<String> },
    AddCredential(String),
    ImportProfile,
    ExportProfile(String),
    ImportBookmarksHtml,
    ExportBookmarksHtml,
    BookmarkUpsert {
        edit_id: Option<String>,
        title: String,
        url: String,
        folder: String,
        target_profile_id: Option<String>,
        profile_only: bool,
        favicon_url: Option<String>,
    },
    ClearProfileCache(String),
    ClearAllCache,
    ClearProfileData(String),
    DeleteProfile(String),
    PickDownloadsDir,
    DownloadUrl { init_url: String, error: Option<String> },
    AddTorrent { init_input: String, error: Option<String> },
    ConfirmTorrentMagnet {
        uri: String,
        profile_id: String,
        profile_name: String,
        profile_color: String,
        is_ephemeral: bool,
        save_dir: PathBuf,
        proxy_url: Option<String>,
    },
    ConfirmTorrentBytes {
        bytes: Vec<u8>,
        source_url: String,
        profile_id: String,
        profile_name: String,
        profile_color: String,
        is_ephemeral: bool,
        save_dir: PathBuf,
        proxy_url: Option<String>,
    },
    ConfirmDeleteDownloadFromDisk {
        id: String,
        is_torrent: bool,
        name: String,
        path: String,
    },
    InfoNotice {
        title: String,
        message: String,
    },
    ConfirmSyncClick(String),
    ConfirmDefaultBrowserUnregister,
    ConfirmDeletePassword {
        profile_id: String,
        entry_id: String,
        origin: String,
        username: String,
    },
    MobileCustomDevice(String),
    MobileCustomCoords(String),
    RestoreSession { session: SavedSession },
}

/// A regular tab captured at close time for Ctrl+Shift+T reopen (item 15).
#[derive(Debug, Clone)]

pub(super) fn exec_pending_modal(bundle: &WindowBundle) {
    let modal = {
        let mut bw = bundle.state.borrow_mut();
        bw.pending_modal.take()
    };
    let Some(modal) = modal else {
        return;
    };
    let (hwnd, factories, palette, core) = {
        let bw = bundle.state.borrow();
        (bw.hwnd, bw.factories.clone(), bw.palette, bw.core.clone())
    };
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
        PendingModal::CreateProfile => {
            let presets: Vec<String> = PROFILE_COLOR_PRESETS.iter().map(|s| (*s).to_string()).collect();
            let mut init_name = String::new();
            let mut init_col = presets[1].clone();
            let mut init_url = String::new();
            let mut err: Option<String> = None;
            while let Some(res) = show_profile_form_modal(
                hwnd,
                factories.clone(),
                palette,
                "Buat Profil",
                "Buat Profil",
                presets.clone(),
                &init_name,
                &init_col,
                &init_url,
                err.as_deref(),
            ) {
                let opt_url = if res.default_url.trim().is_empty() {
                    None
                } else {
                    Some(res.default_url.as_str())
                };
                match create_profile_record(
                    &core.profiles_dir,
                    &core.profiles_store_path,
                    &core.profile_names_path,
                    &res.name,
                    Some(&res.color),
                    opt_url,
                ) {
                    Ok(rec) => {
                        let mut bw = bundle.state.borrow_mut();
                        bw.open_tab(rec.id, false, None);
                        bw.sync_drawer(false);
                        bw.repaint();
                        return;
                    }
                    Err(msg) => {
                        init_name = res.name;
                        init_col = res.color;
                        init_url = res.default_url;
                        err = Some(msg);
                    }
                }
            }
        }
        PendingModal::EditProfile(pid) => {
            let Some(rec) = find_profile_record(
                &core.profiles_dir,
                &core.profiles_store_path,
                &core.profile_names_path,
                &pid,
            ) else {
                return;
            };
            let presets: Vec<String> = PROFILE_COLOR_PRESETS.iter().map(|s| (*s).to_string()).collect();
            let mut init_name = rec.name;
            let mut init_col = rec.color;
            let mut init_url = rec.default_url.unwrap_or_default();
            let mut err: Option<String> = None;
            while let Some(res) = show_profile_form_modal(
                hwnd,
                factories.clone(),
                palette,
                "Edit Profil",
                "Simpan",
                presets.clone(),
                &init_name,
                &init_col,
                &init_url,
                err.as_deref(),
            ) {
                match update_profile_record(
                    &core.profiles_dir,
                    &core.profiles_store_path,
                    &core.profile_names_path,
                    &pid,
                    &res.name,
                    Some(&res.color),
                    Some(Some(&res.default_url)),
                    None,
                    None,
                ) {
                    Ok(updated) => {
                        let mut bw = bundle.state.borrow_mut();
                        for t in &mut bw.tabs {
                            if !t.entry.is_ephemeral && t.entry.profile_id == updated.id {
                                t.entry.profile_key = updated.name.clone();
                                t.entry.profile_color = updated.color.clone();
                            }
                        }
                        bw.sync_drawer(false);
                        bw.repaint();
                        return;
                    }
                    Err(msg) => {
                        init_name = res.name;
                        init_col = res.color;
                        init_url = res.default_url;
                        err = Some(msg);
                    }
                }
            }
        }
        PendingModal::EditProfileDns {
            profile_id,
            force_custom,
        } => {
            let Some(rec) = find_profile_record(
                &core.profiles_dir,
                &core.profiles_store_path,
                &core.profile_names_path,
                &profile_id,
            ) else {
                return;
            };
            let mut init_mode = if force_custom {
                DnsMode::Custom
            } else {
                rec.dns_mode
            };
            let mut init_tpl = rec.dns_template.unwrap_or_default();
            let mut err: Option<String> = None;
            while let Some(res) = show_profile_dns_modal(
                hwnd,
                factories.clone(),
                palette,
                &rec.name,
                init_mode.clone(),
                &init_tpl,
                err.as_deref(),
            ) {
                let mut bw = bundle.state.borrow_mut();
                match bw.apply_profile_dns_update(&profile_id, res.mode.clone(), Some(&res.template)) {
                    Ok(()) => {
                        bw.sync_drawer(false);
                        bw.repaint();
                        return;
                    }
                    Err(msg) => {
                        init_mode = res.mode;
                        init_tpl = res.template;
                        err = Some(msg);
                    }
                }
            }
        }
        PendingModal::EditProfileProxy {
            profile_id,
            force_mode,
        } => {
            let Some(rec) = find_profile_record(
                &core.profiles_dir,
                &core.profiles_store_path,
                &core.profile_names_path,
                &profile_id,
            ) else {
                return;
            };
            let mut init_mode = force_mode.unwrap_or(rec.proxy_mode);
            let mut init_addr = rec.proxy_address.unwrap_or_default();
            let mut err: Option<String> = None;
            while let Some(res) = show_profile_proxy_modal(
                hwnd,
                factories.clone(),
                palette,
                &rec.name,
                init_mode.clone(),
                &init_addr,
                err.as_deref(),
            ) {
                let mut bw = bundle.state.borrow_mut();
                match bw.apply_profile_proxy_update(&profile_id, res.mode.clone(), Some(&res.address)) {
                    Ok(()) => {
                        bw.sync_drawer(false);
                        bw.repaint();
                        return;
                    }
                    Err(msg) => {
                        init_mode = res.mode;
                        init_addr = res.address;
                        err = Some(msg);
                    }
                }
            }
        }
        PendingModal::EditTorrentProxy => {
            let mut init_val = core
                .preferences
                .lock()
                .unwrap()
                .torrent
                .socks5_proxy
                .clone()
                .unwrap_or_default();
            let mut err: Option<String> = None;
            while let Some(raw) = show_torrent_proxy_modal(
                hwnd,
                factories.clone(),
                palette,
                &init_val,
                err.as_deref(),
            ) {
                match normalize_torrent_socks5_proxy(Some(&raw)) {
                    Ok(norm) => {
                        let tor_prefs = {
                            let mut p = core.preferences.lock().unwrap_or_else(|e| e.into_inner());
                            p.torrent.socks5_proxy = norm;
                            if let Err(persist_err) = save_preferences(&core.prefs_path, &p) { eprintln!("Gagal menyimpan preferensi: {persist_err}"); }
                            p.torrent.clone()
                        };
                        core.torrents.apply_preferences(tor_prefs);
                        let bw = bundle.state.borrow();
                        bw.sync_drawer(false);
                        bw.repaint();
                        return;
                    }
                    Err(msg) => {
                        init_val = raw;
                        err = Some(msg);
                    }
                }
            }
        }
        PendingModal::AddCredential(pid) => {
            let Some(rec) = find_profile_record(
                &core.profiles_dir,
                &core.profiles_store_path,
                &core.profile_names_path,
                &pid,
            ) else {
                return;
            };
            let mut init_origin = {
                let bw = bundle.state.borrow();
                bw.active_tab()
                    .and_then(|t| normalize_password_origin(&t.entry.url))
                    .unwrap_or_default()
            };
            let mut init_user = String::new();
            let mut err: Option<String> = None;
            while let Some(res) = show_credential_modal(
                hwnd,
                factories.clone(),
                palette,
                &rec.name,
                &init_origin,
                &init_user,
                err.as_deref(),
            ) {
                match core.passwords.upsert_credential(
                    &pid,
                    &res.origin,
                    &res.username,
                    &res.password,
                    unix_now_secs(),
                ) {
                    Ok(_) => {
                        let bw = bundle.state.borrow();
                        bw.sync_drawer(false);
                        return;
                    }
                    Err(msg) => {
                        init_origin = res.origin;
                        init_user = res.username;
                        err = Some(msg);
                    }
                }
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
        PendingModal::ImportProfile => {
            if let Some(src) = pick_open_zip(hwnd) {
                let encrypted = is_encrypted_profile_archive(&src).unwrap_or(false);
                let mut result: Option<Result<ProfileRecord, String>> = None;
                if encrypted {
                    let mut cur_err: Option<String> = None;
                    while let Some(pw) = show_import_profile_passphrase_modal(
                        hwnd,
                        factories.clone(),
                        palette,
                        cur_err.as_deref(),
                    ) {
                        match import_profile_archive_to_dir(
                            &core.profiles_dir,
                            &core.profiles_store_path,
                            &core.profile_names_path,
                            &src,
                            Some(&pw),
                        ) {
                            Ok(rec) => {
                                result = Some(Ok(rec));
                                break;
                            }
                            Err(e) => {
                                cur_err = Some(e);
                            }
                        }
                    }
                } else {
                    result = Some(import_profile_archive_to_dir(
                        &core.profiles_dir,
                        &core.profiles_store_path,
                        &core.profile_names_path,
                        &src,
                        None,
                    ));
                }
                if let Some(res) = result {
                    let msg = match res {
                        Ok(rec) => format!(
                            "Profil \"{}\" berhasil diimpor.\n\nProxy dan DNS profil hasil impor direset ke Direct/Sistem demi keamanan; atur ulang secara eksplisit bila diperlukan.",
                            rec.name
                        ),
                        Err(e) => format!("Impor profil gagal:\n{e}"),
                    };
                    let _ = show_confirm_modal(
                        hwnd,
                        factories.clone(),
                        palette,
                        "Impor Profil",
                        &msg,
                        "Tutup",
                    );
                }
                let bw = bundle.state.borrow();
                bw.sync_drawer(false);
                bw.repaint();
            }
        }
        PendingModal::ExportProfile(pid) => {
            if let Some(rec) = find_profile_record(
                &core.profiles_dir,
                &core.profiles_store_path,
                &core.profile_names_path,
                &pid,
            ) {
                let proceed = show_warning_confirm_modal(
                    hwnd,
                    factories.clone(),
                    palette,
                    "Enkripsi Ekspor Profil",
                    "Arsip ekspor berisi manifest profil dan SELURUH data sesi di dalam folder profil (termasuk cookies dan LocalStorage) — direktori cache tidak ikut.\n\nArsip DIENKRIPSI dengan passphrase yang Anda buat berikutnya (Argon2id + ChaCha20-Poly1305). Tanpa passphrase tersebut arsip tidak dapat dibuka/diimpor kembali, dan passphrase TIDAK dapat dipulihkan.\n\nEkspor dari folder profil yang sedang dipakai browser dapat menangkap file sesi yang sedang berubah; tutup tab profil ini terlebih dahulu untuk snapshot paling bersih.",
                    "Lanjutkan",
                );
                if proceed {
                    let mut passphrase: Option<String> = None;
                    let mut cur_err: Option<String> = None;
                    while let Some((pw, confirm)) = show_export_profile_passphrase_modal(
                        hwnd,
                        factories.clone(),
                        palette,
                        cur_err.as_deref(),
                    ) {
                        if pw.chars().count() < 10 {
                            cur_err = Some("Passphrase ekspor minimal 10 karakter.".into());
                            continue;
                        }
                        if pw != confirm {
                            cur_err = Some("Konfirmasi passphrase tidak sama.".into());
                            continue;
                        }
                        passphrase = Some(pw);
                        break;
                    }
                    if let Some(pw) = passphrase {
                        if let Some(dest) = pick_save_zip(hwnd, &rec.name) {
                            let msg = match export_profile_dir_to_zip(
                                &rec,
                                &profile_data_dir(&core.profiles_dir, &rec.id),
                                &dest,
                                &pw,
                            ) {
                                Ok(()) => format!(
                                    "Profil \"{}\" berhasil diekspor terenkripsi ke:\n{}",
                                    rec.name,
                                    dest.display()
                                ),
                                Err(e) => format!("Ekspor profil gagal:\n{e}"),
                            };
                            let _ = show_confirm_modal(
                                hwnd,
                                factories.clone(),
                                palette,
                                "Ekspor Profil",
                                &msg,
                                "Tutup",
                            );
                        }
                    }
                }
            }
        }
        PendingModal::ImportBookmarksHtml => {
            if let Some(path) = pick_open_html(hwnd) {
                let notice = match std::fs::read_to_string(&path) {
                    Ok(html) => match core.bookmarks.import_html(&html, unix_now_secs()) {
                        Ok(n) => format!("{n} bookmark diimpor."),
                        Err(e) => e,
                    },
                    Err(e) => format!("Gagal membaca HTML: {e}"),
                };
                let mut bw = bundle.state.borrow_mut();
                bw.bookmark_notice = Some(notice);
                bw.sync_drawer(false);
                bw.repaint();
            }
        }
        PendingModal::ExportBookmarksHtml => {
            if let Some(path) = pick_save_html(hwnd, "browserin-bookmarks") {
                let html = core.bookmarks.export_html();
                let notice = match std::fs::write(&path, html) {
                    Ok(_) => "Bookmark berhasil diekspor.".to_string(),
                    Err(e) => format!("Gagal mengekspor: {e}"),
                };
                let mut bw = bundle.state.borrow_mut();
                bw.bookmark_notice = Some(notice);
                bw.sync_drawer(false);
                bw.repaint();
            }
        }
        PendingModal::BookmarkUpsert {
            edit_id,
            title,
            url,
            folder,
            target_profile_id,
            profile_only,
            favicon_url,
        } => {
            let def = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
            let profiles = sync_profiles_store(
                &core.profiles_dir,
                &core.profiles_store_path,
                &core.profile_names_path,
                def.as_deref(),
            );
            let mut targets = vec![BookmarkTargetOption {
                profile_id: None,
                label: "Ikuti Tab Aktif".into(),
                badge_color: None,
            }];
            let mut init_target_idx = 0_usize;
            for p in profiles {
                let idx = targets.len();
                if target_profile_id.as_deref() == Some(p.id.as_str()) {
                    init_target_idx = idx;
                }
                targets.push(BookmarkTargetOption {
                    profile_id: Some(p.id),
                    label: p.name,
                    badge_color: Some(p.color),
                });
            }
            if let Some(res) = show_bookmark_modal(
                hwnd,
                factories,
                palette,
                edit_id.is_some(),
                &url,
                &title,
                &folder,
                targets,
                init_target_idx,
                profile_only,
            ) {
                match res {
                    BookmarkModalOutcome::Save {
                        title: next_title,
                        folder: next_folder,
                        target_profile_id: next_pid,
                        profile_only: next_profile_only,
                    } => {
                        let mut bw = bundle.state.borrow_mut();
                        match core.bookmarks.upsert_bookmark(
                            edit_id.as_deref(),
                            &next_title,
                            &url,
                            &next_folder,
                            next_pid,
                            next_profile_only,
                            favicon_url,
                            unix_now_secs(),
                        ) {
                            Ok(_) => {
                                bw.bookmark_notice = Some("Bookmark disimpan.".into());
                            }
                            Err(e) => {
                                bw.bookmark_notice =
                                    Some(format!("Gagal menyimpan bookmark: {e}"));
                            }
                        }
                    }
                    BookmarkModalOutcome::Delete => {
                        if let Some(eid) = edit_id.as_deref() {
                            let mut bw = bundle.state.borrow_mut();
                            match core.bookmarks.remove_bookmark(eid) {
                                Ok(true) => {
                                    bw.bookmark_notice = Some("Bookmark dihapus.".into());
                                }
                                Ok(false) => {
                                    bw.bookmark_notice =
                                        Some("Bookmark tidak ditemukan (sudah terhapus).".into());
                                }
                                Err(e) => {
                                    bw.bookmark_notice =
                                        Some(format!("Gagal menghapus bookmark: {e}"));
                                }
                            }
                        }
                    }
                }
                let bw = bundle.state.borrow();
                bw.sync_drawer(false);
                bw.repaint();
            }
        }
        PendingModal::ClearProfileCache(pid) => {
            let (prof_name, total_sz, cache_sz, open_cnt) = {
                let bw = bundle.state.borrow();
                let name = find_profile_record(
                    &core.profiles_dir,
                    &core.profiles_store_path,
                    &core.profile_names_path,
                    &pid,
                )
                .map(|r| r.name)
                .unwrap_or_else(|| pid.clone());
                let pdir = profile_data_dir(&core.profiles_dir, &pid);
                let total_sz = dir_size_bytes(&pdir);
                let cache_sz = profile_cache_size_bytes(&pdir);
                let open_cnt = bw
                    .tabs
                    .iter()
                    .filter(|t| !t.entry.is_ephemeral && t.entry.profile_id == pid)
                    .count();
                (name, total_sz, cache_sz, open_cnt)
            };
            let mut msg = format!(
                "Bersihkan cache untuk profil \"{prof_name}\"?\n\nUkuran profil: {} | Cache: {}\nFolder yang dibersihkan: Cache, Code Cache, GPUCache.\nCookies, login sesi, dan data situs tetap aman.",
                format_bytes_human(total_sz),
                format_bytes_human(cache_sz)
            );
            if open_cnt > 0 {
                msg.push_str(&format!(
                    "\n\nCatatan: {open_cnt} tab sedang terbuka - sisa file terkunci dibersihkan otomatis saat tab ditutup."
                ));
            }
            if show_confirm_modal(
                hwnd,
                factories,
                palette,
                "Clear Cache",
                &msg,
                "Clear Cache",
            ) {
                let mut bw = bundle.state.borrow_mut();
                bw.clear_cache_for_profile(&pid);
                bw.sync_drawer(false);
                bw.repaint();
            }
        }
        PendingModal::ClearAllCache => {
            let (prof_count, total_sz, cache_sz, active_profiles) = {
                let bw = bundle.state.borrow();
                let def = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
                let profiles = sync_profiles_store(
                    &core.profiles_dir,
                    &core.profiles_store_path,
                    &core.profile_names_path,
                    def.as_deref(),
                );
                let mut tot = 0_u64;
                let mut cache = 0_u64;
                let mut act = 0_usize;
                for p in &profiles {
                    let pdir = profile_data_dir(&core.profiles_dir, &p.id);
                    tot = tot.saturating_add(dir_size_bytes(&pdir));
                    cache = cache.saturating_add(profile_cache_size_bytes(&pdir));
                    if bw
                        .tabs
                        .iter()
                        .any(|t| !t.entry.is_ephemeral && t.entry.profile_id == p.id)
                    {
                        act += 1;
                    }
                }
                (profiles.len(), tot, cache, act)
            };
            let mut msg = format!(
                "Bersihkan cache untuk semua profil ({prof_count} profil)?\n\nTotal ukuran profil: {} | Total cache: {}\nFolder yang dibersihkan: Cache, Code Cache, GPUCache.\nCookies, login sesi, dan data situs di semua profil tetap aman.",
                format_bytes_human(total_sz),
                format_bytes_human(cache_sz)
            );
            if active_profiles > 0 {
                msg.push_str(&format!(
                    "\n\nCatatan: {active_profiles} profil memiliki tab aktif - sisa file terkunci dibersihkan otomatis saat tab ditutup."
                ));
            }
            if show_confirm_modal(
                hwnd,
                factories,
                palette,
                "Clear All Cache",
                &msg,
                "Clear All Cache",
            ) {
                let mut bw = bundle.state.borrow_mut();
                bw.clear_cache_for_all_profiles();
                bw.sync_drawer(false);
                bw.repaint();
            }
        }
        PendingModal::ClearProfileData(pid) => {
            if show_confirm_modal(
                hwnd,
                factories,
                palette,
                "Bersihkan Data",
                "Bersihkan cookie, cache, dan riwayat profil ini?",
                "Bersihkan",
            ) {
                let bw = bundle.state.borrow();
                let mut cleared_live = false;
                let ctrls = bw.controllers.borrow();
                for t in &bw.tabs {
                    if !t.entry.is_ephemeral && t.entry.profile_id == pid {
                        if let Some(c) = ctrls.get(&t.entry.id) {
                            if !cleared_live {
                                c.clear_browsing_data();
                                cleared_live = true;
                            }
                            c.reload();
                        }
                        if let Some(mc) = ctrls.get(&mobile_ctrl_key(&t.entry.id)) {
                            mc.reload();
                        }
                    }
                }
                drop(ctrls);
                if !cleared_live {
                    let _ = clear_closed_profile_disk_data(&profile_data_dir(&core.profiles_dir, &pid));
                }
                core.history.clear(&pid, ClearRange::All, unix_now_ms());
                core.history.flush_dirty();
                bw.sync_drawer(false);
                bw.repaint();
            }
        }
        PendingModal::DeleteProfile(pid) => {
            if show_confirm_modal(
                hwnd,
                factories,
                palette,
                "Hapus Profil",
                "Hapus permanen profil beserta seluruh data sesinya?",
                "Hapus Profil",
            ) {
                let mut bw = bundle.state.borrow_mut();
                let matching: Vec<String> = bw
                    .tabs
                    .iter()
                    .filter(|t| !t.entry.is_ephemeral && t.entry.profile_id == pid)
                    .map(|t| t.entry.id.clone())
                    .collect();
                for tid in matching {
                    bw.close_tab_by_id(&tid);
                }
                let dir = profile_data_dir(&core.profiles_dir, &pid);
                bw.pending_dns_profiles.remove(&pid);
                bw.pending_proxy_profiles.remove(&pid);
                bw.pending_cache_clear_profiles.remove(&pid);
                bw.auto_cache_cleared_at.remove(&pid);
                bw.pending_dns_respawns.retain(|(_, p, _)| p != &pid);
                bw.env_cache.invalidate(&dir.display().to_string());
                // Audit item 19: profile deletion failures are reported,
                // not swallowed.
                let mut delete_errors: Vec<String> = Vec::new();
                if let Err(e) = delete_dir_with_retry(&dir, 15, std::time::Duration::from_millis(120)) {
                    delete_errors.push(format!("data folder: {e}"));
                }
                if let Err(e) = remove_profile_record(&core.profiles_store_path, &pid) {
                    delete_errors.push(format!("record profil: {e}"));
                }
                core.history.remove_profile(&pid);
                core.passwords.remove_profile(&pid);
                if let Err(e) = core.bookmarks.clear_deleted_profile_bindings(&pid) {
                    delete_errors.push(format!("ikatan bookmark: {e}"));
                }
                core.torrents.remove_profile_tasks(&pid);
                bw.torrents = core.torrents.snapshot_tasks();
                // Drop closed-tab reopen entries for the deleted profile so
                // Ctrl+Shift+T cannot resurrect it.
                bw.closed_tabs.retain(|c| c.profile_id != pid);
                bw.action_notice = if delete_errors.is_empty() {
                    Some("Profil dihapus.".into())
                } else {
                    Some(format!(
                        "Profil dihapus dengan error: {}",
                        delete_errors.join("; ")
                    ))
                };
                bw.sync_drawer(false);
                bw.repaint();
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
        PendingModal::LockSetup(err) => {
            let mut cur_err = err;
            while let Some((pw, confirm)) =
                show_setup_browser_lock_modal(hwnd, factories.clone(), palette, cur_err.as_deref())
            {
                match core.lock.setup_password(&pw, &confirm, unix_now_secs()) {
                    Ok(()) => {
                        let bw = bundle.state.borrow();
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
        PendingModal::LockChange(err) => {
            let mut cur_err = err;
            while let Some((old_pw, new_pw, confirm_pw)) =
                show_change_browser_lock_modal(hwnd, factories.clone(), palette, cur_err.as_deref())
            {
                match core.lock.change_password(&old_pw, &new_pw, &confirm_pw, unix_now_secs()) {
                    Ok(()) => {
                        let bw = bundle.state.borrow();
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
        PendingModal::LockDisable(err) => {
            let mut cur_err = err;
            while let Some(old_pw) =
                show_disable_browser_lock_modal(hwnd, factories.clone(), palette, cur_err.as_deref())
            {
                match core.lock.disable_password(&old_pw, unix_now_secs()) {
                    Ok(()) => {
                        let bw = bundle.state.borrow();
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
        PendingModal::ConfirmDeletePassword {
            profile_id,
            entry_id,
            origin,
            username,
        } => {
            let msg = format!(
                "Hapus kata sandi tersimpan untuk \"{username}\" di {origin}?\n\nTindakan ini tidak dapat dibatalkan."
            );
            if show_warning_confirm_modal(
                hwnd,
                factories,
                palette,
                "Hapus Kata Sandi?",
                &msg,
                "Hapus",
            ) {
                let delete_result = core.passwords.delete_entry(&profile_id, &entry_id);
                // Audit item 19: report delete failures in the UI, not only stderr.
                if let Err(e) = &delete_result {
                    eprintln!("ERROR menghapus kredensial: {e}");
                }
                let mut bw = bundle.state.borrow_mut();
                if let Err(e) = delete_result {
                    bw.action_notice = Some(format!("Gagal menghapus kata sandi: {e}"));
                } else {
                    bw.action_notice = Some("Kata sandi tersimpan dihapus.".into());
                }
                bw.hide_revealed_password();
                bw.sync_drawer(false);
                bw.repaint();
            }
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
        PendingModal::MobileCustomDevice(tid) => {
            let (iw, ih, idpr) = {
                let bw = bundle.state.borrow();
                bw.tabs
                    .iter()
                    .find(|x| x.entry.id == tid)
                    .map(|t| (t.mobile_sim.custom_width, t.mobile_sim.custom_height, t.mobile_sim.custom_dpr))
                    .unwrap_or((390, 844, 2.0))
            };
            if let Some((w, h, dpr)) = show_mobile_custom_device_modal(
                hwnd,
                factories,
                palette,
                iw,
                ih,
                idpr,
            ) {
                let mut bw = bundle.state.borrow_mut();
                if let Some(t) = bw.tabs.iter_mut().find(|x| x.entry.id == tid) {
                    t.mobile_sim.preset = DevicePresetId::Custom;
                    t.mobile_sim.custom_width = w;
                    t.mobile_sim.custom_height = h;
                    t.mobile_sim.custom_dpr = dpr;
                    t.last_mobile_sim_sig = None;
                }
                bw.layout_children();
                bw.repaint();
            }
        }
        PendingModal::MobileCustomCoords(tid) => {
            let (ilat, ilon, iacc) = {
                let bw = bundle.state.borrow();
                bw.tabs
                    .iter()
                    .find(|x| x.entry.id == tid)
                    .map(|t| (t.mobile_sim.geo.latitude, t.mobile_sim.geo.longitude, t.mobile_sim.geo.accuracy))
                    .unwrap_or((roletab_core::mobile_sim::MEDAN_BASE_LAT, roletab_core::mobile_sim::MEDAN_BASE_LON, 15.0))
            };
            if let Some((lat, lon, acc)) = show_mobile_custom_coords_modal(
                hwnd,
                factories,
                palette,
                ilat,
                ilon,
                iacc,
            ) {
                let mut bw = bundle.state.borrow_mut();
                if let Some(t) = bw.tabs.iter_mut().find(|x| x.entry.id == tid) {
                    t.mobile_sim.geo.set_custom_coords(lat, lon, acc);
                    t.last_mobile_sim_sig = None;
                }
                bw.layout_children();
                bw.repaint();
            }
        }
    }
}
