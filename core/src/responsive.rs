//! Platform-neutral responsive dual-view (Desktop + Mobile) state, viewport layout/zoom math,
//! URL anti-loop sync guard, and standard Web API scroll synchronization scripts.

use serde::{Deserialize, Serialize};

pub const SPLIT_BAR_HEIGHT_DIP: f32 = 34.0;
pub const SPLIT_DIVIDER_WIDTH_DIP: f32 = 6.0;
pub const ANDROID_MOBILE_USER_AGENT: &str = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MobilePreset {
    Phone360,
    #[default]
    Phone390,
    Phone430,
}

impl MobilePreset {
    pub fn width_dip(self) -> f32 {
        match self {
            MobilePreset::Phone360 => 360.0,
            MobilePreset::Phone390 => 390.0,
            MobilePreset::Phone430 => 430.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MobilePreset::Phone360 => "360 px",
            MobilePreset::Phone390 => "390 px",
            MobilePreset::Phone430 => "430 px",
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            MobilePreset::Phone360 => MobilePreset::Phone390,
            MobilePreset::Phone390 => MobilePreset::Phone430,
            MobilePreset::Phone430 => MobilePreset::Phone360,
        }
    }
}

/// Shares a native content area between the desktop and mobile WebViews.
pub fn compact_split_widths(available: u32, preset: MobilePreset) -> (u32, u32, u32) {
    let divider = (SPLIT_DIVIDER_WIDTH_DIP as u32).min(available.saturating_sub(2));
    let content = available - divider;
    let mobile = (preset.width_dip() as u32).min(content / 2);
    (content - mobile, divider, mobile)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DesktopTargetPreset {
    #[default]
    W1280,
    W1440,
    Auto,
}

impl DesktopTargetPreset {
    pub fn target_width_dip(self) -> Option<f32> {
        match self {
            DesktopTargetPreset::W1280 => Some(1280.0),
            DesktopTargetPreset::W1440 => Some(1440.0),
            DesktopTargetPreset::Auto => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DesktopTargetPreset::W1280 => "1280 px",
            DesktopTargetPreset::W1440 => "1440 px",
            DesktopTargetPreset::Auto => "Auto",
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            DesktopTargetPreset::W1280 => DesktopTargetPreset::W1440,
            DesktopTargetPreset::W1440 => DesktopTargetPreset::Auto,
            DesktopTargetPreset::Auto => DesktopTargetPreset::W1280,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PaneRole {
    Desktop,
    Mobile,
}

impl PaneRole {
    pub fn tag(self) -> &'static str {
        match self {
            PaneRole::Desktop => "desktop",
            PaneRole::Mobile => "mobile",
        }
    }

    pub fn other(self) -> Self {
        match self {
            PaneRole::Desktop => PaneRole::Mobile,
            PaneRole::Mobile => PaneRole::Desktop,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResponsiveSplitConfig {
    pub enabled: bool,
    pub mobile_preset: MobilePreset,
    pub desktop_preset: DesktopTargetPreset,
    pub sync_scroll: bool,
    pub sync_input: bool,
    pub sync_click: bool,
    pub mobile_ua: bool,
}

impl Default for ResponsiveSplitConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mobile_preset: MobilePreset::Phone390,
            desktop_preset: DesktopTargetPreset::W1280,
            sync_scroll: false,
            sync_input: false,
            sync_click: false,
            mobile_ua: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonitorFrameRects {
    pub stage: SplitRect,
    pub bezel: SplitRect,
    pub chin: SplitRect,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhoneFrameRects {
    pub stage: SplitRect,
    pub chassis: SplitRect,
    pub island: SplitRect,
    pub camera_x: f32,
    pub camera_y: f32,
    pub home_bar: SplitRect,
    pub side_power: SplitRect,
    pub side_vol_up: SplitRect,
    pub side_vol_dn: SplitRect,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitLayout {
    pub bar: SplitRect,
    pub desktop: SplitRect,
    pub divider: SplitRect,
    pub mobile: SplitRect,
    pub monitor: MonitorFrameRects,
    pub phone: PhoneFrameRects,
    pub desktop_zoom: f64,
}

/// Computes responsive split pane bounds inside hardware-framed Desktop Monitor and Mobile
/// Smartphone silhouettes, keeping mobile at 1:1 CSS scale and scaling desktop proportionally.
pub fn compute_split_layout(
    vp_x: f32,
    vp_y: f32,
    vp_w: f32,
    vp_h: f32,
    cfg: &ResponsiveSplitConfig,
) -> SplitLayout {
    let safe_w = vp_w.max(480.0);
    let safe_h = vp_h.max(160.0);
    let bar = SplitRect {
        x: vp_x,
        y: vp_y,
        w: safe_w,
        h: SPLIT_BAR_HEIGHT_DIP,
    };
    let body_y = vp_y + SPLIT_BAR_HEIGHT_DIP;
    let body_h = (safe_h - SPLIT_BAR_HEIGHT_DIP).max(120.0);

    // Hardware frame constants
    let phone_side_bezel = 9.0_f32;
    let phone_stage_pad_x = 12.0_f32;
    let phone_top_bezel = 24.0_f32;
    let phone_bottom_bezel = 18.0_f32;
    let phone_overhead_w = (phone_side_bezel + phone_stage_pad_x) * 2.0; // 42.0

    let max_mobile_screen_w = (safe_w * 0.46 - phone_overhead_w).max(240.0);
    let mobile_screen_w = cfg.mobile_preset.width_dip().min(max_mobile_screen_w).max(240.0);
    let phone_stage_w = mobile_screen_w + phone_overhead_w;
    let div_w = SPLIT_DIVIDER_WIDTH_DIP;
    let monitor_stage_w = (safe_w - phone_stage_w - div_w).max(220.0);

    // Desktop Monitor mockup geometry (standless, flush-aligned vertically with Mobile frame)
    let compact_h = body_h < 320.0;
    let mon_stage_pad_x = if monitor_stage_w >= 420.0 { 16.0 } else { 8.0 };
    let stage_pad_y = if compact_h { 6.0 } else { 12.0 };
    let mon_bezel_side = 8.0_f32;
    let mon_bezel_top = 8.0_f32;
    let mon_chin_h = if compact_h { 12.0 } else { 18.0 };

    let mon_bezel_w = (monitor_stage_w - mon_stage_pad_x * 2.0).max(180.0);
    let desktop_w = (mon_bezel_w - mon_bezel_side * 2.0).max(160.0);
    let mon_bezel_total_h = (body_h - stage_pad_y * 2.0).max(110.0);
    let desktop_h = (mon_bezel_total_h - mon_bezel_top - mon_chin_h).max(80.0);

    let mon_bezel_x = vp_x + (monitor_stage_w - mon_bezel_w) * 0.5;
    let mon_bezel_y = body_y + stage_pad_y;
    let mon_bezel = SplitRect {
        x: mon_bezel_x,
        y: mon_bezel_y,
        w: mon_bezel_w,
        h: desktop_h + mon_bezel_top + mon_chin_h,
    };
    let mon_chin = SplitRect {
        x: mon_bezel_x + 1.0,
        y: mon_bezel.y + mon_bezel_top + desktop_h,
        w: (mon_bezel_w - 2.0).max(40.0),
        h: mon_chin_h,
    };

    // Mobile Smartphone mockup geometry (1:1 screen width, top-aligned with Monitor frame)
    let phone_stage_x = vp_x + monitor_stage_w + div_w;
    let avail_phone_screen_h = (body_h - stage_pad_y * 2.0 - phone_top_bezel - phone_bottom_bezel).max(90.0);
    let ideal_max_phone_h = (mobile_screen_w * 2.22).max(520.0);
    let mobile_screen_h = avail_phone_screen_h.min(ideal_max_phone_h);

    let chassis_w = mobile_screen_w + phone_side_bezel * 2.0;
    let chassis_h = mobile_screen_h + phone_top_bezel + phone_bottom_bezel;
    let chassis_x = phone_stage_x + (phone_stage_w - chassis_w) * 0.5;
    let chassis_y = mon_bezel_y;
    let mobile_screen_x = chassis_x + phone_side_bezel;
    let mobile_screen_y = chassis_y + phone_top_bezel;

    let island_w = (mobile_screen_w * 0.22).clamp(64.0, 92.0);
    let island = SplitRect {
        x: chassis_x + (chassis_w - island_w) * 0.5,
        y: chassis_y + (phone_top_bezel - 9.0) * 0.5,
        w: island_w,
        h: 9.0,
    };
    let home_w = (mobile_screen_w * 0.30).clamp(80.0, 128.0);
    let home_bar = SplitRect {
        x: chassis_x + (chassis_w - home_w) * 0.5,
        y: mobile_screen_y + mobile_screen_h + (phone_bottom_bezel - 4.0) * 0.5,
        w: home_w,
        h: 4.0,
    };
    let side_power = SplitRect {
        x: chassis_x + chassis_w,
        y: chassis_y + (chassis_h * 0.23).min(130.0),
        w: 2.5,
        h: 42.0,
    };
    let side_vol_up = SplitRect {
        x: chassis_x - 2.5,
        y: chassis_y + (chassis_h * 0.20).min(112.0),
        w: 2.5,
        h: 32.0,
    };
    let side_vol_dn = SplitRect {
        x: chassis_x - 2.5,
        y: side_vol_up.y + side_vol_up.h + 8.0,
        w: 2.5,
        h: 32.0,
    };

    let desktop_zoom = match cfg.desktop_preset.target_width_dip() {
        Some(target_w) => f64::from((desktop_w / target_w).clamp(0.35, 1.0)),
        None => 1.0,
    };

    SplitLayout {
        bar,
        desktop: SplitRect {
            x: mon_bezel_x + mon_bezel_side,
            y: mon_bezel_y + mon_bezel_top,
            w: desktop_w,
            h: desktop_h,
        },
        divider: SplitRect {
            x: vp_x + monitor_stage_w,
            y: body_y,
            w: div_w,
            h: body_h,
        },
        mobile: SplitRect {
            x: mobile_screen_x,
            y: mobile_screen_y,
            w: mobile_screen_w,
            h: mobile_screen_h,
        },
        monitor: MonitorFrameRects {
            stage: SplitRect {
                x: vp_x,
                y: body_y,
                w: monitor_stage_w,
                h: body_h,
            },
            bezel: mon_bezel,
            chin: mon_chin,
        },
        phone: PhoneFrameRects {
            stage: SplitRect {
                x: phone_stage_x,
                y: body_y,
                w: phone_stage_w,
                h: body_h,
            },
            chassis: SplitRect {
                x: chassis_x,
                y: chassis_y,
                w: chassis_w,
                h: chassis_h,
            },
            island,
            camera_x: island.x + island.w - 11.0,
            camera_y: island.y + island.h * 0.5,
            home_bar,
            side_power,
            side_vol_up,
            side_vol_dn,
        },
        desktop_zoom,
    }
}

/// Prevents desktop <-> mobile `SourceChanged` feedback loops and keeps companion sync strictly
/// on safe URL (`GET`) navigation transitions.
#[derive(Debug, Clone, Default)]
pub struct UrlSyncGuard {
    last_desktop: String,
    last_mobile: String,
    suppress_desktop_until: Option<(String, u64)>,
    suppress_mobile_until: Option<(String, u64)>,
}

const SYNC_SUPPRESS_WINDOW_MS: u64 = 2_500;

fn is_syncable_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with("http://") || trimmed.starts_with("https://")
}

impl UrlSyncGuard {
    pub fn reset(&mut self) {
        self.last_desktop.clear();
        self.last_mobile.clear();
        self.suppress_desktop_until = None;
        self.suppress_mobile_until = None;
    }

    /// Marks an explicit navigation initiated from the shared browser toolbar/omnibox so neither
    /// pane bounces that initial navigation back to the other.
    pub fn note_shared_navigation(&mut self, url: &str, now_ms: u64) {
        let trimmed = url.trim().to_string();
        if !is_syncable_url(&trimmed) {
            return;
        }
        self.last_desktop = trimmed.clone();
        self.last_mobile = trimmed.clone();
        let exp = now_ms.saturating_add(SYNC_SUPPRESS_WINDOW_MS);
        self.suppress_desktop_until = Some((trimmed.clone(), exp));
        self.suppress_mobile_until = Some((trimmed, exp));
    }

    /// Evaluates whether a `SourceChanged` event from `source` should navigate `source.other()`
    /// to `new_url` via `GET`.
    pub fn on_source_changed(
        &mut self,
        source: PaneRole,
        new_url: &str,
        now_ms: u64,
    ) -> Option<(PaneRole, String)> {
        let trimmed = new_url.trim().to_string();
        if !is_syncable_url(&trimmed) {
            return None;
        }

        match source {
            PaneRole::Desktop => {
                if let Some((sup_url, exp)) = &self.suppress_desktop_until {
                    if now_ms <= *exp && sup_url == &trimmed {
                        self.suppress_desktop_until = None;
                        self.last_desktop = trimmed;
                        return None;
                    }
                }
                if self.last_desktop == trimmed && self.last_mobile == trimmed {
                    return None;
                }
                self.last_desktop = trimmed.clone();
                if self.last_mobile == trimmed {
                    return None;
                }
                self.last_mobile = trimmed.clone();
                self.suppress_mobile_until =
                    Some((trimmed.clone(), now_ms.saturating_add(SYNC_SUPPRESS_WINDOW_MS)));
                Some((PaneRole::Mobile, trimmed))
            }
            PaneRole::Mobile => {
                if let Some((sup_url, exp)) = &self.suppress_mobile_until {
                    if now_ms <= *exp && sup_url == &trimmed {
                        self.suppress_mobile_until = None;
                        self.last_mobile = trimmed;
                        return None;
                    }
                }
                if self.last_mobile == trimmed && self.last_desktop == trimmed {
                    return None;
                }
                self.last_mobile = trimmed.clone();
                if self.last_desktop == trimmed {
                    return None;
                }
                self.last_desktop = trimmed.clone();
                self.suppress_desktop_until =
                    Some((trimmed.clone(), now_ms.saturating_add(SYNC_SUPPRESS_WINDOW_MS)));
                Some((PaneRole::Desktop, trimmed))
            }
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_split_keeps_both_views_inside_the_window() {
        assert_eq!(compact_split_widths(1120, MobilePreset::Phone390), (724, 6, 390));
        assert_eq!(compact_split_widths(440, MobilePreset::Phone430), (217, 6, 217));
        assert_eq!(compact_split_widths(1, MobilePreset::Phone360), (1, 0, 0));
    }

    #[test]
    fn computes_split_layout_with_proportional_desktop_zoom_and_mobile_scale() {
        let mut cfg = ResponsiveSplitConfig::default();
        cfg.enabled = true;
        cfg.mobile_preset = MobilePreset::Phone390;
        cfg.desktop_preset = DesktopTargetPreset::W1280;

        let layout = compute_split_layout(0.0, 78.0, 1280.0, 720.0, &cfg);
        assert_eq!(layout.bar.h, SPLIT_BAR_HEIGHT_DIP);
        assert!((layout.mobile.w - 390.0).abs() < 0.01);
        // Screen rects remain cleanly inset inside monitor bezel and smartphone chassis (aligned horizontally)
        assert!(layout.desktop.x > layout.monitor.bezel.x);
        assert!(layout.desktop.x + layout.desktop.w < layout.monitor.bezel.x + layout.monitor.bezel.w);
        assert!((layout.monitor.bezel.y - layout.phone.chassis.y).abs() < 0.01);
        assert!((layout.monitor.bezel.h - layout.phone.chassis.h).abs() < 0.01);
        assert!(layout.mobile.x > layout.phone.chassis.x);
        assert!(layout.mobile.y > layout.phone.chassis.y);
        assert!(layout.mobile.y + layout.mobile.h < layout.phone.chassis.y + layout.phone.chassis.h);
        assert!((layout.monitor.stage.w + layout.divider.w + layout.phone.stage.w - 1280.0).abs() < 0.1);
        let expected_zoom = f64::from(layout.desktop.w / 1280.0);
        assert!((layout.desktop_zoom - expected_zoom).abs() < 0.0001);
        assert!(layout.desktop_zoom < 1.0 && layout.desktop_zoom > 0.45);

        // Auto desktop keeps 1.0 zoom
        cfg.desktop_preset = DesktopTargetPreset::Auto;
        assert_eq!(compute_split_layout(0.0, 78.0, 1280.0, 720.0, &cfg).desktop_zoom, 1.0);

        // Ultrawide desktop clamps zoom at 1.0 max (never zooms above 100%)
        cfg.desktop_preset = DesktopTargetPreset::W1280;
        assert_eq!(compute_split_layout(0.0, 78.0, 2200.0, 1000.0, &cfg).desktop_zoom, 1.0);
    }

    #[test]
    fn url_sync_guard_syncs_two_way_without_feedback_loops() {
        let mut guard = UrlSyncGuard::default();

        // User clicks link in Mobile -> syncs Desktop via GET
        assert_eq!(
            guard.on_source_changed(PaneRole::Mobile, "https://app.test/orders", 1000),
            Some((PaneRole::Desktop, "https://app.test/orders".to_string()))
        );
        // Desktop reports SourceChanged after receiving Navigate -> suppressed (no bounce back!)
        assert_eq!(
            guard.on_source_changed(PaneRole::Desktop, "https://app.test/orders", 1150),
            None
        );

        // User clicks link in Desktop -> syncs Mobile via GET
        assert_eq!(
            guard.on_source_changed(PaneRole::Desktop, "https://app.test/orders/42", 2000),
            Some((PaneRole::Mobile, "https://app.test/orders/42".to_string()))
        );
        // Mobile acknowledges -> suppressed
        assert_eq!(
            guard.on_source_changed(PaneRole::Mobile, "https://app.test/orders/42", 2100),
            None
        );

        // Blank / internal URLs ignored
        assert_eq!(
            guard.on_source_changed(PaneRole::Desktop, "about:blank", 3000),
            None
        );

        // Shared toolbar navigation suppresses echo from both panes
        guard.note_shared_navigation("https://app.test/home", 4000);
        assert_eq!(guard.on_source_changed(PaneRole::Desktop, "https://app.test/home", 4100), None);
        assert_eq!(guard.on_source_changed(PaneRole::Mobile, "https://app.test/home", 4200), None);
    }

    #[test]
    fn generates_portable_scroll_scripts() {
        let hook = build_scroll_hook_script("fn", PaneRole::Mobile);
        assert!(hook.contains("roletab_scroll_sync"));
        assert!(hook.contains("\"mobile\""));
        let apply = build_apply_scroll_script(1.4);
        assert!(apply.contains("1.000000"));
        assert!(apply.contains("__rtScrollSuppressedAt"));
    }

    #[test]
    fn generates_portable_dom_input_and_click_sync_scripts() {
        let cfg = ResponsiveSplitConfig::default();
        assert!(!cfg.sync_scroll);
        assert!(!cfg.sync_input);
        assert!(!cfg.sync_click);

        let hook = build_dom_sync_hook_script("postFn", PaneRole::Desktop);
        assert!(hook.contains("roletab_input_sync"));
        assert!(hook.contains("roletab_click_sync"));
        assert!(hook.contains("e.isTrusted"));
        assert!(hook.contains("itype === 'submit'"));
        assert!(hook.contains("itype === 'file'"));

        let apply_input = build_apply_input_script(r#"{"target":{"id":"email"},"value":"a@b.test"}"#);
        assert!(apply_input.contains("__rtInputSuppressedAt"));
        assert!(apply_input.contains("getOwnPropertyDescriptor"));
        assert!(apply_input.contains("dispatchEvent(new Event('input'"));

        let apply_click = build_apply_click_script(r#"{"target":{"testid":"open-modal"}}"#);
        assert!(apply_click.contains("__rtClickSuppressedAt"));
        assert!(apply_click.contains("findTarget(payload.target)"));
        assert!(apply_click.contains("itype === 'submit'"));
    }
}
