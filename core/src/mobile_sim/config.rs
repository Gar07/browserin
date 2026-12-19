use super::*;
use super::geo::MobileGeoOverride;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MobileSimConfig {
    pub enabled: bool,
    pub preset: DevicePresetId,
    pub custom_width: u32,
    pub custom_height: u32,
    pub custom_dpr: f32,
    pub orientation: MobileOrientation,
    pub ua_mode: UaPlatformMode,
    pub color_scheme: ColorSchemeMode,
    pub zoom_mode: ZoomMode,
    pub virtual_keyboard: bool,
    pub geo: MobileGeoOverride,
}

impl Default for MobileSimConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: DevicePresetId::Iphone15Pro,
            custom_width: 390,
            custom_height: 844,
            custom_dpr: 2.0,
            orientation: MobileOrientation::Portrait,
            ua_mode: UaPlatformMode::DeviceDefault,
            color_scheme: ColorSchemeMode::System,
            zoom_mode: ZoomMode::AutoFit,
            virtual_keyboard: false,
            geo: MobileGeoOverride::default(),
        }
    }
}

impl MobileSimConfig {
    pub fn preset_label(&self) -> &'static str {
        self.preset.label()
    }

    pub fn resolved_ua_mode(&self) -> UaPlatformMode {
        match self.ua_mode {
            UaPlatformMode::DeviceDefault => profile_for_preset(self.preset)
                .map(|p| p.default_ua)
                .unwrap_or(UaPlatformMode::AndroidChrome),
            explicit => explicit,
        }
    }
}

pub fn parse_custom_device_inputs(
    width_raw: &str,
    height_raw: &str,
    dpr_raw: &str,
) -> Result<(u32, u32, f32), String> {
    let w = width_raw
        .trim()
        .parse::<u32>()
        .map_err(|_| "Width harus berupa angka bulat (240..1600).".to_string())?;
    let h = height_raw
        .trim()
        .parse::<u32>()
        .map_err(|_| "Height harus berupa angka bulat (320..2400).".to_string())?;
    let dpr = dpr_raw
        .trim()
        .replace(',', ".")
        .parse::<f32>()
        .map_err(|_| "DPR harus berupa angka desimal (1.0..4.0).".to_string())?;
    if !(240..=1600).contains(&w) {
        return Err("Width harus di antara 240 dan 1600 px.".into());
    }
    if !(320..=2400).contains(&h) {
        return Err("Height harus di antara 320 dan 2400 px.".into());
    }
    if !dpr.is_finite() || !(1.0..=4.0).contains(&dpr) {
        return Err("DPR harus di antara 1.0 dan 4.0.".into());
    }
    Ok((w, h, dpr))
}

pub fn parse_custom_coords_inputs(
    lat_raw: &str,
    lon_raw: &str,
    acc_raw: &str,
) -> Result<(f64, f64, f64), String> {
    let lat = lat_raw
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .map_err(|_| "Latitude harus berupa angka valid (-90..90).".to_string())?;
    let lon = lon_raw
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .map_err(|_| "Longitude harus berupa angka valid (-180..180).".to_string())?;
    let acc = acc_raw
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .map_err(|_| "Accuracy harus berupa angka positif (1..5000 m).".to_string())?;

    if !lat.is_finite() || !(-90.0..=90.0).contains(&lat) {
        return Err("Latitude harus di antara -90.0 dan 90.0.".into());
    }
    if !lon.is_finite() || !(-180.0..=180.0).contains(&lon) {
        return Err("Longitude harus di antara -180.0 dan 180.0.".into());
    }
    if !acc.is_finite() || !(1.0..=5000.0).contains(&acc) {
        return Err("Accuracy harus di antara 1 dan 5000 meter.".into());
    }
    Ok((lat, lon, acc))
}

/// Returns `(screen_width, screen_height, dpr)` after Portrait/Landscape rotation
/// before subtracting any on-screen Virtual Keyboard.
pub fn device_logical_dimensions(cfg: &MobileSimConfig) -> (u32, u32, f32) {
    let (base_w, base_h, base_dpr) = if let Some(prof) = profile_for_preset(cfg.preset) {
        (prof.width, prof.height, prof.dpr)
    } else {
        (
            cfg.custom_width.clamp(240, 1600),
            cfg.custom_height.clamp(320, 2400),
            if cfg.custom_dpr.is_finite() {
                cfg.custom_dpr.clamp(1.0, 4.0)
            } else {
                2.0
            },
        )
    };
    match cfg.orientation {
        MobileOrientation::Portrait => (base_w, base_h, base_dpr),
        MobileOrientation::Landscape => (base_h, base_w, base_dpr),
    }
}

/// Returns effective CSS viewport `(width, height, dpr)` accounting for
/// Virtual Keyboard height reduction when toggled on.
pub fn effective_viewport_dimensions(cfg: &MobileSimConfig) -> (u32, u32, f32) {
    let (w, h, dpr) = device_logical_dimensions(cfg);
    let eff_h = if cfg.virtual_keyboard {
        let kb = VIRTUAL_KEYBOARD_HEIGHT_DIP.min(h.saturating_sub(160));
        h.saturating_sub(kb).max(160)
    } else {
        h
    };
    (w, eff_h, dpr)
}