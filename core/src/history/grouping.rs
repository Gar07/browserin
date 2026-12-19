use super::*;

impl HistoryDayGroup {
    pub fn label(self) -> &'static str {
        match self {
            Self::Today => "Hari Ini",
            Self::Yesterday => "Kemarin",
            Self::Last7Days => "7 Hari Terakhir",
            Self::Older => "Lebih Lama",
        }
    }
}

/// Converts days since Unix epoch (`1970-01-01`) to proleptic Gregorian `(year, month, day)`.
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
    (year, m as u32, d as u32)
}

pub fn format_history_host(url: &str) -> String {
    let h = host_of(url);
    if h.is_empty() {
        url.to_string()
    } else {
        h
    }
}

pub fn format_history_entry_meta(
    entry: &HistoryEntry,
    now_ms: u64,
    local_offset_secs: i64,
) -> (HistoryDayGroup, String) {
    let visit_secs = (entry.last_visit_ms / 1000) as i64 + local_offset_secs;
    let now_secs = (now_ms / 1000) as i64 + local_offset_secs;
    let visit_day = visit_secs.div_euclid(86_400);
    let now_day = now_secs.div_euclid(86_400);
    let diff = now_day - visit_day;
    let group = if diff <= 0 {
        HistoryDayGroup::Today
    } else if diff == 1 {
        HistoryDayGroup::Yesterday
    } else if diff < 7 {
        HistoryDayGroup::Last7Days
    } else {
        HistoryDayGroup::Older
    };

    let sec_of_day = visit_secs.rem_euclid(86_400);
    let hh = sec_of_day / 3600;
    let mm = (sec_of_day % 3600) / 60;
    let time_str = match group {
        HistoryDayGroup::Today | HistoryDayGroup::Yesterday => format!("{hh:02}:{mm:02}"),
        HistoryDayGroup::Last7Days | HistoryDayGroup::Older => {
            let (_, m, d) = civil_from_days(visit_day);
            format!("{d:02}/{m:02} {hh:02}:{mm:02}")
        }
    };

    let host = format_history_host(&entry.url);
    let meta = if entry.visit_count > 1 {
        format!("{host} | {time_str} | {}x", entry.visit_count)
    } else {
        format!("{host} | {time_str}")
    };
    (group, meta)
}

pub fn group_history_entries(
    entries: &[HistoryEntry],
    now_ms: u64,
    local_offset_secs: i64,
) -> Vec<(HistoryDayGroup, Vec<(&HistoryEntry, String)>)> {
    let mut today = Vec::new();
    let mut yesterday = Vec::new();
    let mut week = Vec::new();
    let mut older = Vec::new();

    for entry in entries {
        let (grp, meta) = format_history_entry_meta(entry, now_ms, local_offset_secs);
        match grp {
            HistoryDayGroup::Today => today.push((entry, meta)),
            HistoryDayGroup::Yesterday => yesterday.push((entry, meta)),
            HistoryDayGroup::Last7Days => week.push((entry, meta)),
            HistoryDayGroup::Older => older.push((entry, meta)),
        }
    }

    let mut out = Vec::new();
    for (grp, list) in [
        (HistoryDayGroup::Today, today),
        (HistoryDayGroup::Yesterday, yesterday),
        (HistoryDayGroup::Last7Days, week),
        (HistoryDayGroup::Older, older),
    ] {
        if !list.is_empty() {
            out.push((grp, list));
        }
    }
    out
}