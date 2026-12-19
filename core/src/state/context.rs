use super::*;

/// Shared application core context holding filesystem paths, preferences, and per-profile history.
pub struct CoreContext {
    pub profiles_dir: PathBuf,
    pub ephemeral_dir: PathBuf,
    pub downloads_dir: PathBuf,
    pub prefs_path: PathBuf,
    pub profiles_store_path: PathBuf,
    pub profile_names_path: PathBuf,
    pub workspaces_path: PathBuf,
    pub bookmarks_path: PathBuf,
    pub preferences: Mutex<AppPreferences>,
    pub history: crate::history::HistoryManager,
    pub bookmarks: crate::bookmarks::BookmarkManager,
    pub passwords: crate::passwords::PasswordVaultManager,
    pub lock: crate::security::BrowserLockManager,
    /// Set when lock.json was corrupt/unreadable at startup (the file is
    /// quarantined by the loader). The manager then starts disabled so the
    /// user can explicitly set a new browser password; the desktop shell
    /// surfaces this message at startup.
    pub lock_load_error: Option<String>,
    pub downloads: crate::downloads::DownloadManager,
    pub torrents: crate::torrent::TorrentManager,
    pub adblock: crate::adblock::AdblockManager,
    pub site_permissions:
        Mutex<HashMap<String, Arc<Mutex<crate::site_permissions::SitePermissionsStore>>>>,
}

impl CoreContext {
    pub fn new(
        profiles_dir: PathBuf,
        ephemeral_dir: PathBuf,
        downloads_dir: PathBuf,
        prefs_path: PathBuf,
        profiles_store_path: PathBuf,
        profile_names_path: PathBuf,
    ) -> Self {
        let loaded_prefs = load_preferences(&prefs_path);
        let workspaces_path = profiles_store_path.with_file_name("workspaces.json");
        let bookmarks_path = profiles_store_path.with_file_name("bookmarks.json");
        let history = crate::history::HistoryManager::new(profiles_store_path.with_file_name("history"));
        let bookmarks = crate::bookmarks::BookmarkManager::new(bookmarks_path.clone());
        let passwords = crate::passwords::PasswordVaultManager::new(
            profiles_store_path.with_file_name("passwords"),
        );
        let lock_path = profiles_store_path.with_file_name("lock.json");
        let (lock, lock_load_error) =
            match crate::security::BrowserLockManager::new(lock_path.clone()) {
                Ok(mgr) => (mgr, None),
                Err(e) => (
                    crate::security::BrowserLockManager::disabled(lock_path),
                    Some(e),
                ),
            };
        let downloads = crate::downloads::DownloadManager::new(
            profiles_store_path.with_file_name("downloads.json"),
        );
        let torrents = crate::torrent::TorrentManager::new(
            profiles_store_path.with_file_name("torrents.json"),
        );
        torrents.apply_preferences(loaded_prefs.torrent.clone());
        let adblock = crate::adblock::AdblockManager::new(Some(
            profiles_store_path.with_file_name("adblock_engine.dat"),
        ));
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        history.set_retention_days(u64::from(loaded_prefs.history_retention_days), now_ms);
        let _ = std::fs::create_dir_all(&profiles_dir);
        let _ = std::fs::create_dir_all(&ephemeral_dir);
        cleanup_stale_ephemeral_dirs(&ephemeral_dir);
        Self {
            profiles_dir,
            ephemeral_dir,
            downloads_dir,
            prefs_path,
            profiles_store_path,
            profile_names_path,
            workspaces_path,
            bookmarks_path,
            preferences: Mutex::new(loaded_prefs),
            history,
            bookmarks,
            passwords,
            lock,
            lock_load_error,
            downloads,
            torrents,
            adblock,
            site_permissions: Mutex::new(HashMap::new()),
        }
    }

    /// Returns the effective download directory (user-configured override or OS default).
    pub fn effective_downloads_dir(&self) -> PathBuf {
        let custom = self
            .preferences
            .lock()
            .unwrap()
            .downloads_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        custom.unwrap_or_else(|| self.downloads_dir.clone())
    }

    /// Returns the cached per-profile site-permissions store, loading it
    /// from disk on first use. A corrupt store file is surfaced on stderr
    /// and replaced with an empty (prompt-again) store; decisions are
    /// never silently treated as allowed.
    pub fn site_permissions_for(
        &self,
        profile_id: &str,
    ) -> Arc<Mutex<crate::site_permissions::SitePermissionsStore>> {
        let mut cache = self.site_permissions.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(store) = cache.get(profile_id) {
            return store.clone();
        }
        let path = crate::profile::profile_data_dir(&self.profiles_dir, profile_id)
            .join("site_permissions.json");
        let store = match crate::site_permissions::SitePermissionsStore::load(&path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("ERROR memuat izin situs: {e}");
                crate::site_permissions::SitePermissionsStore::empty(path)
            }
        };
        let store = Arc::new(Mutex::new(store));
        cache.insert(profile_id.to_string(), store.clone());
        store
    }
}

/// Removes leftover per-tab Ephemeral temp directories from prior crashes.
pub fn cleanup_stale_ephemeral_dirs(ephemeral_dir: &std::path::Path) {
    if let Ok(entries) = std::fs::read_dir(ephemeral_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let _ = std::fs::remove_dir_all(p);
            }
        }
    }
}

/// Sums working-set RAM across tabs without double-counting shared `browser_pid` processes.
pub fn compute_dedup_memory_mb(tabs: &[TabEntry]) -> u64 {
    let mut seen_pids = std::collections::HashSet::new();
    let mut total = 0_u64;
    for tab in tabs {
        if let (Some(pid), Some(mb)) = (tab.browser_pid, tab.memory_mb) {
            if seen_pids.insert(pid) {
                total = total.saturating_add(mb);
            }
        }
    }
    total
}

/// Loads saved preferences from disk, falling back to defaults only when
/// the file is missing. A corrupt file is quarantined and the last-good
/// backup restored when available (see crate::persist).
pub fn load_preferences(path: &Path) -> AppPreferences {
    match crate::persist::load_json_with_recovery(path) {
        Ok(Some(prefs)) => prefs,
        Ok(None) => AppPreferences::default(),
        Err(e) => {
            eprintln!("ERROR memuat preferensi: {e}");
            AppPreferences::default()
        }
    }
}

/// Persists preferences to disk.
pub fn save_preferences(path: &Path, prefs: &AppPreferences) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    crate::persist::write_atomic_with_backup(path, json.as_bytes())
        .map_err(|e| format!("Gagal menyimpan preferensi: {e}"))
}

/// Extracts the first `http://` or `https://` URL argument passed on launch.
pub fn extract_cli_url(argv: &[String]) -> Option<String> {
    argv.iter().skip(1).find_map(|arg| {
        let trimmed = arg.trim();
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            url::Url::parse(trimmed).ok().map(|u| u.to_string())
        } else {
            None
        }
    })
}

/// Extracts the first navigable external launch target (`http://`, `https://`, `file:///`,
/// or a local `.html`/`.htm` path) passed via CLI arguments, skipping argv[0] and flags.
pub fn extract_cli_launch_target(argv: &[String]) -> Option<String> {
    argv.iter().skip(1).find_map(|arg| parse_cli_launch_arg(arg))
}

fn parse_cli_launch_arg(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() || trimmed.starts_with('-') {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("file:///") {
        let parsed = url::Url::parse(trimmed).ok()?;
        return Some(parsed.to_string());
    }
    if lower.contains("://") || lower.starts_with("javascript:") || lower.starts_with("data:") {
        return None;
    }
    let p = std::path::Path::new(trimmed);
    if !crate::media_viewer::is_browser_viewable_file(p) {
        return None;
    }
    if p.is_absolute() {
        url::Url::from_file_path(p).ok().map(|u| u.to_string())
    } else if p.exists() {
        std::fs::canonicalize(p)
            .ok()
            .and_then(|abs| url::Url::from_file_path(abs).ok())
            .map(|u| u.to_string())
    } else {
        None
    }
}

/// Resolves the `(profile_id, is_ephemeral)` destination for opening an external link
/// according to the user's configured `ExternalLinkTarget`.
pub fn resolve_external_link_profile(
    target: ExternalLinkTarget,
    default_profile: (String, bool),
    active_profile: Option<(String, bool)>,
) -> (String, bool) {
    match target {
        ExternalLinkTarget::DefaultProfile => default_profile,
        ExternalLinkTarget::ActiveProfile => active_profile.unwrap_or(default_profile),
        ExternalLinkTarget::Ephemeral => ("ephemeral".to_string(), true),
    }
}