//! Per-profile site permission decisions (audit item 9).
//!
//! Stores, per origin and per permission kind (`camera`, `microphone`,
//! `geolocation`, `notifications`), whether the user chose to always
//! allow or always block that site. "Allow once" decisions are handled
//! by the desktop shell and never reach this store. The on-disk format
//! lives next to the profile's other state (`site_permissions.json` in
//! the profile data directory) and is written through the atomic
//! `persist` helpers with a last-good `.bak` copy; loading a corrupt
//! file quarantines it and fails instead of silently discarding the
//! user's choices (fail-closed defaults to prompting again, never to
//! silently allowing).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Permission kinds this store understands.
pub const SITE_PERMISSION_KINDS: [&str; 4] = [
    "camera",
    "microphone",
    "geolocation",
    "notifications",
];

/// Human-readable Indonesian label for a permission kind key.
pub fn site_permission_kind_label(kind: &str) -> &'static str {
    match kind {
        "camera" => "Kamera",
        "microphone" => "Mikrofon",
        "geolocation" => "Geolokasi",
        "notifications" => "Notifikasi",
        _ => "Lainnya",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SitePermissionState {
    Allow,
    Block,
}

impl SitePermissionState {
    pub fn label(self) -> &'static str {
        match self {
            SitePermissionState::Allow => "Diizinkan",
            SitePermissionState::Block => "Diblokir",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SitePermissionEntry {
    pub origin: String,
    pub kind: String,
    pub state: SitePermissionState,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct SitePermissionsFile {
    // origin -> kind -> state
    entries: BTreeMap<String, BTreeMap<String, SitePermissionState>>,
}

/// Per-profile permission store. Ephemeral tabs use an in-memory store
/// (`persist_to_disk == false`) so their decisions never touch disk.
#[derive(Debug, Clone)]
pub struct SitePermissionsStore {
    path: PathBuf,
    persist_to_disk: bool,
    map: BTreeMap<String, BTreeMap<String, SitePermissionState>>,
}

impl SitePermissionsStore {
    /// Loads the store from `path`. A missing file yields an empty store;
    /// a corrupt file is quarantined by the shared persist loader and
    /// reported as an error (see `crate::persist::load_json_with_recovery`).
    pub fn load(path: &Path) -> Result<Self, String> {
        match crate::persist::load_json_with_recovery::<SitePermissionsFile>(path) {
            Ok(Some(file)) => Ok(Self {
                path: path.to_path_buf(),
                persist_to_disk: true,
                map: file.entries,
            }),
            Ok(None) => Ok(Self::empty(path.to_path_buf())),
            Err(e) => Err(e),
        }
    }

    /// An empty store bound to `path` (used as fallback after a load
    /// error was already surfaced/quarantined by the loader).
    pub fn empty(path: PathBuf) -> Self {
        Self {
            path,
            persist_to_disk: true,
            map: BTreeMap::new(),
        }
    }

    /// A session-only store that never writes to disk (ephemeral tabs).
    pub fn in_memory() -> Self {
        Self {
            path: PathBuf::new(),
            persist_to_disk: false,
            map: BTreeMap::new(),
        }
    }

    pub fn decision(&self, origin: &str, kind: &str) -> Option<SitePermissionState> {
        self.map.get(origin).and_then(|kinds| kinds.get(kind).copied())
    }

    /// Records an always-allow / always-block decision and persists it.
    pub fn record(
        &mut self,
        origin: &str,
        kind: &str,
        state: SitePermissionState,
    ) -> Result<(), String> {
        self.map
            .entry(origin.to_string())
            .or_default()
            .insert(kind.to_string(), state);
        self.save()
    }

    /// Removes a stored decision (management UI "revoke").
    pub fn revoke(&mut self, origin: &str, kind: &str) -> Result<(), String> {
        if let Some(kinds) = self.map.get_mut(origin) {
            kinds.remove(kind);
            if kinds.is_empty() {
                self.map.remove(origin);
            }
        }
        self.save()
    }

    /// All stored decisions, sorted by origin then kind.
    pub fn entries(&self) -> Vec<SitePermissionEntry> {
        let mut out = Vec::new();
        for (origin, kinds) in &self.map {
            for (kind, state) in kinds {
                out.push(SitePermissionEntry {
                    origin: origin.clone(),
                    kind: kind.clone(),
                    state: *state,
                });
            }
        }
        out
    }

    fn save(&self) -> Result<(), String> {
        if !self.persist_to_disk {
            return Ok(());
        }
        let file = SitePermissionsFile {
            entries: self.map.clone(),
        };
        let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
        crate::persist::write_atomic_with_backup(&self.path, json.as_bytes())
            .map_err(|e| format!("Gagal menyimpan izin situs: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_store_path(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "browserin_siteperms_{}_{}",
            tag,
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir.join("site_permissions.json")
    }

    #[test]
    fn missing_file_loads_as_empty_store() {
        let path = temp_store_path("missing");
        let store = SitePermissionsStore::load(&path).unwrap();
        assert!(store.entries().is_empty());
        assert_eq!(store.decision("https://example.com", "camera"), None);
    }

    #[test]
    fn decisions_persist_across_reload() {
        let path = temp_store_path("persist");
        {
            let mut store = SitePermissionsStore::load(&path).unwrap();
            store
                .record("https://example.com", "camera", SitePermissionState::Allow)
                .unwrap();
            store
                .record("https://example.com", "geolocation", SitePermissionState::Block)
                .unwrap();
            store
                .record("https://other.example.org", "notifications", SitePermissionState::Allow)
                .unwrap();
        }
        let reloaded = SitePermissionsStore::load(&path).unwrap();
        assert_eq!(
            reloaded.decision("https://example.com", "camera"),
            Some(SitePermissionState::Allow)
        );
        assert_eq!(
            reloaded.decision("https://example.com", "geolocation"),
            Some(SitePermissionState::Block)
        );
        assert_eq!(reloaded.decision("https://example.com", "microphone"), None);
        let entries = reloaded.entries();
        assert_eq!(entries.len(), 3);
        // Sorted by origin, then kind.
        assert_eq!(entries[0].origin, "https://example.com");
        assert_eq!(entries[0].kind, "camera");
        assert_eq!(entries[2].origin, "https://other.example.org");
    }

    #[test]
    fn revoke_removes_only_the_named_decision() {
        let path = temp_store_path("revoke");
        let mut store = SitePermissionsStore::load(&path).unwrap();
        store
            .record("https://example.com", "camera", SitePermissionState::Allow)
            .unwrap();
        store
            .record("https://example.com", "microphone", SitePermissionState::Block)
            .unwrap();
        store.revoke("https://example.com", "camera").unwrap();
        assert_eq!(store.decision("https://example.com", "camera"), None);
        assert_eq!(
            store.decision("https://example.com", "microphone"),
            Some(SitePermissionState::Block)
        );
        // Revoking an absent entry is a no-op success.
        store.revoke("https://example.com", "camera").unwrap();
        store.revoke("https://never.example", "camera").unwrap();

        let reloaded = SitePermissionsStore::load(&path).unwrap();
        assert_eq!(reloaded.entries().len(), 1);
    }

    #[test]
    fn corrupt_file_is_an_error_not_an_empty_store() {
        let path = temp_store_path("corrupt");
        fs::write(&path, "{corrupt").unwrap();
        assert!(SitePermissionsStore::load(&path).is_err());
        // The corrupt file was quarantined, not silently dropped.
        assert!(!path.exists());
    }

    #[test]
    fn in_memory_store_never_touches_disk() {
        let mut store = SitePermissionsStore::in_memory();
        store
            .record("https://example.com", "camera", SitePermissionState::Allow)
            .unwrap();
        assert_eq!(
            store.decision("https://example.com", "camera"),
            Some(SitePermissionState::Allow)
        );
        assert!(!store.path.exists());
        assert_eq!(store.entries().len(), 1);
    }

    #[test]
    fn kind_labels_cover_standard_kinds() {
        for kind in SITE_PERMISSION_KINDS {
            assert_ne!(site_permission_kind_label(kind), "Lainnya", "{kind}");
        }
        assert_eq!(site_permission_kind_label("something-else"), "Lainnya");
        assert_eq!(SitePermissionState::Allow.label(), "Diizinkan");
        assert_eq!(SitePermissionState::Block.label(), "Diblokir");
    }
}
