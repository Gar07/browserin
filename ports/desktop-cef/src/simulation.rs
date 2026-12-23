use roletab_core::network_simulation::{cdp_commands, NetworkPreset};

type Command = (&'static str, &'static str);

/// One ordered CDP transaction per browser instance. Only the host owns
/// message IDs. A later selection replaces the queued target, never a reply.
#[derive(Default)]
pub struct PaneSimulation {
    applied: NetworkPreset,
    requested: NetworkPreset,
    running: Option<NetworkPreset>,
    remaining: std::vec::IntoIter<Command>,
    rolling_back: bool,
    pub failed: bool,
    pub initial_url: Option<String>,
}

impl PaneSimulation {
    pub fn pending(&self) -> bool {
        self.running.is_some()
    }

    pub fn request(&mut self, target: NetworkPreset) -> Option<Command> {
        self.requested = target;
        if self.pending() || (self.applied == target && !self.failed) {
            return None;
        }
        self.remaining = cdp_commands(self.applied, target, self.failed).into_iter();
        self.failed = false;
        self.running = Some(target);
        self.remaining.next()
    }

    pub fn complete(&mut self, success: bool) -> Option<Command> {
        let target = self.running?;
        if !success && !self.rolling_back {
            self.rolling_back = true;
            self.remaining = cdp_commands(target, self.applied, true).into_iter();
            return self.remaining.next();
        }
        if success {
            if let Some(command) = self.remaining.next() {
                return Some(command);
            }
            if !self.rolling_back {
                self.applied = target;
            }
        }
        self.failed = self.rolling_back;
        self.rolling_back = false;
        self.running = None;
        if self.requested != target {
            return self.request(self.requested);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use NetworkPreset::*;

    #[test]
    fn rapid_selection_waits_for_all_replies_and_runs_only_the_last_choice() {
        let mut pane = PaneSimulation::default();
        assert!(pane.request(StrictOffline).is_some());
        assert!(pane.request(Slow3g).is_none());
        assert!(pane.request(Normal).is_none());
        for _ in 0..3 {
            assert!(pane.complete(true).is_some());
            assert_eq!(pane.applied, Normal);
        }
        assert_eq!(pane.complete(true).unwrap().0, "Network.setCacheDisabled");
        assert_eq!(pane.applied, StrictOffline);
        while pane.complete(true).is_some() {}
        assert_eq!(pane.applied, Normal);
        assert!(!pane.pending() && !pane.failed);
    }

    #[test]
    fn partial_failure_rolls_back_and_failed_cleanup_can_be_retried() {
        for rollback_ok in [true, false] {
            let mut pane = PaneSimulation::default();
            pane.request(Offline).unwrap();
            assert!(pane.complete(true).is_none());
            pane.request(StrictOffline).unwrap();
            pane.complete(true).unwrap();
            pane.complete(true).unwrap();
            assert_eq!(pane.complete(false).unwrap().1, r#"{"cacheDisabled":false}"#);
            while pane.complete(rollback_ok).is_some() {}
            assert_eq!(pane.applied, Offline);
            assert!(pane.failed && !pane.pending());
            assert!(pane.request(Offline).is_some());
            while pane.complete(true).is_some() {}
            assert!(!pane.failed);
        }
    }
}
