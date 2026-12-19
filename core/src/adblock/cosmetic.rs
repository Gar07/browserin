use super::*;

impl AdblockManager {
    pub fn cosmetic_css_for_url(&self, prefs: &AdblockPreferences, url: &str) -> Option<String> {
        if !prefs.enabled || !prefs.cosmetic_enabled {
            return None;
        }
        let host = extract_http_host(url)?;
        if is_local_bypass_host(&host) || is_whitelisted(&host, &prefs.whitelist) {
            return None;
        }

        let eng = self.engine();
        let res = eng.url_cosmetic_resources(url);
        let mut selectors: Vec<String> = res.hide_selectors.into_iter().collect();
        if !res.generichide {
            let class_slice: Vec<String> = COMMON_AD_CLASSES.iter().map(|s| (*s).to_string()).collect();
            let id_slice: Vec<String> = COMMON_AD_IDS.iter().map(|s| (*s).to_string()).collect();
            let generic = eng.hidden_class_id_selectors(&class_slice, &id_slice, &res.exceptions);
            for sel in generic {
                if !selectors.contains(&sel) {
                    selectors.push(sel);
                }
            }
        }
        selectors.retain(|s| !s.trim().is_empty());
        if selectors.is_empty() {
            return None;
        }
        selectors.sort();
        Some(format!("{} {{ display: none !important; }}", selectors.join(", ")))
    }

    pub fn build_cosmetic_inject_script(css: &str) -> String {
        let css_js = serde_json::to_string(css).unwrap_or_else(|_| "\"\"".into());
        format!(
            r#"(function(){{
var css = {css_js};
if (css) {{
  var id = 'browserin-adblock-style';
  var el = document.getElementById(id);
  if (!el) {{
    el = document.createElement('style');
    el.id = id;
    el.setAttribute('data-browserin-adblock', '1');
    (document.head || document.documentElement).appendChild(el);
  }}
  if (el.textContent !== css) el.textContent = css;
}}
if (typeof window.__brAbScanOverlays === 'function') window.__brAbScanOverlays();
}})();"#
        )
    }

    /// Generates an idempotent early DOM shield script (`AddScriptToExecuteOnDocumentCreated`)
    /// that intercepts `window.open`, synthetic `<a target="_blank">.click()`, and invisible overlays
    /// before page ad scripts run, returning a harmless dummy `Window` stub so pop-unders stall cleanly.
    pub fn build_popup_shield_script(prefs: &AdblockPreferences) -> String {
        let cfg_json = serde_json::json!({
            "enabled": prefs.enabled,
            "aggressive": prefs.level == AdblockLevel::Aggressive,
            "whitelist": prefs.whitelist,
        })
        .to_string();
        format!(
            r#"(function(){{
var cfg = {cfg_json};
window.__brAbCfg = cfg;
window.__brAbUpdate = function(nextCfg) {{ window.__brAbCfg = nextCfg; cfg = nextCfg; if (typeof window.__brAbScanOverlays === 'function') window.__brAbScanOverlays(); }};
if (window.__brAbInstalled) {{ return; }}
window.__brAbInstalled = true;

function post(m) {{
  try {{ if (window.chrome && window.chrome.webview) window.chrome.webview.postMessage(m); }} catch(_) {{}}
}}
function normHost(h) {{ return String(h || '').trim().replace(/\.$/, '').toLowerCase(); }}
function isLocal(h) {{ return !h || h === 'localhost' || h.endsWith('.localhost') || h === '127.0.0.1' || h === '::1' || h === '0.0.0.0'; }}
function isActive() {{
  var c = window.__brAbCfg || cfg;
  if (!c || !c.enabled) return false;
  var h = normHost(location.hostname);
  if (isLocal(h)) return false;
  var wl = c.whitelist || [];
  for (var i = 0; i < wl.length; i++) {{
    var w = normHost(wl[i]);
    if (w && (h === w || h.endsWith('.' + w))) return false;
  }}
  return true;
}}
function regSite(h) {{
  var p = normHost(h).split('.');
  return p.length >= 2 ? p.slice(-2).join('.') : normHost(h);
}}
function resolveUrl(raw) {{
  var s = String(raw || '').trim();
  if (!s || s === 'about:blank') return 'about:blank';
  try {{ return new URL(s, location.href).href; }} catch(_) {{ return s; }}
}}
function isAuthOrPay(u) {{
  var l = String(u || '').toLowerCase();
  if (/accounts\.google\.com|login\.microsoftonline\.com|login\.live\.com|auth0\.com|okta\.com|stripe\.com|paypal\.com|midtrans\.com|xendit\.co/.test(l)) return true;
  return /(\/oauth|oauth2|authorize|\/signin|\/login|\/sso|\/saml|checkout|\/pay|payment)/.test(l);
}}
function hasAdSig(u) {{
  return /(\/afu\.php|popunder|pop_ad|zoneid=|zone_id=|clickid=|click_id=|adurl=|\/adserve|\/adclick|\/go\.php|\/out\.php|\/redirect\.php|subid=|offer_id=)/i.test(String(u || ''));
}}
function isCrossOrigin(u) {{
  try {{
    var parsed = new URL(u, location.href);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return true;
    var th = normHost(parsed.hostname);
    var sh = normHost(location.hostname);
    if (!sh) return false;
    return regSite(th) !== regSite(sh);
  }} catch(_) {{ return true; }}
}}
function makeDummyWin(u) {{
  var noop = function(){{}};
  var doc = {{ open: noop, write: noop, writeln: noop, close: noop, body: {{}}, head: {{}} }};
  return {{
    closed: false, opener: window, location: {{ href: String(u || 'about:blank'), assign: noop, replace: noop }},
    document: doc, focus: noop, blur: noop, close: function(){{ this.closed = true; }}, moveTo: noop, resizeTo: noop, postMessage: noop
  }};
}}

var dynMap = new WeakMap();
var lastRealLink = {{ href: '', ts: 0 }};

function isOverlayEl(el) {{
  try {{
    var vw = window.innerWidth || 0, vh = window.innerHeight || 0;
    if (vw <= 0 || vh <= 0) return false;
    var cur = el;
    for (var depth = 0; cur && cur.nodeType === 1 && depth < 4; depth++, cur = cur.parentElement) {{
      if (cur === document.body || cur === document.documentElement) break;
      var cs = window.getComputedStyle(cur);
      if (cs.position !== 'fixed' && cs.position !== 'absolute') continue;
      var r = cur.getBoundingClientRect();
      if (r.width >= vw * 0.45 && r.height >= vh * 0.45) {{
        var op = parseFloat(cs.opacity || '1');
        var txt = (cur.textContent || '').trim();
        var hasVis = !!cur.querySelector('img,video,canvas,svg,button,input');
        if (op <= 0.1 || cs.visibility === 'hidden' || (!txt && !hasVis) || cur.tagName === 'A') return true;
      }}
    }}
  }} catch(_) {{}}
  return false;
}}

window.__brAbScanOverlays = function() {{
  if (!isActive()) return;
  try {{
    var vw = window.innerWidth || 0, vh = window.innerHeight || 0;
    if (vw <= 0 || vh <= 0) return;
    var links = document.querySelectorAll('a[target="_blank"], div[onclick], span[onclick]');
    for (var i = 0; i < links.length; i++) {{
      var el = links[i];
      if (isOverlayEl(el)) el.style.setProperty('pointer-events', 'none', 'important');
    }}
  }} catch(_) {{}}
}};

function inspectClickEvent(ev, isPrimaryDown) {{
  if (!isActive()) return;
  try {{
    var t = ev.target && ev.target.closest ? ev.target.closest('a[href]') : null;
    if (!t) return;
    var href = resolveUrl(t.getAttribute('href') || t.href || '');
    if (href === 'about:blank' || !/^https?:/i.test(href)) return;
    var addedAt = dynMap.get(t) || 0;
    var recentlyInjected = addedAt > 0 && (Date.now() - addedAt) < 700;
    if (recentlyInjected || isOverlayEl(t) || hasAdSig(href)) {{
      ev.preventDefault();
      ev.stopPropagation();
      if (ev.stopImmediatePropagation) ev.stopImmediatePropagation();
      t.style.setProperty('pointer-events', 'none', 'important');
      if (isPrimaryDown) post({{ kind: 'roletab_adblock_popup_blocked', url: href }});
      return;
    }}
    lastRealLink = {{ href: href, ts: Date.now() }};
    if (isPrimaryDown) post({{ kind: 'roletab_adblock_link_intent', href: href }});
  }} catch(_) {{}}
}}

window.addEventListener('pointerdown', function(ev) {{
  if (ev.button === 0) inspectClickEvent(ev, true);
}}, true);
window.addEventListener('click', function(ev) {{
  inspectClickEvent(ev, false);
}}, true);

var origOpen = window.open;
window.open = function(url, target, features) {{
  if (!isActive()) return origOpen.apply(this, arguments);
  var c = window.__brAbCfg || cfg;
  var resolved = resolveUrl(url);
  var authPay = isAuthOrPay(resolved);
  var cross = resolved === 'about:blank' || isCrossOrigin(resolved);
  var hasFeat = !!(features && String(features).trim().length > 0);
  var realMatch = lastRealLink.href && (Date.now() - lastRealLink.ts) < 1500 && lastRealLink.href === resolved;
  if (!authPay && (resolved === 'about:blank' || hasAdSig(resolved) || hasFeat || (c.aggressive && cross && !realMatch))) {{
    post({{ kind: 'roletab_adblock_popup_blocked', url: resolved }});
    return makeDummyWin(resolved);
  }}
  return origOpen.apply(this, arguments);
}};

var origAnchorClick = HTMLAnchorElement.prototype.click;
HTMLAnchorElement.prototype.click = function() {{
  if (isActive()) {{
    var c = window.__brAbCfg || cfg;
    var href = resolveUrl(this.getAttribute('href') || this.href || '');
    var isBlank = (this.target || '').toLowerCase() === '_blank' || !this.isConnected;
    if (isBlank && c.aggressive && !isAuthOrPay(href) && (isCrossOrigin(href) || hasAdSig(href))) {{
      post({{ kind: 'roletab_adblock_popup_blocked', url: href }});
      return;
    }}
  }}
  return origAnchorClick.apply(this, arguments);
}};

try {{
  var scanTimer = 0;
  var mo = new MutationObserver(function(muts) {{
    var now = Date.now();
    for (var i = 0; i < muts.length; i++) {{
      var m = muts[i];
      if (m.type === 'childList') {{
        for (var j = 0; j < m.addedNodes.length; j++) {{
          var n = m.addedNodes[j];
          if (n && n.nodeType === 1) {{
            if (n.tagName === 'A') dynMap.set(n, now);
            if (n.querySelectorAll) {{
              var nested = n.querySelectorAll('a[href]');
              for (var k = 0; k < nested.length; k++) dynMap.set(nested[k], now);
            }}
          }}
        }}
      }} else if (m.type === 'attributes' && m.target && m.target.tagName === 'A') {{
        dynMap.set(m.target, now);
      }}
    }}
    if (!scanTimer) {{
      scanTimer = setTimeout(function() {{ scanTimer = 0; window.__brAbScanOverlays(); }}, 180);
    }}
  }});
  var root = document.documentElement || document;
  mo.observe(root, {{ childList: true, subtree: true, attributes: true, attributeFilter: ['href', 'target', 'style', 'class'] }});
}} catch(_) {{}}
}})();"#
        )
    }
}