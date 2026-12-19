//! Per-profile encrypted Password Vault using AEAD ChaCha20-Poly1305 (`BRV2`) by default
//! with a 256-bit master vault key sealed via Windows DPAPI (`CryptProtectData`),
//! stored outside the WebView2 user data directory (`%APPDATA%\com.browserin.browser\passwords`).

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use uuid::Uuid;
use zeroize::{Zeroize, ZeroizeOnDrop};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SavedPasswordEntry {
    pub id: String,
    pub origin: String,
    pub username: String,
    pub password: String,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct ProfilePasswordVault {
    #[serde(default)]
    entries: Vec<SavedPasswordEntry>,
    #[serde(default)]
    never_origins: Vec<String>,
}

const VAULT_ENTROPY: &[u8] = b"RoleTab.PasswordVault.v1";
const VAULT_KEY_ENTROPY: &[u8] = b"Browserin.VaultKey.v2";
const VAULT_V2_MAGIC: &[u8; 4] = b"BRV2";
const VAULT_V2_NONCE_LEN: usize = 12;

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
struct VaultKeyGuard([u8; 32]);

/// Normalizes an existing `http://` or `https://` URL down to its origin (`scheme://host[:port]`).
pub fn normalize_password_origin(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = url::Url::parse(trimmed).ok()?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return None;
    }
    let origin = parsed.origin().ascii_serialization();
    if origin == "null" {
        return None;
    }
    Some(origin)
}

/// Returns true when a page-supplied origin (from `roletab_login_capture`)
/// matches the origin of the current top-frame URL. A page in one origin
/// must not be able to trigger a credential-save prompt claiming to be a
/// different origin (audit item 6): the payload origin is untrusted input.
pub fn login_capture_matches_top_frame(payload_origin: &str, current_top_url: &str) -> bool {
    match (
        normalize_password_origin(payload_origin),
        normalize_password_origin(current_top_url),
    ) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// Normalizes manual user input (`app.example.com` -> `https://app.example.com`, `localhost:3000` -> `http://localhost:3000`).
pub fn normalize_manual_password_origin(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL situs wajib diisi".to_string());
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err("URL situs tidak boleh mengandung spasi".to_string());
    }
    let candidate = if trimmed.contains("://") {
        trimmed.to_string()
    } else if trimmed.starts_with("localhost")
        || trimmed.starts_with("127.")
        || trimmed.starts_with("[::1]")
    {
        format!("http://{trimmed}")
    } else {
        format!("https://{trimmed}")
    };
    normalize_password_origin(&candidate)
        .ok_or_else(|| "Format URL situs tidak valid (gunakan http:// atau https://)".to_string())
}

#[cfg(windows)]
fn dpapi_protect_with_entropy(plain: &[u8], entropy_bytes: &[u8]) -> Result<Vec<u8>, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: plain.len() as u32,
        pbData: plain.as_ptr() as *mut u8,
    };
    let entropy = CRYPT_INTEGER_BLOB {
        cbData: entropy_bytes.len() as u32,
        pbData: entropy_bytes.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &input,
            PCWSTR::null(),
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|e| format!("Gagal mengenkripsi brankas sandi: {e}"))?;
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let encrypted = slice.to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut _)));
        Ok(encrypted)
    }
}

#[cfg(windows)]
fn dpapi_unprotect_with_entropy(cipher: &[u8], entropy_bytes: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    if cipher.is_empty() {
        return Err("Data vault kosong".to_string());
    }
    let input = CRYPT_INTEGER_BLOB {
        cbData: cipher.len() as u32,
        pbData: cipher.as_ptr() as *mut u8,
    };
    let entropy = CRYPT_INTEGER_BLOB {
        cbData: entropy_bytes.len() as u32,
        pbData: entropy_bytes.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|e| format!("Gagal membuka brankas sandi: {e}"))?;
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let plain = slice.to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut _)));
        Ok(plain)
    }
}

#[cfg(windows)]
pub fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    dpapi_protect_with_entropy(plain, VAULT_ENTROPY)
}

#[cfg(windows)]
pub fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
    dpapi_unprotect_with_entropy(cipher, VAULT_ENTROPY)
}

#[cfg(not(windows))]
pub fn dpapi_protect(_plain: &[u8]) -> Result<Vec<u8>, String> {
    Err("Penyimpanan brankas kata sandi aman belum tersedia di OS ini.".to_string())
}

#[cfg(not(windows))]
pub fn dpapi_unprotect(_cipher: &[u8]) -> Result<Vec<u8>, String> {
    Err("Pembukaan brankas kata sandi aman belum tersedia di OS ini.".to_string())
}

#[cfg(windows)]
fn seal_os_vault_key(raw: &[u8; 32]) -> Result<Vec<u8>, String> {
    dpapi_protect_with_entropy(raw, VAULT_KEY_ENTROPY)
}

#[cfg(windows)]
fn unseal_os_vault_key(sealed: &[u8]) -> Result<VaultKeyGuard, String> {
    let mut plain = dpapi_unprotect_with_entropy(sealed, VAULT_KEY_ENTROPY)?;
    if plain.len() != 32 {
        plain.zeroize();
        return Err("Panjang kunci vault tidak valid.".to_string());
    }
    let mut key = [0_u8; 32];
    key.copy_from_slice(&plain);
    plain.zeroize();
    Ok(VaultKeyGuard(key))
}

#[cfg(not(windows))]
fn seal_os_vault_key(_raw: &[u8; 32]) -> Result<Vec<u8>, String> {
    Err("Penyegelan kunci brankas kata sandi belum tersedia di OS ini.".to_string())
}

#[cfg(not(windows))]
fn unseal_os_vault_key(_sealed: &[u8]) -> Result<VaultKeyGuard, String> {
    Err("Pembukaan kunci brankas kata sandi belum tersedia di OS ini.".to_string())
}

fn encrypt_vault_v2(key: &VaultKeyGuard, plain: &[u8]) -> Result<Vec<u8>, String> {
    let mut nonce_bytes = [0_u8; VAULT_V2_NONCE_LEN];
    getrandom::getrandom(&mut nonce_bytes)
        .map_err(|e| format!("Gagal menyiapkan sesi enkripsi sandi: {e}"))?;
    let cipher = ChaCha20Poly1305::new((&key.0).into());
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ct = cipher
        .encrypt(nonce, plain)
        .map_err(|_| "Gagal mengenkripsi brankas kata sandi.".to_string())?;
    let mut out = Vec::with_capacity(VAULT_V2_MAGIC.len() + VAULT_V2_NONCE_LEN + ct.len());
    out.extend_from_slice(VAULT_V2_MAGIC);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    Ok(out)
}

fn decrypt_vault_v2(key: &VaultKeyGuard, blob: &[u8]) -> Result<Vec<u8>, String> {
    let min_len = VAULT_V2_MAGIC.len() + VAULT_V2_NONCE_LEN + 16;
    if !blob.starts_with(VAULT_V2_MAGIC) || blob.len() < min_len {
        return Err("Format atau ukuran berkas brankas sandi tidak valid.".to_string());
    }
    let nonce_start = VAULT_V2_MAGIC.len();
    let ct_start = nonce_start + VAULT_V2_NONCE_LEN;
    let cipher = ChaCha20Poly1305::new((&key.0).into());
    let nonce = Nonce::from_slice(&blob[nonce_start..ct_start]);
    cipher
        .decrypt(nonce, &blob[ct_start..])
        .map_err(|_| "Gagal membuka atau memverifikasi integritas brankas kata sandi.".to_string())
}


fn load_or_create_vault_key(dir: &Path) -> Result<VaultKeyGuard, String> {
    let key_path = dir.join("vault.key");
    match std::fs::read(&key_path) {
        Ok(sealed) => return unseal_os_vault_key(&sealed),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            // Fail closed: kunci yang ada tapi tidak terbaca tidak boleh
            // diam-diam diganti kunci baru (vault lama jadi tak terbuka).
            return Err(format!("Gagal membaca kunci master vault: {e}"));
        }
    }
    let mut raw = [0_u8; 32];
    getrandom::getrandom(&mut raw)
        .map_err(|e| format!("Gagal menghasilkan kunci master vault: {e}"))?;
    let sealed_res = seal_os_vault_key(&raw);
    let guard = VaultKeyGuard(raw);
    raw.zeroize();
    let sealed = sealed_res?;
    crate::persist::write_atomic(&key_path, &sealed).map_err(|e| e.to_string())?;
    Ok(guard)
}

fn load_vault(path: &Path, key: Option<&VaultKeyGuard>) -> Result<ProfilePasswordVault, String> {
    let cipher = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ProfilePasswordVault::default());
        }
        Err(e) => return Err(format!("Gagal membaca berkas brankas sandi: {e}")),
    };
    if cipher.starts_with(VAULT_V2_MAGIC) {
        let Some(k) = key else {
            return Err(
                "Kunci master vault tidak tersedia untuk membuka brankas sandi.".to_string(),
            );
        };
        let mut plain = decrypt_vault_v2(k, &cipher).map_err(|e| {
            let _ = crate::persist::quarantine_corrupt(path);
            format!("{e} Berkas vault dikarantina agar tidak tertimpa.")
        })?;
        let parsed = serde_json::from_slice(&plain);
        plain.zeroize();
        return parsed.map_err(|e| {
            let _ = crate::persist::quarantine_corrupt(path);
            format!("Isi brankas sandi korup ({e}); berkas dikarantina agar tidak tertimpa.")
        });
    }
    // Legacy v1 (DPAPI-wrapped JSON): decrypt and auto-upgrade in place to AEAD BRV2.
    let mut plain = dpapi_unprotect(&cipher).map_err(|e| {
        let _ = crate::persist::quarantine_corrupt(path);
        format!("{e} Berkas vault lama dikarantina agar tidak tertimpa.")
    })?;
    let parsed = serde_json::from_slice(&plain);
    plain.zeroize();
    let parsed = parsed.map_err(|e| {
        let _ = crate::persist::quarantine_corrupt(path);
        format!("Isi brankas sandi lama korup ({e}); berkas dikarantina agar tidak tertimpa.")
    })?;
    if let Some(k) = key {
        if let Err(e) = save_vault(path, k, &parsed) {
            eprintln!("ERROR memperbarui format vault lama: {e}");
        }
    }
    Ok(parsed)
}
fn save_vault(path: &Path, key: &VaultKeyGuard, vault: &ProfilePasswordVault) -> Result<(), String> {
    let mut json = serde_json::to_vec(vault).map_err(|e| e.to_string())?;
    let cipher_res = encrypt_vault_v2(key, &json);
    json.zeroize();
    let cipher = cipher_res?;
    crate::persist::write_atomic_with_backup(path, &cipher).map_err(|e| e.to_string())
}

/// Manages AEAD-encrypted (`ChaCha20-Poly1305`) per-profile credential vaults (`<dir>/<profile_id>.vault`).
pub struct PasswordVaultManager {
    dir: PathBuf,
    vault_key: Mutex<Option<VaultKeyGuard>>,
    vaults: Mutex<HashMap<String, ProfilePasswordVault>>,
    load_errors: Mutex<HashMap<String, String>>,
}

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

    fn get_or_load_key(&self) -> Result<VaultKeyGuard, String> {
        let mut kg = self.vault_key.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref k) = *kg {
            return Ok(k.clone());
        }
        let loaded = load_or_create_vault_key(&self.dir)?;
        *kg = Some(loaded.clone());
        Ok(loaded)
    }

    fn file_for(&self, profile_id: &str) -> PathBuf {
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

    fn record_load_error(&self, profile_id: &str, error: String) {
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

    fn with_vault<T>(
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

    fn with_vault_mut<T>(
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

    pub fn upsert_credential(
        &self,
        profile_id: &str,
        url_or_origin: &str,
        username: &str,
        password: &str,
        now_secs: u64,
    ) -> Result<SavedPasswordEntry, String> {
        let origin = normalize_manual_password_origin(url_or_origin)?;
        let user = username.trim();
        if user.is_empty() {
            return Err("Username / email wajib diisi".to_string());
        }
        if password.is_empty() {
            return Err("Kata sandi wajib diisi".to_string());
        }
        self.with_vault_mut(profile_id, |v, path, key| {
            let k = key.ok_or_else(|| "Kunci vault tidak tersedia.".to_string())?;
            v.never_origins.retain(|o| o != &origin);
            let entry = if let Some(existing) = v
                .entries
                .iter_mut()
                .find(|e| e.origin == origin && e.username == user)
            {
                existing.password = password.to_string();
                existing.updated_at = now_secs;
                existing.clone()
            } else {
                let item = SavedPasswordEntry {
                    id: Uuid::new_v4().simple().to_string(),
                    origin,
                    username: user.to_string(),
                    password: password.to_string(),
                    created_at: now_secs,
                    updated_at: now_secs,
                };
                v.entries.push(item.clone());
                item
            };
            save_vault(path, k, v)?;
            Ok(entry)
        })
    }

    pub fn delete_entry(&self, profile_id: &str, entry_id: &str) -> Result<(), String> {
        self.with_vault_mut(profile_id, |v, path, key| {
            let k = key.ok_or_else(|| "Kunci vault tidak tersedia.".to_string())?;
            let before = v.entries.len();
            v.entries.retain(|e| e.id != entry_id);
            if v.entries.len() != before {
                save_vault(path, k, v)?;
            }
            Ok(())
        })
    }

    pub fn clear_profile(&self, profile_id: &str) -> Result<(), String> {
        self.with_vault_mut(profile_id, |v, path, key| {
            let k = key.ok_or_else(|| "Kunci vault tidak tersedia.".to_string())?;
            v.entries.clear();
            v.never_origins.clear();
            save_vault(path, k, v)
        })
    }

    pub fn remove_profile(&self, profile_id: &str) {
        self.vaults.lock().unwrap_or_else(|e| e.into_inner()).remove(profile_id);
        self.load_errors.lock().unwrap_or_else(|e| e.into_inner()).remove(profile_id);
        let p = self.file_for(profile_id);
        if p.exists() {
            let _ = std::fs::remove_file(&p);
        }
        let bak = crate::persist::backup_path(&p);
        if bak.exists() {
            let _ = std::fs::remove_file(bak);
        }
    }
}

/// Decides whether a captured login submission should trigger a user confirmation prompt,
/// returning the normalized origin (`Some(origin)`) when prompting is allowed.
pub fn should_prompt_password_save(
    vault: &PasswordVaultManager,
    save_passwords_enabled: bool,
    is_ephemeral: bool,
    profile_id: &str,
    origin: &str,
    username: &str,
    password: &str,
) -> Option<String> {
    if !save_passwords_enabled || is_ephemeral || profile_id.trim().is_empty() {
        return None;
    }
    if username.trim().is_empty() || password.is_empty() {
        return None;
    }
    let norm = normalize_password_origin(origin)?;
    if vault.is_origin_never_saved(profile_id, &norm)
        || vault.has_exact_credential(profile_id, &norm, username, password)
    {
        return None;
    }
    Some(norm)
}

/// Builds a standard Web API script that captures form/SPA password submissions and delivers JSON
/// via `post_message_js` (e.g. `window.chrome.webview.postMessage` on Windows WebView2 or
/// `window.webkit.messageHandlers.roletab.postMessage` on macOS WKWebView).
pub fn build_login_capture_script(post_message_js: &str) -> String {
    format!(
        r#"(function(){{
if (window.__rtPwHooked) return;
window.__rtPwHooked = true;
if (location.protocol !== 'http:' && location.protocol !== 'https:') return;
var lastSig = '';
var lastTs = 0;
function findUserInput(pw, scope) {{
  var all = Array.prototype.slice.call((scope || document).querySelectorAll('input'));
  var idx = all.indexOf(pw);
  var limit = idx >= 0 ? idx : all.length;
  var fallback = null;
  for (var i = limit - 1; i >= 0; i--) {{
    var el = all[i];
    var t = (el.type || 'text').toLowerCase();
    if (t !== 'text' && t !== 'email' && t !== 'tel' && t !== '') continue;
    if (el.offsetParent === null || !el.value || !el.value.trim()) continue;
    var ac = (el.autocomplete || '').toLowerCase();
    var hint = ((el.name || '') + ' ' + (el.id || '')).toLowerCase();
    if (ac.indexOf('user') >= 0 || ac.indexOf('email') >= 0 || /user|email|login|account|akun|nik|nim/.test(hint)) {{
      return el.value.trim();
    }}
    if (!fallback) fallback = el.value.trim();
  }}
  return fallback || '';
}}
function tryEmit(scope) {{
  try {{
    var root = scope || document;
    var pws = root.querySelectorAll('input[type="password"]');
    var pw = null;
    for (var i = 0; i < pws.length; i++) {{
      if (pws[i].value && pws[i].value.length > 0 && pws[i].offsetParent !== null) {{ pw = pws[i]; break; }}
    }}
    if (!pw) {{
      var docPws = document.querySelectorAll('input[type="password"]');
      for (var j = 0; j < docPws.length; j++) {{
        if (docPws[j].value && docPws[j].value.length > 0) {{ pw = docPws[j]; break; }}
      }}
    }}
    if (!pw || !pw.value) return;
    var user = findUserInput(pw, pw.form || root);
    if (!user) return;
    var sig = location.origin + '|' + user + '|' + pw.value;
    var now = Date.now();
    if (sig === lastSig && now - lastTs < 1500) return;
    lastSig = sig;
    lastTs = now;
    var payload = JSON.stringify({{
      kind: 'roletab_login_capture',
      origin: location.origin,
      username: user,
      password: pw.value
    }});
    ({post_message_js})(payload);
  }} catch (e) {{}}
}}
document.addEventListener('submit', function(ev) {{ tryEmit(ev.target); }}, true);
document.addEventListener('click', function(ev) {{
  var btn = ev.target && ev.target.closest ? ev.target.closest('button, input[type="submit"], [role="button"]') : null;
  if (btn) tryEmit(btn.form || document);
}}, true);
document.addEventListener('keydown', function(ev) {{
  if (ev.key === 'Enter' && ev.target && ev.target.tagName === 'INPUT') {{
    tryEmit(ev.target.form || document);
  }}
}}, true);
}})();"#
    )
}

/// Builds a standard Web API autofill script strictly matching `expected_origin`.
pub fn build_autofill_script(expected_origin: &str, username: &str, password: &str) -> String {
    let origin_js = serde_json::to_string(expected_origin).unwrap_or_else(|_| "\"\"".into());
    let user_js = serde_json::to_string(username).unwrap_or_else(|_| "\"\"".into());
    let pass_js = serde_json::to_string(password).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"(function(){{
if (location.origin !== {origin_js}) return;
var pw = null;
var pws = document.querySelectorAll('input[type="password"]');
for (var i = 0; i < pws.length; i++) {{
  if (pws[i].offsetParent !== null && !pws[i].disabled && !pws[i].readOnly) {{ pw = pws[i]; break; }}
}}
if (!pw && pws.length > 0) pw = pws[0];
if (!pw) return;
var scope = pw.form || pw.closest('form, main, section, div') || document;
var cand = Array.prototype.slice.call(scope.querySelectorAll('input'));
var userEl = null;
var pwIdx = cand.indexOf(pw);
var limit = pwIdx >= 0 ? pwIdx : cand.length;
for (var j = limit - 1; j >= 0; j--) {{
  var el = cand[j];
  var t = (el.type || 'text').toLowerCase();
  if (t === 'text' || t === 'email' || t === 'tel' || t === '') {{
    if (el.offsetParent !== null && !el.disabled && !el.readOnly) {{ userEl = el; break; }}
  }}
}}
var setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
if (userEl) {{
  setter.call(userEl, {user_js});
  userEl.dispatchEvent(new Event('input', {{ bubbles: true }}));
  userEl.dispatchEvent(new Event('change', {{ bubbles: true }}));
}}
setter.call(pw, {pass_js});
pw.dispatchEvent(new Event('input', {{ bubbles: true }}));
pw.dispatchEvent(new Event('change', {{ bubbles: true }}));
}})();"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_origins_and_rejects_non_web_schemes() {
        assert_eq!(
            normalize_password_origin("https://App.Example.com:8443/login?next=/dash#top"),
            Some("https://app.example.com:8443".into())
        );
        assert_eq!(
            normalize_password_origin("https://example.com:443/auth"),
            Some("https://example.com".into())
        );
        assert_eq!(normalize_password_origin("about:blank"), None);
        assert_eq!(normalize_password_origin("file:///C:/test.html"), None);

        assert_eq!(
            normalize_manual_password_origin("localhost:3000/login").unwrap(),
            "http://localhost:3000"
        );
        assert_eq!(
            normalize_manual_password_origin("portal.test.local").unwrap(),
            "https://portal.test.local"
        );
        assert!(normalize_manual_password_origin("   ").is_err());
        assert!(normalize_manual_password_origin("bad host").is_err());
    }

    #[test]
    fn login_capture_origin_must_match_top_frame() {
        // Same origin, even with path/query and default port noise: match.
        assert!(login_capture_matches_top_frame(
            "https://example.com",
            "https://example.com/login?next=/dash"
        ));
        assert!(login_capture_matches_top_frame(
            "https://example.com/login",
            "https://example.com:443/auth"
        ));
        // Different host / scheme: no match (page A must not pose as B).
        assert!(!login_capture_matches_top_frame(
            "https://evil.example",
            "https://bank.example/login"
        ));
        assert!(!login_capture_matches_top_frame(
            "http://example.com",
            "https://example.com/login"
        ));
        // Non-web top frame or malformed payload: no match.
        assert!(!login_capture_matches_top_frame(
            "https://example.com",
            "about:blank"
        ));
        assert!(!login_capture_matches_top_frame("", "https://example.com/login"));
        assert!(!login_capture_matches_top_frame(
            "file:///C:/evil.html",
            "https://example.com/login"
        ));
    }

    #[test]
    fn dpapi_roundtrip_and_tamper_rejection() {
        let plain = b"{\"secret\":\"s3cr3t-pass!\"}";
        let cipher = dpapi_protect(plain).unwrap();
        assert_ne!(cipher, plain);
        let restored = dpapi_unprotect(&cipher).unwrap();
        assert_eq!(restored, plain);
        assert!(dpapi_unprotect(b"not-valid-dpapi").is_err());
    }

    #[test]
    fn vault_isolates_profiles_encrypts_disk_and_manages_never_origins() {
        let base = std::env::temp_dir().join(format!("roletab_vault_{}", Uuid::new_v4().simple()));
        let mgr = PasswordVaultManager::new(base.clone());

        let saved = mgr
            .upsert_credential(
                "admin-id",
                "https://panel.internal/login",
                "admin@internal",
                "Passw0rd!1",
                100,
            )
            .unwrap();
        assert_eq!(saved.origin, "https://panel.internal");

        // Verify disk file uses BRV2 AEAD header and does NOT store plaintext password or username.
        let disk_bytes = std::fs::read(base.join("admin-id.vault")).unwrap();
        assert!(disk_bytes.starts_with(VAULT_V2_MAGIC));
        assert!(base.join("vault.key").exists());
        assert!(
            !disk_bytes.windows("Passw0rd!1".len()).any(|w| w == b"Passw0rd!1"),
            "password must never appear in plaintext on disk"
        );
        assert!(
            !disk_bytes.windows("admin@internal".len()).any(|w| w == b"admin@internal"),
            "username must never appear in plaintext on disk"
        );

        // Update existing credential keeps same ID/count and updates password.
        mgr.upsert_credential(
            "admin-id",
            "https://panel.internal/settings",
            "admin@internal",
            "Passw0rd!2",
            200,
        )
        .unwrap();
        assert_eq!(mgr.list_for_profile("admin-id").len(), 1);
        assert_eq!(mgr.list_for_origin("admin-id", "https://panel.internal")[0].password, "Passw0rd!2");

        // Isolation across profiles.
        assert!(mgr.list_for_profile("user-id").is_empty());

        // Never-save origin block & reset.
        mgr.mark_origin_never_save("admin-id", "https://bank.local/signin")
            .unwrap();
        assert!(mgr.is_origin_never_saved("admin-id", "https://bank.local/other"));
        assert_eq!(mgr.never_count("admin-id"), 1);
        mgr.clear_never_origins("admin-id").unwrap();
        assert!(!mgr.is_origin_never_saved("admin-id", "https://bank.local/other"));

        // Reload fresh manager from disk -> decrypts via DPAPI cleanly.
        let reloaded = PasswordVaultManager::new(base.clone());
        let rows = reloaded.list_for_profile("admin-id");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].password, "Passw0rd!2");

        // Delete entry & remove profile.
        reloaded.delete_entry("admin-id", &rows[0].id).unwrap();
        assert!(reloaded.list_for_profile("admin-id").is_empty());
        reloaded.remove_profile("admin-id");
        assert!(!base.join("admin-id.vault").exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn generates_portable_scripts_and_gates_save_prompts() {
        let js_win = build_login_capture_script("function(m){window.chrome.webview.postMessage(m);}");
        assert!(js_win.contains("roletab_login_capture"));
        assert!(js_win.contains("window.chrome.webview.postMessage"));

        let js_mac = build_login_capture_script("function(m){window.webkit.messageHandlers.roletab.postMessage(m);}");
        assert!(js_mac.contains("window.webkit.messageHandlers.roletab"));

        let fill = build_autofill_script("https://app.example.com", "user\"1", "p@ss");
        assert!(fill.contains("https://app.example.com"));
        assert!(fill.contains("\"user\\\"1\""));

        let base = std::env::temp_dir().join(format!("roletab_gate_{}", Uuid::new_v4().simple()));
        let mgr = PasswordVaultManager::new(base.clone());
        assert_eq!(
            should_prompt_password_save(&mgr, false, false, "p1", "https://a.test", "u", "p"),
            None
        );
        assert_eq!(
            should_prompt_password_save(&mgr, true, true, "p1", "https://a.test", "u", "p"),
            None
        );
        assert_eq!(
            should_prompt_password_save(&mgr, true, false, "p1", "https://a.test/login", "u", "p"),
            Some("https://a.test".into())
        );
        mgr.upsert_credential("p1", "https://a.test", "u", "p", 1).unwrap();
        assert_eq!(
            should_prompt_password_save(&mgr, true, false, "p1", "https://a.test/login", "u", "p"),
            None
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn aead_v2_rejects_tamper_and_upgrades_legacy_v1_dpapi_vault() {
        let key = VaultKeyGuard([7_u8; 32]);
        let plain = b"{\"entries\":[],\"neverOrigins\":[]}";
        let mut blob = encrypt_vault_v2(&key, plain).unwrap();
        assert!(blob.starts_with(VAULT_V2_MAGIC));
        assert_eq!(decrypt_vault_v2(&key, &blob).unwrap(), plain);

        // Flip 1 byte in ciphertext -> AEAD authentication must reject.
        let last = blob.len() - 1;
        blob[last] ^= 0x01;
        assert!(decrypt_vault_v2(&key, &blob).is_err());

        // Legacy v1 DPAPI vault file auto-upgrades to BRV2 on first load.
        let base = std::env::temp_dir().join(format!("roletab_v1_upg_{}", Uuid::new_v4().simple()));
        std::fs::create_dir_all(&base).unwrap();
        let legacy_vault = ProfilePasswordVault {
            entries: vec![SavedPasswordEntry {
                id: "e1".into(),
                origin: "https://legacy.test".into(),
                username: "qa".into(),
                password: "OldPassword!9".into(),
                created_at: 10,
                updated_at: 10,
            }],
            never_origins: vec!["https://skip.test".into()],
        };
        let legacy_cipher = dpapi_protect(&serde_json::to_vec(&legacy_vault).unwrap()).unwrap();
        let legacy_path = base.join("legacy-p.vault");
        std::fs::write(&legacy_path, &legacy_cipher).unwrap();

        let mgr = PasswordVaultManager::new(base.clone());
        let rows = mgr.list_for_profile("legacy-p");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].password, "OldPassword!9");
        assert!(mgr.is_origin_never_saved("legacy-p", "https://skip.test"));
        assert!(std::fs::read(&legacy_path).unwrap().starts_with(VAULT_V2_MAGIC));

        // Cache eviction clears memory and still reloads cleanly from disk.
        mgr.clear_memory_cache();
        assert_eq!(mgr.list_for_profile("legacy-p")[0].password, "OldPassword!9");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn public_vault_label_never_exposes_crypto_algorithms() {
        let mgr = PasswordVaultManager::new(std::env::temp_dir().join("noop_label_check"));
        let label = mgr.vault_format_label().to_ascii_lowercase();
        for forbidden in ["chacha", "poly1305", "aead", "dpapi", "argon2", "brv", "v2"] {
            assert!(
                !label.contains(forbidden),
                "public label `{label}` must not disclose `{forbidden}`"
            );
        }
    }
    #[test]
    fn corrupt_vault_is_quarantined_and_blocks_writes_until_reset() {
        let base = std::env::temp_dir().join(format!(
            "roletab_vault_corrupt_{}",
            Uuid::new_v4().simple()
        ));
        let mgr = PasswordVaultManager::new(base.clone());
        mgr.upsert_credential(
            "pid1",
            "https://example.com/login",
            "user@x",
            "secret123",
            100,
        )
        .unwrap();
        let vault_path = base.join("pid1.vault");
        assert!(vault_path.exists());
        std::fs::write(&vault_path, b"garbage-not-a-vault").unwrap();

        // Fresh manager: corrupt file must quarantine + sticky error.
        let mgr2 = PasswordVaultManager::new(base.clone());
        assert!(mgr2.list_for_profile("pid1").is_empty());
        assert!(mgr2.vault_load_error("pid1").is_some());
        assert!(!vault_path.exists(), "corrupt vault must be moved aside");
        let quarantined = std::fs::read_dir(&base)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt-"));
        assert!(quarantined);

        // Mutations blocked (no empty-vault overwrite) until reset.
        assert!(mgr2
            .upsert_credential(
                "pid1",
                "https://example.com/login",
                "user@x",
                "secret123",
                200,
            )
            .is_err());
        mgr2.reset_vault("pid1").unwrap();
        assert!(mgr2.vault_load_error("pid1").is_none());
        mgr2.upsert_credential(
            "pid1",
            "https://example.com/login",
            "user@x",
            "secret123",
            300,
        )
        .unwrap();
        assert_eq!(mgr2.list_for_profile("pid1").len(), 1);

        let _ = std::fs::remove_dir_all(base);
    }

}
