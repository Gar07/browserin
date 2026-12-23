use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

// Lab has no predecessor. Never discover official or Preview data implicitly.
const LEGACY_IDS: &[&str] = &[];
pub const MIGRATION_MARKER_FILE: &str = ".migrated-from-v1.json";

const LEGACY_METADATA_FILES: &[&str] = &[
    "profiles.json",
    "profile_names.json",
    "preferences.json",
    "bookmarks.json",
    "workspaces.json",
    "lock.json",
    "downloads.json",
    "torrents.json",
    "session.json",
];

const SKIP_CACHE_NAMES: &[&str] = &[
    "lock",
    "lockfile",
    "singletonlock",
    "singletonsocket",
    "singletoncookie",
    "parent.lock",
    "crashpad",
    "browsermetrics",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationReport {
    pub status: &'static str,
    pub source_local: Option<PathBuf>,
    pub source_roaming: Option<PathBuf>,
    pub backup_dir: Option<PathBuf>,
    pub migrated_files: usize,
    pub migrated_profiles: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MigrationMarker<'a> {
    version: u32,
    migrated_at_secs: u64,
    source_local: Option<&'a Path>,
    source_roaming: Option<&'a Path>,
    backup_dir: &'a Path,
    backup_preserved: bool,
    migrated_files: usize,
    migrated_profiles: usize,
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn present(path: &Path) -> Result<bool, String> {
    path.try_exists().map_err(|e| e.to_string())
}

fn find_legacy_dir(base: &Path, ids: &[&str]) -> Result<Option<PathBuf>, String> {
    for id in ids {
        let path = base.join(id);
        if present(&path)? {
            if !path.is_dir() {
                return Err(format!("Direktori data tidak valid: {}", path.display()));
            }
            return Ok(Some(path));
        }
    }
    Ok(None)
}

fn should_skip_cache_entry(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SKIP_CACHE_NAMES.iter().any(|s| lower == *s)
        || lower.starts_with("browsermetrics-")
        || lower.ends_with(".tmp")
}

/// Menyalin file secara aman tanpa menimpa file tujuan yang sudah ada.
fn copy_file(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.is_file() || src.is_symlink() || present(dst)? {
        return Err(format!("Berkas migrasi tidak valid: {}", src.display()));
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::copy(src, dst).map_err(|e| e.to_string())?;
    Ok(())
}

/// Menyalin direktori secara rekursif dengan opsi melewatkan file lock/sementara Chromium.
fn copy_dir_non_destructive(
    src_dir: &Path,
    dst_dir: &Path,
    skip_transient_locks: bool,
) -> Result<usize, String> {
    if !present(src_dir)? {
        return Ok(0);
    }
    if src_dir.is_symlink() {
        return Err("Direktori sumber berupa tautan simbolis".to_owned());
    }
    fs::create_dir_all(dst_dir).map_err(|e| e.to_string())?;
    let mut count = 0usize;
    let entries = fs::read_dir(src_dir).map_err(|e| e.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        if skip_transient_locks && should_skip_cache_entry(&name.to_string_lossy()) {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst_dir.join(&name);
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if ft.is_dir() {
            count += copy_dir_non_destructive(&src_path, &dst_path, skip_transient_locks)?;
        } else if ft.is_file() {
            copy_file(&src_path, &dst_path)?;
            count += 1;
        }
    }
    Ok(count)
}

fn migrate_profile_caches(
    legacy_profiles_dir: &Path,
    target_profiles_dir: &Path,
) -> Result<(usize, usize), String> {
    if !present(legacy_profiles_dir)? {
        return Ok((0, 0));
    }
    if legacy_profiles_dir.is_symlink() {
        return Err("Direktori profil berupa tautan simbolis".to_owned());
    }
    fs::create_dir_all(target_profiles_dir).map_err(|e| e.to_string())?;
    let mut profile_count = 0usize;
    let mut file_count = 0usize;

    let entries = fs::read_dir(legacy_profiles_dir).map_err(|e| e.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if !ft.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let label = name.to_string_lossy();
        if label.eq_ignore_ascii_case("Default") || label.eq_ignore_ascii_case("ActorSafetyLists") {
            continue;
        }
        let src_profile = entry.path();
        let eb_dir = src_profile.join("EBWebView");
        let cache_src = if present(&eb_dir)? {
            eb_dir.as_path()
        } else {
            src_profile.as_path()
        };
        let dst_profile = target_profiles_dir.join(&name);
        let copied = copy_dir_non_destructive(cache_src, &dst_profile, true)?;
        file_count += copied;
        if copied > 0 || dst_profile.is_dir() {
            profile_count += 1;
        }
    }
    Ok((profile_count, file_count))
}

/// Memigrasi data profil & setelan dari instalasi v1.1.x (`com.browserin.browser`) ke direktori CEF
/// tanpa menghapus data asli v1.1.x, serta menyimpan salinan cadangan metadata untuk rollback aman.
pub fn migrate_legacy_v1_if_needed(
    local_base: &Path,
    roaming_base: &Path,
    data_root: &Path,
) -> Result<MigrationReport, String> {
    migrate_from(local_base, roaming_base, data_root, LEGACY_IDS)
}

fn migrate_from(
    local_base: &Path,
    roaming_base: &Path,
    data_root: &Path,
    ids: &[&str],
) -> Result<MigrationReport, String> {
    let marker_path = data_root.join(MIGRATION_MARKER_FILE);
    if present(&marker_path)? || present(&data_root.join("profiles.json"))? {
        return Ok(MigrationReport {
            status: "already_initialized",
            source_local: None,
            source_roaming: None,
            backup_dir: None,
            migrated_files: 0,
            migrated_profiles: 0,
        });
    }

    let source_roaming = find_legacy_dir(roaming_base, ids)?;
    let source_local = find_legacy_dir(local_base, ids)?;
    if source_roaming.is_none() && source_local.is_none() {
        return Ok(MigrationReport {
            status: "no_legacy_data",
            source_local: None,
            source_roaming: None,
            backup_dir: None,
            migrated_files: 0,
            migrated_profiles: 0,
        });
    }

    // Pastikan direktori v1 ditemukan baik pada tata letak terpisah Windows maupun satu folder di Linux/macOS.
    let meta_source = match source_roaming.as_deref() {
        Some(path)
            if present(&path.join("profiles.json"))?
                || present(&path.join("preferences.json"))? => Some(path),
        _ => source_local.as_deref().or(source_roaming.as_deref()),
    };

    // Publish the complete tree in one rename. A failed copy must never leave
    // profiles.json where the next launch could mistake it for a complete import.
    let destination = data_root;
    let parent = destination.parent().ok_or("Lokasi data tidak valid")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let staging = tempfile::Builder::new()
        .prefix(".browserin-migration-")
        .tempdir_in(parent)
        .map_err(|e| e.to_string())?;
    let data_root = staging.path();
    let backup_dir = data_root.join("backups").join("v1-pre-cef");
    fs::create_dir_all(&backup_dir).map_err(|e| e.to_string())?;

    let mut migrated_files = 0usize;
    if let Some(src_meta) = meta_source {
        for file_name in LEGACY_METADATA_FILES {
            let src = src_meta.join(file_name);
            if present(&src)? {
                copy_file(&src, &backup_dir.join(file_name))?;
                copy_file(&src, &data_root.join(file_name))?;
                migrated_files += 1;
            }
        }
        migrated_files += copy_dir_non_destructive(
            &src_meta.join("history"),
            &backup_dir.join("history"),
            false,
        )?;
        migrated_files += copy_dir_non_destructive(
            &src_meta.join("history"),
            &data_root.join("history"),
            false,
        )?;

        // Vault kata sandi di v1.1.x memakai folder `passwords`, sedangkan desktop-cef memakai `vault`.
        let vault_src = if present(&src_meta.join("passwords"))? {
            src_meta.join("passwords")
        } else {
            src_meta.join("vault")
        };
        if present(&vault_src)? {
            let _ = copy_dir_non_destructive(&vault_src, &backup_dir.join("passwords"), false)?;
            migrated_files +=
                copy_dir_non_destructive(&vault_src, &data_root.join("vault"), false)?;
        }
    }

    let mut migrated_profiles = 0usize;
    if let Some(src_local) = source_local.as_deref() {
        let (p_cnt, f_cnt) = migrate_profile_caches(
            &src_local.join("profiles"),
            &data_root.join("profiles"),
        )?;
        migrated_profiles += p_cnt;
        migrated_files += f_cnt;
    }

    let backup_dir = destination.join("backups").join("v1-pre-cef");
    let marker = MigrationMarker {
        version: 1,
        migrated_at_secs: unix_now_secs(),
        source_local: source_local.as_deref(),
        source_roaming: source_roaming.as_deref(),
        backup_dir: &backup_dir,
        backup_preserved: true,
        migrated_files,
        migrated_profiles,
    };
    let marker_json = serde_json::to_string_pretty(&marker).map_err(|e| e.to_string())?;
    fs::write(data_root.join(MIGRATION_MARKER_FILE), marker_json).map_err(|e| e.to_string())?;
    if present(destination)? {
        if destination.is_symlink() {
            return Err("Lokasi tujuan berupa tautan simbolis".to_owned());
        }
        // Windows cannot rename over an empty directory. Never remove its contents.
        fs::remove_dir(destination).map_err(|e| format!("Direktori tujuan belum kosong: {e}"))?;
    }
    fs::rename(data_root, destination).map_err(|e| e.to_string())?;

    Ok(MigrationReport {
        status: "migrated",
        source_local,
        source_roaming,
        backup_dir: Some(backup_dir),
        migrated_files,
        migrated_profiles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEGACY_V1_APP_ID: &str = "com.browserin.browser";

    fn migrate_fixture(local: &Path, roaming: &Path, target: &Path) -> Result<MigrationReport, String> {
        migrate_from(local, roaming, target, &[LEGACY_V1_APP_ID])
    }

    #[test]
    fn lab_does_not_import_official_or_preview_accounts() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        let root = crate::config::cef_app_data_root(base);
        for id in [LEGACY_V1_APP_ID, "com.roletab.browser", "com.browserin.browser.cef-preview", "com.gar07.browserin.preview"] {
            let source = base.join(id);
            assert_ne!(root, source);
            fs::create_dir(&source).unwrap();
            fs::write(source.join("profiles.json"), "[]").unwrap();
        }
        let report = super::migrate_legacy_v1_if_needed(base, base, &root).unwrap();
        assert_eq!(report.status, "no_legacy_data");
        assert!(!root.exists());
    }

    fn temp_dir_root(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("browserin-mig-{tag}-{}", uuid::Uuid::new_v4()))
    }

    #[test]
    fn failed_import_leaves_no_partial_profile_and_retries_with_fresh_data() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path();
        let source = base.join(LEGACY_V1_APP_ID);
        let target = base.join("cef");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("profiles.json"), "[]").unwrap();
        // A broken history path fails after metadata has been copied.
        fs::write(source.join("history"), "invalid").unwrap();
        assert!(migrate_fixture(base, base, &target).is_err());
        assert!(!target.exists());
        assert_eq!(fs::read_dir(base).unwrap().count(), 1);
        fs::remove_file(source.join("history")).unwrap();
        fs::write(source.join("profiles.json"), r#"[{"id":"retry"}]"#).unwrap();
        fs::create_dir(&target).unwrap();
        let report = migrate_fixture(base, base, &target).unwrap();
        assert_eq!(report.status, "migrated");
        let backup = report.backup_dir.unwrap();
        let marker: serde_json::Value =
            serde_json::from_slice(&fs::read(target.join(MIGRATION_MARKER_FILE)).unwrap()).unwrap();
        assert_eq!(marker["backupDir"], serde_json::json!(backup));
        for path in [&target, &source, &backup] {
            assert_eq!(fs::read_to_string(path.join("profiles.json")).unwrap(), r#"[{"id":"retry"}]"#);
        }
        let retry = migrate_fixture(base, base, &target).unwrap();
        assert_eq!(retry.status, "already_initialized");
    }

    #[test]
    fn refuses_to_mix_legacy_data_into_an_unrecognized_existing_directory() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path();
        let source = base.join(LEGACY_V1_APP_ID);
        let target = base.join("cef");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("profiles.json"), "[]").unwrap();
        fs::create_dir(&target).unwrap();
        fs::write(target.join("bookmarks.json"), "keep").unwrap();
        assert!(migrate_fixture(base, base, &target).is_err());
        assert_eq!(fs::read_to_string(target.join("bookmarks.json")).unwrap(), "keep");
        assert!(!target.join("profiles.json").exists());
        assert!(!target.join(MIGRATION_MARKER_FILE).exists());
    }

    #[test]
    fn migrates_v1_split_roaming_and_local_webview2_profiles_preserving_backup() {
        let root = temp_dir_root("win");
        let local_base = root.join("local");
        let roaming_base = root.join("roaming");
        let data_root = local_base.join("com.browserin.browser.cef-preview");

        let legacy_roaming = roaming_base.join(LEGACY_V1_APP_ID);
        let legacy_local = local_base.join(LEGACY_V1_APP_ID);
        fs::create_dir_all(legacy_roaming.join("history")).unwrap();
        fs::create_dir_all(legacy_roaming.join("passwords")).unwrap();
        fs::create_dir_all(legacy_local.join("profiles").join("p-qa").join("EBWebView").join("Default")).unwrap();

        fs::write(legacy_roaming.join("profiles.json"), r#"[{"id":"p-qa","name":"QA"}]"#).unwrap();
        fs::write(legacy_roaming.join("bookmarks.json"), r#"[{"title":"Docs"}]"#).unwrap();
        fs::write(legacy_roaming.join("preferences.json"), r#"{"language":"id"}"#).unwrap();
        fs::write(legacy_roaming.join("history").join("p-qa.json"), "[]").unwrap();
        fs::write(legacy_roaming.join("passwords").join("p-qa.vault"), "enc").unwrap();

        let eb_default = legacy_local.join("profiles").join("p-qa").join("EBWebView").join("Default");
        fs::write(eb_default.join("Cookies"), "sqlite-bytes").unwrap();
        fs::write(legacy_local.join("profiles").join("p-qa").join("EBWebView").join("LOCK"), "lock").unwrap();
        fs::write(legacy_local.join("profiles").join("p-qa").join("EBWebView").join("SingletonLock"), "1").unwrap();

        let report = migrate_fixture(&local_base, &roaming_base, &data_root).unwrap();
        assert_eq!(report.status, "migrated");
        assert_eq!(report.migrated_profiles, 1);
        assert!(data_root.join(MIGRATION_MARKER_FILE).is_file());
        assert!(data_root.join("profiles.json").is_file());
        assert!(data_root.join("bookmarks.json").is_file());
        assert!(data_root.join("vault").join("p-qa.vault").is_file());
        assert!(data_root.join("history").join("p-qa.json").is_file());
        assert_eq!(
            fs::read_to_string(data_root.join("profiles").join("p-qa").join("Default").join("Cookies")).unwrap(),
            "sqlite-bytes"
        );
        // Transient lockfile tidak disalin agar CEF bebas error lock saat start.
        assert!(!data_root.join("profiles").join("p-qa").join("LOCK").exists());
        assert!(!data_root.join("profiles").join("p-qa").join("SingletonLock").exists());
        // Cadangan v1 & sumber asli tetap utuh untuk rollback ke v1.1.x.
        assert!(data_root.join("backups").join("v1-pre-cef").join("profiles.json").is_file());
        assert!(legacy_roaming.join("profiles.json").is_file());
        assert!(eb_default.join("Cookies").is_file());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn skips_migration_when_target_already_initialized_or_marker_exists() {
        let root = temp_dir_root("skip");
        let local_base = root.join("local");
        let roaming_base = root.join("roaming");
        let data_root = local_base.join("com.browserin.browser.cef-preview");

        fs::create_dir_all(roaming_base.join(LEGACY_V1_APP_ID)).unwrap();
        fs::write(roaming_base.join(LEGACY_V1_APP_ID).join("profiles.json"), "legacy").unwrap();

        fs::create_dir_all(&data_root).unwrap();
        fs::write(data_root.join("profiles.json"), "existing-cef").unwrap();

        let report = migrate_fixture(&local_base, &roaming_base, &data_root).unwrap();
        assert_eq!(report.status, "already_initialized");
        assert_eq!(fs::read_to_string(data_root.join("profiles.json")).unwrap(), "existing-cef");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn supports_unified_unix_legacy_dir_and_skips_reserved_chromium_dirs() {
        let root = temp_dir_root("unix");
        let unix_base = root.join("xdg");
        let data_root = unix_base.join("com.browserin.browser.cef-preview");
        let legacy = unix_base.join(LEGACY_V1_APP_ID);

        fs::create_dir_all(legacy.join("profiles").join("Default")).unwrap();
        fs::create_dir_all(legacy.join("profiles").join("role-1")).unwrap();
        fs::create_dir_all(legacy.join("passwords")).unwrap();
        fs::write(legacy.join("profiles.json"), "[]").unwrap();
        fs::write(legacy.join("passwords").join("role-1.vault"), "secret").unwrap();
        fs::write(legacy.join("profiles").join("role-1").join("data.db"), "ok").unwrap();
        fs::write(legacy.join("profiles").join("Default").join("bad"), "skip").unwrap();

        let report = migrate_fixture(&unix_base, &unix_base, &data_root).unwrap();
        assert_eq!(report.status, "migrated");
        assert!(data_root.join("vault").join("role-1.vault").is_file());
        assert!(data_root.join("profiles").join("role-1").join("data.db").is_file());
        assert!(!data_root.join("profiles").join("Default").exists());

        let _ = fs::remove_dir_all(&root);
    }
}
