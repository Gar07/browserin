//! Profile cache/data clearing + delete modals.
//!
//! Child of `app_window::modal_dispatch`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

pub(super) fn modal_profile_data(bundle: &WindowBundle, modal: PendingModal, hwnd: HWND, factories: Rc<D2dFactorySet>, palette: ThemePalette, core: Arc<CoreContext>) {
    match modal {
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

        PendingModal::DeleteProfile(pid) if show_confirm_modal(
            hwnd,
            factories,
            palette,
            "Hapus Profil",
            "Hapus permanen profil beserta seluruh data sesinya?",
            "Hapus Profil",
        ) => {
                let mut bw = bundle.state.borrow_mut();
                let mut profiles = bw.session_profiles();
                if profiles.remove(&pid).is_none() {
                    bw.action_notice = Some("Profil tidak ditemukan. Data tidak dihapus.".into());
                    bw.sync_drawer(false);
                    bw.repaint();
                    return;
                }
                let matching: Vec<String> = bw
                    .tabs
                    .iter()
                    .filter(|t| !t.entry.is_ephemeral && t.entry.profile_id == pid)
                    .map(|t| t.entry.id.clone())
                    .collect();
                // Closing the last tab normally opens the current default again.
                if !matching.is_empty() && matching.len() == bw.tabs.len() {
                    bw.close_all_tabs_silent();
                    let replacement = profiles.into_values().find(|p| p.is_default);
                    bw.append_tab(replacement, None, false);
                } else {
                    for tid in matching {
                        bw.close_tab_by_id(&tid);
                    }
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
        _ => {}
    }
}
