//! Bookmark import/export/upsert modals.
//!
//! Child of `app_window::modal_dispatch`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

pub(super) fn modal_bookmark(bundle: &WindowBundle, modal: PendingModal, hwnd: HWND, factories: Rc<D2dFactorySet>, palette: ThemePalette, core: Arc<CoreContext>) {
    match modal {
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
        _ => {}
    }
}
