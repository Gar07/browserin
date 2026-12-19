//! Per-profile browsing history: real visits recorded from WebView navigation,
//! stored as one JSON file per profile outside the WebView2 data folder.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

pub const MAX_ENTRIES_PER_PROFILE: usize = 10_000;
pub const RETENTION_DAYS: u64 = 90;
const DAY_MS: u64 = 86_400_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryDayGroup {
    Today,
    Yesterday,
    Last7Days,
    Older,
}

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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub favicon_url: Option<String>,
    pub visit_count: u32,
    pub last_visit_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClearRange {
    Hour,
    Day,
    All,
}

/// Returns a history key for `raw` (http/https only, fragment removed), or `None` if it should not be recorded.
pub fn normalize_history_url(raw: &str) -> Option<String> {
    let mut url = url::Url::parse(raw).ok()?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return None;
    }
    url.host_str()?;
    url.set_fragment(None);
    Some(url.to_string())
}

fn host_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
        .map(|h| h.strip_prefix("www.").unwrap_or(&h).to_string())
        .unwrap_or_default()
}

fn score(entry: &HistoryEntry, query_lc: &str, now_ms: u64) -> Option<i64> {
    let url_lc = entry.url.to_ascii_lowercase();
    let title_lc = entry.title.to_lowercase();
    let haystack = format!("{url_lc} {title_lc}");
    if !query_lc
        .split_whitespace()
        .all(|tok| haystack.contains(tok))
    {
        return None;
    }
    let mut s: i64 = 0;
    if !query_lc.is_empty() {
        if host_of(&entry.url).starts_with(query_lc) {
            s += 100;
        }
        if title_lc.starts_with(query_lc) {
            s += 50;
        }
        if url_lc.contains(query_lc) {
            s += 10;
        }
    }
    s += i64::from(entry.visit_count.min(20)) * 2;
    let age = now_ms.saturating_sub(entry.last_visit_ms);
    if age < DAY_MS {
        s += 10;
    } else if age < 7 * DAY_MS {
        s += 5;
    }
    Some(s)
}

#[derive(Debug, Default, Clone)]
pub struct HistoryStore {
    entries: Vec<HistoryEntry>,
}

impl HistoryStore {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn record_visit(&mut self, url: &str, title: &str, now_ms: u64) {
        let Some(key) = normalize_history_url(url) else {
            return;
        };
        if let Some(e) = self.entries.iter_mut().find(|e| e.url == key) {
            e.visit_count = e.visit_count.saturating_add(1);
            e.last_visit_ms = now_ms;
            if !title.trim().is_empty() {
                e.title = title.to_string();
            }
        } else {
            self.entries.push(HistoryEntry {
                url: key,
                title: title.to_string(),
                favicon_url: None,
                visit_count: 1,
                last_visit_ms: now_ms,
            });
            if self.entries.len() > MAX_ENTRIES_PER_PROFILE {
                self.entries.sort_by_key(|e| std::cmp::Reverse(e.last_visit_ms));
                self.entries.truncate(MAX_ENTRIES_PER_PROFILE);
            }
        }
    }

    pub fn update_title(&mut self, url: &str, title: &str) -> bool {
        let Some(key) = normalize_history_url(url) else {
            return false;
        };
        if title.trim().is_empty() {
            return false;
        }
        match self.entries.iter_mut().find(|e| e.url == key) {
            Some(e) if e.title != title => {
                e.title = title.to_string();
                true
            }
            _ => false,
        }
    }

    pub fn update_favicon(&mut self, url: &str, favicon: &str) -> bool {
        let Some(key) = normalize_history_url(url) else {
            return false;
        };
        match self.entries.iter_mut().find(|e| e.url == key) {
            Some(e) if e.favicon_url.as_deref() != Some(favicon) => {
                e.favicon_url = Some(favicon.to_string());
                true
            }
            _ => false,
        }
    }

    /// Ranked matches for `query`; empty query returns the most-visited entries.
    pub fn search(&self, query: &str, limit: usize, now_ms: u64) -> Vec<HistoryEntry> {
        let query_lc = query.trim().to_lowercase();
        let mut scored: Vec<(i64, &HistoryEntry)> = self
            .entries
            .iter()
            .filter_map(|e| score(e, &query_lc, now_ms).map(|s| (s, e)))
            .collect();
        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then(b.1.last_visit_ms.cmp(&a.1.last_visit_ms))
        });
        scored.into_iter().take(limit).map(|(_, e)| e.clone()).collect()
    }

    /// Newest-first listing with optional text filter.
    pub fn list(&self, query: &str, offset: usize, limit: usize) -> Vec<HistoryEntry> {
        let query_lc = query.trim().to_lowercase();
        let mut items: Vec<&HistoryEntry> = self
            .entries
            .iter()
            .filter(|e| {
                let hay = format!("{} {}", e.url.to_ascii_lowercase(), e.title.to_lowercase());
                query_lc.split_whitespace().all(|t| hay.contains(t))
            })
            .collect();
        items.sort_by_key(|e| std::cmp::Reverse(e.last_visit_ms));
        items.into_iter().skip(offset).take(limit).cloned().collect()
    }

    pub fn delete(&mut self, url: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.url != url);
        self.entries.len() != before
    }

    pub fn clear(&mut self, range: ClearRange, now_ms: u64) {
        let window = match range {
            ClearRange::All => {
                self.entries.clear();
                return;
            }
            ClearRange::Hour => 3_600_000,
            ClearRange::Day => DAY_MS,
        };
        let cutoff = now_ms.saturating_sub(window);
        self.entries.retain(|e| e.last_visit_ms < cutoff);
    }

    pub fn prune_older_than_days(&mut self, days: u64, now_ms: u64) {
        let cutoff = now_ms.saturating_sub(days * DAY_MS);
        self.entries.retain(|e| e.last_visit_ms >= cutoff);
    }
}

fn load_file(path: &Path) -> Vec<HistoryEntry> {
    match crate::persist::load_json_with_recovery(path) {
        Ok(Some(entries)) => entries,
        Ok(None) => Vec::new(),
        Err(e) => {
            eprintln!("ERROR memuat riwayat: {e}");
            Vec::new()
        }
    }
}

fn save_atomic(path: &Path, entries: &[HistoryEntry]) -> std::io::Result<()> {
    let data = serde_json::to_vec(entries).map_err(std::io::Error::other)?;
    crate::persist::write_atomic(path, &data)
}

/// Owns all per-profile stores; lazily loads from `dir` and tracks which need flushing.
pub struct HistoryManager {
    dir: PathBuf,
    stores: Mutex<HashMap<String, HistoryStore>>,
    dirty: Mutex<HashSet<String>>,
    retention_days: AtomicU64,
}

impl HistoryManager {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            stores: Mutex::new(HashMap::new()),
            dirty: Mutex::new(HashSet::new()),
            retention_days: AtomicU64::new(RETENTION_DAYS),
        }
    }

    pub fn set_retention_days(&self, days: u64, now_ms: u64) {
        self.retention_days.store(days, Ordering::Relaxed);
        if days > 0 {
            let mut stores = self.stores.lock().unwrap_or_else(|e| e.into_inner());
            let mut dirty = self.dirty.lock().unwrap_or_else(|e| e.into_inner());
            for (pid, store) in stores.iter_mut() {
                let before = store.entries.len();
                store.prune_older_than_days(days, now_ms);
                if store.entries.len() != before {
                    dirty.insert(pid.clone());
                }
            }
        }
    }

    fn file_for(&self, profile_id: &str) -> PathBuf {
        let safe: String = profile_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        self.dir.join(format!("{safe}.json"))
    }

    fn with_store<T>(&self, profile_id: &str, now_ms: u64, f: impl FnOnce(&mut HistoryStore) -> T) -> T {
        let days = self.retention_days.load(Ordering::Relaxed);
        let mut stores = self.stores.lock().unwrap_or_else(|e| e.into_inner());
        let store = stores.entry(profile_id.to_string()).or_insert_with(|| {
            let mut s = HistoryStore {
                entries: load_file(&self.file_for(profile_id)),
            };
            if days > 0 {
                s.prune_older_than_days(days, now_ms);
            }
            s
        });
        f(store)
    }

    fn mark_dirty(&self, profile_id: &str) {
        self.dirty.lock().unwrap_or_else(|e| e.into_inner()).insert(profile_id.to_string());
    }

    pub fn record_visit(&self, profile_id: &str, url: &str, title: &str, now_ms: u64) {
        if normalize_history_url(url).is_none() {
            return;
        }
        self.with_store(profile_id, now_ms, |s| s.record_visit(url, title, now_ms));
        self.mark_dirty(profile_id);
    }

    pub fn update_title(&self, profile_id: &str, url: &str, title: &str, now_ms: u64) {
        if self.with_store(profile_id, now_ms, |s| s.update_title(url, title)) {
            self.mark_dirty(profile_id);
        }
    }

    pub fn update_favicon(&self, profile_id: &str, url: &str, favicon: &str, now_ms: u64) {
        if self.with_store(profile_id, now_ms, |s| s.update_favicon(url, favicon)) {
            self.mark_dirty(profile_id);
        }
    }

    pub fn search(&self, profile_id: &str, query: &str, limit: usize, now_ms: u64) -> Vec<HistoryEntry> {
        self.with_store(profile_id, now_ms, |s| s.search(query, limit, now_ms))
    }

    pub fn list(&self, profile_id: &str, query: &str, offset: usize, limit: usize, now_ms: u64) -> Vec<HistoryEntry> {
        self.with_store(profile_id, now_ms, |s| s.list(query, offset, limit))
    }

    pub fn delete(&self, profile_id: &str, url: &str, now_ms: u64) -> bool {
        let removed = self.with_store(profile_id, now_ms, |s| s.delete(url));
        if removed {
            self.mark_dirty(profile_id);
        }
        removed
    }

    pub fn clear(&self, profile_id: &str, range: ClearRange, now_ms: u64) {
        self.with_store(profile_id, now_ms, |s| s.clear(range, now_ms));
        self.mark_dirty(profile_id);
    }

    /// Removes in-memory and on-disk history for a deleted profile.
    pub fn remove_profile(&self, profile_id: &str) {
        self.stores.lock().unwrap_or_else(|e| e.into_inner()).remove(profile_id);
        self.dirty.lock().unwrap_or_else(|e| e.into_inner()).remove(profile_id);
        let _ = std::fs::remove_file(self.file_for(profile_id));
    }

    /// Writes every dirty store to disk atomically. Safe to call from a background thread.
    pub fn flush_dirty(&self) {
        let ids: Vec<String> = self.dirty.lock().unwrap_or_else(|e| e.into_inner()).drain().collect();
        for id in ids {
            let snapshot = self.stores.lock().unwrap_or_else(|e| e.into_inner()).get(&id).map(|s| s.entries.clone());
            if let Some(entries) = snapshot {
                let _ = save_atomic(&self.file_for(&id), &entries);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    fn temp_dir() -> PathBuf {
        std::env::temp_dir().join(format!("roletab-history-{}", uuid::Uuid::new_v4().simple()))
    }

    #[test]
    fn record_visit_dedups_ignores_fragment_and_counts() {
        let mut s = HistoryStore::default();
        s.record_visit("https://example.com/a#x", "A", NOW);
        s.record_visit("https://example.com/a#y", "A2", NOW + 1);
        assert_eq!(s.len(), 1);
        let e = &s.search("", 5, NOW + 2)[0];
        assert_eq!(e.visit_count, 2);
        assert_eq!(e.title, "A2");
        assert_eq!(e.url, "https://example.com/a");
    }

    #[test]
    fn ignores_non_web_urls() {
        let mut s = HistoryStore::default();
        for u in ["about:blank", "data:text/html,hi", "blob:https://x/1", "file:///c:/a.txt", "garbage"] {
            s.record_visit(u, "t", NOW);
        }
        assert_eq!(s.len(), 0);
    }

    #[test]
    fn search_ranks_host_prefix_and_frequency() {
        let mut s = HistoryStore::default();
        s.record_visit("https://blog.example.org/github-tips", "Tips about GitHub", NOW);
        s.record_visit("https://github.com/", "GitHub", NOW);
        let r = s.search("git", 5, NOW);
        assert_eq!(r[0].url, "https://github.com/");
        assert_eq!(r.len(), 2);

        let mut f = HistoryStore::default();
        f.record_visit("https://a.test/one", "same", NOW);
        f.record_visit("https://a.test/two", "same", NOW);
        for _ in 0..5 {
            f.record_visit("https://a.test/two", "same", NOW);
        }
        assert_eq!(f.search("a.test", 5, NOW)[0].url, "https://a.test/two");
        assert!(f.search("zzz", 5, NOW).is_empty());
    }

    #[test]
    fn delete_clear_and_prune_work() {
        let mut s = HistoryStore::default();
        s.record_visit("https://old.test/", "old", NOW - 100 * DAY_MS);
        s.record_visit("https://hour.test/", "h", NOW - 1_000);
        s.record_visit("https://day.test/", "d", NOW - 2 * 3_600_000);
        assert!(s.delete("https://old.test/"));
        assert!(!s.delete("https://old.test/"));
        s.clear(ClearRange::Hour, NOW);
        assert_eq!(s.len(), 1);
        s.clear(ClearRange::Day, NOW);
        assert_eq!(s.len(), 0);
        s.record_visit("https://old.test/", "old", NOW - 100 * DAY_MS);
        s.prune_older_than_days(RETENTION_DAYS, NOW);
        assert_eq!(s.len(), 0);
    }

    #[test]
    fn caps_entries_per_profile() {
        let mut s = HistoryStore::default();
        for i in 0..(MAX_ENTRIES_PER_PROFILE + 25) {
            s.record_visit(&format!("https://h.test/{i}"), "t", NOW + i as u64);
        }
        assert_eq!(s.len(), MAX_ENTRIES_PER_PROFILE);
        assert!(s.search("h.test/0", 5, NOW).iter().all(|e| e.url != "https://h.test/0"));
    }

    #[test]
    fn manager_isolates_profiles_persists_and_removes() {
        let dir = temp_dir();
        let m = HistoryManager::new(dir.clone());
        m.record_visit("admin", "https://admin.test/", "Admin", NOW);
        m.record_visit("user", "https://user.test/", "User", NOW);
        assert_eq!(m.search("admin", "", 10, NOW).len(), 1);
        assert!(m.search("admin", "user.test", 10, NOW).is_empty());
        m.flush_dirty();

        let reloaded = HistoryManager::new(dir.clone());
        let r = reloaded.search("admin", "", 10, NOW);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].url, "https://admin.test/");

        reloaded.remove_profile("admin");
        assert!(!dir.join("admin.json").exists());
        assert!(HistoryManager::new(dir.clone()).search("admin", "", 10, NOW).is_empty());
        assert_eq!(HistoryManager::new(dir.clone()).search("user", "", 10, NOW).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_file_falls_back_to_empty() {
        let dir = temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("p.json"), "{not json").unwrap();
        let m = HistoryManager::new(dir.clone());
        assert!(m.search("p", "", 10, NOW).is_empty());
        m.record_visit("p", "https://ok.test/", "ok", NOW);
        assert_eq!(m.search("p", "", 10, NOW).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn groups_history_entries_by_local_day_and_formats_metadata() {
        let offset = 7 * 3600; // WIB (+07:00)
        // Base time: 2026-12-07 09:00:00Z = 16:00:00 WIB
        let now_ms = 1_796_634_000_000_u64;
        let entries = vec![
            HistoryEntry {
                url: "https://www.youtube.com/watch?v=123".into(),
                title: "Rust Tutorial".into(),
                favicon_url: None,
                visit_count: 3,
                last_visit_ms: now_ms - 30 * 60_000,
            },
            HistoryEntry {
                url: "https://docs.rs/".into(),
                title: "Docs.rs".into(),
                favicon_url: None,
                visit_count: 1,
                last_visit_ms: now_ms - DAY_MS,
            },
            HistoryEntry {
                url: "https://github.com/insansimple".into(),
                title: "GitHub".into(),
                favicon_url: None,
                visit_count: 2,
                last_visit_ms: now_ms - 4 * DAY_MS,
            },
            HistoryEntry {
                url: "https://old.example.com/".into(),
                title: "Old Page".into(),
                favicon_url: None,
                visit_count: 1,
                last_visit_ms: now_ms - 20 * DAY_MS,
            },
        ];

        let groups = group_history_entries(&entries, now_ms, offset);
        assert_eq!(groups.len(), 4);
        assert_eq!(groups[0].0, HistoryDayGroup::Today);
        assert!(groups[0].1[0].1.starts_with("youtube.com | "));
        assert!(groups[0].1[0].1.ends_with(" | 3x"));
        assert_eq!(groups[1].0, HistoryDayGroup::Yesterday);
        assert!(groups[1].1[0].1.starts_with("docs.rs | "));
        assert_eq!(groups[2].0, HistoryDayGroup::Last7Days);
        assert_eq!(groups[3].0, HistoryDayGroup::Older);
    }
}
