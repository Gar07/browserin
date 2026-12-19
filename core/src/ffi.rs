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


mod handlers_history;
mod handlers_profile;
mod handlers_prefs;
mod handlers_adblock;
mod handlers_lock;
mod handlers_misc;
#[cfg(test)]
mod tests;

pub fn dispatch_on_context(core: &CoreContext, op: &str, payload: Value) -> Result<Value, String> {
    if let Some(res) = dispatch_stateless(op, &payload) {
        return res;
    }
    if let Some(v) = handlers_history::handle_history(core, op, &payload)? { return Ok(v); }
    if let Some(v) = handlers_profile::handle_profile(core, op, &payload)? { return Ok(v); }
    if let Some(v) = handlers_prefs::handle_prefs(core, op, &payload)? { return Ok(v); }
    if let Some(v) = handlers_adblock::handle_adblock(core, op, &payload)? { return Ok(v); }
    if let Some(v) = handlers_lock::handle_lock(core, op, &payload)? { return Ok(v); }
    if let Some(v) = handlers_misc::handle_misc(core, op, &payload)? { return Ok(v); }
    Err(format!("Operasi core tidak dikenal: {op}"))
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