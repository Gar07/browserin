use super::*;
use serde_json::{json, Value};

pub(super) fn handle_history(core: &CoreContext, op: &str, payload: &Value) -> Option<Result<Value, String>> {
    if !matches!(op, "omnibox_suggest" | "history_record_visit" | "history_update_title" | "history_update_favicon" | "history_list" | "history_delete" | "history_clear" | "history_flush") {
        return None;
    }
    let run = || -> Result<Value, String> {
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
            _ => unreachable!("handler group guard"),
        }
    };
    Some(run())
}