pub use roletab_core::network_simulation::{NetworkPreset, NetworkScope};
use roletab_core::state::Language;

pub use roletab_core::navigation_timing::{NavigationTiming, TIMING_SCRIPT};

pub const PRESETS: [(&str, NetworkPreset); 5] = [
    ("normal", NetworkPreset::Normal),
    ("4g", NetworkPreset::Fast4g),
    ("3g", NetworkPreset::Slow3g),
    ("offline", NetworkPreset::Offline),
    ("strict", NetworkPreset::StrictOffline),
];

pub const SCOPES: [(&str, NetworkScope); 3] = [
    ("desktop", NetworkScope::Desktop),
    ("mobile", NetworkScope::Mobile),
    ("both", NetworkScope::Both),
];

pub fn preset_label(preset: NetworkPreset, language: &Language) -> &'static str {
    match preset {
        NetworkPreset::Normal => "Normal",
        NetworkPreset::Fast4g => "4G",
        NetworkPreset::Slow3g => "3G",
        NetworkPreset::Offline => "Offline",
        NetworkPreset::StrictOffline => language.text("Offline Ketat", "Strict Offline"),
    }
}

pub fn scope_label(scope: NetworkScope, language: &Language) -> &'static str {
    match scope {
        NetworkScope::Desktop => "Desktop",
        NetworkScope::Mobile => "Mobile",
        NetworkScope::Both => language.text("Keduanya", "Both"),
    }
}

#[cfg(test)]
use roletab_core::network_simulation::cdp_params;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn network_reset_removes_limits_and_offline_is_explicit() {
        let params =
            |preset: NetworkPreset| serde_json::from_str::<Value>(cdp_params(preset)).unwrap();
        assert_eq!(params(NetworkPreset::Normal)["downloadThroughput"], -1);
        assert_eq!(params(NetworkPreset::Normal)["uploadThroughput"], -1);
        assert_eq!(params(NetworkPreset::Normal)["latency"], 0);
        assert_eq!(params(NetworkPreset::Normal)["offline"], false);
        assert_eq!(params(NetworkPreset::Offline)["offline"], true);
        assert_eq!(params(NetworkPreset::Fast4g)["downloadThroughput"], 500000);
        assert_eq!(params(NetworkPreset::Slow3g)["latency"], 400);
    }
}
