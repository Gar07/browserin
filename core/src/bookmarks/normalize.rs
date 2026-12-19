use super::*;

pub(super) fn default_folder() -> String {
    DEFAULT_BOOKMARK_FOLDER.to_string()
}

pub fn normalize_folder_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        DEFAULT_BOOKMARK_FOLDER.to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

pub fn normalize_bookmark_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL bookmark tidak boleh kosong.".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("file:///")) {
        return Err("URL bookmark harus memakai http://, https://, atau file:///.".to_string());
    }
    let parsed = url::Url::parse(trimmed).map_err(|e| format!("URL tidak valid: {e}"))?;
    Ok(parsed.to_string())
}

/// Menentukan profil pembuka bookmark.
/// Mengembalikan `(Some(pid), true)` bila harus membuka/pindah ke tab profil `pid`,
/// atau `(None, false)` bila cukup menavigasi tab aktif saat ini.
pub fn resolve_bookmark_open_profile(
    target_profile_id: Option<&str>,
    available_profile_ids: &[String],
    active_profile_id: Option<&str>,
    active_is_ephemeral: bool,
) -> (Option<String>, bool) {
    let Some(target) = target_profile_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return (None, false);
    };
    if !available_profile_ids.iter().any(|id| id == target) {
        return (None, false);
    }
    if !active_is_ephemeral && active_profile_id == Some(target) {
        return (None, false);
    }
    (Some(target.to_string()), true)
}