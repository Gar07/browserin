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

#[cfg(test)]
mod tests {
    use super::*;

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
