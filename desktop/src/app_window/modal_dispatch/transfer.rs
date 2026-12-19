//! Profile import/export modals.
//!
//! Child of `app_window::modal_dispatch`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

pub(super) fn modal_transfer(bundle: &WindowBundle, modal: PendingModal, hwnd: HWND, factories: Rc<D2dFactorySet>, palette: ThemePalette, core: Arc<CoreContext>) {
    match modal {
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
        _ => {}
    }
}
