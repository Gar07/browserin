//! Per-profile encrypted Password Vault using AEAD ChaCha20-Poly1305 (`BRV2`) by default
//! The master key uses Windows DPAPI or the native desktop's OS credential store.

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use serde::{Deserialize, Serialize};
use std::collections::{hash_map::Entry, HashMap};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use uuid::Uuid;
use zeroize::{Zeroize, ZeroizeOnDrop};
#[cfg(not(windows))]
use zeroize::Zeroizing;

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

impl Drop for ProfilePasswordVault {
    fn drop(&mut self) {
        for entry in &mut self.entries {
            entry.password.zeroize();
        }
    }
}

#[cfg(windows)]
const VAULT_ENTROPY: &[u8] = b"RoleTab.PasswordVault.v1";
#[cfg(windows)]
const VAULT_KEY_ENTROPY: &[u8] = b"Browserin.VaultKey.v2";
const VAULT_V2_MAGIC: &[u8; 4] = b"BRV2";
const VAULT_V2_NONCE_LEN: usize = 12;

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
struct VaultKeyGuard([u8; 32]);

/// Native secure storage for the shared vault's master key.
#[cfg(not(windows))]
pub trait VaultKeyStore: Send + Sync {
    /// Return `None` only when the credential store is available and the key is absent.
    fn load(&self) -> Result<Option<Zeroizing<[u8; 32]>>, String>;
    fn store(&self, key: &[u8; 32]) -> Result<(), String>;
}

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

    let mut input = CRYPT_INTEGER_BLOB {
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
            &mut input,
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
    let mut input = CRYPT_INTEGER_BLOB {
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
            &mut input,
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

fn encrypt_vault_v2(key: &VaultKeyGuard, plain: &[u8]) -> Result<Vec<u8>, String> {
    let mut nonce_bytes = [0_u8; VAULT_V2_NONCE_LEN];
    getrandom::fill(&mut nonce_bytes)
        .map_err(|e| format!("Gagal menyiapkan sesi enkripsi sandi: {e}"))?;
    let cipher = ChaCha20Poly1305::new((&key.0).into());
    let nonce = Nonce::from(nonce_bytes);
    let ct = cipher
        .encrypt(&nonce, plain)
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
    let nonce = Nonce::try_from(&blob[nonce_start..ct_start])
        .map_err(|_| "Ukuran nonce brankas sandi tidak valid.".to_string())?;
    cipher
        .decrypt(&nonce, &blob[ct_start..])
        .map_err(|_| "Gagal membuka atau memverifikasi integritas brankas kata sandi.".to_string())
}

fn decode_vault_json(mut plain: Vec<u8>) -> Result<ProfilePasswordVault, String> {
    let vault = serde_json::from_slice(&plain);
    plain.zeroize();
    vault.map_err(|_| "Format isi brankas kata sandi tidak valid.".to_string())
}

fn verify_safe_key_creation(dir: &Path) -> Result<(), String> {
    // Only verified legacy DPAPI vaults can be migrated without the original master key.
    match fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                let path = entry.map_err(|error| error.to_string())?.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("vault") {
                    continue;
                }
                let cipher = fs::read(path).map_err(|error| error.to_string())?;
                if cipher.starts_with(VAULT_V2_MAGIC)
                    || dpapi_unprotect(&cipher).and_then(decode_vault_json).is_err()
                {
                    return Err(
                        "Kunci brankas tidak ditemukan. Pulihkan kunci asli untuk membuka data.".into(),
                    );
                }
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => (),
        Err(error) => return Err(error.to_string()),
    }
    Ok(())
}

fn load_vault(path: &Path, key: &VaultKeyGuard) -> Result<ProfilePasswordVault, String> {
    let cipher = match fs::read(path) {
        Ok(cipher) => cipher,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Ok(ProfilePasswordVault::default());
        }
        Err(error) => return Err(error.to_string()),
    };
    let legacy = !cipher.starts_with(VAULT_V2_MAGIC);
    let plain = if legacy {
        dpapi_unprotect(&cipher)?
    } else {
        decrypt_vault_v2(key, &cipher)?
    };
    let vault = decode_vault_json(plain)?;
    if legacy {
        let _ = save_vault(path, key, &vault);
    }
    Ok(vault)
}

fn save_vault(path: &Path, key: &VaultKeyGuard, vault: &ProfilePasswordVault) -> Result<(), String> {
    let mut json = serde_json::to_vec(vault).map_err(|e| e.to_string())?;
    let cipher_res = encrypt_vault_v2(key, &json);
    json.zeroize();
    let cipher = cipher_res?;
    crate::storage::write_atomic(path, &cipher).map_err(|error| error.to_string())
}

/// Manages AEAD-encrypted (`ChaCha20-Poly1305`) per-profile credential vaults (`<dir>/<profile_id>.vault`).
pub struct PasswordVaultManager {
    dir: PathBuf,
    #[cfg(not(windows))]
    key_store: Option<Box<dyn VaultKeyStore>>,
    vault_key: Mutex<Option<VaultKeyGuard>>,
    vaults: Mutex<HashMap<String, ProfilePasswordVault>>,
}

impl PasswordVaultManager {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            #[cfg(not(windows))]
            key_store: None,
            vault_key: Mutex::new(None),
            vaults: Mutex::new(HashMap::new()),
        }
    }

    #[cfg(not(windows))]
    pub fn with_key_store(dir: PathBuf, store: impl VaultKeyStore + 'static) -> Self {
        Self {
            key_store: Some(Box::new(store)),
            ..Self::new(dir)
        }
    }

    pub fn vault_format_label(&self) -> &'static str {
        "Terenkripsi Lokal"
    }

    /// Evicts in-memory plaintext credentials and zeroizes the cached vault key (e.g. when locking browser).
    pub fn clear_memory_cache(&self) {
        let mut vaults = self.vaults.lock().unwrap();
        vaults.clear();
        *self.vault_key.lock().unwrap() = None;
    }

    fn get_or_load_key(&self) -> Result<VaultKeyGuard, String> {
        let mut kg = self.vault_key.lock().unwrap();
        if let Some(ref k) = *kg {
            return Ok(k.clone());
        }
        let loaded = match self.load_key()? {
            Some(key) => key,
            None => {
                verify_safe_key_creation(&self.dir)?;
                let mut key = VaultKeyGuard([0; 32]);
                getrandom::fill(&mut key.0)
                    .map_err(|e| format!("Gagal menghasilkan kunci master vault: {e}"))?;
                self.store_key(&key)?;
                key
            }
        };
        *kg = Some(loaded.clone());
        Ok(loaded)
    }

    #[cfg(windows)]
    fn load_key(&self) -> Result<Option<VaultKeyGuard>, String> {
        match fs::read(self.dir.join("vault.key")) {
            Ok(sealed) => unseal_os_vault_key(&sealed).map(Some),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    #[cfg(windows)]
    fn store_key(&self, key: &VaultKeyGuard) -> Result<(), String> {
        let sealed = seal_os_vault_key(&key.0)?;
        crate::storage::write_atomic(&self.dir.join("vault.key"), &sealed)
            .map_err(|error| error.to_string())
    }

    #[cfg(not(windows))]
    fn load_key(&self) -> Result<Option<VaultKeyGuard>, String> {
        let store = self.key_store.as_ref().ok_or("Penyimpanan kunci aman tidak tersedia.")?;
        Ok(store.load()?.map(|key| VaultKeyGuard(*key)))
    }

    #[cfg(not(windows))]
    fn store_key(&self, key: &VaultKeyGuard) -> Result<(), String> {
        let store = self.key_store.as_ref().ok_or("Penyimpanan kunci aman tidak tersedia.")?;
        store.store(&key.0)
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

    fn with_vault<T>(
        &self,
        profile_id: &str,
        f: impl FnOnce(&mut ProfilePasswordVault, &Path, &VaultKeyGuard) -> Result<T, String>,
    ) -> Result<T, String> {
        let path = self.file_for(profile_id);
        let mut vaults = self.vaults.lock().unwrap();
        let key = self.get_or_load_key()?;
        let vault = match vaults.entry(profile_id.to_string()) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(load_vault(&path, &key)?),
        };
        let result = f(vault, &path, &key);
        if result.is_err() {
            vaults.remove(profile_id);
        }
        result
    }

    pub fn list_for_profile(&self, profile_id: &str) -> Vec<SavedPasswordEntry> {
        self.inspect_profile(profile_id, None).unwrap_or_default().0
    }

    pub fn list_for_origin(&self, profile_id: &str, url_or_origin: &str) -> Vec<SavedPasswordEntry> {
        self.inspect_profile(profile_id, Some(url_or_origin))
            .unwrap_or_default()
            .0
    }

    pub fn inspect_profile(
        &self,
        profile_id: &str,
        url_or_origin: Option<&str>,
    ) -> Result<(Vec<SavedPasswordEntry>, usize), String> {
        let origin = url_or_origin.and_then(normalize_password_origin);
        self.with_vault(profile_id, |v, _, _| {
            let mut out: Vec<SavedPasswordEntry> = v
                .entries
                .iter()
                .filter(|e| url_or_origin.is_none() || origin.as_ref() == Some(&e.origin))
                .cloned()
                .collect();
            out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
            Ok((out, v.never_origins.len()))
        })
    }

    pub fn never_count(&self, profile_id: &str) -> usize {
        self.with_vault(profile_id, |v, _, _| Ok(v.never_origins.len()))
            .unwrap_or_default()
    }

    pub fn is_origin_never_saved(&self, profile_id: &str, url_or_origin: &str) -> bool {
        let Some(origin) = normalize_password_origin(url_or_origin) else {
            return true;
        };
        self.with_vault(profile_id, |v, _, _| Ok(v.never_origins.contains(&origin)))
            .unwrap_or(false)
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
            Ok(v.entries.iter().any(|e| {
                e.origin == origin && e.username == user && e.password == password
            }))
        })
        .unwrap_or_default()
    }

    pub fn mark_origin_never_save(
        &self,
        profile_id: &str,
        url_or_origin: &str,
    ) -> Result<(), String> {
        let Some(origin) = normalize_password_origin(url_or_origin) else {
            return Ok(());
        };
        self.with_vault(profile_id, |v, path, key| {
            if !v.never_origins.contains(&origin) {
                v.never_origins.push(origin);
                save_vault(path, key, v)?;
            }
            Ok(())
        })
    }

    pub fn clear_never_origins(&self, profile_id: &str) -> Result<(), String> {
        self.with_vault(profile_id, |v, path, key| {
            if !v.never_origins.is_empty() {
                v.never_origins.clear();
                save_vault(path, key, v)?;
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
        self.with_vault(profile_id, |v, path, key| {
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
            save_vault(path, key, v)?;
            Ok(entry)
        })
    }

    pub fn delete_entry(&self, profile_id: &str, entry_id: &str) -> Result<(), String> {
        self.with_vault(profile_id, |v, path, key| {
            let before = v.entries.len();
            v.entries.retain(|e| e.id != entry_id);
            if v.entries.len() != before {
                save_vault(path, key, v)?;
            }
            Ok(())
        })
    }

    pub fn clear_profile(&self, profile_id: &str) -> Result<(), String> {
        self.with_vault(profile_id, |v, path, key| {
            v.entries.clear();
            v.never_origins.clear();
            save_vault(path, key, v)
        })
    }

    pub fn remove_profile(&self, profile_id: &str) {
        let mut vaults = self.vaults.lock().unwrap();
        vaults.remove(profile_id);
        let p = self.file_for(profile_id);
        if p.exists() {
            let _ = std::fs::remove_file(p);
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
    fn existing_brv2_vault_decrypts_and_rejects_a_modified_tag() {
        let key = VaultKeyGuard([7; 32]);
        let mut blob = b"BRV2".to_vec();
        blob.extend_from_slice(&[3; 12]);
        blob.extend_from_slice(&[
            157, 199, 56, 11, 226, 185, 41, 152, 168, 97, 152, 17,
            225, 214, 143, 120, 252, 168, 179, 219, 7, 108, 224, 199,
        ]);
        assert_eq!(decrypt_vault_v2(&key, &blob).unwrap(), b"vault-qa");
        *blob.last_mut().unwrap() ^= 1;
        assert!(decrypt_vault_v2(&key, &blob).is_err());
    }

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

    #[cfg(windows)]
    #[test]
    fn dpapi_roundtrip_and_tamper_rejection() {
        let plain = b"{\"secret\":\"s3cr3t-pass!\"}";
        let cipher = dpapi_protect(plain).unwrap();
        assert_ne!(cipher, plain);
        let restored = dpapi_unprotect(&cipher).unwrap();
        assert_eq!(restored, plain);
        assert!(dpapi_unprotect(b"not-valid-dpapi").is_err());
    }

    #[cfg(windows)]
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
        let saved = mgr.upsert_credential("p1", "https://a.test", "u", "p", 1);
        #[cfg(not(windows))]
        assert!(saved.is_err());
        #[cfg(windows)]
        {
            saved.unwrap();
            assert_eq!(
                should_prompt_password_save(&mgr, true, false, "p1", "https://a.test/login", "u", "p"),
                None
            );
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn aead_v2_rejects_tamper() {
        let key = VaultKeyGuard([7_u8; 32]);
        let plain = b"{\"entries\":[],\"neverOrigins\":[]}";
        let mut blob = encrypt_vault_v2(&key, plain).unwrap();
        assert!(blob.starts_with(VAULT_V2_MAGIC));
        assert_eq!(decrypt_vault_v2(&key, &blob).unwrap(), plain);

        // Flip 1 byte in ciphertext -> AEAD authentication must reject.
        let last = blob.len() - 1;
        blob[last] ^= 0x01;
        assert!(decrypt_vault_v2(&key, &blob).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn unreadable_vaults_are_preserved_and_can_be_retried() {
        let base = std::env::temp_dir().join(format!("browserin-vault-{}", Uuid::new_v4()));
        let manager = PasswordVaultManager::new(base.clone());
        manager
            .upsert_credential("first", "https://site.test", "qa", "original", 1)
            .unwrap();
        let path = base.join("first.vault");
        let original = fs::read(&path).unwrap();
        let mut corrupt = original.clone();
        *corrupt.last_mut().unwrap() ^= 1;
        manager.clear_memory_cache();
        fs::write(&path, &corrupt).unwrap();
        assert!(manager.inspect_profile("first", None).is_err());
        assert!(manager
            .upsert_credential("first", "https://site.test", "qa", "replacement", 2)
            .is_err());
        assert_eq!(fs::read(&path).unwrap(), corrupt);
        fs::write(&path, &original).unwrap();
        assert_eq!(manager.list_for_profile("first")[0].password, "original");

        let key_path = base.join("vault.key");
        let key_backup = fs::read(&key_path).unwrap();
        manager.clear_memory_cache();
        fs::remove_file(&key_path).unwrap();
        assert!(manager
            .upsert_credential("another", "https://site.test", "qa", "new", 3)
            .is_err());
        assert!(!key_path.exists());
        assert_eq!(fs::read(&path).unwrap(), original);

        corrupt[0] ^= 1;
        fs::write(&path, &corrupt).unwrap();
        assert!(manager.inspect_profile("another", None).is_err());
        assert!(!key_path.exists());
        assert_eq!(fs::read(&path).unwrap(), corrupt);

        fs::write(&path, &original).unwrap();
        fs::write(&key_path, key_backup).unwrap();
        assert_eq!(manager.list_for_profile("first")[0].password, "original");
        fs::remove_dir_all(base).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn failed_replacement_does_not_leave_credential_in_cache() {
        use std::os::windows::fs::OpenOptionsExt;

        let base = std::env::temp_dir().join(format!("browserin-vault-{}", Uuid::new_v4()));
        let manager = PasswordVaultManager::new(base.clone());
        manager
            .upsert_credential("first", "https://site.test", "qa", "original", 1)
            .unwrap();
        // A reader that does not share delete blocks the atomic replacement on Windows.
        let handle = fs::OpenOptions::new()
            .read(true)
            .share_mode(0x1 | 0x2)
            .open(base.join("first.vault"))
            .unwrap();
        assert!(manager
            .upsert_credential("first", "https://site.test", "qa", "replacement", 2)
            .is_err());
        assert_eq!(manager.list_for_profile("first")[0].password, "original");
        drop(handle);
        fs::remove_dir_all(base).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn upgrades_legacy_v1_dpapi_vault() {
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
}
