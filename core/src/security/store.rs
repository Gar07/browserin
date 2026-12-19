use super::*;

impl BrowserLockManager {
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