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
                self.entries.sort_by(|a, b| b.last_visit_ms.cmp(&a.last_visit_ms));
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
        items.sort_by(|a, b| b.last_visit_ms.cmp(&a.last_visit_ms));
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
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_atomic(path: &Path, entries: &[HistoryEntry]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(entries).map_err(std::io::Error::other)?)?;
    std::fs::rename(&tmp, path)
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
            let mut stores = self.stores.lock().unwrap();
            let mut dirty = self.dirty.lock().unwrap();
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
        let mut stores = self.stores.lock().unwrap();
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
        self.dirty.lock().unwrap().insert(profile_id.to_string());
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
        self.stores.lock().unwrap().remove(profile_id);
        self.dirty.lock().unwrap().remove(profile_id);
        let _ = std::fs::remove_file(self.file_for(profile_id));
    }

    /// Writes every dirty store to disk atomically. Safe to call from a background thread.
    pub fn flush_dirty(&self) {
        let ids: Vec<String> = self.dirty.lock().unwrap().drain().collect();
        for id in ids {
            let snapshot = self.stores.lock().unwrap().get(&id).map(|s| s.entries.clone());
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
}
