use super::*;

#[cfg(windows)]
pub(super) fn normalize_windows_explorer_path(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('/', "\\");
    raw.strip_prefix("\\\\?\\").unwrap_or(&raw).replace('"', "")
}

#[cfg(windows)]
pub(super) fn build_windows_explorer_raw_arg(path: &Path) -> Result<String, String> {
    if path.exists() {
        let clean = normalize_windows_explorer_path(path);
        return Ok(format!("/select,\"{clean}\""));
    }
    if let Some(parent) = path.parent() {
        if parent.exists() {
            let clean = normalize_windows_explorer_path(parent);
            return Ok(format!("\"{clean}\""));
        }
    }
    Err("File unduhan tidak ditemukan di disk".to_string())
}

/// Reveals a downloaded file in the native OS file manager (`explorer /select,"<path>"` on Windows).
#[cfg(windows)]
pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let raw = build_windows_explorer_raw_arg(path)?;
    std::process::Command::new("explorer.exe")
        .raw_arg(&raw)
        .spawn()
        .map_err(|e| format!("Gagal membuka Explorer: {e}"))?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    if path.exists() {
        std::process::Command::new("open")
            .args(["-R", &path.to_string_lossy()])
            .spawn()
            .map_err(|e| format!("Gagal membuka Finder: {e}"))?;
        return Ok(());
    }
    if let Some(parent) = path.parent().filter(|p| p.exists()) {
        std::process::Command::new("open")
            .arg(parent)
            .spawn()
            .map_err(|e| format!("Gagal membuka folder: {e}"))?;
        return Ok(());
    }
    Err("File unduhan tidak ditemukan di disk".to_string())
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    let target = if path.is_dir() {
        path
    } else if let Some(parent) = path.parent().filter(|p| p.exists()) {
        parent
    } else {
        return Err("File unduhan tidak ditemukan di disk".to_string());
    };
    std::process::Command::new("xdg-open")
        .arg(target)
        .spawn()
        .map_err(|e| format!("Gagal membuka file manager: {e}"))?;
    Ok(())
}