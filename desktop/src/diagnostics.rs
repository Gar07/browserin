use roletab_core::state::Language;
use serde_json::Value;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::{
    TaskDialogIndirect, TASKDIALOGCONFIG, TASKDIALOG_BUTTON, TDCBF_CANCEL_BUTTON,
    TDF_ALLOW_DIALOG_CANCELLATION, TDF_POSITION_RELATIVE_TO_WINDOW,
};
use windows::Win32::UI::WindowsAndMessaging::IDOK;

// Sample the current page once. Never return URLs, headers or resource names to the host.
pub const TIMING_SCRIPT: &str = r#"(() => {
    if (!['http:', 'https:'].includes(location.protocol)) return null;
    const n = performance.getEntriesByType('navigation')[0];
    if (!n) return null;
    const phase = (a, b) => a > 0 && b > a && n.transferSize > 0 && !n.workerStart ? b - a : null;
    const sinceStart = end => end > n.startTime ? end - n.startTime : null;
    return [
        phase(n.domainLookupStart, n.domainLookupEnd),
        phase(n.connectStart, n.secureConnectionStart || n.connectEnd),
        phase(n.secureConnectionStart, n.connectEnd),
        phase(n.requestStart, n.responseStart),
        phase(n.responseStart, n.responseEnd),
        sinceStart(performance.getEntriesByName('first-contentful-paint', 'paint')[0]?.startTime),
        sinceStart(n.domContentLoadedEventEnd),
        sinceStart(n.loadEventEnd),
        performance.getEntriesByType('resource').length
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

    fn display(&self, language: &Language) -> String {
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NetworkPreset {
    #[default]
    Normal,
    Fast4g,
    Slow3g,
    Offline,
}

impl NetworkPreset {
    const ALL: [Self; 4] = [Self::Normal, Self::Fast4g, Self::Slow3g, Self::Offline];

    pub fn cdp_params(self) -> &'static str {
        match self {
            Self::Normal => {
                r#"{"offline":false,"latency":0,"downloadThroughput":-1,"uploadThroughput":-1,"connectionType":"none"}"#
            }
            Self::Fast4g => {
                r#"{"offline":false,"latency":60,"downloadThroughput":500000,"uploadThroughput":375000,"connectionType":"cellular4g"}"#
            }
            Self::Slow3g => {
                r#"{"offline":false,"latency":400,"downloadThroughput":50000,"uploadThroughput":50000,"connectionType":"cellular3g"}"#
            }
            Self::Offline => {
                r#"{"offline":true,"latency":0,"downloadThroughput":0,"uploadThroughput":0,"connectionType":"none"}"#
            }
        }
    }
}

pub fn show(
    owner: HWND,
    language: &Language,
    timing: Option<&NavigationTiming>,
    preset: NetworkPreset,
) -> windows::core::Result<Option<NetworkPreset>> {
    let mut content = timing.map_or_else(
        || {
            language.text(
        "Data waktu belum tersedia. Buka halaman HTTP(S), tunggu selesai, lalu buka lagi.",
        "No timing data yet. Load an HTTP(S) page, wait for it to finish, then reopen.",
    ).to_owned()
        },
        |timing| timing.display(language),
    );
    content.push_str(language.text(
        "\n\nSimulasi berlaku pada panel utama tab ini. Muat ulang untuk mengukur ulang. Cache dan service worker dapat tetap melayani respons saat Offline.",
        "\n\nSimulation applies to this tab's primary pane. Reload to measure again. Cached or service worker responses may still work offline.",
    ));
    let content = HSTRING::from(content);
    let title = HSTRING::from(language.text("Diagnostik web", "Web diagnostics"));
    let names = [
        HSTRING::from(language.text("Normal (reset)", "Normal (reset)")),
        HSTRING::from(language.text("4G · 60 ms · 4 / 3 Mbps", "4G · 60 ms · 4 / 3 Mbps")),
        HSTRING::from(language.text(
            "3G · 400 ms · 400 / 400 kbps",
            "3G · 400 ms · 400 / 400 kbps",
        )),
        HSTRING::from(language.text("Offline", "Offline")),
    ];
    let radios = std::array::from_fn::<_, 4, _>(|i| TASKDIALOG_BUTTON {
        nButtonID: i as i32 + 100,
        pszButtonText: PCWSTR(names[i].as_ptr()),
    });
    let apply_label = HSTRING::from(language.text("Terapkan simulasi", "Apply simulation"));
    let apply = TASKDIALOG_BUTTON {
        nButtonID: IDOK.0,
        pszButtonText: PCWSTR(apply_label.as_ptr()),
    };
    let config = TASKDIALOGCONFIG {
        cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: owner,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW,
        dwCommonButtons: TDCBF_CANCEL_BUTTON,
        pszWindowTitle: PCWSTR(title.as_ptr()),
        pszMainInstruction: w!("Web Performance"),
        pszContent: PCWSTR(content.as_ptr()),
        cButtons: 1,
        pButtons: &apply,
        cRadioButtons: radios.len() as u32,
        pRadioButtons: radios.as_ptr(),
        nDefaultRadioButton: NetworkPreset::ALL
            .iter()
            .position(|p| *p == preset)
            .unwrap_or(0) as i32
            + 100,
        ..Default::default()
    };
    let mut button = 0;
    let mut radio = 0;
    unsafe {
        TaskDialogIndirect(&config, Some(&mut button), Some(&mut radio), None)?;
    }
    Ok(if button == IDOK.0 {
        radio
            .checked_sub(100)
            .and_then(|i| NetworkPreset::ALL.get(i as usize).copied())
    } else {
        None
    })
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

    #[test]
    fn network_reset_removes_limits_and_offline_is_explicit() {
        let params =
            |preset: NetworkPreset| serde_json::from_str::<Value>(preset.cdp_params()).unwrap();
        assert_eq!(params(NetworkPreset::Normal)["downloadThroughput"], -1);
        assert_eq!(params(NetworkPreset::Normal)["uploadThroughput"], -1);
        assert_eq!(params(NetworkPreset::Normal)["latency"], 0);
        assert_eq!(params(NetworkPreset::Normal)["offline"], false);
        assert_eq!(params(NetworkPreset::Offline)["offline"], true);
        assert_eq!(params(NetworkPreset::Fast4g)["downloadThroughput"], 500000);
        assert_eq!(params(NetworkPreset::Slow3g)["latency"], 400);
    }
}
