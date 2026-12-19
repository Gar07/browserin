use super::*;

impl PasswordVaultManager {
    pub fn upsert_credential(
        &self,
        profile_id: &str,
        url_or_origin: &str,
        username: &str,
        password: &str,
        now_secs: u64,
    ) -> Result<SavedPasswordEntry, String> {
        let origin = normalize_manual_password_origin(url_or_origin)?;
        let user = username.trim();
        if user.is_empty() {
            return Err("Username / email wajib diisi".to_string());
        }
        if password.is_empty() {
            return Err("Kata sandi wajib diisi".to_string());
        }
        self.with_vault_mut(profile_id, |v, path, key| {
            let k = key.ok_or_else(|| "Kunci vault tidak tersedia.".to_string())?;
            v.never_origins.retain(|o| o != &origin);
            let entry = if let Some(existing) = v
                .entries
                .iter_mut()
                .find(|e| e.origin == origin && e.username == user)
            {
                existing.password = password.to_string();
                existing.updated_at = now_secs;
                existing.clone()
            } else {
                let item = SavedPasswordEntry {
                    id: Uuid::new_v4().simple().to_string(),
                    origin,
                    username: user.to_string(),
                    password: password.to_string(),
                    created_at: now_secs,
                    updated_at: now_secs,
                };
                v.entries.push(item.clone());
                item
            };
            save_vault(path, k, v)?;
            Ok(entry)
        })
    }

    pub fn delete_entry(&self, profile_id: &str, entry_id: &str) -> Result<(), String> {
        self.with_vault_mut(profile_id, |v, path, key| {
            let k = key.ok_or_else(|| "Kunci vault tidak tersedia.".to_string())?;
            let before = v.entries.len();
            v.entries.retain(|e| e.id != entry_id);
            if v.entries.len() != before {
                save_vault(path, k, v)?;
            }
            Ok(())
        })
    }

    pub fn clear_profile(&self, profile_id: &str) -> Result<(), String> {
        self.with_vault_mut(profile_id, |v, path, key| {
            let k = key.ok_or_else(|| "Kunci vault tidak tersedia.".to_string())?;
            v.entries.clear();
            v.never_origins.clear();
            save_vault(path, k, v)
        })
    }

    pub fn remove_profile(&self, profile_id: &str) {
        self.vaults.lock().unwrap_or_else(|e| e.into_inner()).remove(profile_id);
        self.load_errors.lock().unwrap_or_else(|e| e.into_inner()).remove(profile_id);
        let p = self.file_for(profile_id);
        if p.exists() {
            let _ = std::fs::remove_file(&p);
        }
        let bak = crate::persist::backup_path(&p);
        if bak.exists() {
            let _ = std::fs::remove_file(bak);
        }
    }
}

/// Decides whether a captured login submission should trigger a user confirmation prompt,
/// returning the normalized origin (`Some(origin)`) when prompting is allowed.
pub fn should_prompt_password_save(
    vault: &PasswordVaultManager,
    save_passwords_enabled: bool,
    is_ephemeral: bool,
    profile_id: &str,
    origin: &str,
    username: &str,
    password: &str,
) -> Option<String> {
    if !save_passwords_enabled || is_ephemeral || profile_id.trim().is_empty() {
        return None;
    }
    if username.trim().is_empty() || password.is_empty() {
        return None;
    }
    let norm = normalize_password_origin(origin)?;
    if vault.is_origin_never_saved(profile_id, &norm)
        || vault.has_exact_credential(profile_id, &norm, username, password)
    {
        return None;
    }
    Some(norm)
}
}

/// Builds a standard Web API script that captures form/SPA password submissions and delivers JSON
/// via `post_message_js` (e.g. `window.chrome.webview.postMessage` on Windows WebView2 or
/// `window.webkit.messageHandlers.roletab.postMessage` on macOS WKWebView).
pub fn build_login_capture_script(post_message_js: &str) -> String {
    format!(
        r#"(function(){{
if (window.__rtPwHooked) return;
window.__rtPwHooked = true;
if (location.protocol !== 'http:' && location.protocol !== 'https:') return;
var lastSig = '';
var lastTs = 0;
function findUserInput(pw, scope) {{
  var all = Array.prototype.slice.call((scope || document).querySelectorAll('input'));
  var idx = all.indexOf(pw);
  var limit = idx >= 0 ? idx : all.length;
  var fallback = null;
  for (var i = limit - 1; i >= 0; i--) {{
    var el = all[i];
    var t = (el.type || 'text').toLowerCase();
    if (t !== 'text' && t !== 'email' && t !== 'tel' && t !== '') continue;
    if (el.offsetParent === null || !el.value || !el.value.trim()) continue;
    var ac = (el.autocomplete || '').toLowerCase();
    var hint = ((el.name || '') + ' ' + (el.id || '')).toLowerCase();
    if (ac.indexOf('user') >= 0 || ac.indexOf('email') >= 0 || /user|email|login|account|akun|nik|nim/.test(hint)) {{
      return el.value.trim();
    }}
    if (!fallback) fallback = el.value.trim();
  }}
  return fallback || '';
}}
function tryEmit(scope) {{
  try {{
    var root = scope || document;
    var pws = root.querySelectorAll('input[type="password"]');
    var pw = null;
    for (var i = 0; i < pws.length; i++) {{
      if (pws[i].value && pws[i].value.length > 0 && pws[i].offsetParent !== null) {{ pw = pws[i]; break; }}
    }}
    if (!pw) {{
      var docPws = document.querySelectorAll('input[type="password"]');
      for (var j = 0; j < docPws.length; j++) {{
        if (docPws[j].value && docPws[j].value.length > 0) {{ pw = docPws[j]; break; }}
      }}
    }}
    if (!pw || !pw.value) return;
    var user = findUserInput(pw, pw.form || root);
    if (!user) return;
    var sig = location.origin + '|' + user + '|' + pw.value;
    var now = Date.now();
    if (sig === lastSig && now - lastTs < 1500) return;
    lastSig = sig;
    lastTs = now;
    var payload = JSON.stringify({{
      kind: 'roletab_login_capture',
      origin: location.origin,
      username: user,
      password: pw.value
    }});
    ({post_message_js})(payload);
  }} catch (e) {{}}
}}
document.addEventListener('submit', function(ev) {{ tryEmit(ev.target); }}, true);
document.addEventListener('click', function(ev) {{
  var btn = ev.target && ev.target.closest ? ev.target.closest('button, input[type="submit"], [role="button"]') : null;
  if (btn) tryEmit(btn.form || document);
}}, true);
document.addEventListener('keydown', function(ev) {{
  if (ev.key === 'Enter' && ev.target && ev.target.tagName === 'INPUT') {{
    tryEmit(ev.target.form || document);
  }}
}}, true);
}})();"#
    )
}

/// Builds a standard Web API autofill script strictly matching `expected_origin`.
pub fn build_autofill_script(expected_origin: &str, username: &str, password: &str) -> String {
    let origin_js = serde_json::to_string(expected_origin).unwrap_or_else(|_| "\"\"".into());
    let user_js = serde_json::to_string(username).unwrap_or_else(|_| "\"\"".into());
    let pass_js = serde_json::to_string(password).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"(function(){{
if (location.origin !== {origin_js}) return;
var pw = null;
var pws = document.querySelectorAll('input[type="password"]');
for (var i = 0; i < pws.length; i++) {{
  if (pws[i].offsetParent !== null && !pws[i].disabled && !pws[i].readOnly) {{ pw = pws[i]; break; }}
}}
if (!pw && pws.length > 0) pw = pws[0];
if (!pw) return;
var scope = pw.form || pw.closest('form, main, section, div') || document;
var cand = Array.prototype.slice.call(scope.querySelectorAll('input'));
var userEl = null;
var pwIdx = cand.indexOf(pw);
var limit = pwIdx >= 0 ? pwIdx : cand.length;
for (var j = limit - 1; j >= 0; j--) {{
  var el = cand[j];
  var t = (el.type || 'text').toLowerCase();
  if (t === 'text' || t === 'email' || t === 'tel' || t === '') {{
    if (el.offsetParent !== null && !el.disabled && !el.readOnly) {{ userEl = el; break; }}
  }}
}}
var setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
if (userEl) {{
  setter.call(userEl, {user_js});
  userEl.dispatchEvent(new Event('input', {{ bubbles: true }}));
  userEl.dispatchEvent(new Event('change', {{ bubbles: true }}));
}}
setter.call(pw, {pass_js});
pw.dispatchEvent(new Event('input', {{ bubbles: true }}));
pw.dispatchEvent(new Event('change', {{ bubbles: true }}));
}})();"#
    )
}