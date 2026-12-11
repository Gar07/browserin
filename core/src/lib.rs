//! Platform-neutral core engine for RoleTab:
//! profile isolation store, per-profile history, address parsing, downloads routing,
//! zip export/import, workspaces, tab sleep heuristics, and updater manifest evaluation.

pub mod adblock;
pub mod bookmarks;
pub mod downloads;
pub mod ffi;
pub mod history;
pub mod media_viewer;
pub mod mobile_sim;
pub mod navigation_timing;
pub mod network_simulation;
pub mod omnibox;
pub mod passwords;
pub mod profile;
pub mod profile_transfer;
pub mod responsive;
pub mod runtime_check;
pub mod security;
pub mod session;
pub mod state;
mod storage;
pub mod torrent;
pub mod updater;
pub mod webkit_filter;
pub mod workspace;

pub use ffi::{roletab_core_dispatch, roletab_core_free};
