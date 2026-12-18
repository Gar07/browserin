//! Browser Password (App Lock) manager backed by Argon2id PHC verifier hashes.
//! Platform-neutral (`roletab_core`) and independent from default Saved Password vault encryption.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use argon2::{Algorithm, Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier, Version};
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

const MIN_BROWSER_PASSWORD_LEN: usize = 4;
const MAX_BROWSER_PASSWORD_LEN: usize = 256;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct BrowserLockConfig {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    verifier_phc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BrowserLockStatus {
    pub enabled: bool,
    pub locked: bool,
    pub failed_attempts: u32,
    pub remaining_lockout_secs: u64,
}

struct LockInner {
    config: BrowserLockConfig,
    locked: bool,
    failed_attempts: u32,
    lockout_until_secs: u64,
    last_activity_secs: u64,
}

pub struct BrowserLockManager {
    path: PathBuf,
    inner: Mutex<LockInner>,
}

fn argon2_hasher() -> Argon2<'static> {
    let params = Params::new(16 * 1024, 2, 1, None).unwrap_or_default();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

pub fn validate_browser_password(password: &str) -> Result<(), String> {
    if password.trim().is_empty() {
        return Err("Sandi browser tidak boleh kosong.".to_string());
    }
    let len = password.chars().count();
    if len < MIN_BROWSER_PASSWORD_LEN {
        return Err(format!(
            "Sandi browser minimal {MIN_BROWSER_PASSWORD_LEN} karakter."
        ));
    }
    if len > MAX_BROWSER_PASSWORD_LEN {
        return Err(format!(
            "Sandi browser maksimal {MAX_BROWSER_PASSWORD_LEN} karakter."
        ));
    }
    Ok(())
}

fn hash_browser_password(password: &str) -> Result<String, String> {
    validate_browser_password(password)?;
    let mut pw_bytes = password.as_bytes().to_vec();
    let res = argon2_hasher()
        .hash_password(&pw_bytes)
        .map(|h| h.to_string())
        .map_err(|e| format!("Gagal memproses sandi browser: {e}"));
    pw_bytes.zeroize();
    res
}

fn verify_hash(password: &str, phc: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc) else {
        return false;
    };
    let mut pw_bytes = password.as_bytes().to_vec();
    let ok = argon2_hasher().verify_password(&pw_bytes, &parsed).is_ok();
    pw_bytes.zeroize();
    ok
}

fn backoff_secs_for_failures(failures: u32) -> u64 {
    if failures >= 10 {
        60
    } else if failures >= 8 {
        30
    } else if failures >= 5 {
        10
    } else {
        0
    }
}

fn load_config(path: &Path) -> BrowserLockConfig {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return BrowserLockConfig::default();
    };
    let mut cfg: BrowserLockConfig = serde_json::from_str(&raw).unwrap_or_default();
    if cfg.enabled && PasswordHash::new(&cfg.verifier_phc).is_err() {
        cfg.enabled = false;
        cfg.verifier_phc.clear();
    }
    cfg
}

fn save_config(path: &Path, cfg: &BrowserLockConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &json).map_err(|e| e.to_string())?;
    if std::fs::rename(&tmp, path).is_err() {
        std::fs::write(path, &json).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(())
}

impl BrowserLockManager {
    pub fn new(path: PathBuf) -> Self {
        let config = load_config(&path);
        let locked = config.enabled;
        Self {
            path,
            inner: Mutex::new(LockInner {
                config,
                locked,
                failed_attempts: 0,
                lockout_until_secs: 0,
                last_activity_secs: 0,
            }),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.inner.lock().unwrap().config.enabled
    }

    pub fn is_locked(&self) -> bool {
        let g = self.inner.lock().unwrap();
        g.config.enabled && g.locked
    }

    pub fn status(&self, now_secs: u64) -> BrowserLockStatus {
        let g = self.inner.lock().unwrap();
        let remaining = if g.lockout_until_secs > now_secs {
            g.lockout_until_secs - now_secs
        } else {
            0
        };
        BrowserLockStatus {
            enabled: g.config.enabled,
            locked: g.config.enabled && g.locked,
            failed_attempts: g.failed_attempts,
            remaining_lockout_secs: remaining,
        }
    }

    pub fn setup_password(
        &self,
        new_password: &str,
        confirm_password: &str,
        now_secs: u64,
    ) -> Result<(), String> {
        validate_browser_password(new_password)?;
        if new_password != confirm_password {
            return Err("Konfirmasi sandi tidak cocok.".to_string());
        }
        let phc = hash_browser_password(new_password)?;
        let mut g = self.inner.lock().unwrap();
        if g.config.enabled {
            return Err("Sandi browser sudah aktif. Gunakan fitur Ubah Sandi.".to_string());
        }
        let next = BrowserLockConfig {
            enabled: true,
            verifier_phc: phc,
        };
        save_config(&self.path, &next)?;
        g.config = next;
        g.locked = false;
        g.failed_attempts = 0;
        g.lockout_until_secs = 0;
        g.last_activity_secs = now_secs;
        Ok(())
    }

    pub fn verify_and_unlock(&self, password: &str, now_secs: u64) -> Result<(), String> {
        let mut g = self.inner.lock().unwrap();
        if !g.config.enabled {
            g.locked = false;
            return Ok(());
        }
        if g.lockout_until_secs > now_secs {
            let wait = g.lockout_until_secs - now_secs;
            return Err(format!(
                "Terlalu banyak percobaan salah. Coba lagi dalam {wait} detik."
            ));
        }
        if verify_hash(password, &g.config.verifier_phc) {
            g.locked = false;
            g.failed_attempts = 0;
            g.lockout_until_secs = 0;
            g.last_activity_secs = now_secs;
            Ok(())
        } else {
            g.failed_attempts = g.failed_attempts.saturating_add(1);
            let wait = backoff_secs_for_failures(g.failed_attempts);
            if wait > 0 {
                g.lockout_until_secs = now_secs.saturating_add(wait);
                Err(format!(
                    "Sandi browser salah. Coba lagi dalam {wait} detik."
                ))
            } else {
                Err("Sandi browser salah.".to_string())
            }
        }
    }

    pub fn change_password(
        &self,
        old_password: &str,
        new_password: &str,
        confirm_password: &str,
        now_secs: u64,
    ) -> Result<(), String> {
        validate_browser_password(new_password)?;
        if new_password != confirm_password {
            return Err("Konfirmasi sandi baru tidak cocok.".to_string());
        }
        let mut g = self.inner.lock().unwrap();
        if !g.config.enabled {
            return Err("Sandi browser belum diaktifkan.".to_string());
        }
        if g.lockout_until_secs > now_secs {
            let wait = g.lockout_until_secs - now_secs;
            return Err(format!(
                "Terlalu banyak percobaan salah. Coba lagi dalam {wait} detik."
            ));
        }
        if !verify_hash(old_password, &g.config.verifier_phc) {
            g.failed_attempts = g.failed_attempts.saturating_add(1);
            let wait = backoff_secs_for_failures(g.failed_attempts);
            if wait > 0 {
                g.lockout_until_secs = now_secs.saturating_add(wait);
            }
            return Err("Sandi lama salah.".to_string());
        }
        let phc = hash_browser_password(new_password)?;
        let next = BrowserLockConfig {
            enabled: true,
            verifier_phc: phc,
        };
        save_config(&self.path, &next)?;
        g.config = next;
        g.failed_attempts = 0;
        g.lockout_until_secs = 0;
        g.last_activity_secs = now_secs;
        Ok(())
    }

    pub fn disable_password(&self, old_password: &str, now_secs: u64) -> Result<(), String> {
        let mut g = self.inner.lock().unwrap();
        if !g.config.enabled {
            return Ok(());
        }
        if g.lockout_until_secs > now_secs {
            let wait = g.lockout_until_secs - now_secs;
            return Err(format!(
                "Terlalu banyak percobaan salah. Coba lagi dalam {wait} detik."
            ));
        }
        if !verify_hash(old_password, &g.config.verifier_phc) {
            g.failed_attempts = g.failed_attempts.saturating_add(1);
            let wait = backoff_secs_for_failures(g.failed_attempts);
            if wait > 0 {
                g.lockout_until_secs = now_secs.saturating_add(wait);
            }
            return Err("Sandi browser salah.".to_string());
        }
        let next = BrowserLockConfig::default();
        save_config(&self.path, &next)?;
        g.config = next;
        g.locked = false;
        g.failed_attempts = 0;
        g.lockout_until_secs = 0;
        Ok(())
    }

    pub fn lock(&self) -> bool {
        let mut g = self.inner.lock().unwrap();
        if g.config.enabled {
            g.locked = true;
            true
        } else {
            false
        }
    }

    pub fn touch_activity(&self, now_secs: u64) {
        let mut g = self.inner.lock().unwrap();
        if !g.locked {
            g.last_activity_secs = now_secs;
        }
    }

    pub fn check_auto_lock(&self, auto_lock_minutes: u32, now_secs: u64) -> bool {
        if auto_lock_minutes == 0 {
            return false;
        }
        let mut g = self.inner.lock().unwrap();
        if !g.config.enabled || g.locked {
            return false;
        }
        if g.last_activity_secs == 0 {
            g.last_activity_secs = now_secs;
            return false;
        }
        let threshold = u64::from(auto_lock_minutes) * 60;
        if now_secs.saturating_sub(g.last_activity_secs) >= threshold {
            g.locked = true;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_lock_path() -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "browserin_lock_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        (dir.join("lock.json"), dir)
    }

    #[test]
    fn existing_argon2id_lock_remains_locked_until_verified() {
        let (path, dir) = temp_lock_path();
        let phc = "$argon2id$v=19$m=16384,t=2,p=1$AwMDAwMDAwMDAwMDAwMDAw$owZhlb8XIiv5pBUBwtyig2HjyotvLZF7WzK7unDVtyI";
        save_config(
            &path,
            &BrowserLockConfig {
                enabled: true,
                verifier_phc: phc.into(),
            },
        )
        .unwrap();
        let lock = BrowserLockManager::new(path);
        assert!(lock.is_locked());
        assert!(lock.verify_and_unlock("wrong", 100).is_err());
        lock.verify_and_unlock("browserin-qa", 101).unwrap();
        assert!(!lock.is_locked());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn setup_unlock_change_disable_and_startup_lock_work() {
        let (path, dir) = temp_lock_path();
        let mgr = BrowserLockManager::new(path.clone());
        assert!(!mgr.is_enabled());
        assert!(!mgr.is_locked());

        assert!(mgr.setup_password("123", "123", 100).is_err());
        assert!(mgr.setup_password("abcd", "abce", 100).is_err());
        mgr.setup_password("rahasia1", "rahasia1", 100).unwrap();
        assert!(mgr.is_enabled());
        assert!(!mgr.is_locked());

        // Fresh manager from disk must start locked.
        let reloaded = BrowserLockManager::new(path.clone());
        assert!(reloaded.is_enabled());
        assert!(reloaded.is_locked());
        assert!(reloaded.verify_and_unlock("salah", 105).is_err());
        assert!(reloaded.is_locked());
        reloaded.verify_and_unlock("rahasia1", 106).unwrap();
        assert!(!reloaded.is_locked());

        // Lock manually, unlock, change, then disable.
        assert!(reloaded.lock());
        assert!(reloaded.is_locked());
        reloaded.verify_and_unlock("rahasia1", 110).unwrap();
        assert!(reloaded
            .change_password("salah", "baru123", "baru123", 115)
            .is_err());
        reloaded
            .change_password("rahasia1", "baru123", "baru123", 116)
            .unwrap();
        assert!(reloaded.lock());
        assert!(reloaded.verify_and_unlock("rahasia1", 117).is_err());
        reloaded.verify_and_unlock("baru123", 118).unwrap();

        assert!(reloaded.disable_password("salah", 120).is_err());
        reloaded.disable_password("baru123", 121).unwrap();
        assert!(!reloaded.is_enabled());
        assert!(!reloaded.is_locked());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn enforces_progressive_backoff_and_auto_lock_idle() {
        let (path, dir) = temp_lock_path();
        let mgr = BrowserLockManager::new(path);
        mgr.setup_password("qa-secret", "qa-secret", 1000).unwrap();

        // Auto-lock after 5 minutes (300s) idle.
        mgr.touch_activity(1000);
        assert!(!mgr.check_auto_lock(5, 1299));
        assert!(mgr.check_auto_lock(5, 1300));
        assert!(mgr.is_locked());

        // 5 consecutive failures trigger 10s lockout.
        for i in 0..5 {
            assert!(mgr.verify_and_unlock("wrong", 1301 + i).is_err());
        }
        let st = mgr.status(1306);
        assert_eq!(st.failed_attempts, 5);
        assert!(st.remaining_lockout_secs > 0);
        // Even correct password is rejected during active lockout.
        assert!(mgr.verify_and_unlock("qa-secret", 1306).is_err());
        // Succeeds once lockout expires.
        mgr.verify_and_unlock("qa-secret", 1316).unwrap();
        assert!(!mgr.is_locked());

        let _ = std::fs::remove_dir_all(dir);
    }
}
