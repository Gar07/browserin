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

mod geo;
mod config;
mod stage;
#[cfg(test)]
mod tests;
pub use geo::MobileGeoOverride;
pub use geo::{haversine_distance_m, point_within_radius_m, randomize_medan_coords};
pub use config::MobileSimConfig;
pub use config::{device_logical_dimensions, effective_viewport_dimensions, parse_custom_coords_inputs, parse_custom_device_inputs};
pub use stage::{StageRect, MobileStageLayout, ResolvedUaOverride, compute_stage_layout, build_device_metrics_cdp_json, build_user_agent_cdp_json, build_emulated_media_cdp_json, build_geolocation_cdp_json};