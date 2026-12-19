//! Profile export/import (audit item 5).
//!
//! Exports are encrypted archives: a plaintext ZIP (profile manifest +
//! `data/` tree, written streaming per file and without cache directories)
//! is encrypted chunk-by-chunk with ChaCha20-Poly1305 under an Argon2id
//! derived key from the user's passphrase. The exported file therefore
//! cannot be opened without the passphrase; a failed export never leaves a
//! partial archive behind.
//!
//! Imports accept both the encrypted format and legacy plaintext ZIPs, but
//! enforce entry-count / total-size limits (anti zip-bomb), always reset
//! proxy/DNS settings instead of inheriting them from the archive manifest,
//! and clean up the target directory when extraction fails halfway.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::profile::{
    load_profiles_store, normalize_profile_color, profile_data_dir, save_profiles_store,
    sync_profiles_store, validate_profile_name, DnsMode, ProfileRecord, ProxyMode,
};

const MANIFEST_ENTRY_NAME: &str = "browserin-profile.json";
const LEGACY_MANIFEST_ENTRY_NAME: &str = "roletab-profile.json";
const DATA_PREFIX: &str = "data/";

/// Magic header of an encrypted profile archive (`BRPZENC1`).
pub const ENCRYPTED_EXPORT_MAGIC: &[u8; 8] = b"BRPZENC1";
const EXPORT_SALT_LEN: usize = 16;
const EXPORT_NONCE_LEN: usize = 12;
const EXPORT_CHUNK_BYTES: usize = 64 * 1024;
const EXPORT_TAG_LEN: usize = 16;
const EXPORT_MAX_FRAME: usize = EXPORT_CHUNK_BYTES + EXPORT_TAG_LEN + 1024;
const MIN_EXPORT_PASSPHRASE_LEN: usize = 10;
const MANIFEST_MAX_BYTES: u64 = 1_048_576;

/// Import anti zip-bomb limits.
pub const MAX_IMPORT_ENTRIES: usize = 10_000;
pub const MAX_IMPORT_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportedProfileManifest {
    id: String,
    name: String,
    color: String,
    #[serde(default)]
    proxy_mode: ProxyMode,
    #[serde(default)]
    proxy_address: Option<String>,
    #[serde(default)]
    dns_mode: DnsMode,
    #[serde(default)]
    dns_template: Option<String>,
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn is_cache_dir_name(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "cache" | "code cache" | "gpucache" | "shadercache" | "grshadercache"
    )
}

fn append_dir_to_zip(
    writer: &mut ZipWriter<File>,
    root_dir: &Path,
    cur_dir: &Path,
    options: SimpleFileOptions,
) -> Result<(), String> {
    let entries = fs::read_dir(cur_dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        let rel = path.strip_prefix(root_dir).map_err(|e| e.to_string())?;
        let rel_slash = rel.to_string_lossy().replace('\\', "/");
        if path.is_dir() {
            // Cache directories are bulky, machine-local, and a prime
            // exfiltration/snapshot-staleness risk; never export them.
            let dir_name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            if is_cache_dir_name(dir_name) {
                continue;
            }
            append_dir_to_zip(writer, root_dir, &path, options)?;
        } else if path.is_file() {
            let entry_name = format!("{DATA_PREFIX}{rel_slash}");
            writer
                .start_file(entry_name, options)
                .map_err(|e| e.to_string())?;
            let mut f = File::open(&path).map_err(|e| e.to_string())?;
            // Stream file -> ZIP entry without loading whole files into RAM.
            std::io::copy(&mut f, writer).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn derive_export_key(passphrase: &str, salt: &[u8]) -> Result<[u8; 32], String> {
    let params = Params::new(64 * 1024, 3, 4, Some(32)).unwrap_or_default();
    let hasher = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = [0_u8; 32];
    hasher
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|e| format!("Gagal menurunkan kunci enkripsi (Argon2id): {e}"))?;
    Ok(key)
}

fn chunk_nonce(base_nonce: &[u8; EXPORT_NONCE_LEN], counter: u32) -> [u8; EXPORT_NONCE_LEN] {
    let mut nonce = *base_nonce;
    nonce[..4].copy_from_slice(&counter.to_le_bytes());
    nonce
}

/// Encrypts `src` (a plaintext ZIP) into the chunked AEAD container at `dest`.
fn encrypt_file_to_container(src: &Path, dest: &Path, passphrase: &str) -> Result<(), String> {
    let mut salt = [0_u8; EXPORT_SALT_LEN];
    let mut base_nonce = [0_u8; EXPORT_NONCE_LEN];
    getrandom::getrandom(&mut salt).map_err(|e| format!("Gagal menyiapkan garam enkripsi: {e}"))?;
    getrandom::getrandom(&mut base_nonce)
        .map_err(|e| format!("Gagal menyiapkan nonce enkripsi: {e}"))?;
    let key = derive_export_key(passphrase, &salt)?;
    let cipher = ChaCha20Poly1305::new((&key).into());

    let mut reader = File::open(src).map_err(|e| e.to_string())?;
    let mut out = File::create(dest).map_err(|e| e.to_string())?;
    out.write_all(ENCRYPTED_EXPORT_MAGIC)
        .map_err(|e| e.to_string())?;
    out.write_all(&salt).map_err(|e| e.to_string())?;
    out.write_all(&base_nonce).map_err(|e| e.to_string())?;

    let mut buf = vec![0_u8; EXPORT_CHUNK_BYTES];
    let mut counter: u32 = 0;
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        let nonce = chunk_nonce(&base_nonce, counter);
        counter = counter.wrapping_add(1);
        let ct = cipher
            .encrypt(Nonce::from_slice(&nonce), &buf[..n])
            .map_err(|_| "Gagal mengenkripsi arsip ekspor profil.".to_string())?;
        out.write_all(&(ct.len() as u32).to_le_bytes())
            .map_err(|e| e.to_string())?;
        out.write_all(&ct).map_err(|e| e.to_string())?;
    }
    out.write_all(&0_u32.to_le_bytes())
        .map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())?;
    Ok(())
}

/// Returns true when `path` starts with the encrypted-export magic header.
pub fn is_encrypted_profile_archive(path: &Path) -> Result<bool, String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let mut magic = [0_u8; 8];
    match f.read_exact(&mut magic) {
        Ok(()) => Ok(&magic == ENCRYPTED_EXPORT_MAGIC),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

/// Decrypts an encrypted profile archive at `src` into a plaintext ZIP at
/// `dest`. Wrong passphrases and truncated/corrupt containers are errors;
/// a failed decryption removes the partial output file.
pub fn decrypt_profile_archive(src: &Path, dest: &Path, passphrase: &str) -> Result<(), String> {
    let run = (|| -> Result<(), String> {
        let mut reader = File::open(src).map_err(|e| e.to_string())?;
        let mut magic = [0_u8; 8];
        reader.read_exact(&mut magic).map_err(|e| e.to_string())?;
        if &magic != ENCRYPTED_EXPORT_MAGIC {
            return Err("Berkas bukan arsip ekspor profil terenkripsi yang valid.".to_string());
        }
        let mut salt = [0_u8; EXPORT_SALT_LEN];
        let mut base_nonce = [0_u8; EXPORT_NONCE_LEN];
        reader.read_exact(&mut salt).map_err(|e| e.to_string())?;
        reader
            .read_exact(&mut base_nonce)
            .map_err(|e| e.to_string())?;
        let key = derive_export_key(passphrase, &salt)?;
        let cipher = ChaCha20Poly1305::new((&key).into());

        let mut out = File::create(dest).map_err(|e| e.to_string())?;
        let mut counter: u32 = 0;
        loop {
            let mut len_buf = [0_u8; 4];
            reader.read_exact(&mut len_buf).map_err(|e| {
                format!("Arsip ekspor terpotong/tidak valid: {e}")
            })?;
            let ct_len = u32::from_le_bytes(len_buf) as usize;
            if ct_len == 0 {
                break;
            }
            if ct_len > EXPORT_MAX_FRAME {
                return Err("Arsip ekspor terenkripsi tidak valid (ukuran frame janggal).".to_string());
            }
            let mut ct = vec![0_u8; ct_len];
            reader
                .read_exact(&mut ct)
                .map_err(|e| format!("Arsip ekspor terpotong/tidak valid: {e}"))?;
            let nonce = chunk_nonce(&base_nonce, counter);
            counter = counter.wrapping_add(1);
            let plain = cipher
                .decrypt(Nonce::from_slice(&nonce), ct.as_slice())
                .map_err(|_| {
                    "Passphrase salah atau arsip ekspor rusak/tidak valid.".to_string()
                })?;
            out.write_all(&plain).map_err(|e| e.to_string())?;
        }
        out.flush().map_err(|e| e.to_string())?;
        Ok(())
    })();
    if run.is_err() {
        let _ = fs::remove_file(dest);
    }
    run
}

fn sibling_temp_path(dest: &Path, tag: &str) -> PathBuf {
    PathBuf::from(format!("{}.tmp-{}-{}", dest.display(), tag, Uuid::new_v4().simple()))
}

/// Packages `record` metadata + files inside `profile_dir` into an
/// encrypted archive at `dest_zip`. Cache directories are excluded, the ZIP
/// is written streaming per file to a temp file, encrypted chunk-wise, and
/// atomically renamed into place; any failure removes all partial files.
pub fn export_profile_dir_to_zip(
    record: &ProfileRecord,
    profile_dir: &Path,
    dest_zip: &Path,
    passphrase: &str,
) -> Result<(), String> {
    if passphrase.chars().count() < MIN_EXPORT_PASSPHRASE_LEN {
        return Err(format!(
            "Passphrase ekspor minimal {MIN_EXPORT_PASSPHRASE_LEN} karakter."
        ));
    }
    if let Some(parent) = dest_zip.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let plain_tmp = sibling_temp_path(dest_zip, "plain");
    let enc_tmp = sibling_temp_path(dest_zip, "enc");

    let build = (|| -> Result<(), String> {
        let file = File::create(&plain_tmp).map_err(|e| e.to_string())?;
        let mut writer = ZipWriter::new(file);
        let options =
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let manifest = ExportedProfileManifest {
            id: record.id.clone(),
            name: record.name.clone(),
            color: record.color.clone(),
            proxy_mode: record.proxy_mode.clone(),
            proxy_address: record.proxy_address.clone(),
            dns_mode: record.dns_mode.clone(),
            dns_template: record.dns_template.clone(),
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
        writer
            .start_file(MANIFEST_ENTRY_NAME, options)
            .map_err(|e| e.to_string())?;
        writer
            .write_all(&manifest_bytes)
            .map_err(|e| e.to_string())?;

        if profile_dir.exists() {
            append_dir_to_zip(&mut writer, profile_dir, profile_dir, options)?;
        }
        writer.finish().map_err(|e| e.to_string())?;

        encrypt_file_to_container(&plain_tmp, &enc_tmp, passphrase)?;

        let _ = fs::remove_file(dest_zip);
        fs::rename(&enc_tmp, dest_zip).map_err(|e| e.to_string())?;
        Ok(())
    })();

    let _ = fs::remove_file(&plain_tmp);
    let _ = fs::remove_file(&enc_tmp);
    build
}

fn pick_unique_import_name(base_name: &str, existing: &[ProfileRecord]) -> String {
    let trimmed = if base_name.trim().is_empty() {
        "Imported Role"
    } else {
        base_name.trim()
    };
    if validate_profile_name(trimmed, existing, None).is_ok() {
        return trimmed.to_string();
    }
    for i in 1..=999 {
        let candidate = if i == 1 {
            format!("{trimmed} (Import)")
        } else {
            format!("{trimmed} (Import {i})")
        };
        if validate_profile_name(&candidate, existing, None).is_ok() {
            return candidate;
        }
    }
    format!("Profile {}", Uuid::new_v4().simple())
}

fn validate_import_limits(entry_count: usize, total_uncompressed: u64) -> Result<(), String> {
    if entry_count > MAX_IMPORT_ENTRIES {
        return Err(format!(
            "Arsip berisi terlalu banyak berkas ({entry_count} > {MAX_IMPORT_ENTRIES})."
        ));
    }
    if total_uncompressed > MAX_IMPORT_TOTAL_BYTES {
        return Err(format!(
            "Ukuran arsip terdekompresi melebihi batas ({total_uncompressed} > {MAX_IMPORT_TOTAL_BYTES} byte)."
        ));
    }
    Ok(())
}

/// Imports a Browserin `.zip` profile archive into `profiles_dir`, assigning a fresh UUID if
/// colliding with an existing profile ID and preventing Zip Slip path traversal.
/// Proxy/DNS settings are always reset (Direct/System) rather than inherited
/// from the archive, entry/size limits are enforced, and a failed extraction
/// removes the partially created profile directory.
pub fn import_profile_zip_to_dir(
    profiles_dir: &Path,
    profiles_store_path: &Path,
    legacy_names_path: &Path,
    src_zip: &Path,
) -> Result<ProfileRecord, String> {
    let file = File::open(src_zip).map_err(|e| e.to_string())?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Arsip ZIP tidak valid: {e}"))?;

    // Anti zip-bomb pre-check using declared uncompressed sizes.
    let declared_total: u64 = (0..archive.len())
        .filter_map(|idx| archive.by_index(idx).ok().map(|e| e.size()))
        .sum();
    validate_import_limits(archive.len(), declared_total)?;

    let mut manifest_opt: Option<ExportedProfileManifest> = None;
    for candidate_name in [MANIFEST_ENTRY_NAME, LEGACY_MANIFEST_ENTRY_NAME] {
        if let Ok(mut mf) = archive.by_name(candidate_name) {
            let mut raw = String::new();
            let _ = (&mut mf).take(MANIFEST_MAX_BYTES).read_to_string(&mut raw);
            manifest_opt = serde_json::from_str(&raw).ok();
            if manifest_opt.is_some() {
                break;
            }
        }
    }

    let records = sync_profiles_store(profiles_dir, profiles_store_path, legacy_names_path, None);
    let fallback_name = src_zip
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported");

    // NOTE (audit item 5): proxy_mode/proxy_address/dns_mode/dns_template
    // from the manifest are deliberately NOT applied to the imported
    // profile. A transplanted profile must never silently inherit network
    // routing; the user re-configures it explicitly after import.
    let (raw_id, raw_name, raw_color) = match manifest_opt {
        Some(m) => {
            // Read (and deliberately drop) the routing fields to make the
            // reset-to-default choice explicit in code, not just by omission.
            let _ = (&m.proxy_mode, &m.proxy_address, &m.dns_mode, &m.dns_template);
            (m.id, m.name, Some(m.color))
        }
        None => (String::new(), fallback_name.to_string(), None),
    };

    let target_id = if raw_id.trim().is_empty()
        || records.iter().any(|r| r.id == raw_id)
        || profile_data_dir(profiles_dir, &raw_id).exists()
    {
        Uuid::new_v4().simple().to_string()
    } else {
        raw_id
    };

    let final_name = pick_unique_import_name(&raw_name, &records);
    let final_color = normalize_profile_color(raw_color.as_deref(), &final_name);
    let target_dir = profile_data_dir(profiles_dir, &target_id);
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;

    let extract = (|| -> Result<(), String> {
        let mut written_total: u64 = 0;
        let mut buf = vec![0_u8; EXPORT_CHUNK_BYTES];
        for idx in 0..archive.len() {
            let mut entry = archive.by_index(idx).map_err(|e| e.to_string())?;
            if entry.is_dir() {
                continue;
            }
            let Some(enclosed) = entry.enclosed_name() else {
                return Err("Entri ZIP mengandung path traversal tidak aman".to_string());
            };
            let enclosed_str = enclosed.to_string_lossy().replace('\\', "/");
            if enclosed_str == MANIFEST_ENTRY_NAME || enclosed_str == LEGACY_MANIFEST_ENTRY_NAME {
                continue;
            }
            let rel = enclosed_str.strip_prefix(DATA_PREFIX).unwrap_or(&enclosed_str);
            if rel.is_empty() {
                continue;
            }
            let out_path = target_dir.join(rel);
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out_file = File::create(&out_path).map_err(|e| e.to_string())?;
            loop {
                let n = entry.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                written_total = written_total.saturating_add(n as u64);
                if written_total > MAX_IMPORT_TOTAL_BYTES {
                    return Err(
                        "Ukuran arsip terdekompresi melebihi batas aman.".to_string()
                    );
                }
                out_file
                    .write_all(&buf[..n])
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })();
    if let Err(e) = extract {
        let _ = fs::remove_dir_all(&target_dir);
        return Err(e);
    }

    let now = unix_now_secs();
    let imported = ProfileRecord {
        id: target_id,
        name: final_name,
        color: final_color,
        is_default: false,
        last_used_at: now,
        created_at: now,
        proxy_mode: ProxyMode::Direct,
        proxy_address: None,
        default_url: None,
        dns_mode: DnsMode::System,
        dns_template: None,
    };

    let mut latest = load_profiles_store(profiles_store_path);
    if latest.is_empty() {
        latest = records;
    }
    latest.push(imported.clone());
    latest.sort_by_key(|r| r.name.to_ascii_lowercase());
    save_profiles_store(profiles_store_path, &latest)?;
    Ok(imported)
}

/// Imports an archive that may be encrypted (see
/// [`export_profile_dir_to_zip`]) or a legacy plaintext ZIP. Encrypted
/// archives require `passphrase`; they are decrypted to a temp plaintext ZIP
/// that is removed afterwards.
pub fn import_profile_archive_to_dir(
    profiles_dir: &Path,
    profiles_store_path: &Path,
    legacy_names_path: &Path,
    src_archive: &Path,
    passphrase: Option<&str>,
) -> Result<ProfileRecord, String> {
    if !is_encrypted_profile_archive(src_archive)? {
        return import_profile_zip_to_dir(
            profiles_dir,
            profiles_store_path,
            legacy_names_path,
            src_archive,
        );
    }
    let pw = passphrase
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Arsip ekspor terenkripsi membutuhkan passphrase.".to_string())?;
    let plain_tmp = sibling_temp_path(src_archive, "dec");
    let run = decrypt_profile_archive(src_archive, &plain_tmp, pw).and_then(|()| {
        import_profile_zip_to_dir(
            profiles_dir,
            profiles_store_path,
            legacy_names_path,
            &plain_tmp,
        )
    });
    let _ = fs::remove_file(&plain_tmp);
    run
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{create_profile_record, profile_data_dir};

    const TEST_PASSPHRASE: &str = "test-passphrase-123";

    fn setup_profile(base: &Path) -> (ProfileRecord, PathBuf, PathBuf, PathBuf) {
        let profiles_dir = base.join("profiles");
        let store_path = base.join("profiles.json");
        let names_path = base.join("profile_names.json");
        std::fs::create_dir_all(&profiles_dir).unwrap();
        let mut rec =
            create_profile_record(&profiles_dir, &store_path, &names_path, "Kasir", Some("#0f766e"), None)
                .unwrap();
        // Dangerous routing that import must NOT inherit.
        rec.proxy_mode = ProxyMode::Socks5;
        rec.proxy_address = Some("127.0.0.1:1080".to_string());
        rec.dns_mode = DnsMode::Custom;
        rec.dns_template = Some("https://dns.example/dns-query".to_string());
        let src_dir = profile_data_dir(&profiles_dir, &rec.id);
        std::fs::create_dir_all(src_dir.join("EBWebView/Default")).unwrap();
        std::fs::write(
            src_dir.join("EBWebView/Default/Cookies"),
            b"session_token=kasir_123",
        )
        .unwrap();
        // Cache content must never be exported.
        std::fs::create_dir_all(src_dir.join("EBWebView/Default/Cache")).unwrap();
        std::fs::write(src_dir.join("EBWebView/Default/Cache/junk.bin"), b"junk").unwrap();
        std::fs::create_dir_all(src_dir.join("Code Cache/js")).unwrap();
        std::fs::write(src_dir.join("Code Cache/js/junk.bin"), b"junk").unwrap();
        (rec, profiles_dir, store_path, names_path)
    }

    #[test]
    fn encrypted_export_roundtrips_and_resets_network_settings() {
        let base = std::env::temp_dir().join(format!("roletab_zip_{}", Uuid::new_v4().simple()));
        let (rec, profiles_dir, store_path, names_path) = setup_profile(&base);
        let src_dir = profile_data_dir(&profiles_dir, &rec.id);

        let zip_path = base.join("kasir_export.zip");
        export_profile_dir_to_zip(&rec, &src_dir, &zip_path, TEST_PASSPHRASE).unwrap();
        assert!(zip_path.exists());
        // Encrypted container, not a plaintext ZIP anyone can unzip.
        assert!(is_encrypted_profile_archive(&zip_path).unwrap());
        let plain_head = std::fs::read(&zip_path).unwrap();
        assert!(!plain_head.starts_with(b"PK"));

        // Plaintext import path must reject the encrypted container.
        assert!(import_profile_zip_to_dir(&profiles_dir, &store_path, &names_path, &zip_path).is_err());

        // Import back into the SAME store where `rec.id` and `"Kasir"` already exist
        let imported = import_profile_archive_to_dir(
            &profiles_dir,
            &store_path,
            &names_path,
            &zip_path,
            Some(TEST_PASSPHRASE),
        )
        .unwrap();
        assert_ne!(imported.id, rec.id);
        assert_eq!(imported.name, "Kasir (Import)");
        assert_eq!(imported.color, "#0f766e");
        // Network routing is reset, never inherited from the archive.
        assert_eq!(imported.proxy_mode, ProxyMode::Direct);
        assert_eq!(imported.proxy_address, None);
        assert_eq!(imported.dns_mode, DnsMode::System);
        assert_eq!(imported.dns_template, None);

        let imported_cookies =
            std::fs::read(profile_data_dir(&profiles_dir, &imported.id).join("EBWebView/Default/Cookies"))
                .unwrap();
        assert_eq!(imported_cookies, b"session_token=kasir_123");
        // Cache directories were excluded from the export.
        assert!(!profile_data_dir(&profiles_dir, &imported.id)
            .join("EBWebView/Default/Cache/junk.bin")
            .exists());
        assert!(!profile_data_dir(&profiles_dir, &imported.id)
            .join("Code Cache/js/junk.bin")
            .exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn encrypted_export_rejects_wrong_passphrase_and_short_passphrase() {
        let base = std::env::temp_dir().join(format!("roletab_zipenc_{}", Uuid::new_v4().simple()));
        let (rec, profiles_dir, store_path, names_path) = setup_profile(&base);
        let src_dir = profile_data_dir(&profiles_dir, &rec.id);
        let zip_path = base.join("enc.zip");

        assert!(export_profile_dir_to_zip(&rec, &src_dir, &zip_path, "short").is_err());
        assert!(!zip_path.exists(), "failed export must leave no partial archive");

        export_profile_dir_to_zip(&rec, &src_dir, &zip_path, TEST_PASSPHRASE).unwrap();
        assert!(import_profile_archive_to_dir(
            &profiles_dir,
            &store_path,
            &names_path,
            &zip_path,
            Some("passphrase-yang-salah"),
        )
        .is_err());
        assert!(import_profile_archive_to_dir(
            &profiles_dir,
            &store_path,
            &names_path,
            &zip_path,
            None,
        )
        .is_err());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn import_limits_reject_oversized_archives() {
        assert!(validate_import_limits(MAX_IMPORT_ENTRIES + 1, 0).is_err());
        assert!(validate_import_limits(0, MAX_IMPORT_TOTAL_BYTES + 1).is_err());
        assert!(validate_import_limits(MAX_IMPORT_ENTRIES, MAX_IMPORT_TOTAL_BYTES).is_ok());
        assert!(validate_import_limits(3, 1024).is_ok());
    }

    #[test]
    fn import_rejects_zip_slip_traversal_entries() {
        let base =
            std::env::temp_dir().join(format!("roletab_zipslip_{}", Uuid::new_v4().simple()));
        let profiles_dir = base.join("profiles");
        let store_path = base.join("profiles.json");
        let names_path = base.join("profile_names.json");
        std::fs::create_dir_all(&profiles_dir).unwrap();

        let bad_zip = base.join("evil.zip");
        {
            let file = File::create(&bad_zip).unwrap();
            let mut w = ZipWriter::new(file);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            w.start_file("../../escaped.txt", opts).unwrap();
            w.write_all(b"evil").unwrap();
            w.finish().unwrap();
        }

        assert!(import_profile_zip_to_dir(&profiles_dir, &store_path, &names_path, &bad_zip).is_err());
        assert!(!base.join("escaped.txt").exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}
