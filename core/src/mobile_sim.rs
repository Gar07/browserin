//! Platform-neutral core definitions, layout math, geolocation helpers,
//! and CDP payload builders for standalone Complete Mobile Simulation.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::f64::consts::PI;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const VIRTUAL_KEYBOARD_HEIGHT_DIP: u32 = 280;
pub const MEDAN_BASE_LAT: f64 = 3.610529494852068;
pub const MEDAN_BASE_LON: f64 = 98.71495259534912;
pub const MEDAN_RANDOM_RADIUS_M: f64 = 5000.0;
const EARTH_RADIUS_M: f64 = 6_371_000.0;

static GEO_RNG_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DevicePresetId {
    IphoneSe,
    Iphone15Pro,
    Iphone15ProMax,
    Pixel8,
    GalaxyS24,
    IpadMini,
    Custom,
}

impl DevicePresetId {
    pub const ALL: [Self; 7] = [
        Self::IphoneSe,
        Self::Iphone15Pro,
        Self::Iphone15ProMax,
        Self::Pixel8,
        Self::GalaxyS24,
        Self::IpadMini,
        Self::Custom,
    ];

    pub fn id_str(self) -> &'static str {
        match self {
            Self::IphoneSe => "iphone_se",
            Self::Iphone15Pro => "iphone_15_pro",
            Self::Iphone15ProMax => "iphone_15_pro_max",
            Self::Pixel8 => "pixel_8",
            Self::GalaxyS24 => "galaxy_s24",
            Self::IpadMini => "ipad_mini",
            Self::Custom => "custom",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id_str() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::IphoneSe => "iPhone SE",
            Self::Iphone15Pro => "iPhone 15 Pro",
            Self::Iphone15ProMax => "iPhone 15 Pro Max",
            Self::Pixel8 => "Pixel 8",
            Self::GalaxyS24 => "Galaxy S24",
            Self::IpadMini => "iPad Mini",
            Self::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceCategory {
    Phone,
    Tablet,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobileDeviceProfile {
    pub id: DevicePresetId,
    pub label: &'static str,
    pub category: DeviceCategory,
    pub width: u32,
    pub height: u32,
    pub dpr: f32,
    pub default_ua: UaPlatformMode,
    pub device_model: &'static str,
}

pub const MOBILE_DEVICE_CATALOG: [MobileDeviceProfile; 6] = [
    MobileDeviceProfile {
        id: DevicePresetId::IphoneSe,
        label: "iPhone SE",
        category: DeviceCategory::Phone,
        width: 375,
        height: 667,
        dpr: 2.0,
        default_ua: UaPlatformMode::IosSafari,
        device_model: "iPhone",
    },
    MobileDeviceProfile {
        id: DevicePresetId::Iphone15Pro,
        label: "iPhone 15 Pro",
        category: DeviceCategory::Phone,
        width: 393,
        height: 852,
        dpr: 3.0,
        default_ua: UaPlatformMode::IosSafari,
        device_model: "iPhone",
    },
    MobileDeviceProfile {
        id: DevicePresetId::Iphone15ProMax,
        label: "iPhone 15 Pro Max",
        category: DeviceCategory::Phone,
        width: 430,
        height: 932,
        dpr: 3.0,
        default_ua: UaPlatformMode::IosSafari,
        device_model: "iPhone",
    },
    MobileDeviceProfile {
        id: DevicePresetId::Pixel8,
        label: "Pixel 8",
        category: DeviceCategory::Phone,
        width: 412,
        height: 915,
        dpr: 2.625,
        default_ua: UaPlatformMode::AndroidChrome,
        device_model: "Pixel 8",
    },
    MobileDeviceProfile {
        id: DevicePresetId::GalaxyS24,
        label: "Galaxy S24",
        category: DeviceCategory::Phone,
        width: 360,
        height: 780,
        dpr: 3.0,
        default_ua: UaPlatformMode::AndroidChrome,
        device_model: "SM-S921B",
    },
    MobileDeviceProfile {
        id: DevicePresetId::IpadMini,
        label: "iPad Mini",
        category: DeviceCategory::Tablet,
        width: 744,
        height: 1133,
        dpr: 2.0,
        default_ua: UaPlatformMode::IosSafari,
        device_model: "iPad",
    },
];

pub fn profile_for_preset(preset: DevicePresetId) -> Option<MobileDeviceProfile> {
    MOBILE_DEVICE_CATALOG.into_iter().find(|p| p.id == preset)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MobileOrientation {
    Portrait,
    Landscape,
}

impl MobileOrientation {
    pub fn id_str(self) -> &'static str {
        match self {
            Self::Portrait => "portrait",
            Self::Landscape => "landscape",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "portrait" => Some(Self::Portrait),
            "landscape" => Some(Self::Landscape),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Portrait => "Portrait",
            Self::Landscape => "Landscape",
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::Portrait => Self::Landscape,
            Self::Landscape => Self::Portrait,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorSchemeMode {
    System,
    Light,
    Dark,
}

impl ColorSchemeMode {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn id_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.id_str() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Sistem",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoomMode {
    AutoFit,
    Scale100,
    Scale75,
    Scale50,
}

impl ZoomMode {
    pub const ALL: [Self; 4] = [Self::AutoFit, Self::Scale100, Self::Scale75, Self::Scale50];

    pub fn id_str(self) -> &'static str {
        match self {
            Self::AutoFit => "auto",
            Self::Scale100 => "100",
            Self::Scale75 => "75",
            Self::Scale50 => "50",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|z| z.id_str() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AutoFit => "Auto Fit",
            Self::Scale100 => "100%",
            Self::Scale75 => "75%",
            Self::Scale50 => "50%",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UaPlatformMode {
    DeviceDefault,
    AndroidChrome,
    IosSafari,
    DesktopPassThrough,
}

impl UaPlatformMode {
    pub const ALL: [Self; 4] = [
        Self::DeviceDefault,
        Self::AndroidChrome,
        Self::IosSafari,
        Self::DesktopPassThrough,
    ];

    pub fn id_str(self) -> &'static str {
        match self {
            Self::DeviceDefault => "device_default",
            Self::AndroidChrome => "android",
            Self::IosSafari => "ios",
            Self::DesktopPassThrough => "desktop",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|u| u.id_str() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::DeviceDefault => "Default Device",
            Self::AndroidChrome => "Android Chrome",
            Self::IosSafari => "iOS Safari",
            Self::DesktopPassThrough => "Desktop",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeoPresetId {
    System,
    Medan,
    Jakarta,
    Surabaya,
    Makassar,
    Singapore,
    Tokyo,
    London,
    Custom,
}

impl GeoPresetId {
    pub const ALL: [Self; 9] = [
        Self::System,
        Self::Medan,
        Self::Jakarta,
        Self::Surabaya,
        Self::Makassar,
        Self::Singapore,
        Self::Tokyo,
        Self::London,
        Self::Custom,
    ];

    pub fn id_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Medan => "medan",
            Self::Jakarta => "jakarta",
            Self::Surabaya => "surabaya",
            Self::Makassar => "makassar",
            Self::Singapore => "singapore",
            Self::Tokyo => "tokyo",
            Self::London => "london",
            Self::Custom => "custom",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.id_str() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Medan => "Medan",
            Self::Jakarta => "Jakarta",
            Self::Surabaya => "Surabaya",
            Self::Makassar => "Makassar",
            Self::Singapore => "Singapore",
            Self::Tokyo => "Tokyo",
            Self::London => "London",
            Self::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeoRandomRadius {
    Km1,
    Km5,
    Km10,
    Km15,
}

impl GeoRandomRadius {
    pub const ALL: [Self; 4] = [Self::Km1, Self::Km5, Self::Km10, Self::Km15];

    pub fn id_str(self) -> &'static str {
        match self {
            Self::Km1 => "1km",
            Self::Km5 => "5km",
            Self::Km10 => "10km",
            Self::Km15 => "15km",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.id_str() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Km1 => "1 km",
            Self::Km5 => "5 km",
            Self::Km10 => "10 km",
            Self::Km15 => "15 km",
        }
    }

    pub fn meters(self) -> f64 {
        match self {
            Self::Km1 => 1000.0,
            Self::Km5 => 5000.0,
            Self::Km10 => 10000.0,
            Self::Km15 => 15000.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MobileGeoOverride {
    pub preset: GeoPresetId,
    pub base_latitude: f64,
    pub base_longitude: f64,
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy: f64,
    pub random_radius: GeoRandomRadius,
}

impl Default for MobileGeoOverride {
    fn default() -> Self {
        Self {
            preset: GeoPresetId::System,
            base_latitude: MEDAN_BASE_LAT,
            base_longitude: MEDAN_BASE_LON,
            latitude: MEDAN_BASE_LAT,
            longitude: MEDAN_BASE_LON,
            accuracy: 15.0,
            random_radius: GeoRandomRadius::Km5,
        }
    }
}

impl MobileGeoOverride {
    pub fn apply_preset(&mut self, preset: GeoPresetId) {
        self.preset = preset;
        match preset {
            GeoPresetId::System | GeoPresetId::Custom => {}
            GeoPresetId::Medan => {
                self.base_latitude = MEDAN_BASE_LAT;
                self.base_longitude = MEDAN_BASE_LON;
                self.accuracy = 15.0;
                self.randomize_within_radius();
            }
            GeoPresetId::Jakarta => self.set_fixed_base(-6.2088, 106.8456, 15.0),
            GeoPresetId::Surabaya => self.set_fixed_base(-7.2575, 112.7521, 15.0),
            GeoPresetId::Makassar => self.set_fixed_base(-5.1477, 119.4327, 15.0),
            GeoPresetId::Singapore => self.set_fixed_base(1.3521, 103.8198, 15.0),
            GeoPresetId::Tokyo => self.set_fixed_base(35.6762, 139.6503, 15.0),
            GeoPresetId::London => self.set_fixed_base(51.5074, -0.1278, 15.0),
        }
    }

    fn set_fixed_base(&mut self, lat: f64, lon: f64, acc: f64) {
        self.base_latitude = lat;
        self.base_longitude = lon;
        self.latitude = lat;
        self.longitude = lon;
        self.accuracy = acc;
    }

    pub fn set_custom_coords(&mut self, lat: f64, lon: f64, acc: f64) {
        self.preset = GeoPresetId::Custom;
        self.set_fixed_base(lat, lon, acc);
    }

    /// Randomizes active `(latitude, longitude)` within `self.random_radius` around the
    /// active preset or custom base coordinate. If currently on `System`, switches to
    /// `Medan` base before randomizing.
    pub fn randomize_within_radius(&mut self) {
        if self.preset == GeoPresetId::System {
            self.preset = GeoPresetId::Medan;
            self.base_latitude = MEDAN_BASE_LAT;
            self.base_longitude = MEDAN_BASE_LON;
            self.accuracy = 15.0;
        }
        let (u1, u2) = next_unit_pair();
        let (lat, lon) = point_within_radius_m(
            self.base_latitude,
            self.base_longitude,
            self.random_radius.meters(),
            u1,
            u2,
        );
        self.latitude = lat;
        self.longitude = lon;
    }

    pub fn is_overriding(&self) -> bool {
        self.preset != GeoPresetId::System
    }

    pub fn summary_text(&self) -> String {
        if self.preset == GeoPresetId::System {
            "Lokasi Sistem".to_string()
        } else {
            format!(
                "{:.4}, {:.4} | {} m",
                self.latitude,
                self.longitude,
                self.accuracy.round() as i64
            )
        }
    }
}

/// Generates a point uniformly distributed inside a circle of `max_radius_m`
/// meters around `(base_lat, base_lon)` using normalized unit variates `u_dist`
/// and `u_angle` in `[0, 1]`.
pub fn point_within_radius_m(
    base_lat: f64,
    base_lon: f64,
    max_radius_m: f64,
    u_dist: f64,
    u_angle: f64,
) -> (f64, f64) {
    let radius_m = max_radius_m.max(0.0) * u_dist.clamp(0.0, 1.0).sqrt();
    let theta = 2.0 * PI * u_angle.rem_euclid(1.0);
    let ang_dist = radius_m / EARTH_RADIUS_M;

    let lat1 = base_lat.to_radians();
    let lon1 = base_lon.to_radians();
    let sin_lat1 = lat1.sin();
    let cos_lat1 = lat1.cos();
    let sin_ad = ang_dist.sin();
    let cos_ad = ang_dist.cos();

    let sin_lat2 = (sin_lat1 * cos_ad + cos_lat1 * sin_ad * theta.cos()).clamp(-1.0, 1.0);
    let lat2 = sin_lat2.asin();
    let lon2 = lon1 + (theta.sin() * sin_ad * cos_lat1).atan2(cos_ad - sin_lat1 * sin_lat2);

    let mut lon_deg = lon2.to_degrees();
    if lon_deg > 180.0 {
        lon_deg -= 360.0;
    } else if lon_deg < -180.0 {
        lon_deg += 360.0;
    }
    (lat2.to_degrees().clamp(-90.0, 90.0), lon_deg)
}

/// Computes the great-circle Haversine distance in meters between two WGS-84 coordinates.
pub fn haversine_distance_m(lat1_deg: f64, lon1_deg: f64, lat2_deg: f64, lon2_deg: f64) -> f64 {
    let lat1 = lat1_deg.to_radians();
    let lat2 = lat2_deg.to_radians();
    let dlat = (lat2_deg - lat1_deg).to_radians();
    let dlon = (lon2_deg - lon1_deg).to_radians();
    let a = (dlat * 0.5).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon * 0.5).sin().powi(2);
    let c = 2.0 * a.sqrt().clamp(0.0, 1.0).asin();
    EARTH_RADIUS_M * c
}

fn next_unit_pair() -> (f64, f64) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let seq = GEO_RNG_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut x = nanos ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut splitmix = || -> u64 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let u1 = ((splitmix() >> 11) as f64) / ((1_u64 << 53) as f64);
    let u2 = ((splitmix() >> 11) as f64) / ((1_u64 << 53) as f64);
    (u1, u2)
}

pub fn randomize_medan_coords() -> (f64, f64) {
    let (u1, u2) = next_unit_pair();
    point_within_radius_m(MEDAN_BASE_LAT, MEDAN_BASE_LON, MEDAN_RANDOM_RADIUS_M, u1, u2)
}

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

pub const IPHONE_USER_AGENT: &str =
    "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1";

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
                    IPHONE_USER_AGENT.to_string(),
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

/// Urutan perintah CDP untuk memulihkan tab dari simulasi mobile kembali ke browser desktop normal.
pub const DESKTOP_EMULATION_RESET_CDP_CALLS: [(&str, &str); 7] = [
    ("Emulation.setUserAgentOverride", r#"{"userAgent":""}"#),
    ("Emulation.resetPageScaleFactor", "{}"),
    ("Emulation.clearDeviceMetricsOverride", "{}"),
    ("Emulation.setTouchEmulationEnabled", r#"{"enabled":false}"#),
    ("Emulation.setEmitTouchEventsForMouse", r#"{"enabled":false}"#),
    ("Emulation.setEmulatedMedia", r#"{"media":"","features":[]}"#),
    ("Emulation.clearGeolocationOverride", "{}"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_catalog_has_valid_profiles() {
        assert_eq!(MOBILE_DEVICE_CATALOG.len(), 6);
        for prof in MOBILE_DEVICE_CATALOG {
            assert!(prof.width >= 320);
            assert!(prof.height >= 568);
            assert!(prof.dpr >= 1.0 && prof.dpr <= 4.0);
        }
    }

    #[test]
    fn orientation_and_virtual_keyboard_adjust_effective_dimensions() {
        let mut cfg = MobileSimConfig::default();
        assert_eq!(device_logical_dimensions(&cfg), (393, 852, 3.0));
        assert_eq!(effective_viewport_dimensions(&cfg), (393, 852, 3.0));

        cfg.virtual_keyboard = true;
        assert_eq!(effective_viewport_dimensions(&cfg), (393, 852 - 280, 3.0));

        cfg.orientation = MobileOrientation::Landscape;
        assert_eq!(device_logical_dimensions(&cfg), (852, 393, 3.0));
        assert_eq!(effective_viewport_dimensions(&cfg), (852, 160, 3.0));
    }

    #[test]
    fn stage_layout_never_overlaps_across_window_sizes() {
        for (cw, ch) in [(1440.0_f32, 820.0_f32), (1024.0, 680.0), (640.0, 520.0)] {
            for preset in DevicePresetId::ALL {
                for kb in [false, true] {
                    let cfg = MobileSimConfig {
                        enabled: true,
                        preset,
                        virtual_keyboard: kb,
                        ..MobileSimConfig::default()
                    };
                    let layout = compute_stage_layout(StageRect::new(0.0, 80.0, cw, ch), &cfg);
                    assert!(!layout.chassis.overlaps(layout.control_panel));
                    assert!(!layout.webview.overlaps(layout.control_panel));
                    assert!(!layout.pill_bar.overlaps(layout.chassis));
                    assert!(layout.webview.x >= layout.chassis.x);
                    assert!(layout.webview.right() <= layout.chassis.right());
                    assert!(layout.webview.y >= layout.chassis.y);
                    assert!(layout.webview.bottom() <= layout.chassis.bottom());
                    if let Some(kb_rect) = layout.keyboard {
                        assert!(!layout.webview.overlaps(kb_rect));
                        assert!(kb_rect.bottom() <= layout.chassis.bottom());
                    }
                }
            }
        }
    }

    #[test]
    fn medan_random_points_stay_within_five_km_radius() {
        for u1 in [0.0_f64, 0.05, 0.25, 0.5, 0.85, 1.0] {
            for u2 in [0.0_f64, 0.125, 0.37, 0.5, 0.75, 0.999] {
                let (lat, lon) = point_within_radius_m(
                    MEDAN_BASE_LAT,
                    MEDAN_BASE_LON,
                    MEDAN_RANDOM_RADIUS_M,
                    u1,
                    u2,
                );
                let dist = haversine_distance_m(MEDAN_BASE_LAT, MEDAN_BASE_LON, lat, lon);
                assert!(
                    dist <= MEDAN_RANDOM_RADIUS_M + 0.01,
                    "u1={u1} u2={u2} dist={dist}m exceeded 5km"
                );
            }
        }
        let mut geo = MobileGeoOverride::default();
        for _ in 0..16 {
            geo.apply_preset(GeoPresetId::Medan);
            let dist = haversine_distance_m(
                MEDAN_BASE_LAT,
                MEDAN_BASE_LON,
                geo.latitude,
                geo.longitude,
            );
            assert!(dist <= MEDAN_RANDOM_RADIUS_M + 0.01);
        }
    }

    #[test]
    fn custom_device_and_coords_validators_reject_invalid_values() {
        assert_eq!(parse_custom_device_inputs("412", "915", "2.625").unwrap(), (412, 915, 2.625));
        assert!(parse_custom_device_inputs("100", "915", "2.0").is_err());
        assert!(parse_custom_device_inputs("400", "900", "5.0").is_err());

        assert_eq!(parse_custom_coords_inputs("3.6105", "98.7149", "20").unwrap(), (3.6105, 98.7149, 20.0));
        assert!(parse_custom_coords_inputs("95.0", "98.0", "15").is_err());
        assert!(parse_custom_coords_inputs("3.6", "-181.0", "15").is_err());
        assert!(parse_custom_coords_inputs("3.6", "98.7", "0").is_err());
    }

    #[test]
    fn randomizes_any_preset_and_custom_within_selected_radius() {
        for (preset, radius) in [
            (GeoPresetId::Medan, GeoRandomRadius::Km1),
            (GeoPresetId::Jakarta, GeoRandomRadius::Km5),
            (GeoPresetId::Tokyo, GeoRandomRadius::Km10),
            (GeoPresetId::London, GeoRandomRadius::Km15),
        ] {
            let mut geo = MobileGeoOverride::default();
            geo.random_radius = radius;
            geo.apply_preset(preset);
            for _ in 0..8 {
                geo.randomize_within_radius();
                let dist = haversine_distance_m(
                    geo.base_latitude,
                    geo.base_longitude,
                    geo.latitude,
                    geo.longitude,
                );
                assert!(
                    dist <= radius.meters() + 0.01,
                    "preset={preset:?} radius={radius:?} dist={dist} exceeded limit"
                );
            }
        }

        let mut custom = MobileGeoOverride::default();
        custom.set_custom_coords(-6.9175, 107.6191, 20.0);
        assert_eq!(custom.latitude, -6.9175);
        assert_eq!(custom.longitude, 107.6191);
        custom.random_radius = GeoRandomRadius::Km10;
        custom.randomize_within_radius();
        let dist = haversine_distance_m(-6.9175, 107.6191, custom.latitude, custom.longitude);
        assert!(dist <= 10_000.01);
    }

    #[test]
    fn cdp_json_builders_produce_valid_payloads() {
        let mut cfg = MobileSimConfig {
            enabled: true,
            preset: DevicePresetId::Pixel8,
            color_scheme: ColorSchemeMode::Dark,
            ..MobileSimConfig::default()
        };
        cfg.geo.apply_preset(GeoPresetId::Jakarta);

        let metrics: Value = serde_json::from_str(&build_device_metrics_cdp_json(&cfg, 0.72)).unwrap();
        assert_eq!(metrics["width"], 412);
        assert_eq!(metrics["height"], 915);
        assert_eq!(metrics["mobile"], true);
        assert_eq!(metrics["fitWindow"], false);
        assert!((metrics["scale"].as_f64().unwrap() - 0.72).abs() < 0.001);
        assert_eq!(metrics["screenOrientation"]["type"], "portraitPrimary");

        let ua_ov = build_user_agent_cdp_json(&cfg).expect("pixel 8 ua");
        let ua_val: Value = serde_json::from_str(&ua_ov.cdp_json).unwrap();
        assert_eq!(ua_val["userAgentMetadata"]["platform"], "Android");
        assert_eq!(ua_val["userAgentMetadata"]["mobile"], true);

        let media: Value =
            serde_json::from_str(&build_emulated_media_cdp_json(ColorSchemeMode::Dark, true)).unwrap();
        let feats = media["features"].as_array().unwrap();
        assert!(feats.iter().any(|f| f["name"] == "pointer" && f["value"] == "coarse"));
        assert!(feats.iter().any(|f| f["name"] == "prefers-color-scheme" && f["value"] == "dark"));

        let geo_json = build_geolocation_cdp_json(&cfg.geo).expect("jakarta geo");
        let geo_val: Value = serde_json::from_str(&geo_json).unwrap();
        assert_eq!(geo_val["latitude"], -6.2088);
        assert_eq!(geo_val["longitude"], 106.8456);

        cfg.geo.apply_preset(GeoPresetId::System);
        assert!(build_geolocation_cdp_json(&cfg.geo).is_none());
    }

    #[test]
    fn desktop_reset_cdp_calls_omit_invalid_touch_points_and_clear_ua_media() {
        assert_eq!(DESKTOP_EMULATION_RESET_CDP_CALLS.len(), 7);
        for (method, params) in DESKTOP_EMULATION_RESET_CDP_CALLS {
            let parsed: Value = serde_json::from_str(params).expect("valid CDP JSON");
            if method == "Emulation.setTouchEmulationEnabled" {
                assert_eq!(parsed["enabled"], false);
                assert!(
                    parsed.get("maxTouchPoints").is_none(),
                    "maxTouchPoints:0 ditolak CDP saat touch dimatikan"
                );
            } else if method == "Emulation.setUserAgentOverride" {
                assert_eq!(parsed["userAgent"], "");
            } else if method == "Emulation.setEmulatedMedia" {
                assert_eq!(parsed["media"], "");
                assert_eq!(parsed["features"].as_array().map(|a| a.len()), Some(0));
            }
        }
    }
}
