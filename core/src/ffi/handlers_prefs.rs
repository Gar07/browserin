use super::*;
use serde_json::{json, Value};

pub(super) fn handle_prefs(core: &CoreContext, op: &str, payload: &Value) -> Option<Result<Value, String>> {
    if !matches!(op, "prefs_get" | "prefs_save" | "downloads_resolve_path" | "password_list" | "password_should_prompt" | "password_upsert" | "password_delete" | "password_mark_never" | "password_clear_never" | "sound_get_state" | "sound_set_volume") {
        return None;
    }
    let run = || -> Result<Value, String> {
        match op {
        "prefs_get" => {
            let prefs = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).clone();
            Ok(serde_json::to_value(prefs).map_err(|e| e.to_string())?)
        }
        "prefs_save" => {
            let next: AppPreferences =
                serde_json::from_value(payload.clone()).map_err(|e| e.to_string())?;
            save_preferences(&core.prefs_path, &next)?;
            core.history
                .set_retention_days(u64::from(next.history_retention_days), now_ms());
            *core.preferences.lock().unwrap_or_else(|e| e.into_inner()) = next.clone();
            Ok(serde_json::to_value(next).map_err(|e| e.to_string())?)
        }
        "downloads_resolve_path" => {
            let prof_name = payload["profileName"].as_str().unwrap_or("Default");
            let file_name = payload["fileName"].as_str().unwrap_or("download.bin");
            let grouped = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).group_downloads_by_profile;
            let base_dir = core.effective_downloads_dir();
            let target_dir = resolve_download_target_dir(&base_dir, prof_name, grouped);
            let _ = std::fs::create_dir_all(&target_dir);
            let full = resolve_unique_download_path(&target_dir, file_name);
            Ok(json!({ "targetPath": full.display().to_string() }))
        }
        "password_list" => {
            if core.lock.is_locked() {
                return Err("Browser sedang terkunci.".to_string());
            }
            let pid = payload["profileId"].as_str().unwrap_or_default();
            let entries = match payload["origin"].as_str().filter(|s| !s.trim().is_empty()) {
                Some(orig) => core.passwords.list_for_origin(pid, orig),
                None => core.passwords.list_for_profile(pid),
            };
            Ok(json!({
                "entries": entries,
                "neverCount": core.passwords.never_count(pid),
                "vaultFormat": core.passwords.vault_format_label(),
            }))
        }
        "password_should_prompt" => {
            if core.lock.is_locked() {
                return Ok(json!({ "shouldPrompt": false, "origin": Value::Null }));
            }
            let pid = payload["profileId"].as_str().unwrap_or_default();
            let is_eph = payload["isEphemeral"].as_bool().unwrap_or(false);
            let origin = payload["origin"].as_str().unwrap_or_default();
            let user = payload["username"].as_str().unwrap_or_default();
            let pass = payload["password"].as_str().unwrap_or_default();
            let enabled = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).save_passwords;
            let norm = should_prompt_password_save(
                &core.passwords,
                enabled,
                is_eph,
                pid,
                origin,
                user,
                pass,
            );
            Ok(json!({ "shouldPrompt": norm.is_some(), "origin": norm }))
        }
        "password_upsert" => {
            if core.lock.is_locked() {
                return Err("Browser sedang terkunci.".to_string());
            }
            let pid = payload["profileId"].as_str().unwrap_or_default();
            let origin = payload["origin"].as_str().unwrap_or_default();
            let user = payload["username"].as_str().unwrap_or_default();
            let pass = payload["password"].as_str().unwrap_or_default();
            let now_secs = now_ms() / 1000;
            let entry = core.passwords.upsert_credential(pid, origin, user, pass, now_secs)?;
            Ok(serde_json::to_value(entry).map_err(|e| e.to_string())?)
        }
        "password_delete" => {
            if core.lock.is_locked() {
                return Err("Browser sedang terkunci.".to_string());
            }
            let pid = payload["profileId"].as_str().unwrap_or_default();
            let id = payload["entryId"].as_str().unwrap_or_default();
            core.passwords.delete_entry(pid, id)?;
            Ok(json!({ "deleted": true }))
        }
        "password_mark_never" => {
            if core.lock.is_locked() {
                return Err("Browser sedang terkunci.".to_string());
            }
            let pid = payload["profileId"].as_str().unwrap_or_default();
            let origin = payload["origin"].as_str().unwrap_or_default();
            core.passwords.mark_origin_never_save(pid, origin)?;
            Ok(json!({ "marked": true }))
        }
        "password_clear_never" => {
            if core.lock.is_locked() {
                return Err("Browser sedang terkunci.".to_string());
            }
            let pid = payload["profileId"].as_str().unwrap_or_default();
            core.passwords.clear_never_origins(pid)?;
            Ok(json!({ "cleared": true }))
        }
        "sound_get_state" => {
            let p = core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            let (vol, eff_muted) = p.effective_audio_state();
            Ok(json!({
                "volume": vol,
                "muted": p.sound_muted,
                "effectiveMuted": eff_muted,
            }))
        }
        "sound_set_volume" => {
            let mut p = core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(v) = payload["volume"].as_u64() {
                p.set_sound_volume(v.min(100) as u8);
            }
            if let Some(m) = payload["muted"].as_bool() {
                p.sound_muted = m;
            }
            let (vol, eff_muted) = p.effective_audio_state();
            let muted = p.sound_muted;
            save_preferences(&core.prefs_path, &p)?;
            Ok(json!({
                "volume": vol,
                "muted": muted,
                "effectiveMuted": eff_muted,
            }))
        }
            _ => unreachable!("handler group guard"),
        }
    };
    Some(run())
}