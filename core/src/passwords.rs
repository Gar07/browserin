//! Per-profile encrypted Password Vault backed by Windows DPAPI (`CryptProtectData`),
//! stored outside the WebView2 user data directory (`%APPDATA%\com.roletab.browser\passwords`).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use uuid::Uuid;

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
pub fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, String> {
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
        cbData: VAULT_ENTROPY.len() as u32,
        pbData: VAULT_ENTROPY.as_ptr() as *mut u8,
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
        .map_err(|e| format!("Gagal mengenkripsi vault DPAPI: {e}"))?;
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let encrypted = slice.to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut _)));
        Ok(encrypted)
    }
}

#[cfg(windows)]
pub fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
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
        cbData: VAULT_ENTROPY.len() as u32,
        pbData: VAULT_ENTROPY.as_ptr() as *mut u8,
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
        .map_err(|e| format!("Gagal mendekripsi vault DPAPI: {e}"))?;
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let plain = slice.to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut _)));
        Ok(plain)
    }
}

#[cfg(not(windows))]
pub fn dpapi_protect(_plain: &[u8]) -> Result<Vec<u8>, String> {
    Err("Enkripsi Password Vault untuk OS ini belum diimplementasikan (memerlukan Keychain / Secret Service)".to_string())
}

#[cfg(not(windows))]
pub fn dpapi_unprotect(_cipher: &[u8]) -> Result<Vec<u8>, String> {
    Err("Dekripsi Password Vault untuk OS ini belum diimplementasikan (memerlukan Keychain / Secret Service)".to_string())
}

fn load_vault(path: &Path) -> ProfilePasswordVault {
    let Ok(cipher) = std::fs::read(path) else {
        return ProfilePasswordVault::default();
    };
    let Ok(plain) = dpapi_unprotect(&cipher) else {
        return ProfilePasswordVault::default();
    };
    serde_json::from_slice(&plain).unwrap_or_default()
}

fn save_vault(path: &Path, vault: &ProfilePasswordVault) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec(vault).map_err(|e| e.to_string())?;
    let cipher = dpapi_protect(&json)?;
    let tmp = path.with_extension("vault.tmp");
    std::fs::write(&tmp, &cipher).map_err(|e| e.to_string())?;
    if std::fs::rename(&tmp, path).is_err() {
        std::fs::write(path, &cipher).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(())
}

/// Manages DPAPI-encrypted per-profile credential vaults (`<dir>/<profile_id>.vault`).
pub struct PasswordVaultManager {
    dir: PathBuf,
    vaults: Mutex<HashMap<String, ProfilePasswordVault>>,
}

impl PasswordVaultManager {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            vaults: Mutex::new(HashMap::new()),
        }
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
        f: impl FnOnce(&mut ProfilePasswordVault, &Path) -> T,
    ) -> T {
        let path = self.file_for(profile_id);
        let mut guard = self.vaults.lock().unwrap();
        let vault = guard
            .entry(profile_id.to_string())
            .or_insert_with(|| load_vault(&path));
        f(vault, &path)
    }

    pub fn list_for_profile(&self, profile_id: &str) -> Vec<SavedPasswordEntry> {
        self.with_vault(profile_id, |v, _| {
            let mut out = v.entries.clone();
            out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
            out
        })
    }

    pub fn list_for_origin(&self, profile_id: &str, url_or_origin: &str) -> Vec<SavedPasswordEntry> {
        let Some(origin) = normalize_password_origin(url_or_origin) else {
            return Vec::new();
        };
        self.with_vault(profile_id, |v, _| {
            let mut out: Vec<SavedPasswordEntry> = v
                .entries
                .iter()
                .filter(|e| e.origin == origin)
                .cloned()
                .collect();
            out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
            out
        })
    }

    pub fn never_count(&self, profile_id: &str) -> usize {
        self.with_vault(profile_id, |v, _| v.never_origins.len())
    }

    pub fn is_origin_never_saved(&self, profile_id: &str, url_or_origin: &str) -> bool {
        let Some(origin) = normalize_password_origin(url_or_origin) else {
            return true;
        };
        self.with_vault(profile_id, |v, _| v.never_origins.contains(&origin))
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
        self.with_vault(profile_id, |v, _| {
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
        self.with_vault(profile_id, |v, path| {
            if !v.never_origins.contains(&origin) {
                v.never_origins.push(origin);
                save_vault(path, v)?;
            }
            Ok(())
        })
    }

    pub fn clear_never_origins(&self, profile_id: &str) -> Result<(), String> {
        self.with_vault(profile_id, |v, path| {
            if !v.never_origins.is_empty() {
                v.never_origins.clear();
                save_vault(path, v)?;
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
        self.with_vault(profile_id, |v, path| {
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
            save_vault(path, v)?;
            Ok(entry)
        })
    }

    pub fn delete_entry(&self, profile_id: &str, entry_id: &str) -> Result<(), String> {
        self.with_vault(profile_id, |v, path| {
            let before = v.entries.len();
            v.entries.retain(|e| e.id != entry_id);
            if v.entries.len() != before {
                save_vault(path, v)?;
            }
            Ok(())
        })
    }

    pub fn clear_profile(&self, profile_id: &str) -> Result<(), String> {
        self.with_vault(profile_id, |v, path| {
            v.entries.clear();
            v.never_origins.clear();
            save_vault(path, v)
        })
    }

    pub fn remove_profile(&self, profile_id: &str) {
        self.vaults.lock().unwrap().remove(profile_id);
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

        // Verify disk file does NOT store plaintext password or username.
        let disk_bytes = std::fs::read(base.join("admin-id.vault")).unwrap();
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
}
