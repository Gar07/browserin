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

mod manager;
mod creds;
#[cfg(test)]
mod tests;
pub use creds::{build_login_capture_script, build_autofill_script, should_prompt_password_save};