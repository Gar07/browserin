use super::*;
use serde_json::{json, Value};

pub(super) fn handle_adblock(core: &CoreContext, op: &str, payload: &Value) -> Option<Result<Value, String>> {
    if !matches!(op, "app_get_mode" | "app_set_mode" | "casual" | "developer" | "dev_tools_list" | "adblock_set_enabled" | "adblock_toggle_whitelist" | "add" | "remove" | "adblock_list_whitelist" | "adblock_get_tab_stats" | "adblock_check_url") {
        return None;
    }
    let run = || -> Result<Value, String> {
        match op {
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
            _ => unreachable!("handler group guard"),
        }
    };
    Some(run())
}