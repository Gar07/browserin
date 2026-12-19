use super::*;

/// Builds a portable DOM scroll-observer script (`throttled` + anti-echo guard) delivering
/// `{ kind: 'roletab_scroll_sync', pane, ratio }` through `post_message_js`.
pub fn build_scroll_hook_script(post_message_js: &str, pane: PaneRole) -> String {
    let tag_js = serde_json::to_string(pane.tag()).unwrap_or_else(|_| "\"desktop\"".into());
    format!(
        r#"(function(){{
window.__rtPaneRole = {tag_js};
if (window.__rtScrollHooked) return;
window.__rtScrollHooked = true;
if (location.protocol !== 'http:' && location.protocol !== 'https:') return;
var queued = false;
window.addEventListener('scroll', function() {{
  if (Date.now() - (window.__rtScrollSuppressedAt || 0) < 120) return;
  if (queued) return;
  queued = true;
  requestAnimationFrame(function() {{
    queued = false;
    var doc = document.documentElement || document.body;
    var maxY = Math.max(1, (doc ? doc.scrollHeight : 0) - window.innerHeight);
    var ratio = Math.min(1, Math.max(0, window.scrollY / maxY));
    ({post_message_js})(JSON.stringify({{
      kind: 'roletab_scroll_sync',
      pane: window.__rtPaneRole || {tag_js},
      ratio: ratio
    }}));
  }});
}}, {{ passive: true }});
}})();"#
    )
}

/// Builds a portable DOM script scrolling smoothly without triggering loop echo back to the sender pane.
pub fn build_apply_scroll_script(ratio: f64) -> String {
    let clamped = ratio.clamp(0.0, 1.0);
    format!(
        r#"(function(){{
window.__rtScrollSuppressedAt = Date.now();
var doc = document.documentElement || document.body;
var maxY = Math.max(0, (doc ? doc.scrollHeight : 0) - window.innerHeight);
window.scrollTo({{ top: Math.round(maxY * {clamped:.6}), behavior: 'instant' }});
}})();"#
    )
}

/// Builds a portable DOM observer script for trusted user inputs (`input` / `change`) and UI
/// clicks (`click`, excluding form submit controls) so Desktop <-> Mobile panes can sync state
/// without mutating app source code.
pub fn build_dom_sync_hook_script(post_message_js: &str, pane: PaneRole) -> String {
    let tag_js = serde_json::to_string(pane.tag()).unwrap_or_else(|_| "\"desktop\"".into());
    format!(
        r#"(function(){{
window.__rtPaneRole = {tag_js};
if (window.__rtDomSyncHooked) return;
window.__rtDomSyncHooked = true;
if (location.protocol !== 'http:' && location.protocol !== 'https:') return;

function buildPath(el) {{
  var parts = [];
  var cur = el;
  var depth = 0;
  while (cur && cur.nodeType === 1 && cur !== document.body && cur !== document.documentElement && depth < 10) {{
    var tag = cur.tagName.toLowerCase();
    var idx = 1;
    var sib = cur.previousElementSibling;
    while (sib) {{
      if (sib.tagName === cur.tagName) idx++;
      sib = sib.previousElementSibling;
    }}
    parts.unshift(tag + ':nth-of-type(' + idx + ')');
    cur = cur.parentElement;
    depth++;
  }}
  return parts.join(' > ');
}}

function describeEl(el) {{
  var tag = (el.tagName || '').toLowerCase();
  var itype = (el.getAttribute('type') || '').toLowerCase();
  var text = '';
  if (tag !== 'input' && tag !== 'textarea' && tag !== 'select') {{
    text = (el.innerText || el.textContent || '').replace(/\s+/g, ' ').trim().slice(0, 80);
  }}
  return {{
    id: el.id || null,
    testid: el.getAttribute('data-testid') || el.getAttribute('data-test') || el.getAttribute('data-cy') || null,
    name: el.getAttribute('name') || null,
    tag: tag,
    inputType: itype || null,
    ariaLabel: el.getAttribute('aria-label') || null,
    value: (itype === 'radio' || itype === 'checkbox') ? (el.value || null) : null,
    text: text || null,
    path: buildPath(el)
  }};
}}

function onFormInput(e) {{
  if (!e.isTrusted) return;
  if (Date.now() - (window.__rtInputSuppressedAt || 0) < 180) return;
  var el = e.target;
  if (!el || !el.tagName) return;
  var tag = el.tagName.toLowerCase();
  if (tag !== 'input' && tag !== 'textarea' && tag !== 'select') return;
  var itype = (el.getAttribute('type') || 'text').toLowerCase();
  if (itype === 'submit' || itype === 'button' || itype === 'reset' || itype === 'file') return;
  ({post_message_js})(JSON.stringify({{
    kind: 'roletab_input_sync',
    pane: window.__rtPaneRole || {tag_js},
    payload: {{
      target: describeEl(el),
      value: (typeof el.value === 'string') ? el.value : '',
      checked: !!el.checked,
      selectedIndex: (tag === 'select') ? el.selectedIndex : -1
    }}
  }}));
}}

document.addEventListener('input', onFormInput, true);
document.addEventListener('change', onFormInput, true);

document.addEventListener('click', function(e) {{
  if (!e.isTrusted) return;
  if (Date.now() - (window.__rtClickSuppressedAt || 0) < 180) return;
  var raw = e.target;
  if (!raw || !raw.closest) return;
  var el = raw.closest('button, a, [role="button"], [role="tab"], [role="menuitem"], [role="switch"], summary, [data-testid], [onclick]') || raw;
  if (!el || !el.tagName) return;
  var tag = el.tagName.toLowerCase();
  if (tag === 'input' || tag === 'textarea' || tag === 'select' || tag === 'option') return;
  var itype = (el.getAttribute('type') || '').toLowerCase();
  if (itype === 'submit') return;
  ({post_message_js})(JSON.stringify({{
    kind: 'roletab_click_sync',
    pane: window.__rtPaneRole || {tag_js},
    payload: {{
      target: describeEl(el)
    }}
  }}));
}}, true);
}})();"#
    )
}

fn dom_locator_helper_js() -> &'static str {
    r#"function findTarget(t) {
  if (!t) return null;
  var cssEsc = (window.CSS && CSS.escape) ? CSS.escape : function(s){ return String(s).replace(/([^\w-])/g, '\\$1'); };
  if (t.id) {
    var byId = document.getElementById(t.id);
    if (byId) return byId;
  }
  if (t.testid) {
    var attrs = ['data-testid', 'data-test', 'data-cy'];
    for (var i = 0; i < attrs.length; i++) {
      var list = document.querySelectorAll('[' + attrs[i] + '="' + cssEsc(t.testid) + '"]');
      if (list.length === 1) return list[0];
      for (var j = 0; j < list.length; j++) {
        if (list[j].offsetParent !== null) return list[j];
      }
      if (list.length > 0) return list[0];
    }
  }
  if (t.name && t.tag) {
    var q = t.tag + '[name="' + cssEsc(t.name) + '"]';
    if (t.inputType) q += '[type="' + cssEsc(t.inputType) + '"]';
    if (t.value !== null && t.value !== undefined) q += '[value="' + cssEsc(t.value) + '"]';
    var nlist = document.querySelectorAll(q);
    for (var k = 0; k < nlist.length; k++) {
      if (nlist[k].offsetParent !== null) return nlist[k];
    }
    if (nlist.length > 0) return nlist[0];
  }
  if (t.ariaLabel && t.tag) {
    var alist = document.querySelectorAll(t.tag + '[aria-label="' + cssEsc(t.ariaLabel) + '"]');
    for (var a = 0; a < alist.length; a++) {
      if (alist[a].offsetParent !== null) return alist[a];
    }
    if (alist.length > 0) return alist[0];
  }
  if (t.path) {
    try {
      var byPath = document.querySelector(t.path);
      if (byPath) {
        if (!t.text || (byPath.innerText || byPath.textContent || '').replace(/\s+/g, ' ').trim().indexOf(t.text) !== -1) {
          return byPath;
        }
      }
    } catch (_) {}
  }
  if (t.text && t.tag) {
    var cands = document.querySelectorAll(t.tag + ', [role="tab"], [role="button"]');
    for (var c = 0; c < cands.length; c++) {
      var txt = (cands[c].innerText || cands[c].textContent || '').replace(/\s+/g, ' ').trim();
      if (txt === t.text && cands[c].offsetParent !== null) return cands[c];
    }
    for (var c2 = 0; c2 < cands.length; c2++) {
      var txt2 = (cands[c2].innerText || cands[c2].textContent || '').replace(/\s+/g, ' ').trim();
      if (txt2 === t.text) return cands[c2];
    }
  }
  return null;
}"#
}

/// Builds a portable DOM script applying synced form values via native descriptor setters so
/// controlled UI frameworks (React/Vue/Angular) receive `input`/`change` updates cleanly.
pub fn build_apply_input_script(payload_json: &str) -> String {
    let helper = dom_locator_helper_js();
    format!(
        r#"(function(payload){{
if (!payload || !payload.target) return;
window.__rtInputSuppressedAt = Date.now();
{helper}
var el = findTarget(payload.target);
if (!el || el.disabled) return;
var tag = (el.tagName || '').toLowerCase();
var itype = (el.getAttribute('type') || 'text').toLowerCase();
if (itype === 'checkbox' || itype === 'radio') {{
  var descC = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'checked');
  if (descC && descC.set) descC.set.call(el, !!payload.checked);
  else el.checked = !!payload.checked;
}} else if (tag === 'select') {{
  var descS = Object.getOwnPropertyDescriptor(window.HTMLSelectElement.prototype, 'value');
  if (descS && descS.set) descS.set.call(el, payload.value);
  else el.value = payload.value;
  if (typeof payload.selectedIndex === 'number' && payload.selectedIndex >= 0 && el.value !== payload.value) {{
    el.selectedIndex = payload.selectedIndex;
  }}
}} else {{
  var proto = (tag === 'textarea') ? window.HTMLTextAreaElement.prototype : window.HTMLInputElement.prototype;
  var descV = Object.getOwnPropertyDescriptor(proto, 'value');
  if (descV && descV.set) descV.set.call(el, payload.value);
  else el.value = payload.value;
}}
el.dispatchEvent(new Event('input', {{ bubbles: true }}));
el.dispatchEvent(new Event('change', {{ bubbles: true }}));
}})({payload_json});"#
    )
}

/// Builds a portable DOM script mirroring UI clicks (`sync_click`) without double-submitting forms.
pub fn build_apply_click_script(payload_json: &str) -> String {
    let helper = dom_locator_helper_js();
    format!(
        r#"(function(payload){{
if (!payload || !payload.target) return;
window.__rtClickSuppressedAt = Date.now();
{helper}
var el = findTarget(payload.target);
if (!el || el.disabled) return;
var itype = (el.getAttribute && (el.getAttribute('type') || '')).toLowerCase();
if (itype === 'submit') return;
if (typeof el.click === 'function') {{
  el.click();
}} else {{
  el.dispatchEvent(new MouseEvent('click', {{ bubbles: true, cancelable: true }}));
}}
}})({payload_json});"#
    )
}