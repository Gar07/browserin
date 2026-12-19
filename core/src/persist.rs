//! Atomic persistence helpers shared by all on-disk state stores.
//!
//! Invariants enforced here:
//! - Writers never truncate the live file: data goes to a unique temp file
//!   in the same directory, is flushed + `sync_all`ed, then renamed over the
//!   destination. A failed rename is an error, never silently ignored.
//! - Critical stores additionally keep a `.bak` last-good copy, refreshed
//!   after every successful primary write.
//! - Loaders never silently turn a corrupt file into empty defaults: the
//!   corrupt file is quarantined to `<name>.corrupt-<timestamp>` and the
//!   last-good backup (when present and valid) is restored instead. When no
//!   valid backup exists the load fails with an error — callers must not
//!   then overwrite the path with empty state.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;

pub fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Locks `mutex`, recovering from poison instead of panicking (audit item 18).
/// Production code should use this (or the equivalent
/// `unwrap_or_else(|e| e.into_inner())`) rather than unwrapping the lock
/// result directly, so a
/// panicked holder cannot cascade failures into every later lock acquisition.
pub fn lock_recover<'a, T>(mutex: &'a Mutex<T>) -> MutexGuard<'a, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// `RwLock` read variant of [`lock_recover`].
pub fn read_recover<'a, T>(lock: &'a RwLock<T>) -> RwLockReadGuard<'a, T> {
    lock.read().unwrap_or_else(|e| e.into_inner())
}

/// `RwLock` write variant of [`lock_recover`].
pub fn write_recover<'a, T>(lock: &'a RwLock<T>) -> RwLockWriteGuard<'a, T> {
    lock.write().unwrap_or_else(|e| e.into_inner())
}

/// Path of the last-good backup copy (`<path>.bak`).
pub fn backup_path(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.bak", path.display()))
}

/// Atomically replace `path` with `data`: unique temp file in the same
/// directory + flush + `sync_all` + rename + best-effort directory sync.
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    std::fs::create_dir_all(&parent)?;
    let stem = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("state");
    let tmp = parent.join(format!(".{}.{}.tmp", stem, uuid::Uuid::new_v4().simple()));
    let result = (|| -> io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)?;
        // Best-effort directory sync so the rename itself is durable.
        // Windows does not support syncing directory handles, hence the
        // error is intentionally not fatal there.
        if let Ok(dir) = File::open(&parent) {
            let _ = dir.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// `write_atomic` plus a last-good `.bak` copy. A backup failure does not
/// fail the already-successful primary write.
pub fn write_atomic_with_backup(path: &Path, data: &[u8]) -> io::Result<()> {
    write_atomic(path, data)?;
    let _ = write_atomic(&backup_path(path), data);
    Ok(())
}

/// Move a corrupt file aside to `<path>.corrupt-<unix-seconds>` (suffix
/// counter appended on same-second collisions). Returns the new path.
pub fn quarantine_corrupt(path: &Path) -> io::Result<PathBuf> {
    let stamp = unix_now_secs();
    let mut dest = PathBuf::from(format!("{}.corrupt-{}", path.display(), stamp));
    let mut counter = 1u32;
    while dest.exists() {
        dest = PathBuf::from(format!(
            "{}.corrupt-{}-{}",
            path.display(),
            stamp,
            counter
        ));
        counter += 1;
    }
    std::fs::rename(path, &dest)?;
    Ok(dest)
}

/// Load a JSON state file with recovery semantics:
/// - missing file: `Ok(None)` (a valid `.bak` is restored when present),
/// - corrupt JSON: file is quarantined, then the `.bak` copy is restored
///   when valid (`Ok(Some(..))`); without a valid backup this is `Err`
///   and the original bytes remain available in the quarantined file,
/// - other IO errors: `Err`.
pub fn load_json_with_recovery<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    match std::fs::read_to_string(path) {
        Ok(raw) => match serde_json::from_str::<T>(&raw) {
            Ok(value) => Ok(Some(value)),
            Err(err) => {
                let quarantined = quarantine_corrupt(path).map_err(|qe| {
                    format!(
                        "File {} korup ({err}) dan gagal dikarantina: {qe}",
                        path.display()
                    )
                })?;
                match std::fs::read_to_string(backup_path(path)) {
                    Ok(bak_raw) => match serde_json::from_str::<T>(&bak_raw) {
                        Ok(value) => {
                            let _ = write_atomic(path, bak_raw.as_bytes());
                            Ok(Some(value))
                        }
                        Err(_) => Err(format!(
                            "File {} korup ({err}) dan backup terakhir tidak valid; file asli dikarantina ke {}",
                            path.display(),
                            quarantined.display()
                        )),
                    },
                    Err(_) => Err(format!(
                        "File {} korup ({err}) dan tidak ada backup valid; file asli dikarantina ke {}",
                        path.display(),
                        quarantined.display()
                    )),
                }
            }
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if let Ok(bak_raw) = std::fs::read_to_string(backup_path(path)) {
                if let Ok(value) = serde_json::from_str::<T>(&bak_raw) {
                    let _ = write_atomic(path, bak_raw.as_bytes());
                    return Ok(Some(value));
                }
            }
            Ok(None)
        }
        Err(e) => Err(format!("Gagal membaca {}: {e}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    struct Sample {
        name: String,
        count: u32,
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "browserin_persist_{}_{}",
            tag,
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn write_atomic_replaces_and_keeps_backup() {
        let dir = temp_dir("atomic");
        let path = dir.join("state.json");
        write_atomic_with_backup(&path, b"{\"v\":1}").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"v\":1}");
        assert_eq!(
            std::fs::read_to_string(backup_path(&path)).unwrap(),
            "{\"v\":1}"
        );
        write_atomic_with_backup(&path, b"{\"v\":2}").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"v\":2}");
        // No temp files left behind.
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "temp leftovers: {leftovers:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn lock_recover_survives_poisoned_mutex() {
        let m = std::sync::Mutex::new(1_u32);
        // Poison the mutex by panicking in a holder thread.
        let m2 = std::sync::Arc::new(m);
        let cloned = m2.clone();
        let _ = std::thread::spawn(move || {
            let _guard = lock_recover(&cloned);
            panic!("intentional poison for test");
        })
        .join();
        let mut guard = lock_recover(&m2);
        *guard = 2;
        assert_eq!(*guard, 2);
    }

    #[test]
    fn corrupt_without_backup_errors_and_quarantines() {
        let dir = temp_dir("corrupt");
        let path = dir.join("state.json");
        std::fs::write(&path, "{not json").unwrap();
        let loaded: Result<Option<Sample>, String> = load_json_with_recovery(&path);
        assert!(loaded.is_err());
        assert!(!path.exists(), "corrupt file must be moved aside");
        let quarantined: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.contains(".corrupt-"))
            .collect();
        assert_eq!(quarantined.len(), 1, "quarantined: {quarantined:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_with_backup_restores_last_good() {
        let dir = temp_dir("restore");
        let path = dir.join("state.json");
        let good = Sample {
            name: "keep".to_string(),
            count: 7,
        };
        let raw = serde_json::to_string(&good).unwrap();
        write_atomic_with_backup(&path, raw.as_bytes()).unwrap();
        std::fs::write(&path, "{broken").unwrap();

        let loaded: Option<Sample> = load_json_with_recovery(&path).unwrap();
        assert_eq!(loaded, Some(good));
        // Main file rewritten from backup and valid again.
        let restored: Sample =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(restored.count, 7);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_file_is_none() {
        let dir = temp_dir("missing");
        let path = dir.join("absent.json");
        let loaded: Option<Sample> = load_json_with_recovery(&path).unwrap();
        assert_eq!(loaded, None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
