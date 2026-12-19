use super::*;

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

pub(super) fn validate_import_limits(entry_count: usize, total_uncompressed: u64) -> Result<(), String> {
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