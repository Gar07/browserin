//! Profile create/edit modals (incl. DNS/proxy/torrent-proxy).
//!
//! Child of `app_window::modal_dispatch`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

pub(super) fn modal_profile(bundle: &WindowBundle, modal: PendingModal, hwnd: HWND, factories: Rc<D2dFactorySet>, palette: ThemePalette, core: Arc<CoreContext>) {
    match modal {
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
        _ => {}
    }
}
