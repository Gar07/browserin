use super::*;

/// Persistent metadata record stored in `profiles.json` (`%APPDATA%\RoleTab\`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRecord {
    pub id: String,
    pub name: String,
    pub color: String,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub last_used_at: u64,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub proxy_mode: ProxyMode,
    #[serde(default)]
    pub proxy_address: Option<String>,
    #[serde(default)]
    pub default_url: Option<String>,
    #[serde(default)]
    pub dns_mode: DnsMode,
    #[serde(default)]
    pub dns_template: Option<String>,
}

/// Real disk and runtime summary for a persistent profile shown in Profile Manager.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSummary {
    pub id: String,
    pub key: String,
    pub name: String,
    pub color: String,
    pub path: String,
    pub size_bytes: u64,
    pub open_tab_count: usize,
    pub is_default: bool,
    pub last_used_at: u64,
    pub proxy_mode: ProxyMode,
    pub proxy_address: Option<String>,
    pub default_url: Option<String>,
    pub dns_mode: DnsMode,
    pub dns_template: Option<String>,
}

/// Validates and normalizes an optional per-profile default URL.
pub fn normalize_profile_default_url(raw: Option<&str>) -> Result<Option<String>, String> {
    let trimmed = raw.unwrap_or("").trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err("URL default tidak boleh mengandung spasi".to_string());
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
    let parsed = url::Url::parse(&candidate)
        .map_err(|_| "Format URL default tidak valid (contoh: https://app.example.com)".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err("URL default harus berupa tautan http:// atau https://".to_string());
    }
    Ok(Some(parsed.to_string()))
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Sanitizes a profile name/key into a safe filesystem folder segment (also rejects path traversal).
pub fn sanitize_profile_key(key: &str) -> String {
    let cleaned: String = key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "default".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Picks a deterministic high-contrast preset hex color for a profile name.
pub fn default_color_for_name(name: &str) -> String {
    let lower = name.trim().to_ascii_lowercase();
    if lower == "admin" {
        return PROFILE_COLOR_PRESETS[0].to_string();
    }
    if lower == "user" {
        return PROFILE_COLOR_PRESETS[1].to_string();
    }
    let mut hash: usize = 0;
    for b in lower.as_bytes() {
        hash = hash.wrapping_mul(31).wrapping_add(*b as usize);
    }
    PROFILE_COLOR_PRESETS[2 + (hash % (PROFILE_COLOR_PRESETS.len() - 2))].to_string()
}

/// Normalizes/validates a hex color against the contrast-safe preset palette (falls back safely).
pub fn normalize_profile_color(raw: Option<&str>, fallback_name: &str) -> String {
    if let Some(hex) = raw {
        let trimmed = hex.trim();
        if let Some(found) = PROFILE_COLOR_PRESETS
            .iter()
            .find(|preset| preset.eq_ignore_ascii_case(trimmed))
        {
            return (*found).to_string();
        }
    }
    default_color_for_name(fallback_name)
}

/// Resolves the isolated `.data_directory()` path for a persistent profile ID.
pub fn profile_data_dir(base_profiles_dir: &Path, profile_id: &str) -> PathBuf {
    base_profiles_dir.join(sanitize_profile_key(profile_id))
}

/// Loads legacy `sanitized_key -> display_name` map if present for smooth migration.
pub fn load_profile_names(path: &Path) -> HashMap<String, String> {
    // Recovery semantics: corrupt file is quarantined and the last-good
    // backup restored when available; never silently overwritten.
    match crate::persist::load_json_with_recovery(path) {
        Ok(Some(map)) => map,
        Ok(None) => HashMap::new(),
        Err(e) => {
            eprintln!("ERROR memuat nama profil: {e}");
            HashMap::new()
        }
    }
}

/// Loads profiles.json from disk, returning empty vec if missing.
/// A corrupt file is quarantined and the last-good backup restored when
/// available; on unrecoverable corruption the error is logged (the
/// quarantined file is preserved, never silently overwritten).
pub fn load_profiles_store(path: &Path) -> Vec<ProfileRecord> {
    match load_profiles_store_result(path) {
        Ok(records) => records,
        Err(e) => {
            eprintln!("ERROR memuat profiles.json: {e}");
            Vec::new()
        }
    }
}

/// Fallible variant: missing file is an empty store, corrupt/unreadable
/// file (without a valid backup) is an error after quarantine.
pub fn load_profiles_store_result(path: &Path) -> Result<Vec<ProfileRecord>, String> {
    Ok(crate::persist::load_json_with_recovery(path)?.unwrap_or_default())
}

/// Persists `profiles.json` atomically-cleanly to disk.
pub fn save_profiles_store(path: &Path, records: &[ProfileRecord]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(records).map_err(|e| e.to_string())?;
    crate::persist::write_atomic_with_backup(path, json.as_bytes())
        .map_err(|e| format!("Gagal menyimpan profiles.json: {e}"))
}

/// Synchronizes `profiles.json` with real directories in `profiles_dir` (auto-importing any
/// legacy pre-Plan-4 folders cleanly without overwriting user-created UUID records).
pub fn sync_profiles_store(
    profiles_dir: &Path,
    profiles_store_path: &Path,
    legacy_names_path: &Path,
    legacy_default_key: Option<&str>,
) -> Vec<ProfileRecord> {
    let mut records = load_profiles_store(profiles_store_path);
    let legacy_names = load_profile_names(legacy_names_path);
    let mut changed = false;

    if let Ok(entries) = std::fs::read_dir(profiles_dir) {
        for entry in entries.flatten() {
            if !entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                continue;
            }
            let folder = entry.file_name().to_string_lossy().to_string();
            let safe_id = sanitize_profile_key(&folder);
            if records.iter().any(|r| r.id == safe_id) {
                continue;
            }
            let name = legacy_names.get(&safe_id).cloned().unwrap_or(folder);
            let now = unix_now_secs();
            let is_default = legacy_default_key
                .map(sanitize_profile_key)
                .as_deref()
                == Some(safe_id.as_str())
                && !records.iter().any(|r| r.is_default);
            records.push(ProfileRecord {
                id: safe_id,
                color: default_color_for_name(&name),
                name,
                is_default,
                last_used_at: now,
                created_at: now,
                proxy_mode: ProxyMode::Direct,
                proxy_address: None,
                default_url: None,
                dns_mode: DnsMode::System,
                dns_template: None,
            });
            changed = true;
        }
    }

    records.sort_by_key(|r| r.name.to_ascii_lowercase());
    if changed {
        if let Err(e) = save_profiles_store(profiles_store_path, &records) {
            eprintln!("ERROR menyimpan profiles.json hasil sinkronisasi: {e}");
        }
    }
    records
}

/// Validates a new or renamed profile display name against existing `ProfileRecord`s.
pub fn validate_profile_name(
    raw_name: &str,
    existing: &[ProfileRecord],
    exclude_id: Option<&str>,
) -> Result<String, String> {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return Err("Nama profil tidak boleh kosong".to_string());
    }
    if !trimmed.chars().any(|c| c.is_ascii_alphanumeric()) {
        return Err("Nama profil harus mengandung huruf atau angka".to_string());
    }
    if trimmed.eq_ignore_ascii_case("ephemeral") {
        return Err("Nama 'ephemeral' dicadangkan untuk tab anonim".to_string());
    }

    for rec in existing {
        if exclude_id == Some(rec.id.as_str()) {
            continue;
        }
        if rec.name.eq_ignore_ascii_case(trimmed) {
            return Err(format!("Nama profil \"{trimmed}\" sudah ada"));
        }
    }

    Ok(trimmed.to_string())
}

/// Creates a new UUID-backed `ProfileRecord` and its empty data directory.
pub fn create_profile_record(
    profiles_dir: &Path,
    profiles_store_path: &Path,
    legacy_names_path: &Path,
    raw_name: &str,
    color: Option<&str>,
    default_url: Option<&str>,
) -> Result<ProfileRecord, String> {
    let mut records = sync_profiles_store(profiles_dir, profiles_store_path, legacy_names_path, None);
    let name = validate_profile_name(raw_name, &records, None)?;
    let normalized_url = normalize_profile_default_url(default_url)?;
    let now = unix_now_secs();
    let record = ProfileRecord {
        id: Uuid::new_v4().simple().to_string(),
        color: normalize_profile_color(color, &name),
        name,
        is_default: false,
        last_used_at: now,
        created_at: now,
        proxy_mode: ProxyMode::Direct,
        proxy_address: None,
        default_url: normalized_url,
        dns_mode: DnsMode::System,
        dns_template: None,
    };

    let dir = profile_data_dir(profiles_dir, &record.id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    records.push(record.clone());
    records.sort_by_key(|r| r.name.to_ascii_lowercase());
    save_profiles_store(profiles_store_path, &records)?;
    Ok(record)
}

/// Updates a profile's display name, badge color, optional default URL, and optional proxy settings in `profiles.json`.
#[allow(clippy::too_many_arguments)]
pub fn update_profile_record(
    profiles_dir: &Path,
    profiles_store_path: &Path,
    legacy_names_path: &Path,
    profile_id: &str,
    raw_name: &str,
    color: Option<&str>,
    default_url: Option<Option<&str>>,
    proxy_mode: Option<ProxyMode>,
    proxy_address: Option<String>,
) -> Result<ProfileRecord, String> {
    let mut records = sync_profiles_store(profiles_dir, profiles_store_path, legacy_names_path, None);
    let name = validate_profile_name(raw_name, &records, Some(profile_id))?;

    let normalized_url = match default_url {
        Some(raw) => Some(normalize_profile_default_url(raw)?),
        None => None,
    };

    if let Some(ref mode) = proxy_mode {
        build_profile_proxy_url(mode, proxy_address.as_deref())?;
    }

    let target = records
        .iter_mut()
        .find(|r| r.id == profile_id)
        .ok_or_else(|| "Profil tidak ditemukan".to_string())?;
    target.name = name.clone();
    target.color = normalize_profile_color(color, &name);
    if let Some(next_url) = normalized_url {
        target.default_url = next_url;
    }
    if let Some(mode) = proxy_mode {
        target.proxy_mode = mode.clone();
        target.proxy_address = if mode == ProxyMode::Direct {
            None
        } else {
            proxy_address.map(|a| a.trim().to_string()).filter(|a| !a.is_empty())
        };
    }
    let updated = target.clone();

    records.sort_by_key(|r| r.name.to_ascii_lowercase());
    save_profiles_store(profiles_store_path, &records)?;
    Ok(updated)
}

/// Updates only a profile's DNS resolver settings in `profiles.json`.
pub fn update_profile_dns_record(
    profiles_dir: &Path,
    profiles_store_path: &Path,
    legacy_names_path: &Path,
    profile_id: &str,
    dns_mode: DnsMode,
    dns_template: Option<&str>,
) -> Result<ProfileRecord, String> {
    let resolved = resolve_profile_dns_template(&dns_mode, dns_template)?;
    let mut records = sync_profiles_store(profiles_dir, profiles_store_path, legacy_names_path, None);
    let target = records
        .iter_mut()
        .find(|r| r.id == profile_id)
        .ok_or_else(|| "Profil tidak ditemukan".to_string())?;
    target.dns_mode = dns_mode.clone();
    target.dns_template = if dns_mode == DnsMode::Custom {
        resolved
    } else {
        None
    };
    let updated = target.clone();
    save_profiles_store(profiles_store_path, &records)?;
    Ok(updated)
}

/// Marks one profile as default (clearing `is_default` on all others), or clears all when `None`.
pub fn set_default_profile_record(
    profiles_dir: &Path,
    profiles_store_path: &Path,
    legacy_names_path: &Path,
    profile_id: Option<&str>,
) -> Result<Vec<ProfileRecord>, String> {
    let mut records = sync_profiles_store(profiles_dir, profiles_store_path, legacy_names_path, None);
    if let Some(pid) = profile_id {
        if !records.iter().any(|r| r.id == pid) {
            return Err("Profil tidak ditemukan".to_string());
        }
    }
    for r in &mut records {
        r.is_default = profile_id == Some(r.id.as_str());
    }
    save_profiles_store(profiles_store_path, &records)?;
    Ok(records)
}

/// Updates `last_used_at` timestamp for `profile_id`.
pub fn touch_profile_last_used(profiles_store_path: &Path, profile_id: &str) {
    let mut records = load_profiles_store(profiles_store_path);
    if let Some(rec) = records.iter_mut().find(|r| r.id == profile_id) {
        rec.last_used_at = unix_now_secs();
        if let Err(e) = save_profiles_store(profiles_store_path, &records) {
            eprintln!("ERROR menyimpan profiles.json hasil sinkronisasi: {e}");
        }
    }
}

/// Removes a deleted profile from `profiles.json`.
pub fn remove_profile_record(profiles_store_path: &Path, profile_id: &str) -> Result<(), String> {
    let mut records = load_profiles_store(profiles_store_path);
    let before = records.len();
    records.retain(|r| r.id != profile_id);
    if records.len() != before {
        save_profiles_store(profiles_store_path, &records)?;
    }
    Ok(())
}

/// Finds a profile by ID or case-insensitive name.
pub fn find_profile_record(
    profiles_dir: &Path,
    profiles_store_path: &Path,
    legacy_names_path: &Path,
    id_or_name: &str,
) -> Option<ProfileRecord> {
    let records = sync_profiles_store(profiles_dir, profiles_store_path, legacy_names_path, None);
    records
        .iter()
        .find(|r| r.id == id_or_name || r.name.eq_ignore_ascii_case(id_or_name))
        .cloned()
}

/// Computes total physical byte size of a directory recursively.
pub fn dir_size_bytes(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0_u64;
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_file() {
            total = total.saturating_add(meta.len());
        } else if meta.is_dir() {
            total = total.saturating_add(dir_size_bytes(&entry.path()));
        }
    }
    total
}