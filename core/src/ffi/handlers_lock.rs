use super::*;
use serde_json::{json, Value};

pub(super) fn handle_lock(core: &CoreContext, op: &str, payload: &Value) -> Option<Result<Value, String>> {
    if !matches!(op, "lock_get_status" | "lock_setup" | "lock_unlock" | "lock_now" | "lock_change" | "lock_disable" | "lock_set_auto_minutes" | "workspaces_list") {
        return None;
    }
    let run = || -> Result<Value, String> {
        match op {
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
            _ => unreachable!("handler group guard"),
        }
    };
    Some(run())
}