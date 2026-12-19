//! C-ABI JSON bridge exposing `roletab_core` capabilities to native OS UI shells (Windows WPF, macOS Swift).

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::adblock::{add_whitelist, remove_whitelist, toggle_site_whitelist};
use crate::downloads::{resolve_download_target_dir, resolve_unique_download_path};
use crate::history::ClearRange;
use crate::omnibox::{build_suggestions_with_bookmarks, normalize_address_input};
use crate::passwords::{
    build_autofill_script, build_login_capture_script, should_prompt_password_save,
};
use crate::profile::{
    build_profile_proxy_url, build_profile_summaries, clear_closed_profile_disk_data,
    create_profile_record, delete_dir_with_retry, find_profile_record, profile_data_dir,
    remove_profile_record, resolve_profile_dns_template, sanitize_profile_key,
    set_default_profile_record, sync_profiles_store, touch_profile_last_used,
    update_profile_dns_record, update_profile_record, DnsMode, EPHEMERAL_BADGE_COLOR,
    PROFILE_COLOR_PRESETS, ProxyMode,
};
use crate::profile_transfer::{
    export_profile_dir_to_zip, import_profile_archive_to_dir,
};
use crate::runtime_check::{validate_webview2_version, MIN_WEBVIEW2_MAJOR};
use crate::state::{
    compute_dedup_memory_mb, compute_idle_sleep_candidates, feature_allowed_in_mode,
    filter_dev_tools, save_preferences, AppMode, AppPreferences, CoreContext, DevFeature,
    DownloadEntry, TabEntry,
};
use crate::updater::evaluate_github_release;
use crate::workspace::{
    create_workspace_preset, delete_workspace_preset, load_workspaces, specs_from_open_tabs,
};

static CORE: OnceLock<CoreContext> = OnceLock::new();

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RequestEnvelope {
    op: String,
    #[serde(default)]
    payload: Value,
}

fn require_core<'a>() -> Result<&'a CoreContext, String> {
    CORE.get()
        .ok_or_else(|| "RoleTab Core belum diinisialisasi".to_string())
}

fn default_startup_profile(core: &CoreContext) -> (String, bool) {
    let def = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
    let records = sync_profiles_store(
        &core.profiles_dir,
        &core.profiles_store_path,
        &core.profile_names_path,
        def.as_deref(),
    );
    if let Some(d) = records.iter().find(|r| r.is_default) {
        return (d.id.clone(), false);
    }
    if let Some(first) = records.into_iter().next() {
        (first.id, false)
    } else {
        ("ephemeral".to_string(), true)
    }
}

fn dispatch_stateless(op: &str, payload: &Value) -> Option<Result<Value, String>> {
    match op {
        "normalize_address" => {
            let raw = payload["raw"].as_str().unwrap_or_default();
            Some(normalize_address_input(raw).map(|u| json!({ "url": u.to_string() })))
        }
        "dedup_memory_mb" => {
            let tabs: Vec<TabEntry> =
                serde_json::from_value(payload["tabs"].clone()).unwrap_or_default();
            Some(Ok(json!({ "totalMb": compute_dedup_memory_mb(&tabs) })))
        }
        "updater_evaluate_release" => {
            let current = payload["currentVersion"]
                .as_str()
                .unwrap_or(env!("CARGO_PKG_VERSION"));
            let json_str = payload["releaseJson"].as_str().unwrap_or_default();
            let res = evaluate_github_release(current, json_str);
            Some(serde_json::to_value(res).map_err(|e| e.to_string()))
        }
        "validate_webview2" => {
            let ver = payload["version"].as_str().unwrap_or_default();
            Some(validate_webview2_version(ver, MIN_WEBVIEW2_MAJOR).map(|major| json!({ "major": major })))
        }
        "password_capture_script" => {
            let bridge = payload["postMessageJs"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("function(){}");
            Some(Ok(json!({ "script": build_login_capture_script(bridge) })))
        }
        "password_autofill_script" => {
            let origin = payload["origin"].as_str().unwrap_or_default();
            let user = payload["username"].as_str().unwrap_or_default();
            let pass = payload["password"].as_str().unwrap_or_default();
            Some(Ok(json!({ "script": build_autofill_script(origin, user, pass) })))
        }
        _ => None,
    }
}

pub fn dispatch_on_context(core: &CoreContext, op: &str, payload: Value) -> Result<Value, String> {
    if let Some(res) = dispatch_stateless(op, &payload) {
        return res;
    }
    match op {
        "omnibox_suggest" => {
            let pid = payload["profileId"].as_str().unwrap_or_default();
            let is_eph = payload["isEphemeral"].as_bool().unwrap_or(false);
            let query = payload["query"].as_str().unwrap_or_default();
            let limit = payload["limit"].as_u64().unwrap_or(7).clamp(1, 20) as usize;
            let bookmarks = if query.trim().is_empty() {
                Vec::new()
            } else {
                let bm_pid = if is_eph || pid.is_empty() { None } else { Some(pid) };
                core.bookmarks.search_suggestions(bm_pid, is_eph, query, 4)
            };
            let history = if is_eph || pid.is_empty() {
                Vec::new()
            } else {
                core.history.search(pid, query, limit, now_ms())
            };
            Ok(json!({ "items": build_suggestions_with_bookmarks(query, bookmarks, history) }))
        }
        "history_record_visit" => {
            let save_enabled = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).save_history;
            let is_eph = payload["isEphemeral"].as_bool().unwrap_or(false);
            let pid = payload["profileId"].as_str().unwrap_or_default();
            let url = payload["url"].as_str().unwrap_or_default();
            let title = payload["title"].as_str().unwrap_or_default();
            if save_enabled && !is_eph && !pid.is_empty() {
                core.history.record_visit(pid, url, title, now_ms());
            }
            Ok(json!({}))
        }
        "history_update_title" => {
            let save_enabled = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).save_history;
            let is_eph = payload["isEphemeral"].as_bool().unwrap_or(false);
            let pid = payload["profileId"].as_str().unwrap_or_default();
            let url = payload["url"].as_str().unwrap_or_default();
            let title = payload["title"].as_str().unwrap_or_default();
            if save_enabled && !is_eph && !pid.is_empty() {
                core.history.update_title(pid, url, title, now_ms());
            }
            Ok(json!({}))
        }
        "history_update_favicon" => {
            let save_enabled = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).save_history;
            let is_eph = payload["isEphemeral"].as_bool().unwrap_or(false);
            let pid = payload["profileId"].as_str().unwrap_or_default();
            let url = payload["url"].as_str().unwrap_or_default();
            let fav = payload["faviconUrl"].as_str().unwrap_or_default();
            if save_enabled && !is_eph && !pid.is_empty() && !fav.is_empty() {
                core.history.update_favicon(pid, url, fav, now_ms());
            }
            Ok(json!({}))
        }
        "history_list" => {
            let pid = payload["profileId"].as_str().unwrap_or_default();
            let is_eph = payload["isEphemeral"].as_bool().unwrap_or(false);
            let query = payload["query"].as_str().unwrap_or_default();
            let offset = payload["offset"].as_u64().unwrap_or(0) as usize;
            let limit = payload["limit"].as_u64().unwrap_or(100).clamp(1, 500) as usize;
            let entries = if is_eph || pid.is_empty() {
                Vec::new()
            } else {
                core.history.list(pid, query, offset, limit, now_ms())
            };
            Ok(json!({ "entries": entries }))
        }
        "history_delete" => {
            let pid = payload["profileId"].as_str().unwrap_or_default();
            let url = payload["url"].as_str().unwrap_or_default();
            let removed = if pid.is_empty() {
                false
            } else {
                core.history.delete(pid, url, now_ms())
            };
            Ok(json!({ "removed": removed }))
        }
        "history_clear" => {
            let pid = payload["profileId"].as_str().unwrap_or_default();
            let range: ClearRange = serde_json::from_value(payload["range"].clone())
                .unwrap_or(ClearRange::All);
            if !pid.is_empty() {
                core.history.clear(pid, range, now_ms());
                core.history.flush_dirty();
            }
            Ok(json!({}))
        }
        "history_flush" => {
            core.history.flush_dirty();
            Ok(json!({}))
        }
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
        "prefs_get" => {
            let prefs = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).clone();
            Ok(serde_json::to_value(prefs).map_err(|e| e.to_string())?)
        }
        "prefs_save" => {
            let next: AppPreferences =
                serde_json::from_value(payload).map_err(|e| e.to_string())?;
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
        "app_get_mode" => {
            let mode = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).app_mode;
            Ok(json!({ "mode": mode }))
        }
        "app_set_mode" => {
            let raw = payload["mode"].as_str().unwrap_or_default().trim().to_ascii_lowercase();
            let next = match raw.as_str() {
                "casual" => AppMode::Casual,
                "developer" => AppMode::Developer,
                _ => return Err("Mode aplikasi tidak valid (gunakan casual atau developer).".to_string()),
            };
            let mut p = core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            p.app_mode = next;
            save_preferences(&core.prefs_path, &p)?;
            Ok(json!({ "mode": next }))
        }
        "dev_tools_list" => {
            let mode = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).app_mode;
            let q = payload["query"].as_str().unwrap_or_default();
            Ok(json!({
                "mode": mode,
                "allowed": feature_allowed_in_mode(mode, DevFeature::DeveloperToolbox),
                "tools": filter_dev_tools(q),
            }))
        }
        "adblock_set_enabled" => {
            let mut p = core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(en) = payload["enabled"].as_bool() {
                p.adblock.enabled = en;
            }
            if let Some(cos) = payload["cosmeticEnabled"].as_bool() {
                p.adblock.cosmetic_enabled = cos;
            }
            if let Some(lvl) = payload["level"].as_str() {
                p.adblock.level = if lvl.eq_ignore_ascii_case("standard") {
                    crate::adblock::AdblockLevel::Standard
                } else {
                    crate::adblock::AdblockLevel::Aggressive
                };
            }
            let out = p.adblock.clone();
            save_preferences(&core.prefs_path, &p)?;
            Ok(serde_json::to_value(out).map_err(|e| e.to_string())?)
        }
        "adblock_toggle_whitelist" => {
            let raw = payload["domain"]
                .as_str()
                .or_else(|| payload["url"].as_str())
                .unwrap_or_default();
            let action = payload["action"].as_str().unwrap_or("toggle");
            let mut p = core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            let (domain, whitelisted) = match action {
                "add" => (add_whitelist(&mut p.adblock.whitelist, raw)?, true),
                "remove" => {
                    let removed = remove_whitelist(&mut p.adblock.whitelist, raw);
                    (raw.trim().to_ascii_lowercase(), !removed)
                }
                _ => toggle_site_whitelist(&mut p.adblock.whitelist, raw)?,
            };
            let list = p.adblock.whitelist.clone();
            save_preferences(&core.prefs_path, &p)?;
            Ok(json!({
                "domain": domain,
                "whitelisted": whitelisted,
                "whitelist": list,
            }))
        }
        "adblock_list_whitelist" => {
            let ab = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
            Ok(serde_json::to_value(ab).map_err(|e| e.to_string())?)
        }
        "adblock_get_tab_stats" => {
            let tab_id = payload["tabId"].as_str().unwrap_or_default();
            let url = payload["url"].as_str().unwrap_or_default();
            let ab = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
            let stats = core.adblock.tab_stats(tab_id, url, &ab);
            Ok(json!({
                "tabId": stats.tab_id,
                "host": stats.host,
                "blockedCount": stats.blocked_count,
                "whitelisted": stats.whitelisted,
                "sessionBlocked": core.adblock.session_blocked_total(),
            }))
        }
        "adblock_check_url" => {
            let tab_id = payload["tabId"].as_str().unwrap_or_default();
            let req_url = payload["requestUrl"].as_str().unwrap_or_default();
            let src_url = payload["sourceUrl"].as_str().unwrap_or_default();
            let rtype = payload["resourceType"].as_str().unwrap_or("other");
            let ab = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).adblock.clone();
            let res = core.adblock.should_block_request(&ab, tab_id, req_url, src_url, rtype);
            Ok(serde_json::to_value(res).map_err(|e| e.to_string())?)
        }
        "lock_get_status" => {
            let now_secs = now_ms() / 1000;
            let st = core.lock.status(now_secs);
            let mins = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).auto_lock_minutes;
            Ok(json!({
                "enabled": st.enabled,
                "locked": st.locked,
                "failedAttempts": st.failed_attempts,
                "remainingLockoutSecs": st.remaining_lockout_secs,
                "autoLockMinutes": mins,
                "vaultFormat": core.passwords.vault_format_label(),
            }))
        }
        "lock_setup" => {
            let pw = payload["password"].as_str().unwrap_or_default();
            let confirm = payload["confirmPassword"].as_str().unwrap_or(pw);
            let now_secs = now_ms() / 1000;
            core.lock.setup_password(pw, confirm, now_secs)?;
            Ok(serde_json::to_value(core.lock.status(now_secs)).map_err(|e| e.to_string())?)
        }
        "lock_unlock" => {
            let pw = payload["password"].as_str().unwrap_or_default();
            let now_secs = now_ms() / 1000;
            core.lock.verify_and_unlock(pw, now_secs)?;
            Ok(serde_json::to_value(core.lock.status(now_secs)).map_err(|e| e.to_string())?)
        }
        "lock_now" => {
            let locked = core.lock.lock();
            if locked {
                core.passwords.clear_memory_cache();
            }
            let now_secs = now_ms() / 1000;
            Ok(serde_json::to_value(core.lock.status(now_secs)).map_err(|e| e.to_string())?)
        }
        "lock_change" => {
            let old_pw = payload["oldPassword"].as_str().unwrap_or_default();
            let new_pw = payload["newPassword"].as_str().unwrap_or_default();
            let confirm = payload["confirmPassword"].as_str().unwrap_or(new_pw);
            let now_secs = now_ms() / 1000;
            core.lock
                .change_password(old_pw, new_pw, confirm, now_secs)?;
            Ok(serde_json::to_value(core.lock.status(now_secs)).map_err(|e| e.to_string())?)
        }
        "lock_disable" => {
            let old_pw = payload["oldPassword"].as_str().unwrap_or_default();
            let now_secs = now_ms() / 1000;
            core.lock.disable_password(old_pw, now_secs)?;
            Ok(serde_json::to_value(core.lock.status(now_secs)).map_err(|e| e.to_string())?)
        }
        "lock_set_auto_minutes" => {
            let mins = payload["minutes"].as_u64().unwrap_or(0) as u32;
            let mut p = core.preferences.lock().unwrap_or_else(|e| e.into_inner());
            p.auto_lock_minutes = match mins {
                0 | 5 | 15 | 30 | 60 => mins,
                _ => 0,
            };
            let saved = p.auto_lock_minutes;
            save_preferences(&core.prefs_path, &p)?;
            Ok(json!({ "autoLockMinutes": saved }))
        }
        "workspaces_list" => Ok(json!({
            "workspaces": load_workspaces(&core.workspaces_path),
        })),
        "workspace_create" => {
            let name = payload["name"].as_str().unwrap_or_default();
            let accent = payload["accentColor"].as_str().map(str::to_string);
            let open_tabs: Vec<TabEntry> =
                serde_json::from_value(payload["openTabs"].clone()).unwrap_or_default();
            let specs = specs_from_open_tabs(&open_tabs);
            let created = create_workspace_preset(&core.workspaces_path, name, specs, accent)?;
            Ok(serde_json::to_value(created).map_err(|e| e.to_string())?)
        }
        "workspace_delete" => {
            let id = payload["workspaceId"].as_str().unwrap_or_default();
            delete_workspace_preset(&core.workspaces_path, id)?;
            Ok(json!({ "deleted": true }))
        }
        "idle_sleep_candidates" => {
            let tabs: Vec<TabEntry> =
                serde_json::from_value(payload["tabs"].clone()).unwrap_or_default();
            let active_ids: Vec<String> =
                serde_json::from_value(payload["activeTabIds"].clone()).unwrap_or_default();
            let downloads: Vec<DownloadEntry> =
                serde_json::from_value(payload["downloads"].clone()).unwrap_or_default();
            let now_secs = payload["nowSecs"].as_u64().unwrap_or(0);
            let mins = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).sleep_idle_minutes;
            let threshold = if mins == 0 {
                None
            } else {
                Some(u64::from(mins) * 60)
            };
            let ids = compute_idle_sleep_candidates(&tabs, &active_ids, &downloads, now_secs, threshold);
            Ok(json!({ "tabIds": ids }))
        }
        "downloads_list" => {
            Ok(json!({ "downloads": core.downloads.list() }))
        }
        "downloads_target_dir" => {
            let pname = payload["profileName"].as_str().unwrap_or("Default");
            let base = core.effective_downloads_dir();
            let group = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).group_downloads_by_profile;
            let resolved = crate::downloads::resolve_download_target_dir(&base, pname, group);
            Ok(json!({ "dir": resolved.display().to_string() }))
        }
        "downloads_remove" => {
            let id = payload["downloadId"].as_str().unwrap_or_default();
            core.downloads.remove_entry(id);
            Ok(json!({ "removed": true }))
        }
        "downloads_clear_finished" => {
            core.downloads.clear_finished();
            Ok(json!({ "cleared": true }))
        }
        "torrent_list" => {
            Ok(json!({ "torrents": core.torrents.snapshot_tasks() }))
        }
        "torrent_add_magnet" => {
            let uri = payload["uri"].as_str().unwrap_or_default();
            let pid = payload["profileId"].as_str().unwrap_or_default();
            let pname = payload["profileName"].as_str().unwrap_or("Default");
            let pcol = payload["profileColor"].as_str().unwrap_or("#64748b");
            let is_eph = payload["isEphemeral"].as_bool().unwrap_or(false);
            let base = core.effective_downloads_dir();
            let group = core.preferences.lock().unwrap_or_else(|e| e.into_inner()).group_downloads_by_profile;
            let target = resolve_download_target_dir(&base, pname, group);
            let task = core
                .torrents
                .add_magnet(uri, pid, pname, pcol, is_eph, &target)?;
            Ok(serde_json::to_value(task).map_err(|e| e.to_string())?)
        }
        "torrent_pause" => {
            let id = payload["torrentId"].as_str().unwrap_or_default();
            Ok(json!({ "paused": core.torrents.pause_task(id) }))
        }
        "torrent_resume" => {
            let id = payload["torrentId"].as_str().unwrap_or_default();
            core.torrents.resume_task(id)?;
            Ok(json!({ "resumed": true }))
        }
        "torrent_remove" => {
            let id = payload["torrentId"].as_str().unwrap_or_default();
            let del = payload["deleteFiles"].as_bool().unwrap_or(false);
            Ok(json!({ "removed": core.torrents.remove_task(id, del) }))
        }
        "torrent_clear_finished" => {
            let cleared = core.torrents.clear_finished();
            Ok(json!({ "cleared": cleared }))
        }
        _ => Err(format!("Operasi core tidak dikenal: {op}")),
    }
}

fn dispatch_json(req_str: &str) -> Result<Value, String> {
    let env: RequestEnvelope = serde_json::from_str(req_str).map_err(|e| e.to_string())?;
    if env.op == "init" {
        let p = &env.payload;
        let ctx = CORE.get_or_init(|| {
            CoreContext::new(
                PathBuf::from(p["profilesDir"].as_str().unwrap_or_default()),
                PathBuf::from(p["ephemeralDir"].as_str().unwrap_or_default()),
                PathBuf::from(p["downloadsDir"].as_str().unwrap_or_default()),
                PathBuf::from(p["prefsPath"].as_str().unwrap_or_default()),
                PathBuf::from(p["profilesStorePath"].as_str().unwrap_or_default()),
                PathBuf::from(p["profileNamesPath"].as_str().unwrap_or_default()),
            )
        });
        let prefs = ctx.preferences.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let profiles = sync_profiles_store(
            &ctx.profiles_dir,
            &ctx.profiles_store_path,
            &ctx.profile_names_path,
            prefs.default_profile.as_deref(),
        );
        let (startup_id, startup_eph) = default_startup_profile(ctx);
        return Ok(json!({
            "coreVersion": env!("CARGO_PKG_VERSION"),
            "preferences": prefs,
            "profiles": profiles,
            "colorPresets": PROFILE_COLOR_PRESETS,
            "ephemeralColor": EPHEMERAL_BADGE_COLOR,
            "workspaces": load_workspaces(&ctx.workspaces_path),
            "startupProfileId": startup_id,
            "startupEphemeral": startup_eph,
        }));
    }
    if let Some(res) = dispatch_stateless(&env.op, &env.payload) {
        return res;
    }
    let core = require_core()?;
    dispatch_on_context(core, &env.op, env.payload)
}

/// Dispatches a UTF-8 JSON request (`{"op": "...", "payload": ...}`) and returns a newly allocated
/// UTF-8 JSON C-string (`{"ok": true, "data": ...}` or `{"ok": false, "error": "..."}`).
/// Caller MUST free the returned pointer with `roletab_core_free`.
///
/// # Safety
/// `req_json` must be null or must point to a valid NUL-terminated C string
/// that remains valid for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn roletab_core_dispatch(req_json: *const c_char) -> *mut c_char {
    let reply = if req_json.is_null() {
        json!({ "ok": false, "error": "Null JSON pointer" })
    } else {
        match CStr::from_ptr(req_json).to_str() {
            Ok(s) => match dispatch_json(s) {
                Ok(data) => json!({ "ok": true, "data": data }),
                Err(err) => json!({ "ok": false, "error": err }),
            },
            Err(err) => json!({ "ok": false, "error": format!("Invalid UTF-8: {err}") }),
        }
    };
    let text = serde_json::to_string(&reply)
        .unwrap_or_else(|_| r#"{"ok":false,"error":"serialization failed"}"#.into());
    CString::new(text)
        .unwrap_or_else(|_| CString::new(r#"{"ok":false,"error":"interior nul"}"#).unwrap())
        .into_raw()
}

/// Frees a C-string returned by `roletab_core_dispatch`.
///
/// # Safety
/// `ptr` must be null or a pointer previously returned by
/// `roletab_core_dispatch` that has not been freed yet.
#[no_mangle]
pub unsafe extern "C" fn roletab_core_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(CString::from_raw(ptr));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn test_context() -> (PathBuf, CoreContext) {
        let base = std::env::temp_dir().join(format!("roletab_ffi_{}", Uuid::new_v4().simple()));
        let ctx = CoreContext::new(
            base.join("profiles"),
            base.join("ephemeral"),
            base.join("downloads"),
            base.join("preferences.json"),
            base.join("profiles.json"),
            base.join("profile_names.json"),
        );
        (base, ctx)
    }

    #[test]
    fn dispatches_profile_history_omnibox_and_cleanup_cleanly() {
        let (base, ctx) = test_context();

        let p1 = dispatch_on_context(&ctx, "profile_create", json!({ "name": "Admin" })).unwrap();
        let pid1 = p1["id"].as_str().unwrap().to_string();
        let p2 = dispatch_on_context(&ctx, "profile_create", json!({ "name": "User" })).unwrap();
        let pid2 = p2["id"].as_str().unwrap().to_string();

        dispatch_on_context(
            &ctx,
            "history_record_visit",
            json!({ "profileId": pid1, "isEphemeral": false, "url": "https://admin.internal/panel", "title": "Admin Panel" }),
        )
        .unwrap();
        dispatch_on_context(
            &ctx,
            "history_record_visit",
            json!({ "profileId": "eph", "isEphemeral": true, "url": "https://secret.test/", "title": "Secret" }),
        )
        .unwrap();

        let sug1 = dispatch_on_context(
            &ctx,
            "omnibox_suggest",
            json!({ "profileId": pid1, "isEphemeral": false, "query": "admin", "limit": 7 }),
        )
        .unwrap();
        assert_eq!(sug1["items"].as_array().unwrap().len(), 2);

        let sug2 = dispatch_on_context(
            &ctx,
            "omnibox_suggest",
            json!({ "profileId": pid2, "isEphemeral": false, "query": "admin", "limit": 7 }),
        )
        .unwrap();
        // User profile only sees search row ("admin"), never Admin's history
        assert_eq!(sug2["items"].as_array().unwrap().len(), 1);
        assert_eq!(sug2["items"][0]["kind"], "search");

        let kw = dispatch_on_context(
            &ctx,
            "normalize_address",
            json!({ "raw": "harga laptop" }),
        )
        .unwrap();
        assert_eq!(kw["url"], "https://www.google.com/search?q=harga+laptop");

        dispatch_on_context(&ctx, "profile_delete_disk", json!({ "profileId": pid1 })).unwrap();
        assert!(dispatch_on_context(
            &ctx,
            "history_list",
            json!({ "profileId": pid1, "query": "", "offset": 0, "limit": 20 }),
        )
        .unwrap()["entries"]
            .as_array()
            .unwrap()
            .is_empty());

        assert!(dispatch_json(r#"{"op":"validate_webview2","payload":{"version":"131.0.2903.0"}}"#).is_ok());

        // Verify per-profile DNS & Password Vault FFI roundtrip + delete cleanup
        let dns = dispatch_on_context(
            &ctx,
            "profile_set_dns",
            json!({ "profileId": pid2, "dnsMode": "cloudflare" }),
        )
        .unwrap();
        assert_eq!(dns["resolvedTemplate"], "https://cloudflare-dns.com/dns-query");

        let prompt_before = dispatch_on_context(
            &ctx,
            "password_should_prompt",
            json!({ "profileId": pid2, "isEphemeral": false, "origin": "https://portal.test/login", "username": "qa", "password": "secret" }),
        )
        .unwrap();
        assert_eq!(prompt_before["shouldPrompt"], true);

        let saved = dispatch_on_context(
            &ctx,
            "password_upsert",
            json!({ "profileId": pid2, "origin": "https://portal.test/login", "username": "qa", "password": "secret" }),
        )
        .unwrap();
        let entry_id = saved["id"].as_str().unwrap().to_string();
        let list = dispatch_on_context(
            &ctx,
            "password_list",
            json!({ "profileId": pid2 }),
        )
        .unwrap();
        assert_eq!(list["entries"].as_array().unwrap().len(), 1);
        assert_eq!(list["entries"][0]["id"], entry_id);

        dispatch_on_context(&ctx, "profile_delete_disk", json!({ "profileId": pid2 })).unwrap();
        let list_after_del = dispatch_on_context(
            &ctx,
            "password_list",
            json!({ "profileId": pid2 }),
        )
        .unwrap();
        assert!(list_after_del["entries"].as_array().unwrap().is_empty());

        let cap = dispatch_json(r#"{"op":"password_capture_script","payload":{"postMessageJs":"fn"}}"#).unwrap();
        assert!(cap["script"].as_str().unwrap().contains("roletab_login_capture"));

        let ddir = dispatch_on_context(
            &ctx,
            "downloads_target_dir",
            json!({ "profileName": "QA:Adm" }),
        )
        .unwrap();
        assert!(!ddir["dir"].as_str().unwrap().is_empty());
        assert!(dispatch_on_context(&ctx, "downloads_list", json!({})).is_ok());

        let t_list = dispatch_on_context(&ctx, "torrent_list", json!({})).unwrap();
        assert!(t_list["torrents"].as_array().unwrap().is_empty());
        assert!(dispatch_on_context(
            &ctx,
            "torrent_add_magnet",
            json!({ "uri": "https://not-a-magnet.test/file.iso" })
        )
        .is_err());

        // Universal sound volume & mute persistence
        let snd = dispatch_on_context(
            &ctx,
            "sound_set_volume",
            json!({ "volume": 35, "muted": true }),
        )
        .unwrap();
        assert_eq!(snd["volume"], 35);
        assert_eq!(snd["muted"], true);
        assert_eq!(snd["effectiveMuted"], true);

        // Default vault encryption works before browser lock is enabled, and lock gates vault access
        let p3 = dispatch_on_context(&ctx, "profile_create", json!({ "name": "Ops" })).unwrap();
        let pid3 = p3["id"].as_str().unwrap().to_string();
        dispatch_on_context(
            &ctx,
            "password_upsert",
            json!({ "profileId": pid3, "origin": "https://ops.test", "username": "op", "password": "secret-ops" }),
        )
        .unwrap();
        dispatch_on_context(
            &ctx,
            "lock_setup",
            json!({ "password": "MasterLock123!", "confirmPassword": "MasterLock123!" }),
        )
        .unwrap();
        dispatch_on_context(&ctx, "lock_now", json!({})).unwrap();
        assert!(dispatch_on_context(&ctx, "password_list", json!({ "profileId": pid3 })).is_err());
        assert_eq!(
            dispatch_on_context(&ctx, "password_should_prompt", json!({ "profileId": pid3, "isEphemeral": false, "origin": "https://x.test", "username": "u", "password": "p" }))
                .unwrap()["shouldPrompt"],
            false
        );
        dispatch_on_context(&ctx, "lock_unlock", json!({ "password": "MasterLock123!" })).unwrap();
        let ops_pw = dispatch_on_context(&ctx, "password_list", json!({ "profileId": pid3 })).unwrap();
        assert_eq!(ops_pw["entries"].as_array().unwrap().len(), 1);
        dispatch_on_context(&ctx, "lock_disable", json!({ "oldPassword": "MasterLock123!" })).unwrap();
        // Disabling browser lock never deletes default-encrypted saved passwords
        let ops_after = dispatch_on_context(&ctx, "password_list", json!({ "profileId": pid3 })).unwrap();
        assert_eq!(ops_after["entries"].as_array().unwrap().len(), 1);

        // AppMode gating + Developer Toolbox catalog via FFI
        let m0 = dispatch_on_context(&ctx, "app_get_mode", json!({})).unwrap();
        assert_eq!(m0["mode"], "casual");
        let list_cas = dispatch_on_context(&ctx, "dev_tools_list", json!({})).unwrap();
        assert_eq!(list_cas["allowed"], false);
        let m1 = dispatch_on_context(&ctx, "app_set_mode", json!({ "mode": "developer" })).unwrap();
        assert_eq!(m1["mode"], "developer");
        let list_dev = dispatch_on_context(&ctx, "dev_tools_list", json!({ "query": "dual" })).unwrap();
        assert_eq!(list_dev["allowed"], true);
        assert_eq!(list_dev["tools"].as_array().unwrap().len(), 1);
        assert!(dispatch_on_context(&ctx, "app_set_mode", json!({ "mode": "invalid" })).is_err());
        let m2 = dispatch_on_context(&ctx, "app_set_mode", json!({ "mode": "casual" })).unwrap();
        assert_eq!(m2["mode"], "casual");

        // Ad Blocker FFI checks, whitelist toggle, and stats
        let ab_chk = dispatch_on_context(
            &ctx,
            "adblock_check_url",
            json!({
                "tabId": "t_ab",
                "requestUrl": "https://doubleclick.net/ads.js",
                "sourceUrl": "https://news.example.com/",
                "resourceType": "script"
            }),
        )
        .unwrap();
        assert_eq!(ab_chk["blocked"], true);
        let ab_st = dispatch_on_context(
            &ctx,
            "adblock_get_tab_stats",
            json!({ "tabId": "t_ab", "url": "https://news.example.com/" }),
        )
        .unwrap();
        assert_eq!(ab_st["blockedCount"], 1);
        let wl = dispatch_on_context(
            &ctx,
            "adblock_toggle_whitelist",
            json!({ "url": "https://news.example.com/article" }),
        )
        .unwrap();
        assert_eq!(wl["whitelisted"], true);
        let ab_after_wl = dispatch_on_context(
            &ctx,
            "adblock_check_url",
            json!({
                "tabId": "t_ab",
                "requestUrl": "https://doubleclick.net/ads.js",
                "sourceUrl": "https://news.example.com/",
                "resourceType": "script"
            }),
        )
        .unwrap();
        assert_eq!(ab_after_wl["blocked"], false);
        dispatch_on_context(&ctx, "adblock_set_enabled", json!({ "enabled": false, "cosmeticEnabled": false })).unwrap();
        let ab_list = dispatch_on_context(&ctx, "adblock_list_whitelist", json!({})).unwrap();
        assert_eq!(ab_list["enabled"], false);
        assert_eq!(ab_list["cosmeticEnabled"], false);

        let _ = std::fs::remove_dir_all(base);
    }
}
