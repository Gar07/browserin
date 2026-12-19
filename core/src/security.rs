//! Browser Password (App Lock) manager backed by Argon2id PHC verifier hashes.
//! Platform-neutral (`roletab_core`) and independent from default Saved Password vault encryption.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

const MIN_BROWSER_PASSWORD_LEN: usize = 10;
const MAX_BROWSER_PASSWORD_LEN: usize = 256;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct BrowserLockConfig {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    verifier_phc: String,
    #[serde(default)]
    failed_attempts: u32,
    #[serde(default)]
    lockout_until_secs: u64,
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
    last_activity_secs: u64,
}

pub struct BrowserLockManager {
    path: PathBuf,
    inner: Mutex<LockInner>,
}

fn argon2_hasher() -> Argon2<'static> {
    // OWASP-recommended Argon2id cost (m=64 MiB, t=3, p=4). Hashes created
    // with older parameters still verify: the PHC string carries its params.
    let params = Params::new(64 * 1024, 3, 4, None).unwrap_or_default();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

/// Skor kekuatan sandi 0..=4 (panjang + keragaman kelas karakter).
/// Dipakai sebagai indikator sekaligus gerbang minimum untuk sandi baru;
/// verifikasi sandi lama tidak memakai skor ini sehingga sandi lama
/// (termasuk yang dibuat sebelum kebijakan minimum 10 karakter) tetap
/// bisa membuka kunci.
pub fn browser_password_strength(password: &str) -> u8 {
    let len = password.chars().count();
    let Some(first) = password.chars().next() else {
        return 0;
    };
    if password.chars().all(|c| c == first) {
        return 0;
    }
    let has_lower = password.chars().any(|c| c.is_lowercase());
    let has_upper = password.chars().any(|c| c.is_uppercase());
    let has_digit = password.chars().any(|c| c.is_ascii_digit());
    let has_symbol = password.chars().any(|c| !c.is_alphanumeric());
    let classes = [has_lower, has_upper, has_digit, has_symbol]
        .into_iter()
        .filter(|b| *b)
        .count();
    let mut score: u8 = 0;
    if len >= 10 {
        score += 1;
    }
    if len >= 14 {
        score += 1;
    }
    if classes >= 3 {
        score += 1;
    }
    if classes == 4 && len >= 12 {
        score += 1;
    }
    score.min(4)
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
    if browser_password_strength(password) < 2 {
        return Err(
            "Sandi terlalu mudah ditebak. Gunakan campuran huruf besar, huruf kecil, angka, dan simbol."
                .to_string(),
        );
    }
    Ok(())
}

fn hash_browser_password(password: &str) -> Result<String, String> {
    validate_browser_password(password)?;
    let salt = SaltString::generate(&mut OsRng);
    let mut pw_bytes = password.as_bytes().to_vec();
    let res = argon2_hasher()
        .hash_password(&pw_bytes, &salt)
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

fn load_config(path: &Path) -> Result<BrowserLockConfig, String> {
    let Some(cfg): Option<BrowserLockConfig> =
        crate::persist::load_json_with_recovery(path)? else {
        return Ok(BrowserLockConfig::default());
    };
    if cfg.enabled && PasswordHash::new(&cfg.verifier_phc).is_err() {
        // Fail closed: verifier rusak tidak boleh diam-diam menonaktifkan
        // App Lock. Karantina file dan laporkan error ke pemanggil.
        let quarantined = crate::persist::quarantine_corrupt(path).map_err(|e| {
            format!("Verifier sandi browser rusak dan gagal dikarantina: {e}")
        })?;
        return Err(format!(
            "Verifier sandi browser rusak; file pengunci dikarantina ke {}",
            quarantined.display()
        ));
    }
    Ok(cfg)
}

fn save_config(path: &Path, cfg: &BrowserLockConfig) -> Result<(), String> {
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    crate::persist::write_atomic_with_backup(path, json.as_bytes())
        .map_err(|e| format!("Gagal menyimpan pengunci sandi browser: {e}"))
}

impl BrowserLockManager {
    /// Load persisted lock state (including the failed-attempt lockout,
    /// so a restart cannot reset the backoff). Returns Err when lock.json
    /// is corrupt/unreadable (after quarantine); callers must fail closed.
    pub fn new(path: PathBuf) -> Result<Self, String> {
        let config = load_config(&path)?;
        let locked = config.enabled;
        Ok(Self {
            path,
            inner: Mutex::new(LockInner {
                config,
                locked,
                last_activity_secs: 0,
            }),
        })
    }

    /// Disabled placeholder used when the persisted lock failed to load,
    /// so the app can surface the error and let the user set a new password.
    pub(crate) fn disabled(path: PathBuf) -> Self {
        Self {
            path,
            inner: Mutex::new(LockInner {
                config: BrowserLockConfig::default(),
                locked: false,
                last_activity_secs: 0,
            }),
        }
    }

    /// Persist a failed attempt (fail-closed): increments the counter,
    /// applies backoff lockout, then stores it atomically. Returns the
    /// error message the caller should surface.
    fn register_failed_attempt(&self, now_secs: u64, wrong_message: &str) -> String {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.config.failed_attempts = g.config.failed_attempts.saturating_add(1);
        let wait = backoff_secs_for_failures(g.config.failed_attempts);
        if wait > 0 {
            g.config.lockout_until_secs = now_secs.saturating_add(wait);
        }
        match save_config(&self.path, &g.config) {
            Ok(()) => {
                if wait > 0 {
                    format!("{wrong_message} Coba lagi dalam {wait} detik.")
                } else {
                    wrong_message.to_string()
                }
            }
            Err(e) => format!("{wrong_message} Gagal menyimpan percobaan masuk: {e}"),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).config.enabled
    }

    pub fn is_locked(&self) -> bool {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.config.enabled && g.locked
    }

    pub fn status(&self, now_secs: u64) -> BrowserLockStatus {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let remaining = g.config.lockout_until_secs.saturating_sub(now_secs);
        BrowserLockStatus {
            enabled: g.config.enabled,
            locked: g.config.enabled && g.locked,
            failed_attempts: g.config.failed_attempts,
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
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.config.enabled {
            return Err("Sandi browser sudah aktif. Gunakan fitur Ubah Sandi.".to_string());
        }
        let next = BrowserLockConfig {
            enabled: true,
            verifier_phc: phc,
            failed_attempts: 0,
            lockout_until_secs: 0,
        };
        save_config(&self.path, &next)?;
        g.config = next;
        g.locked = false;
        g.last_activity_secs = now_secs;
        Ok(())
    }

    pub fn verify_and_unlock(&self, password: &str, now_secs: u64) -> Result<(), String> {
        // Snapshot under lock, hash WITHOUT holding the mutex (Argon2 is
        // intentionally expensive), then re-lock to mutate state.
        let (enabled, phc, lockout_until) = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (
                g.config.enabled,
                g.config.verifier_phc.clone(),
                g.config.lockout_until_secs,
            )
        };
        if !enabled {
            self.inner.lock().unwrap_or_else(|e| e.into_inner()).locked = false;
            return Ok(());
        }
        if lockout_until > now_secs {
            let wait = lockout_until - now_secs;
            return Err(format!(
                "Terlalu banyak percobaan salah. Coba lagi dalam {wait} detik."
            ));
        }
        if verify_hash(password, &phc) {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if !g.config.enabled {
                g.locked = false;
                return Ok(());
            }
            if g.config.lockout_until_secs > now_secs {
                let wait = g.config.lockout_until_secs - now_secs;
                return Err(format!(
                    "Terlalu banyak percobaan salah. Coba lagi dalam {wait} detik."
                ));
            }
            if g.config.verifier_phc != phc {
                return Err("Sandi browser berubah. Coba lagi.".to_string());
            }
            // Fail closed: only unlock once the reset is persisted.
            let mut next = g.config.clone();
            next.failed_attempts = 0;
            next.lockout_until_secs = 0;
            save_config(&self.path, &next)?;
            g.config = next;
            g.locked = false;
            g.last_activity_secs = now_secs;
            Ok(())
        } else {
            Err(self.register_failed_attempt(now_secs, "Sandi browser salah."))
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
        // Verify the old password without holding the mutex during hashing.
        let (enabled, phc, lockout_until) = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (
                g.config.enabled,
                g.config.verifier_phc.clone(),
                g.config.lockout_until_secs,
            )
        };
        if !enabled {
            return Err("Sandi browser belum diaktifkan.".to_string());
        }
        if lockout_until > now_secs {
            let wait = lockout_until - now_secs;
            return Err(format!(
                "Terlalu banyak percobaan salah. Coba lagi dalam {wait} detik."
            ));
        }
        if !verify_hash(old_password, &phc) {
            return Err(self.register_failed_attempt(now_secs, "Sandi lama salah."));
        }
        let new_phc = hash_browser_password(new_password)?;
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !g.config.enabled || g.config.verifier_phc != phc {
            return Err("Sandi browser berubah. Coba lagi.".to_string());
        }
        if g.config.lockout_until_secs > now_secs {
            let wait = g.config.lockout_until_secs - now_secs;
            return Err(format!(
                "Terlalu banyak percobaan salah. Coba lagi dalam {wait} detik."
            ));
        }
        let next = BrowserLockConfig {
            enabled: true,
            verifier_phc: new_phc,
            failed_attempts: 0,
            lockout_until_secs: 0,
        };
        save_config(&self.path, &next)?;
        g.config = next;
        g.last_activity_secs = now_secs;
        Ok(())
    }
    pub fn disable_password(&self, old_password: &str, now_secs: u64) -> Result<(), String> {
        let (enabled, phc, lockout_until) = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (
                g.config.enabled,
                g.config.verifier_phc.clone(),
                g.config.lockout_until_secs,
            )
        };
        if !enabled {
            return Ok(());
        }
        if lockout_until > now_secs {
            let wait = lockout_until - now_secs;
            return Err(format!(
                "Terlalu banyak percobaan salah. Coba lagi dalam {wait} detik."
            ));
        }
        if !verify_hash(old_password, &phc) {
            return Err(self.register_failed_attempt(now_secs, "Sandi browser salah."));
        }
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !g.config.enabled {
            g.locked = false;
            return Ok(());
        }
        if g.config.verifier_phc != phc {
            return Err("Sandi browser berubah. Coba lagi.".to_string());
        }
        let next = BrowserLockConfig::default();
        save_config(&self.path, &next)?;
        g.config = next;
        g.locked = false;
        Ok(())
    }
    pub fn lock(&self) -> bool {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.config.enabled {
            g.locked = true;
            true
        } else {
            false
        }
    }

    pub fn touch_activity(&self, now_secs: u64) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !g.locked {
            g.last_activity_secs = now_secs;
        }
    }

    pub fn check_auto_lock(&self, auto_lock_minutes: u32, now_secs: u64) -> bool {
        if auto_lock_minutes == 0 {
            return false;
        }
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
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
    fn setup_unlock_change_disable_and_startup_lock_work() {
        let (path, dir) = temp_lock_path();
        let mgr = BrowserLockManager::new(path.clone()).unwrap();
        assert!(!mgr.is_enabled());
        assert!(!mgr.is_locked());

        assert!(mgr.setup_password("123", "123", 100).is_err());
        assert!(mgr.setup_password("abcd", "abce", 100).is_err());
        mgr.setup_password("Rahasia123!", "Rahasia123!", 100).unwrap();
        assert!(mgr.is_enabled());
        assert!(!mgr.is_locked());

        // Fresh manager from disk must start locked.
        let reloaded = BrowserLockManager::new(path.clone()).unwrap();
        assert!(reloaded.is_enabled());
        assert!(reloaded.is_locked());
        assert!(reloaded.verify_and_unlock("salah", 105).is_err());
        assert!(reloaded.is_locked());
        reloaded.verify_and_unlock("Rahasia123!", 106).unwrap();
        assert!(!reloaded.is_locked());

        // Lock manually, unlock, change, then disable.
        assert!(reloaded.lock());
        assert!(reloaded.is_locked());
        reloaded.verify_and_unlock("Rahasia123!", 110).unwrap();
        assert!(reloaded
            .change_password("salah", "Baru123456!", "Baru123456!", 115)
            .is_err());
        reloaded
            .change_password("Rahasia123!", "Baru123456!", "Baru123456!", 116)
            .unwrap();
        assert!(reloaded.lock());
        assert!(reloaded.verify_and_unlock("Rahasia123!", 117).is_err());
        reloaded.verify_and_unlock("Baru123456!", 118).unwrap();

        assert!(reloaded.disable_password("salah", 120).is_err());
        reloaded.disable_password("Baru123456!", 121).unwrap();
        assert!(!reloaded.is_enabled());
        assert!(!reloaded.is_locked());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn enforces_progressive_backoff_and_auto_lock_idle() {
        let (path, dir) = temp_lock_path();
        let mgr = BrowserLockManager::new(path).unwrap();
        mgr.setup_password("qa-secret9X", "qa-secret9X", 1000).unwrap();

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
        assert!(mgr.verify_and_unlock("qa-secret9X", 1306).is_err());
        // Succeeds once lockout expires.
        mgr.verify_and_unlock("qa-secret9X", 1316).unwrap();
        assert!(!mgr.is_locked());

        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn lockout_persists_across_restart() {
        let (path, dir) = temp_lock_path();
        {
            let mgr = BrowserLockManager::new(path.clone()).unwrap();
            mgr.setup_password("Rahasia123!", "Rahasia123!", 1000).unwrap();
            for i in 0..5 {
                assert!(mgr.verify_and_unlock("wrong-pass", 1001 + i).is_err());
            }
        }
        // Restart: the lockout must survive (failed attempts persisted).
        let reloaded = BrowserLockManager::new(path.clone()).unwrap();
        let st = reloaded.status(1006);
        assert_eq!(st.failed_attempts, 5);
        assert!(st.remaining_lockout_secs > 0);
        assert!(reloaded.verify_and_unlock("Rahasia123!", 1006).is_err());
        reloaded.verify_and_unlock("Rahasia123!", 1016).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_lock_file_is_quarantined_and_errors() {
        let (path, dir) = temp_lock_path();
        {
            let mgr = BrowserLockManager::new(path.clone()).unwrap();
            mgr.setup_password("Rahasia123!", "Rahasia123!", 100).unwrap();
        }
        // Remove the last-good backup so this exercises the fail-closed path
        // (corrupt primary with no valid backup); with the .bak present the
        // loader would legitimately restore it and succeed.
        let _ = std::fs::remove_file(crate::persist::backup_path(&path));
        std::fs::write(&path, "{corrupt").unwrap();
        assert!(BrowserLockManager::new(path.clone()).is_err());
        assert!(!path.exists());
        let quarantined = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt-"));
        assert!(quarantined);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn password_policy_requires_length_and_strength() {
        assert!(validate_browser_password("Ab1!xyz").is_err());
        assert!(validate_browser_password("aaaaaaaaaa").is_err());
        assert!(validate_browser_password("Rahasia123!").is_ok());
        assert!(browser_password_strength("Rahasia123!") >= 2);
        assert!(browser_password_strength("abc") < browser_password_strength("Rahasia123!xyz9"));
    }

}
