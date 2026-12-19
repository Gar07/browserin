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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

mod layout;
mod url_sync;
mod scripts;
pub use layout::compute_split_layout;
pub use scripts::{build_scroll_hook_script, build_apply_scroll_script, build_dom_sync_hook_script, build_apply_input_script, build_apply_click_script};
pub use url_sync::UrlSyncGuard;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_split_layout_with_proportional_desktop_zoom_and_mobile_scale() {
        let mut cfg = ResponsiveSplitConfig {
            enabled: true,
            mobile_preset: MobilePreset::Phone390,
            desktop_preset: DesktopTargetPreset::W1280,
            ..Default::default()
        };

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