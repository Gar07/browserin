//! Pending-modal dispatch extracted from `app_window` (audit item 18).
//!
//! This is a child module of `app_window`, so it intentionally uses
//! `super::*` to reach the shell state, palette, and dialog helpers the
//! modal arms already depended on. Behavior is unchanged by the move.

use super::*;

mod bookmark;
mod credential;
mod downloads;
mod misc;
mod mobile_sim;
mod profile;
mod profile_data;
mod transfer;

use bookmark::modal_bookmark;
use credential::modal_credential;
use downloads::modal_downloads;
use misc::modal_misc;
use mobile_sim::modal_mobile_sim;
use profile::modal_profile;
use profile_data::modal_profile_data;
use transfer::modal_transfer;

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
        PendingModal::ClearHistory { .. }
        | PendingModal::AddAdblockWhitelist(_)
        | PendingModal::CustomSoundVolume { .. }
        | PendingModal::ConfirmDeleteDownloadFromDisk { .. }
        | PendingModal::RestoreSession { .. }
        | PendingModal::ConfirmDefaultBrowserUnregister
        | PendingModal::InfoNotice { .. }
        | PendingModal::ConfirmSyncClick(_)
        => modal_misc(bundle, modal, hwnd, factories, palette, core),
        PendingModal::ClearDownloads
        | PendingModal::PickDownloadsDir
        | PendingModal::DownloadUrl { .. }
        | PendingModal::AddTorrent { .. }
        | PendingModal::ConfirmTorrentMagnet { .. }
        | PendingModal::ConfirmTorrentBytes { .. }
        => modal_downloads(bundle, modal, hwnd, factories, palette, core),
        PendingModal::CreateProfile
        | PendingModal::EditProfile(_)
        | PendingModal::EditProfileDns { .. }
        | PendingModal::EditProfileProxy { .. }
        | PendingModal::EditTorrentProxy
        => modal_profile(bundle, modal, hwnd, factories, palette, core),
        PendingModal::AddCredential(_)
        | PendingModal::LockSetup(_)
        | PendingModal::LockChange(_)
        | PendingModal::LockDisable(_)
        | PendingModal::ConfirmDeletePassword { .. }
        => modal_credential(bundle, modal, hwnd, factories, palette, core),
        PendingModal::ImportProfile
        | PendingModal::ExportProfile(_)
        => modal_transfer(bundle, modal, hwnd, factories, palette, core),
        PendingModal::ImportBookmarksHtml
        | PendingModal::ExportBookmarksHtml
        | PendingModal::BookmarkUpsert { .. }
        => modal_bookmark(bundle, modal, hwnd, factories, palette, core),
        PendingModal::ClearProfileCache(_)
        | PendingModal::ClearAllCache
        | PendingModal::ClearProfileData(_)
        | PendingModal::DeleteProfile(_)
        => modal_profile_data(bundle, modal, hwnd, factories, palette, core),
        PendingModal::MobileCustomDevice(_)
        | PendingModal::MobileCustomCoords(_)
        => modal_mobile_sim(bundle, modal, hwnd, factories, palette, core),
    }
}
