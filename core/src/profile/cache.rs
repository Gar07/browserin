use super::*;
use super::store::dir_size_bytes;
use super::store::profile_data_dir;

/// Subdirektori cache WebView2 yang dibersihkan oleh aksi Clear Cache tanpa menyentuh login/cookies.
pub const CACHE_ONLY_SUBDIRS: [&str; 3] = ["Cache", "Code Cache", "GPUCache"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheClearStats {
    pub freed_bytes: u64,
    pub had_locked_files: bool,
}

fn cache_target_dirs(profile_dir: &Path) -> [PathBuf; 6] {
    let eb = profile_dir.join("EBWebView").join("Default");
    let cr = profile_dir.join("Default");
    [
        eb.join(CACHE_ONLY_SUBDIRS[0]),
        eb.join(CACHE_ONLY_SUBDIRS[1]),
        eb.join(CACHE_ONLY_SUBDIRS[2]),
        cr.join(CACHE_ONLY_SUBDIRS[0]),
        cr.join(CACHE_ONLY_SUBDIRS[1]),
        cr.join(CACHE_ONLY_SUBDIRS[2]),
    ]
}

fn remove_dir_best_effort(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return dir.exists();
    };
    let mut any_locked = false;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if remove_dir_best_effort(&p) {
                any_locked = true;
            }
        } else if std::fs::remove_file(&p).is_err() {
            any_locked = true;
        }
    }
    if std::fs::remove_dir(dir).is_err() && dir.exists() {
        any_locked = true;
    }
    any_locked
}

/// Menghitung total ukuran fisik `Cache`, `Code Cache`, dan `GPUCache` di dalam folder profil.
pub fn profile_cache_size_bytes(profile_dir: &Path) -> u64 {
    let mut total = 0_u64;
    for target in cache_target_dirs(profile_dir) {
        if target.exists() {
            total = total.saturating_add(dir_size_bytes(&target));
        }
    }
    total
}

/// Menghapus hanya `Cache`, `Code Cache`, dan `GPUCache` tanpa menyentuh `Cookies`, `Local Storage`, atau `IndexedDB`.
pub fn clear_profile_cache_dirs(profile_dir: &Path) -> CacheClearStats {
    let before = profile_cache_size_bytes(profile_dir);
    let mut had_locked_files = false;
    for target in cache_target_dirs(profile_dir) {
        if target.exists() && remove_dir_best_effort(&target) {
            had_locked_files = true;
        }
    }
    let after = profile_cache_size_bytes(profile_dir);
    CacheClearStats {
        freed_bytes: before.saturating_sub(after),
        had_locked_files,
    }
}

/// Menentukan apakah profil harus dibersihkan cache-nya secara otomatis berdasarkan batas MB.
pub fn should_auto_clear_profile_cache(
    profile_size_bytes: u64,
    cache_size_bytes: u64,
    limit_mb: u32,
) -> bool {
    if limit_mb == 0 {
        return false;
    }
    let limit_bytes = u64::from(limit_mb).saturating_mul(1024 * 1024);
    profile_size_bytes > limit_bytes && cache_size_bytes > 0
}

/// Clears browser cache/cookies files inside a closed profile's data directory cleanly
/// across WebView2 (`EBWebView/Default`) and Chromium/CEF (`Default`) layouts.
pub fn clear_closed_profile_disk_data(profile_dir: &Path) -> Result<(), String> {
    for default_dir in [profile_dir.join("EBWebView").join("Default"), profile_dir.join("Default")] {
        if !default_dir.exists() {
            continue;
        }
        for sub in [
            "Cache",
            "Code Cache",
            "GPUCache",
            "DawnCache",
            "DawnGraphiteCache",
            "Service Worker",
            "IndexedDB",
            "Local Storage",
            "Session Storage",
        ] {
            let target = default_dir.join(sub);
            if target.exists() {
                let _ = std::fs::remove_dir_all(&target);
            }
        }
        for file in ["Cookies", "Cookies-journal", "Network Persistent State"] {
            let target = default_dir.join(file);
            if target.exists() {
                let _ = std::fs::remove_file(&target);
            }
        }
    }
    Ok(())
}

/// Builds real per-profile summaries (disk size, open tab counts, default flag) for Profile Manager.
pub fn build_profile_summaries(
    profiles_dir: &Path,
    profiles_store_path: &Path,
    legacy_names_path: &Path,
    open_tabs: &[TabEntry],
    legacy_default_key: Option<&str>,
) -> Vec<ProfileSummary> {
    let records = sync_profiles_store(
        profiles_dir,
        profiles_store_path,
        legacy_names_path,
        legacy_default_key,
    );

    records
        .into_iter()
        .map(|rec| {
            let dir = profile_data_dir(profiles_dir, &rec.id);
            let open_tab_count = open_tabs
                .iter()
                .filter(|t| !t.is_ephemeral && t.profile_id == rec.id)
                .count();
            ProfileSummary {
                id: rec.id.clone(),
                key: rec.id,
                name: rec.name,
                color: rec.color,
                path: dir.display().to_string(),
                size_bytes: dir_size_bytes(&dir),
                open_tab_count,
                is_default: rec.is_default,
                last_used_at: rec.last_used_at,
                proxy_mode: rec.proxy_mode,
                proxy_address: rec.proxy_address,
                default_url: rec.default_url,
                dns_mode: rec.dns_mode,
                dns_template: rec.dns_template,
            }
        })
        .collect()
}

/// Attempts to delete a profile directory with retries to handle brief Windows WebView2 file locks.
pub fn delete_dir_with_retry(path: &Path, max_attempts: usize, delay: Duration) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }

    let mut last_err = String::new();
    for attempt in 0..max_attempts {
        match std::fs::remove_dir_all(path) {
            Ok(()) => return Ok(()),
            Err(err) => {
                last_err = err.to_string();
                if attempt + 1 < max_attempts {
                    std::thread::sleep(delay);
                }
            }
        }
    }

    Err(last_err)
}