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

pub fn cdp_params(preset: NetworkPreset) -> &'static str {
    match preset {
        NetworkPreset::Normal => {
            r#"{"offline":false,"latency":0,"downloadThroughput":-1,"uploadThroughput":-1,"connectionType":"none"}"#
        }
        NetworkPreset::Fast4g => {
            r#"{"offline":false,"latency":60,"downloadThroughput":500000,"uploadThroughput":375000,"connectionType":"cellular4g"}"#
        }
        NetworkPreset::Slow3g => {
            r#"{"offline":false,"latency":400,"downloadThroughput":50000,"uploadThroughput":50000,"connectionType":"cellular3g"}"#
        }
        NetworkPreset::Offline | NetworkPreset::StrictOffline => {
            r#"{"offline":true,"latency":0,"downloadThroughput":0,"uploadThroughput":0,"connectionType":"none"}"#
        }
    }
}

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
