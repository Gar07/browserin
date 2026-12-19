use super::*;
use serde_json::{json, Value};

pub(super) fn handle_profile(core: &CoreContext, op: &str, payload: &Value) -> Option<Result<Value, String>> {
    if !matches!(op, "profile_summaries" | "profile_create" | "profile_update" | "profile_set_dns" | "profile_set_default" | "profile_touch" | "profile_resolve_session" | "profile_delete_disk" | "profile_clear_closed_disk" | "ephemeral_cleanup_tab" | "profile_export_zip" | "profile_import_zip") {
        return None;
    }
    let run = || -> Result<Value, String> {
        match op {
        "profile_summaries" => {
            let open_tabs: Vec<TabEntry> =
                serde_json::from_value(payload["openTabs"].clone()).unwrap_or_default();
            let def = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
            let list = build_profile_summaries(
                &core.profiles_dir,
                &core.profiles_store_path,
                &core.profile_names_path,
                &open_tabs,
                def.as_deref(),
            );
            Ok(json!({
                "profiles": list,
                "colorPresets": PROFILE_COLOR_PRESETS,
                "ephemeralColor": EPHEMERAL_BADGE_COLOR,
            }))
        }
        "profile_create" => {
            let name = payload["name"].as_str().unwrap_or_default();
            let color = payload["color"].as_str();
            let default_url = payload["defaultUrl"].as_str();
            let rec = create_profile_record(
                &core.profiles_dir,
                &core.profiles_store_path,
                &core.profile_names_path,
                name,
                color,
                default_url,
            )?;
            Ok(serde_json::to_value(rec).map_err(|e| e.to_string())?)
        }
        "profile_update" => {
            let pid = payload["profileId"].as_str().unwrap_or_default();
            let name = payload["name"].as_str().unwrap_or_default();
            let color = payload["color"].as_str();
            let default_url = payload.get("defaultUrl").map(|v| v.as_str());
            let proxy_mode: Option<ProxyMode> = payload
                .get("proxyMode")
                .and_then(|v| serde_json::from_value(v.clone()).ok());
            let proxy_addr = payload["proxyAddress"].as_str().map(str::to_string);
            let rec = update_profile_record(
                &core.profiles_dir,
                &core.profiles_store_path,
                &core.profile_names_path,
                pid,
                name,
                color,
                default_url,
                proxy_mode,
                proxy_addr,
            )?;
            Ok(serde_json::to_value(rec).map_err(|e| e.to_string())?)
        }
        "profile_set_dns" => {
            let pid = payload["profileId"].as_str().unwrap_or_default();
            let mode: DnsMode = payload
                .get("dnsMode")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or(DnsMode::System);
            let template = payload["dnsTemplate"].as_str();
            let resolved = resolve_profile_dns_template(&mode, template)?;
            let updated = update_profile_dns_record(
                &core.profiles_dir,
                &core.profiles_store_path,
                &core.profile_names_path,
                pid,
                mode,
                template,
            )?;
            Ok(json!({
                "profile": updated,
                "resolvedTemplate": resolved,
            }))
        }
        "profile_set_default" => {
            let pid = payload["profileId"].as_str().filter(|s| !s.is_empty());
            let records = set_default_profile_record(
                &core.profiles_dir,
                &core.profiles_store_path,
                &core.profile_names_path,
                pid,
            )?;
            let mut prefs = core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            prefs.default_profile = pid.map(str::to_string);
            let _ = save_preferences(&core.prefs_path, &prefs);
            Ok(json!({ "profiles": records }))
        }
        "profile_touch" => {
            if let Some(pid) = payload["profileId"].as_str() {
                touch_profile_last_used(&core.profiles_store_path, pid);
            }
            Ok(json!({}))
        }
        "profile_resolve_session" => {
            let is_eph = payload["isEphemeral"].as_bool().unwrap_or(false);
            if is_eph {
                let tab_id = payload["tabId"].as_str().unwrap_or("eph");
                let dir = core.ephemeral_dir.join(sanitize_profile_key(tab_id));
                let _ = std::fs::create_dir_all(&dir);
                return Ok(json!({
                    "profileId": format!("ephemeral-{tab_id}"),
                    "displayName": "Ephemeral",
                    "color": EPHEMERAL_BADGE_COLOR,
                    "dataDir": dir.display().to_string(),
                    "proxyUrl": Value::Null,
                }));
            }
            let key = payload["profileKey"].as_str().unwrap_or_default();
            let rec = match find_profile_record(
                &core.profiles_dir,
                &core.profiles_store_path,
                &core.profile_names_path,
                key,
            ) {
                Some(r) => r,
                None => create_profile_record(
                    &core.profiles_dir,
                    &core.profiles_store_path,
                    &core.profile_names_path,
                    key,
                    None,
                    None,
                )?,
            };
            let dir = profile_data_dir(&core.profiles_dir, &rec.id);
            let _ = std::fs::create_dir_all(&dir);
            let proxy = build_profile_proxy_url(&rec.proxy_mode, rec.proxy_address.as_deref())?
                .map(|u| u.to_string());
            touch_profile_last_used(&core.profiles_store_path, &rec.id);
            Ok(json!({
                "profileId": rec.id,
                "displayName": rec.name,
                "color": rec.color,
                "dataDir": dir.display().to_string(),
                "proxyUrl": proxy,
                "defaultUrl": rec.default_url,
                "dnsMode": rec.dns_mode,
                "dnsTemplate": rec.dns_template,
            }))
        }
        "profile_delete_disk" => {
            let pid = sanitize_profile_key(payload["profileId"].as_str().unwrap_or_default());
            let dir = profile_data_dir(&core.profiles_dir, &pid);
            delete_dir_with_retry(&dir, 15, Duration::from_millis(120))?;
            remove_profile_record(&core.profiles_store_path, &pid)?;
            core.history.remove_profile(&pid);
            core.passwords.remove_profile(&pid);
            core.torrents.remove_profile_tasks(&pid);
            let mut prefs = core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            if prefs
                .default_profile
                .as_deref()
                .map(sanitize_profile_key)
                .as_deref()
                == Some(pid.as_str())
            {
                prefs.default_profile = None;
                let _ = save_preferences(&core.prefs_path, &prefs);
            }
            Ok(json!({ "deleted": true }))
        }
        "profile_clear_closed_disk" => {
            let pid = sanitize_profile_key(payload["profileId"].as_str().unwrap_or_default());
            let clear_disk = payload["clearDisk"].as_bool().unwrap_or(true);
            if clear_disk {
                clear_closed_profile_disk_data(&profile_data_dir(&core.profiles_dir, &pid))?;
            }
            core.history.clear(&pid, ClearRange::All, now_ms());
            core.history.flush_dirty();
            Ok(json!({ "cleared": true }))
        }
        "ephemeral_cleanup_tab" => {
            if let Some(tab_id) = payload["tabId"].as_str() {
                let dir = core.ephemeral_dir.join(sanitize_profile_key(tab_id));
                let _ = delete_dir_with_retry(&dir, 5, Duration::from_millis(80));
            }
            Ok(json!({}))
        }
        "profile_export_zip" => {
            let pid = sanitize_profile_key(payload["profileId"].as_str().unwrap_or_default());
            let dest = PathBuf::from(payload["destZip"].as_str().unwrap_or_default());
            // Audit item 5: exports are passphrase-encrypted; the caller
            // must supply `passphrase` (min. 10 chars, enforced in core).
            let passphrase = payload["passphrase"]
                .as_str()
                .ok_or_else(|| "Passphrase ekspor wajib diisi.".to_string())?;
            let rec = find_profile_record(
                &core.profiles_dir,
                &core.profiles_store_path,
                &core.profile_names_path,
                &pid,
            )
            .ok_or_else(|| "Profil tidak ditemukan".to_string())?;
            export_profile_dir_to_zip(
                &rec,
                &profile_data_dir(&core.profiles_dir, &rec.id),
                &dest,
                passphrase,
            )?;
            Ok(json!({ "exported": true }))
        }
        "profile_import_zip" => {
            let src = PathBuf::from(payload["srcZip"].as_str().unwrap_or_default());
            let rec = import_profile_archive_to_dir(
                &core.profiles_dir,
                &core.profiles_store_path,
                &core.profile_names_path,
                &src,
                payload["passphrase"].as_str(),
            )?;
            Ok(serde_json::to_value(rec).map_err(|e| e.to_string())?)
        }
            _ => unreachable!("handler group guard"),
        }
    };
    Some(run())
}