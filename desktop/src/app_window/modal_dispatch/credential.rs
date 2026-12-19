//! Credential + app-lock modals.
//!
//! Child of `app_window::modal_dispatch`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

pub(super) fn modal_credential(bundle: &WindowBundle, modal: PendingModal, hwnd: HWND, factories: Rc<D2dFactorySet>, palette: ThemePalette, core: Arc<CoreContext>) {
    match modal {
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
        _ => {}
    }
}
