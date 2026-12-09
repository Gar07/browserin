//! Disk format for the user's opt-in browsing session.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::state::TabEntry;

const MAX_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTab {
    pub profile_id: String,
    pub url: String,
}

impl SessionTab {
    pub fn from_tab(tab: &TabEntry) -> Option<Self> {
        if tab.is_ephemeral || !is_session_url(&tab.url) {
            return None;
        }
        Some(Self {
            profile_id: tab.profile_id.clone(),
            url: tab.url.clone(),
        })
    }
}

fn is_session_url(raw: &str) -> bool {
    raw.len() <= 16_384
        && Url::parse(raw).is_ok_and(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.has_host()
                && url.username().is_empty()
                && url.password().is_none()
        })
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionWindow {
    pub tabs: Vec<SessionTab>,
    pub active: usize,
}

impl SessionWindow {
    pub fn snapshot<'a>(
        tabs: impl IntoIterator<Item = &'a TabEntry>,
        active_id: Option<&str>,
    ) -> Self {
        let mut window = Self::default();
        for tab in tabs {
            if let Some(spec) = SessionTab::from_tab(tab) {
                if Some(tab.id.as_str()) == active_id {
                    window.active = window.tabs.len();
                }
                window.tabs.push(spec);
            }
        }
        window
    }

    pub fn retain_profiles(&mut self, exists: impl Fn(&str) -> bool) {
        let previous_active = self.active;
        self.active = 0;
        let mut index = 0;
        let mut kept = 0;
        self.tabs.retain(|tab| {
            let keep = exists(&tab.profile_id) && is_session_url(&tab.url);
            if keep {
                if index == previous_active {
                    self.active = kept;
                }
                kept += 1;
            }
            index += 1;
            keep
        });
    }
}

#[derive(Serialize, Deserialize)]
struct SessionFile {
    version: u32,
    windows: Vec<SessionWindow>,
}

pub fn load_session(path: &Path) -> Vec<SessionWindow> {
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let mut bytes = Vec::new();
    if file.take(MAX_BYTES + 1).read_to_end(&mut bytes).is_err() || bytes.len() as u64 > MAX_BYTES {
        return Vec::new();
    }
    match serde_json::from_slice::<SessionFile>(&bytes) {
        Ok(file) if file.version == 1 => file.windows,
        _ => Vec::new(),
    }
}

/// The caller serializes writes for all windows. Replacing the file keeps a previous
/// complete snapshot if a write is interrupted before the rename.
pub fn save_session(path: &Path, windows: Vec<SessionWindow>) -> io::Result<()> {
    let bytes = serde_json::to_vec(&SessionFile {
        version: 1,
        windows,
    })?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "session is too large",
        ));
    }
    crate::storage::write_atomic(path, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn snapshot_excludes_ephemeral_tabs_from_otherwise_valid_web_pages() {
        let mut tab = TabEntry {
            id: "tab".into(),
            window_label: "main".into(),
            profile_id: "role".into(),
            profile_key: "Role".into(),
            profile_color: "#000000".into(),
            is_ephemeral: false,
            is_sleeping: false,
            is_pinned: false,
            is_playing_audio: false,
            browser_pid: None,
            memory_mb: None,
            zoom_factor: 1.0,
            crash_kind: None,
            last_active_at: 0,
            can_go_back: false,
            can_go_forward: false,
            is_loading: false,
            has_cert_warning: false,
            favicon_url: None,
            title: "Profile test".into(),
            url: "https://example.test/".into(),
        };
        assert_eq!(SessionWindow::snapshot([&tab], Some("tab")).tabs.len(), 1);
        tab.is_ephemeral = true;
        assert!(SessionWindow::snapshot([&tab], Some("tab")).tabs.is_empty());
    }

    #[test]
    fn validates_profiles_and_keeps_the_active_tab_after_filtering() {
        let mut window = SessionWindow {
            active: 3,
            tabs: [
                ("deleted", "https://example.test/old"),
                ("ok", "file:///some/path"),
                ("ok", "https://user:secret@example.test/"),
                ("ok", "https://example.test/active"),
                ("ok", "http://localhost:8000/"),
            ]
            .into_iter()
            .map(|(profile, url)| SessionTab {
                profile_id: profile.into(),
                url: url.into(),
            })
            .collect(),
        };
        window.retain_profiles(|id| id == "ok");
        assert_eq!(window.active, 0);
        assert_eq!(window.tabs.len(), 2);
        assert_eq!(window.tabs[0].url, "https://example.test/active");
    }

    #[test]
    fn replaces_previous_session_and_handles_invalid_file() {
        let dir = std::env::temp_dir().join(format!("browserin-session-{}", uuid::Uuid::new_v4()));
        let path = dir.join("session.json");
        assert!(load_session(&path).is_empty());
        let windows = vec![SessionWindow {
            tabs: vec![SessionTab {
                profile_id: "role".into(),
                url: "https://example.test/".into(),
            }],
            active: 0,
        }];
        save_session(&path, windows.clone()).unwrap();
        assert_eq!(load_session(&path), windows);
        save_session(&path, Vec::new()).unwrap();
        assert!(load_session(&path).is_empty());
        fs::write(&path, b"invalid json").unwrap();
        assert!(load_session(&path).is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
}
