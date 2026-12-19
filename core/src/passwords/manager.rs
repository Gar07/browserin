use super::*;

impl PasswordVaultManager {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            vault_key: Mutex::new(None),
            vaults: Mutex::new(HashMap::new()),
            load_errors: Mutex::new(HashMap::new()),
        }
    }

    pub fn vault_format_label(&self) -> &'static str {
        "Terenkripsi Lokal"
    }

    /// Evicts in-memory plaintext credentials and zeroizes the cached vault key (e.g. when locking browser).
    pub fn clear_memory_cache(&self) {
        self.vaults.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let mut kg = self.vault_key.lock().unwrap_or_else(|e| e.into_inner());
        *kg = None;
    }

    pub(super) fn get_or_load_key(&self) -> Result<VaultKeyGuard, String> {
        let mut kg = self.vault_key.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref k) = *kg {
            return Ok(k.clone());
        }
        let loaded = load_or_create_vault_key(&self.dir)?;
        *kg = Some(loaded.clone());
        Ok(loaded)
    }

    pub(super) fn file_for(&self, profile_id: &str) -> PathBuf {
        let safe: String = profile_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.dir.join(format!("{safe}.vault"))
    }

    pub(super) fn record_load_error(&self, profile_id: &str, error: String) {
        self.load_errors
            .lock()
            .unwrap()
            .insert(profile_id.to_string(), error);
    }

    /// Last vault load failure for a profile, if any. While present, the
    /// profile vault is treated as unavailable (read methods return empty
    /// transiently, mutating methods fail) until `reset_vault` is called.
    pub fn vault_load_error(&self, profile_id: &str) -> Option<String> {
        self.load_errors.lock().unwrap_or_else(|e| e.into_inner()).get(profile_id).cloned()
    }

    /// Explicit manual reset after a corrupt vault was quarantined: moves
    /// any remaining vault file aside and clears the sticky load error so
    /// a fresh empty vault can be created. Quarantined copies are kept.
    pub fn reset_vault(&self, profile_id: &str) -> Result<(), String> {
        let path = self.file_for(profile_id);
        if path.exists() {
            crate::persist::quarantine_corrupt(&path)
                .map_err(|e| format!("Gagal mengkarantina brankas lama: {e}"))?;
        }
        self.vaults.lock().unwrap_or_else(|e| e.into_inner()).remove(profile_id);
        self.load_errors.lock().unwrap_or_else(|e| e.into_inner()).remove(profile_id);
        Ok(())
    }

    pub(super) fn with_vault<T>(
        &self,
        profile_id: &str,
        f: impl FnOnce(&mut ProfilePasswordVault, &Path, Option<&VaultKeyGuard>) -> T,
    ) -> T {
        let path = self.file_for(profile_id);
        let key_opt = self.get_or_load_key().ok();
        let mut guard = self.vaults.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.contains_key(profile_id) {
            match load_vault(&path, key_opt.as_ref()) {
                Ok(loaded) => {
                    guard.insert(profile_id.to_string(), loaded);
                }
                Err(e) => {
                    // Read path stays available but NEVER caches an empty
                    // vault and never writes: the error stays sticky for
                    // mutating calls until an explicit reset.
                    self.record_load_error(profile_id, e);
                    let mut empty = ProfilePasswordVault::default();
                    return f(&mut empty, &path, key_opt.as_ref());
                }
            }
        }
        let vault = guard.get_mut(profile_id).unwrap();
        f(vault, &path, key_opt.as_ref())
    }

    pub(super) fn with_vault_mut<T>(
        &self,
        profile_id: &str,
        f: impl FnOnce(&mut ProfilePasswordVault, &Path, Option<&VaultKeyGuard>) -> Result<T, String>,
    ) -> Result<T, String> {
        if let Some(e) = self.vault_load_error(profile_id) {
            return Err(e);
        }
        let path = self.file_for(profile_id);
        let key_opt = self.get_or_load_key().ok();
        let mut guard = self.vaults.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.contains_key(profile_id) {
            match load_vault(&path, key_opt.as_ref()) {
                Ok(loaded) => {
                    guard.insert(profile_id.to_string(), loaded);
                }
                Err(e) => {
                    self.record_load_error(profile_id, e.clone());
                    return Err(e);
                }
            }
        }
        let vault = guard.get_mut(profile_id).unwrap();
        f(vault, &path, key_opt.as_ref())
    }
    pub fn list_for_profile(&self, profile_id: &str) -> Vec<SavedPasswordEntry> {
        self.with_vault(profile_id, |v, _, _| {
            let mut out = v.entries.clone();
            out.sort_by_key(|e| std::cmp::Reverse(e.updated_at));
            out
        })
    }

    pub fn list_for_origin(&self, profile_id: &str, url_or_origin: &str) -> Vec<SavedPasswordEntry> {
        let Some(origin) = normalize_password_origin(url_or_origin) else {
            return Vec::new();
        };
        self.with_vault(profile_id, |v, _, _| {
            let mut out: Vec<SavedPasswordEntry> = v
                .entries
                .iter()
                .filter(|e| e.origin == origin)
                .cloned()
                .collect();
            out.sort_by_key(|e| std::cmp::Reverse(e.updated_at));
            out
        })
    }

    pub fn never_count(&self, profile_id: &str) -> usize {
        self.with_vault(profile_id, |v, _, _| v.never_origins.len())
    }

    pub fn is_origin_never_saved(&self, profile_id: &str, url_or_origin: &str) -> bool {
        let Some(origin) = normalize_password_origin(url_or_origin) else {
            return true;
        };
        self.with_vault(profile_id, |v, _, _| v.never_origins.contains(&origin))
    }

    pub fn has_exact_credential(
        &self,
        profile_id: &str,
        url_or_origin: &str,
        username: &str,
        password: &str,
    ) -> bool {
        let Some(origin) = normalize_password_origin(url_or_origin) else {
            return false;
        };
        let user = username.trim();
        self.with_vault(profile_id, |v, _, _| {
            v.entries
                .iter()
                .any(|e| e.origin == origin && e.username == user && e.password == password)
        })
    }

    pub fn mark_origin_never_save(
        &self,
        profile_id: &str,
        url_or_origin: &str,
    ) -> Result<(), String> {
        let Some(origin) = normalize_password_origin(url_or_origin) else {
            return Ok(());
        };
        self.with_vault_mut(profile_id, |v, path, key| {
            let k = key.ok_or_else(|| "Kunci vault tidak tersedia.".to_string())?;
            if !v.never_origins.contains(&origin) {
                v.never_origins.push(origin);
                save_vault(path, k, v)?;
            }
            Ok(())
        })
    }

    pub fn clear_never_origins(&self, profile_id: &str) -> Result<(), String> {
        self.with_vault_mut(profile_id, |v, path, key| {
            let k = key.ok_or_else(|| "Kunci vault tidak tersedia.".to_string())?;
            if !v.never_origins.is_empty() {
                v.never_origins.clear();
                save_vault(path, k, v)?;
            }
            Ok(())
        })
    }
}