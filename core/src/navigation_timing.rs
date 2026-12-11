use crate::state::Language;
use serde_json::Value;

// Sample the current page once. Never return URLs, headers or resource names to the host.
pub const TIMING_SCRIPT: &str = r#"(() => {
    if (!['http:', 'https:'].includes(location.protocol)) return null;
    const n = performance.getEntriesByType('navigation')[0];
    if (!n) return null;
    const bounded = value => typeof value === 'number' && value >= 0 && value <= 86400000 ? value : null;
    const phase = (a, b) => a > 0 && b > a && n.transferSize > 0 && !n.workerStart ? bounded(b - a) : null;
    const sinceStart = end => end > n.startTime ? bounded(end - n.startTime) : null;
    const resources = performance.getEntriesByType('resource').length;
    return [
        phase(n.domainLookupStart, n.domainLookupEnd),
        phase(n.connectStart, n.secureConnectionStart || n.connectEnd),
        phase(n.secureConnectionStart, n.connectEnd),
        phase(n.requestStart, n.responseStart),
        phase(n.responseStart, n.responseEnd),
        sinceStart(performance.getEntriesByName('first-contentful-paint', 'paint')[0]?.startTime),
        sinceStart(n.domContentLoadedEventEnd),
        sinceStart(n.loadEventEnd),
        typeof resources === 'number' && resources % 1 === 0 && resources >= 0 && resources <= 4294967295 ? resources : 0
    ];
})()"#;

#[derive(Clone, Debug)]
pub struct NavigationTiming {
    ms: [Option<f64>; 8],
    resources: u32,
}

impl NavigationTiming {
    pub fn parse(json: &str) -> Option<Self> {
        if json.len() > 1024 {
            return None;
        }
        let values: [Value; 9] = serde_json::from_str(json).ok()?;
        let mut ms = [None; 8];
        for (target, value) in ms.iter_mut().zip(&values) {
            if !value.is_null() {
                let number = value.as_f64()?;
                if !(0.0..=86_400_000.0).contains(&number) {
                    return None;
                }
                *target = Some(number);
            }
        }
        let resources = u32::try_from(values[8].as_u64()?).ok()?;
        Some(Self { ms, resources })
    }

    pub fn display(&self, language: &Language) -> String {
        let labels = [
            "DNS",
            "TCP",
            "TLS",
            "TTFB",
            language.text("Transfer respons", "Response transfer"),
            "First Contentful Paint",
            "DOMContentLoaded",
            "Load",
        ];
        let mut lines = Vec::with_capacity(labels.len() + 2);
        for (label, value) in labels.into_iter().zip(self.ms) {
            let value = value.map_or_else(|| "—".to_owned(), |ms| format!("{ms:.1} ms"));
            lines.push(format!("{label}  {value}"));
        }
        let resources = language.text("Entri sumber daya", "Resource entries");
        lines.push(format!("{resources}  {}", self.resources));
        lines.push(language.text(
            "— berarti fase tidak tercatat, belum selesai, atau memakai cache, service worker, maupun koneksi lama.",
            "— means the phase was unrecorded, incomplete, cached, served by a service worker, or used an existing connection.",
        ).into());
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timing_accepts_missing_phases_and_rejects_untrusted_payloads() {
        let result = NavigationTiming::parse("[null,3.2,null,50,6,null,18,30,12]").unwrap();
        assert_eq!(result.ms[0], None);
        assert_eq!(result.ms[1], Some(3.2));
        assert_eq!(result.resources, 12);
        for bad in [
            "null",
            "[null,-3,null,50,6,null,18,30,12]",
            "[null,\"https://example.test\",null,50,6,null,18,30,12]",
            "[null,300000000,null,50,6,null,18,30,12]",
            "[null,3.2,null,50,6,null,18,30,12.1]",
            "[null,3.2,null,50,6,null,18,30,12,13]",
        ] {
            assert!(NavigationTiming::parse(bad).is_none(), "{bad}");
        }
    }
}
