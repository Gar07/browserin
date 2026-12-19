//! Opt-in session restore store (audit item 15).
//!
//! When the user enables session restore in preferences, regular tabs
//! (profile id + URL + title + pinned flag) are persisted atomically to
//! `session.json` next to the other roaming state files. Ephemeral tabs
//! are NEVER written here — that would break their privacy promise — and
//! the file is removed entirely when the feature is disabled.
//!
//! Each save records `clean_shutdown = false`; a graceful shutdown rewrites
//! the same session with `clean_shutdown = true`, so the shell can tell a
//! crash (previous run killed) apart from a normal close and phrase its
//! restore prompt accordingly. Scroll positions are captured only when a
//! caller provides them (`scroll_y` stays `None` today: the WebView2 host
//! has no script-result channel wired to the shell yet).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::persist::{load_json_with_recovery, write_atomic_with_backup};

/// One restorable regular tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionTab {
    pub profile_id: String,
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub is_pinned: bool,
    /// Vertical scroll offset in CSS pixels, when captured by the shell.
    #[serde(default)]
    pub scroll_y: Option<u32>,
}

/// Persisted session snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSession {
    pub version: u32,
    pub saved_at_unix: u64,
    /// True only when written during a graceful shutdown.
    #[serde(default)]
    pub clean_shutdown: bool,
    /// Index (into `tabs`) of the tab that was active when saved.
    #[serde(default)]
    pub active_index: Option<usize>,
    #[serde(default)]
    pub tabs: Vec<SessionTab>,
}

/// Input row for [`build_saved_session`]; mirrors the shell's tab entry
/// without depending on it.
#[derive(Debug, Clone)]
pub struct SessionTabInput {
    pub profile_id: String,
    pub url: String,
    pub title: String,
    pub is_pinned: bool,
    pub is_ephemeral: bool,
}

/// `session.json` sits next to `profiles.json` / `preferences.json`
/// (derived from the profiles store path, like the other roaming stores).
pub fn session_path_for(profiles_store_path: &Path) -> PathBuf {
    profiles_store_path.with_file_name("session.json")
}

/// Builds a clean snapshot: ephemeral tabs and URL-less rows are dropped,
/// the active index is remapped onto the kept rows.
pub fn build_saved_session(
    inputs: &[SessionTabInput],
    active_input_index: Option<usize>,
    clean_shutdown: bool,
    now_unix: u64,
) -> SavedSession {
    let mut tabs = Vec::new();
    let mut active_index = None;
    for (idx, input) in inputs.iter().enumerate() {
        if input.is_ephemeral {
            continue;
        }
        let url = input.url.trim();
        if url.is_empty() || input.profile_id.trim().is_empty() {
            continue;
        }
        if active_input_index == Some(idx) {
            active_index = Some(tabs.len());
        }
        tabs.push(SessionTab {
            profile_id: input.profile_id.clone(),
            url: url.to_string(),
            title: input.title.clone(),
            is_pinned: input.is_pinned,
            scroll_y: None,
        });
    }
    SavedSession {
        version: 1,
        saved_at_unix: now_unix,
        clean_shutdown,
        active_index,
        tabs,
    }
}

/// Atomically persists `session` (with last-good `.bak` via [`write_atomic_with_backup`]).
pub fn save_session(path: &Path, session: &SavedSession) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(session).map_err(|e| e.to_string())?;
    write_atomic_with_backup(path, raw.as_bytes())
        .map_err(|e| format!("Gagal menyimpan sesi: {e}"))
}

/// Loads the persisted session, if any. Corrupt files follow the shared
/// recovery semantics (quarantine + last-good backup) and otherwise error.
pub fn load_session(path: &Path) -> Result<Option<SavedSession>, String> {
    let loaded: Option<SavedSession> = load_json_with_recovery(path)?;
    Ok(loaded.map(|mut s| {
        s.tabs.retain(|t| !t.url.trim().is_empty() && !t.profile_id.trim().is_empty());
        if let Some(idx) = s.active_index {
            if idx >= s.tabs.len() {
                s.active_index = None;
            }
        }
        s
    }))
}

/// Rewrites `session` marked as a graceful (clean) shutdown.
pub fn mark_clean_shutdown(path: &Path, session: &SavedSession) -> Result<(), String> {
    let mut clean = session.clone();
    clean.clean_shutdown = true;
    save_session(path, &clean)
}

/// Deletes the session file and its last-good backup (feature disabled).
pub fn clear_session_files(path: &Path) {
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(crate::persist::backup_path(path));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(profile: &str, url: &str, ephemeral: bool) -> SessionTabInput {
        SessionTabInput {
            profile_id: profile.to_string(),
            url: url.to_string(),
            title: "Judul".to_string(),
            is_pinned: false,
            is_ephemeral: ephemeral,
        }
    }

    #[test]
    fn build_excludes_ephemeral_and_blank_and_remaps_active() {
        let inputs = vec![
            input("p1", "https://a.example/", false),
            input("eph", "https://secret.example/", true),
            input("p2", "https://b.example/", false),
            input("p3", "  ", false),
        ];
        let s = build_saved_session(&inputs, Some(2), false, 123);
        assert_eq!(s.tabs.len(), 2);
        assert_eq!(s.tabs[0].url, "https://a.example/");
        assert_eq!(s.tabs[1].profile_id, "p2");
        assert_eq!(s.active_index, Some(1));
        assert!(!s.clean_shutdown);
        assert_eq!(s.version, 1);
    }

    #[test]
    fn roundtrip_save_load_and_clean_marking() {
        let dir = std::env::temp_dir().join(format!(
            "browserin_session_{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session.json");
        assert_eq!(load_session(&path).unwrap(), None);

        let s = build_saved_session(
            &[input("p1", "https://a.example/", false)],
            Some(0),
            false,
            42,
        );
        save_session(&path, &s).unwrap();
        assert_eq!(load_session(&path).unwrap(), Some(s.clone()));

        mark_clean_shutdown(&path, &s).unwrap();
        let loaded = load_session(&path).unwrap().unwrap();
        assert!(loaded.clean_shutdown);
        assert_eq!(loaded.tabs.len(), 1);

        clear_session_files(&path);
        assert_eq!(load_session(&path).unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_drops_blank_rows_and_clamps_active_index() {
        let raw = r#"{"version":1,"savedAtUnix":1,"cleanShutdown":true,"activeIndex":9,"tabs":[{"profileId":"p1","url":"https://a.example/"},{"profileId":"","url":"https://x.example/"}]}"#;
        let dir = std::env::temp_dir().join(format!(
            "browserin_session_{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session.json");
        std::fs::write(&path, raw).unwrap();
        let loaded = load_session(&path).unwrap().unwrap();
        assert_eq!(loaded.tabs.len(), 1);
        assert_eq!(loaded.active_index, None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
