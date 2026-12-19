use super::*;

/// Prevents desktop <-> mobile `SourceChanged` feedback loops and keeps companion sync strictly
/// on safe URL (`GET`) navigation transitions.
#[derive(Debug, Clone, Default)]
pub struct UrlSyncGuard {
    last_desktop: String,
    last_mobile: String,
    suppress_desktop_until: Option<(String, u64)>,
    suppress_mobile_until: Option<(String, u64)>,
}

const SYNC_SUPPRESS_WINDOW_MS: u64 = 2_500;

fn is_syncable_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with("http://") || trimmed.starts_with("https://")
}

impl UrlSyncGuard {
    pub fn reset(&mut self) {
        self.last_desktop.clear();
        self.last_mobile.clear();
        self.suppress_desktop_until = None;
        self.suppress_mobile_until = None;
    }

    /// Marks an explicit navigation initiated from the shared browser toolbar/omnibox so neither
    /// pane bounces that initial navigation back to the other.
    pub fn note_shared_navigation(&mut self, url: &str, now_ms: u64) {
        let trimmed = url.trim().to_string();
        if !is_syncable_url(&trimmed) {
            return;
        }
        self.last_desktop = trimmed.clone();
        self.last_mobile = trimmed.clone();
        let exp = now_ms.saturating_add(SYNC_SUPPRESS_WINDOW_MS);
        self.suppress_desktop_until = Some((trimmed.clone(), exp));
        self.suppress_mobile_until = Some((trimmed, exp));
    }

    /// Evaluates whether a `SourceChanged` event from `source` should navigate `source.other()`
    /// to `new_url` via `GET`.
    pub fn on_source_changed(
        &mut self,
        source: PaneRole,
        new_url: &str,
        now_ms: u64,
    ) -> Option<(PaneRole, String)> {
        let trimmed = new_url.trim().to_string();
        if !is_syncable_url(&trimmed) {
            return None;
        }

        match source {
            PaneRole::Desktop => {
                if let Some((sup_url, exp)) = &self.suppress_desktop_until {
                    if now_ms <= *exp && sup_url == &trimmed {
                        self.suppress_desktop_until = None;
                        self.last_desktop = trimmed;
                        return None;
                    }
                }
                if self.last_desktop == trimmed && self.last_mobile == trimmed {
                    return None;
                }
                self.last_desktop = trimmed.clone();
                if self.last_mobile == trimmed {
                    return None;
                }
                self.last_mobile = trimmed.clone();
                self.suppress_mobile_until =
                    Some((trimmed.clone(), now_ms.saturating_add(SYNC_SUPPRESS_WINDOW_MS)));
                Some((PaneRole::Mobile, trimmed))
            }
            PaneRole::Mobile => {
                if let Some((sup_url, exp)) = &self.suppress_mobile_until {
                    if now_ms <= *exp && sup_url == &trimmed {
                        self.suppress_mobile_until = None;
                        self.last_mobile = trimmed;
                        return None;
                    }
                }
                if self.last_mobile == trimmed && self.last_desktop == trimmed {
                    return None;
                }
                self.last_mobile = trimmed.clone();
                if self.last_desktop == trimmed {
                    return None;
                }
                self.last_desktop = trimmed.clone();
                self.suppress_desktop_until =
                    Some((trimmed.clone(), now_ms.saturating_add(SYNC_SUPPRESS_WINDOW_MS)));
                Some((PaneRole::Desktop, trimmed))
            }
        }
    }
}