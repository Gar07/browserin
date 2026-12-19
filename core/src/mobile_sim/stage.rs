use super::*;
use super::config::MobileSimConfig;
use super::config::{device_logical_dimensions, effective_viewport_dimensions};
use super::geo::MobileGeoOverride;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl StageRect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn overlaps(self, other: Self) -> bool {
        self.w > 0.0
            && self.h > 0.0
            && other.w > 0.0
            && other.h > 0.0
            && self.x < other.right()
            && self.right() > other.x
            && self.y < other.bottom()
            && self.bottom() > other.y
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobileStageLayout {
    pub stage_bg: StageRect,
    pub control_panel: StageRect,
    pub pill_bar: StageRect,
    pub chassis: StageRect,
    pub webview: StageRect,
    pub keyboard: Option<StageRect>,
    pub notch: Option<StageRect>,
    pub home_bar: StageRect,
    pub effective_scale: f32,
    pub screen_w: u32,
    pub screen_h: u32,
    pub viewport_w: u32,
    pub viewport_h: u32,
    pub dpr: f32,
}

/// Computes non-overlapping geometry for the standalone Mobile Sim device stage
/// (left/center) and inline control panel (right side inside the browser viewport).
pub fn compute_stage_layout(container: StageRect, cfg: &MobileSimConfig) -> MobileStageLayout {
    let outer_pad = 14.0_f32;
    let panel_w = if container.w >= 980.0 {
        292.0
    } else if container.w >= 680.0 {
        268.0
    } else {
        (container.w * 0.42).clamp(200.0, 260.0)
    };
    let panel_h = (container.h - outer_pad * 2.0).max(160.0);
    let panel_x = (container.right() - panel_w - outer_pad).max(container.x + 120.0);
    let control_panel = StageRect::new(panel_x, container.y + outer_pad, panel_w, panel_h);

    let stage_left_w = (control_panel.x - container.x - outer_pad).max(160.0);
    let stage_bg = StageRect::new(container.x, container.y, container.w, container.h);

    let (screen_w, screen_h, dpr) = device_logical_dimensions(cfg);
    let (viewport_w, viewport_h, _) = effective_viewport_dimensions(cfg);

    let pill_h = 26.0_f32;
    let bezel_x = 18.0_f32;
    let bezel_top = if cfg.orientation == MobileOrientation::Portrait { 26.0 } else { 14.0 };
    let bezel_bot = if cfg.orientation == MobileOrientation::Portrait { 22.0 } else { 14.0 };

    let avail_w = (stage_left_w - outer_pad - bezel_x).max(120.0);
    let avail_h = (container.h - outer_pad * 2.0 - pill_h - 8.0 - bezel_top - bezel_bot).max(140.0);

    let fit_scale = ((avail_w - 1.0).max(80.0) / screen_w as f32)
        .min((avail_h - 1.0).max(100.0) / screen_h as f32)
        .clamp(0.20, 1.0);
    let desired_scale = match cfg.zoom_mode {
        ZoomMode::AutoFit => fit_scale,
        ZoomMode::Scale100 => 1.0,
        ZoomMode::Scale75 => 0.75,
        ZoomMode::Scale50 => 0.50,
    };
    let effective_scale = desired_scale.min(fit_scale).clamp(0.20, 1.0);

    let total_scr_w = (screen_w as f32 * effective_scale).ceil().max(80.0);
    let total_scr_h = (screen_h as f32 * effective_scale).ceil().max(100.0);
    let chassis_w = total_scr_w + bezel_x;
    let chassis_h = total_scr_h + bezel_top + bezel_bot;

    let group_h = pill_h + 8.0 + chassis_h;
    let group_y = container.y + ((container.h - group_h) * 0.5).max(outer_pad);
    let chassis_x = container.x + ((stage_left_w - chassis_w) * 0.5).max(outer_pad * 0.5);
    let pill_w = chassis_w.max(220.0).min((stage_left_w - outer_pad).max(180.0));
    let pill_x = chassis_x + (chassis_w - pill_w) * 0.5;

    let pill_bar = StageRect::new(pill_x, group_y, pill_w, pill_h);
    let chassis = StageRect::new(chassis_x, pill_bar.bottom() + 8.0, chassis_w, chassis_h);

    let scr_x = chassis.x + bezel_x * 0.5;
    let scr_y = chassis.y + bezel_top;
    let wv_h = if cfg.virtual_keyboard {
        (viewport_h as f32 * effective_scale)
            .ceil()
            .clamp(40.0, (total_scr_h - 24.0).max(40.0))
    } else {
        total_scr_h
    };
    let webview = StageRect::new(scr_x, scr_y, total_scr_w, wv_h);
    let keyboard = if cfg.virtual_keyboard {
        let kb_h = (total_scr_h - wv_h).max(0.0);
        if kb_h >= 12.0 {
            Some(StageRect::new(scr_x, webview.bottom(), total_scr_w, kb_h))
        } else {
            None
        }
    } else {
        None
    };

    let notch = if cfg.orientation == MobileOrientation::Portrait {
        let nw = (chassis.w * 0.24).clamp(44.0, 82.0);
        Some(StageRect::new(
            chassis.x + (chassis.w - nw) * 0.5,
            chassis.y + (bezel_top - 10.0) * 0.5,
            nw,
            10.0,
        ))
    } else {
        None
    };
    let bar_w = (chassis.w * 0.30).clamp(42.0, 96.0);
    let home_bar = StageRect::new(
        chassis.x + (chassis.w - bar_w) * 0.5,
        chassis.bottom() - bezel_bot * 0.5 - 2.0,
        bar_w,
        4.0,
    );

    MobileStageLayout {
        stage_bg,
        control_panel,
        pill_bar,
        chassis,
        webview,
        keyboard,
        notch,
        home_bar,
        effective_scale,
        screen_w,
        screen_h,
        viewport_w,
        viewport_h,
        dpr,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedUaOverride {
    pub user_agent: String,
    pub cdp_json: String,
}

pub fn build_device_metrics_cdp_json(cfg: &MobileSimConfig, scale: f32) -> String {
    let (screen_w, screen_h, dpr) = device_logical_dimensions(cfg);
    let (vp_w, vp_h, _) = effective_viewport_dimensions(cfg);
    let clamped_scale = if scale.is_finite() {
        scale.clamp(0.20, 2.0)
    } else {
        1.0
    };
    let (orient_type, angle) = match cfg.orientation {
        MobileOrientation::Portrait => ("portraitPrimary", 0),
        MobileOrientation::Landscape => ("landscapePrimary", 90),
    };
    json!({
        "width": vp_w,
        "height": vp_h,
        "deviceScaleFactor": dpr,
        "mobile": true,
        "scale": clamped_scale,
        "fitWindow": false,
        "screenWidth": screen_w,
        "screenHeight": screen_h,
        "screenOrientation": {
            "type": orient_type,
            "angle": angle
        }
    })
    .to_string()
}

pub fn build_user_agent_cdp_json(cfg: &MobileSimConfig) -> Option<ResolvedUaOverride> {
    let ua_mode = cfg.resolved_ua_mode();
    let model = profile_for_preset(cfg.preset)
        .map(|p| p.device_model)
        .unwrap_or("Mobile");
    match ua_mode {
        UaPlatformMode::DesktopPassThrough | UaPlatformMode::DeviceDefault => None,
        UaPlatformMode::AndroidChrome => {
            let ua = format!(
                "Mozilla/5.0 (Linux; Android 14; {model}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36"
            );
            let cdp_json = json!({
                "userAgent": ua,
                "platform": "Linux armv8l",
                "userAgentMetadata": {
                    "brands": [
                        { "brand": "Chromium", "version": "131" },
                        { "brand": "Not_A Brand", "version": "24" }
                    ],
                    "fullVersionList": [
                        { "brand": "Chromium", "version": "131.0.6778.200" },
                        { "brand": "Not_A Brand", "version": "24.0.0.0" }
                    ],
                    "platform": "Android",
                    "platformVersion": "14.0.0",
                    "architecture": "",
                    "model": model,
                    "mobile": true
                }
            })
            .to_string();
            Some(ResolvedUaOverride {
                user_agent: ua,
                cdp_json,
            })
        }
        UaPlatformMode::IosSafari => {
            let is_tablet = cfg.preset == DevicePresetId::IpadMini;
            let (ua, plat, meta_model) = if is_tablet {
                (
                    "Mozilla/5.0 (iPad; CPU OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1".to_string(),
                    "iPad",
                    "iPad",
                )
            } else {
                (
                    "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1".to_string(),
                    "iPhone",
                    "iPhone",
                )
            };
            let cdp_json = json!({
                "userAgent": ua,
                "platform": plat,
                "userAgentMetadata": {
                    "brands": [
                        { "brand": "Safari", "version": "17" },
                        { "brand": "Not_A Brand", "version": "24" }
                    ],
                    "fullVersionList": [
                        { "brand": "Safari", "version": "17.5" },
                        { "brand": "Not_A Brand", "version": "24.0.0.0" }
                    ],
                    "platform": "iOS",
                    "platformVersion": "17.5.0",
                    "architecture": "",
                    "model": meta_model,
                    "mobile": !is_tablet
                }
            })
            .to_string();
            Some(ResolvedUaOverride {
                user_agent: ua,
                cdp_json,
            })
        }
    }
}

pub fn build_emulated_media_cdp_json(color_scheme: ColorSchemeMode, mobile_media: bool) -> String {
    let mut features: Vec<Value> = if mobile_media {
        vec![
            json!({ "name": "hover", "value": "none" }),
            json!({ "name": "pointer", "value": "coarse" }),
            json!({ "name": "any-hover", "value": "none" }),
            json!({ "name": "any-pointer", "value": "coarse" }),
        ]
    } else {
        Vec::new()
    };
    match color_scheme {
        ColorSchemeMode::System => {}
        ColorSchemeMode::Light => {
            features.push(json!({ "name": "prefers-color-scheme", "value": "light" }));
        }
        ColorSchemeMode::Dark => {
            features.push(json!({ "name": "prefers-color-scheme", "value": "dark" }));
        }
    }
    json!({
        "media": "",
        "features": features
    })
    .to_string()
}

pub fn build_geolocation_cdp_json(geo: &MobileGeoOverride) -> Option<String> {
    if geo.preset == GeoPresetId::System {
        return None;
    }
    let lat = if geo.latitude.is_finite() {
        geo.latitude.clamp(-90.0, 90.0)
    } else {
        MEDAN_BASE_LAT
    };
    let lon = if geo.longitude.is_finite() {
        geo.longitude.clamp(-180.0, 180.0)
    } else {
        MEDAN_BASE_LON
    };
    let acc = if geo.accuracy.is_finite() {
        geo.accuracy.clamp(1.0, 5000.0)
    } else {
        15.0
    };
    Some(
        json!({
            "latitude": lat,
            "longitude": lon,
            "accuracy": acc
        })
        .to_string(),
    )
}