#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NetworkPreset {
    #[default]
    Normal,
    Fast4g,
    Slow3g,
    Offline,
    StrictOffline,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NetworkScope {
    #[default]
    Desktop,
    Mobile,
    Both,
}

impl NetworkScope {
    pub fn pane_preset(self, preset: NetworkPreset, mobile: bool) -> NetworkPreset {
        match (self, mobile) {
            (Self::Desktop, true) | (Self::Mobile, false) => NetworkPreset::Normal,
            _ => preset,
        }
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

/// Both Chromium adapters must undo cache and worker overrides on reset.
/// Force the cleanup when the previous transaction only partly succeeded.
pub fn cdp_commands(
    applied: NetworkPreset,
    target: NetworkPreset,
    force: bool,
) -> Vec<(&'static str, &'static str)> {
    use NetworkPreset::StrictOffline;
    let mut commands = Vec::with_capacity(4);
    if force || (applied == StrictOffline) != (target == StrictOffline) {
        let (cache, worker) = if target == StrictOffline {
            (r#"{"cacheDisabled":true}"#, r#"{"bypass":true}"#)
        } else {
            (r#"{"cacheDisabled":false}"#, r#"{"bypass":false}"#)
        };
        if target == StrictOffline {
            commands.push(("Network.enable", "{}"));
        }
        commands.push(("Network.setCacheDisabled", cache));
        commands.push(("Network.setBypassServiceWorker", worker));
        if target != StrictOffline && (applied == StrictOffline || force) {
            commands.push(("Network.disable", "{}"));
        }
    }
    commands.push(("Network.emulateNetworkConditions", cdp_params(target)));
    commands
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_strict_offline_bypasses_cache_and_service_workers() {
        use NetworkPreset::*;
        let strict = cdp_commands(Offline, StrictOffline, false);
        assert_eq!(strict[0], ("Network.enable", "{}"));
        assert_eq!(strict[1], ("Network.setCacheDisabled", r#"{"cacheDisabled":true}"#));
        assert_eq!(strict[2], ("Network.setBypassServiceWorker", r#"{"bypass":true}"#));
        assert_eq!(strict[3], ("Network.emulateNetworkConditions", cdp_params(StrictOffline)));
        assert_eq!(cdp_commands(Normal, Offline, false).len(), 1);
        for preset in [Normal, Slow3g, Fast4g, Offline] {
            let reset = cdp_commands(StrictOffline, preset, false);
            assert_eq!(reset, cdp_commands(Normal, preset, true));
            assert_eq!(reset[0].1, r#"{"cacheDisabled":false}"#);
            assert_eq!(reset[1].1, r#"{"bypass":false}"#);
            assert_eq!(reset.last().unwrap().1, cdp_params(preset));
        }
    }

    #[test]
    fn simulation_targets_only_selected_panes() {
        let preset = NetworkPreset::StrictOffline;
        assert_eq!(
            NetworkScope::Desktop.pane_preset(preset, true),
            NetworkPreset::Normal
        );
        assert_eq!(
            NetworkScope::Mobile.pane_preset(preset, false),
            NetworkPreset::Normal
        );
        assert_eq!(NetworkScope::Both.pane_preset(preset, true), preset);
        assert_eq!(NetworkScope::Both.pane_preset(preset, false), preset);
    }
}
