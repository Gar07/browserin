use super::*;
use serde_json::{json, Value};

pub(super) fn handle_misc(core: &CoreContext, op: &str, payload: &Value) -> Option<Result<Value, String>> {
    if !matches!(op, "workspace_create" | "workspace_delete" | "idle_sleep_candidates" | "downloads_list" | "downloads_target_dir" | "downloads_remove" | "downloads_clear_finished" | "torrent_list" | "torrent_add_magnet" | "torrent_pause" | "torrent_resume" | "torrent_remove" | "torrent_clear_finished") {
        return None;
    }
    let run = || -> Result<Value, String> {
        match op {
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
            _ => unreachable!("handler group guard"),
        }
    };
    Some(run())
}