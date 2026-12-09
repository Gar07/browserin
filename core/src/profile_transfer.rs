use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::profile::{
    load_profiles_store, normalize_profile_color, profile_data_dir, sanitize_profile_key, save_profiles_store,
    sync_profiles_store, validate_profile_name, DnsMode, ProfileRecord, ProxyMode,
};

const MANIFEST_ENTRY_NAME: &str = "browserin-profile.json";
const LEGACY_MANIFEST_ENTRY_NAME: &str = "roletab-profile.json";
const DATA_PREFIX: &str = "data/";
const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
const MAX_PROFILE_BYTES: u64 = 16 * 1024 * 1024 * 1024;
const MAX_PROFILE_ENTRIES: usize = 100_000;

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

fn append_dir_to_zip(
    writer: &mut ZipWriter<File>,
    root_dir: &Path,
    cur_dir: &Path,
    options: SimpleFileOptions,
) -> Result<(), String> {
    let entries = fs::read_dir(cur_dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        if entry.file_type().map_err(|e| e.to_string())?.is_symlink() {
            continue;
        }
        let path = entry.path();
        let rel = path.strip_prefix(root_dir).map_err(|e| e.to_string())?;
        let rel_slash = rel.to_string_lossy().replace('\\', "/");
        if path.is_dir() {
            append_dir_to_zip(writer, root_dir, &path, options)?;
        } else if path.is_file() {
            let entry_name = format!("{DATA_PREFIX}{rel_slash}");
            writer
                .start_file(entry_name, options)
                .map_err(|e| e.to_string())?;
            let mut f = File::open(&path).map_err(|e| e.to_string())?;
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            writer.write_all(&buf).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Packages `record` metadata + all files inside `profile_dir` into a structured `.zip` archive.
pub fn export_profile_dir_to_zip(
    record: &ProfileRecord,
    profile_dir: &Path,
    dest_zip: &Path,
) -> Result<(), String> {
    if let Some(parent) = dest_zip.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let file = File::create(dest_zip).map_err(|e| e.to_string())?;
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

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
    Ok(())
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

/// Imports a Browserin `.zip` profile archive into `profiles_dir`, assigning a fresh UUID if
/// colliding with an existing profile ID and preventing Zip Slip path traversal.
pub fn import_profile_zip_to_dir(
    profiles_dir: &Path,
    profiles_store_path: &Path,
    legacy_names_path: &Path,
    src_zip: &Path,
) -> Result<ProfileRecord, String> {
    let file = File::open(src_zip).map_err(|e| e.to_string())?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Arsip ZIP tidak valid: {e}"))?;
    if archive.len() > MAX_PROFILE_ENTRIES {
        return Err("Arsip profil berisi terlalu banyak entri".into());
    }

    let mut manifest_opt: Option<ExportedProfileManifest> = None;
    for candidate_name in [MANIFEST_ENTRY_NAME, LEGACY_MANIFEST_ENTRY_NAME] {
        if let Ok(mf) = archive.by_name(candidate_name) {
            if mf.is_symlink() || mf.size() > MAX_MANIFEST_BYTES {
                return Err("Manifest profil tidak valid".into());
            }
            let mut raw = String::new();
            mf.take(MAX_MANIFEST_BYTES + 1).read_to_string(&mut raw).map_err(|e| e.to_string())?;
            if raw.len() as u64 > MAX_MANIFEST_BYTES {
                return Err("Manifest profil terlalu besar".into());
            }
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

    let (raw_id, raw_name, raw_color, proxy_mode, proxy_address, dns_mode, dns_template) = match manifest_opt {
        Some(m) => (
            m.id,
            m.name,
            Some(m.color),
            m.proxy_mode,
            m.proxy_address,
            m.dns_mode,
            m.dns_template,
        ),
        None => (
            String::new(),
            fallback_name.to_string(),
            None,
            ProxyMode::Direct,
            None,
            DnsMode::System,
            None,
        ),
    };

    let target_id = if raw_id.trim().is_empty()
        || sanitize_profile_key(&raw_id) != raw_id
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
    fs::create_dir_all(profiles_dir).map_err(|e| e.to_string())?;
    let staging = profiles_dir.with_file_name(format!(".browserin-import-{}", Uuid::new_v4()));
    fs::create_dir(&staging).map_err(|e| e.to_string())?;
    let extracted = extract_profile_data(&mut archive, &staging).and_then(|()| {
        if target_dir.exists() {
            return Err("Lokasi profil sudah ada".into());
        }
        fs::rename(&staging, &target_dir).map_err(|e| e.to_string())
    });
    if let Err(error) = extracted {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }

    let now = unix_now_secs();
    let imported = ProfileRecord {
        id: target_id,
        name: final_name,
        color: final_color,
        is_default: false,
        last_used_at: now,
        created_at: now,
        proxy_mode,
        proxy_address,
        default_url: None,
        dns_mode,
        dns_template,
    };

    let mut latest = load_profiles_store(profiles_store_path);
    if latest.is_empty() {
        latest = records;
    }
    latest.push(imported.clone());
    latest.sort_by_key(|r| r.name.to_ascii_lowercase());
    if let Err(error) = save_profiles_store(profiles_store_path, &latest) {
        let _ = fs::remove_dir_all(&target_dir);
        return Err(error);
    }
    Ok(imported)
}

fn extract_profile_data(archive: &mut ZipArchive<File>, staging: &Path) -> Result<(), String> {
    let mut total = 0_u64;
    for idx in 0..archive.len() {
        let entry = archive.by_index(idx).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.replace('\\', "/");
        if entry.is_symlink() || entry.enclosed_name().is_none() {
            return Err("Arsip profil berisi path atau tipe entri yang tidak aman".into());
        }
        if entry.is_dir() || name == MANIFEST_ENTRY_NAME || name == LEGACY_MANIFEST_ENTRY_NAME {
            continue;
        }
        let relative = name.strip_prefix(DATA_PREFIX).unwrap_or(&name);
        if relative.split('/').any(|segment| {
            segment.is_empty() || segment.ends_with([' ', '.']) || segment.contains(':')
        }) {
            return Err("Arsip profil berisi nama berkas yang tidak valid".into());
        }
        let size = entry.size();
        total = total.saturating_add(size);
        if total > MAX_PROFILE_BYTES {
            return Err("Isi arsip profil melampaui batas ukuran".into());
        }
        let out_path = staging.join(relative);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = File::create_new(&out_path).map_err(|e| e.to_string())?;
        let copied = std::io::copy(&mut entry.take(size + 1), &mut out).map_err(|e| e.to_string())?;
        if copied != size {
            return Err("Ukuran entri arsip profil tidak sesuai".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{create_profile_record, profile_data_dir};

    #[test]
    fn exports_and_imports_profile_zip_preserving_data_and_resolving_id_collision() {
        let base = std::env::temp_dir().join(format!("roletab_zip_{}", Uuid::new_v4().simple()));
        let profiles_dir = base.join("profiles");
        let store_path = base.join("profiles.json");
        let names_path = base.join("profile_names.json");
        std::fs::create_dir_all(&profiles_dir).unwrap();

        let rec =
            create_profile_record(&profiles_dir, &store_path, &names_path, "Kasir", Some("#0f766e"), None)
                .unwrap();
        let src_dir = profile_data_dir(&profiles_dir, &rec.id);
        std::fs::create_dir_all(src_dir.join("EBWebView/Default")).unwrap();
        std::fs::write(
            src_dir.join("EBWebView/Default/Cookies"),
            b"session_token=kasir_123",
        )
        .unwrap();

        let zip_path = base.join("kasir_export.zip");
        export_profile_dir_to_zip(&rec, &src_dir, &zip_path).unwrap();
        assert!(zip_path.exists());

        // Import back into the SAME store where `rec.id` and `"Kasir"` already exist
        let imported =
            import_profile_zip_to_dir(&profiles_dir, &store_path, &names_path, &zip_path).unwrap();
        assert_ne!(imported.id, rec.id);
        assert_eq!(imported.name, "Kasir (Import)");
        assert_eq!(imported.color, "#0f766e");

        let imported_cookies =
            std::fs::read(profile_data_dir(&profiles_dir, &imported.id).join("EBWebView/Default/Cookies"))
                .unwrap();
        assert_eq!(imported_cookies, b"session_token=kasir_123");

        let _ = std::fs::remove_dir_all(&base);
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
            w.start_file("data/preferences", opts).unwrap();
            w.write_all(b"test profile").unwrap();
            w.start_file("../../escaped.txt", opts).unwrap();
            w.write_all(b"evil").unwrap();
            w.finish().unwrap();
        }

        assert!(import_profile_zip_to_dir(&profiles_dir, &store_path, &names_path, &bad_zip).is_err());
        assert_eq!(std::fs::read_dir(&profiles_dir).unwrap().count(), 0);
        assert!(std::fs::read_dir(&base).unwrap().flatten().all(|entry| {
            !entry.file_name().to_string_lossy().starts_with(".browserin-import-")
        }));
        let _ = std::fs::remove_dir_all(&base);
    }
}
