//! Multi-role centralized Bookmark store (`bookmarks.json`), folder management,
//! Omnibox ranking, profile binding resolution, and Netscape HTML import/export.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use uuid::Uuid;

pub const DEFAULT_BOOKMARK_FOLDER: &str = "Umum";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BookmarkEntry {
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default = "default_folder")]
    pub folder: String,
    #[serde(default)]
    pub target_profile_id: Option<String>,
    #[serde(default)]
    pub profile_only: bool,
    #[serde(default)]
    pub favicon_url: Option<String>,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
}

fn default_folder() -> String {
    DEFAULT_BOOKMARK_FOLDER.to_string()
}

pub fn normalize_folder_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        DEFAULT_BOOKMARK_FOLDER.to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

pub fn normalize_bookmark_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL bookmark tidak boleh kosong.".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("file:///")) {
        return Err("URL bookmark harus memakai http://, https://, atau file:///.".to_string());
    }
    let parsed = url::Url::parse(trimmed).map_err(|e| format!("URL tidak valid: {e}"))?;
    Ok(parsed.to_string())
}

/// Menentukan profil pembuka bookmark.
/// Mengembalikan `(Some(pid), true)` bila harus membuka/pindah ke tab profil `pid`,
/// atau `(None, false)` bila cukup menavigasi tab aktif saat ini.
pub fn resolve_bookmark_open_profile(
    target_profile_id: Option<&str>,
    available_profile_ids: &[String],
    active_profile_id: Option<&str>,
    active_is_ephemeral: bool,
) -> (Option<String>, bool) {
    let Some(target) = target_profile_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return (None, false);
    };
    if !available_profile_ids.iter().any(|id| id == target) {
        return (None, false);
    }
    if !active_is_ephemeral && active_profile_id == Some(target) {
        return (None, false);
    }
    (Some(target.to_string()), true)
}

#[derive(Debug)]
pub struct BookmarkManager {
    path: PathBuf,
    items: Mutex<Vec<BookmarkEntry>>,
}

impl BookmarkManager {
    pub fn new(path: PathBuf) -> Self {
        let items = load_bookmarks_from_disk(&path);
        Self {
            path,
            items: Mutex::new(items),
        }
    }

    pub fn list(&self, filter_profile_id: Option<&str>, query: &str) -> Vec<BookmarkEntry> {
        let q = query.trim().to_ascii_lowercase();
        let guard = self.items.lock().unwrap();
        let mut out: Vec<BookmarkEntry> = guard
            .iter()
            .filter(|b| {
                if let Some(pid) = filter_profile_id {
                    if b.target_profile_id.as_deref() != Some(pid) {
                        return false;
                    }
                } else if b.profile_only {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                b.title.to_ascii_lowercase().contains(&q)
                    || b.url.to_ascii_lowercase().contains(&q)
                    || b.folder.to_ascii_lowercase().contains(&q)
            })
            .cloned()
            .collect();
        out.sort_by(|a, b| {
            let a_def = a.folder.eq_ignore_ascii_case(DEFAULT_BOOKMARK_FOLDER);
            let b_def = b.folder.eq_ignore_ascii_case(DEFAULT_BOOKMARK_FOLDER);
            b_def
                .cmp(&a_def)
                .then_with(|| a.folder.to_ascii_lowercase().cmp(&b.folder.to_ascii_lowercase()))
                .then_with(|| b.updated_at.cmp(&a.updated_at))
                .then_with(|| a.title.to_ascii_lowercase().cmp(&b.title.to_ascii_lowercase()))
        });
        out
    }

    pub fn folders(&self) -> Vec<String> {
        let guard = self.items.lock().unwrap();
        let mut set = BTreeSet::new();
        for b in guard.iter() {
            set.insert(normalize_folder_name(&b.folder));
        }
        let mut out = Vec::with_capacity(set.len() + 1);
        out.push(DEFAULT_BOOKMARK_FOLDER.to_string());
        for f in set {
            if !f.eq_ignore_ascii_case(DEFAULT_BOOKMARK_FOLDER) {
                out.push(f);
            }
        }
        out
    }

    pub fn find_by_url(&self, raw_url: &str) -> Option<BookmarkEntry> {
        let norm = normalize_bookmark_url(raw_url).ok()?;
        let guard = self.items.lock().unwrap();
        guard.iter().find(|b| b.url == norm).cloned()
    }

    pub fn find_by_id(&self, id: &str) -> Option<BookmarkEntry> {
        let guard = self.items.lock().unwrap();
        guard.iter().find(|b| b.id == id).cloned()
    }

    pub fn is_bookmarked(&self, raw_url: &str) -> bool {
        self.find_by_url(raw_url).is_some()
    }

    pub fn upsert_bookmark(
        &self,
        edit_id: Option<&str>,
        title: &str,
        raw_url: &str,
        folder: &str,
        target_profile_id: Option<String>,
        profile_only: bool,
        favicon_url: Option<String>,
        now_secs: u64,
    ) -> Result<BookmarkEntry, String> {
        let url = normalize_bookmark_url(raw_url)?;
        let clean_title = {
            let t = title.trim();
            if t.is_empty() {
                url::Url::parse(&url)
                    .ok()
                    .and_then(|u| u.host_str().map(|h| h.to_string()))
                    .unwrap_or_else(|| url.clone())
            } else {
                t.chars().take(120).collect()
            }
        };
        let clean_folder = normalize_folder_name(folder);
        let clean_pid = target_profile_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let clean_profile_only = profile_only && clean_pid.is_some();

        let mut guard = self.items.lock().unwrap();
        let existing_idx = edit_id
            .and_then(|eid| guard.iter().position(|b| b.id == eid))
            .or_else(|| guard.iter().position(|b| b.url == url));

        let saved = if let Some(idx) = existing_idx {
            let entry = &mut guard[idx];
            entry.title = clean_title;
            entry.url = url;
            entry.folder = clean_folder;
            entry.target_profile_id = clean_pid;
            entry.profile_only = clean_profile_only;
            if favicon_url.is_some() {
                entry.favicon_url = favicon_url;
            }
            entry.updated_at = now_secs;
            entry.clone()
        } else {
            let entry = BookmarkEntry {
                id: Uuid::new_v4().simple().to_string(),
                title: clean_title,
                url,
                folder: clean_folder,
                target_profile_id: clean_pid,
                profile_only: clean_profile_only,
                favicon_url,
                created_at: now_secs,
                updated_at: now_secs,
            };
            guard.push(entry.clone());
            entry
        };
        save_bookmarks_to_disk(&self.path, &guard)?;
        Ok(saved)
    }

    pub fn remove_bookmark(&self, id: &str) -> Result<bool, String> {
        let mut guard = self.items.lock().unwrap();
        let before = guard.len();
        guard.retain(|b| b.id != id);
        if guard.len() == before {
            return Ok(false);
        }
        save_bookmarks_to_disk(&self.path, &guard)?;
        Ok(true)
    }

    pub fn clear_deleted_profile_bindings(&self, deleted_profile_id: &str) -> Result<usize, String> {
        let mut guard = self.items.lock().unwrap();
        let mut changed = 0_usize;
        for b in guard.iter_mut() {
            if b.target_profile_id.as_deref() == Some(deleted_profile_id) {
                b.target_profile_id = None;
                b.profile_only = false;
                changed += 1;
            }
        }
        if changed > 0 {
            save_bookmarks_to_disk(&self.path, &guard)?;
        }
        Ok(changed)
    }

    pub fn search_suggestions(
        &self,
        active_profile_id: Option<&str>,
        is_ephemeral: bool,
        query: &str,
        limit: usize,
    ) -> Vec<BookmarkEntry> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() || limit == 0 {
            return Vec::new();
        }
        let guard = self.items.lock().unwrap();
        let mut scored: Vec<(i32, BookmarkEntry)> = guard
            .iter()
            .filter(|b| {
                if b.profile_only {
                    !is_ephemeral
                        && active_profile_id.is_some()
                        && b.target_profile_id.as_deref() == active_profile_id
                } else {
                    true
                }
            })
            .filter_map(|b| {
                let t = b.title.to_ascii_lowercase();
                let u = b.url.to_ascii_lowercase();
                let score = if t.starts_with(&q) {
                    100
                } else if u
                    .split("://")
                    .nth(1)
                    .is_some_and(|rest| rest.starts_with(&q))
                {
                    90
                } else if t.contains(&q) {
                    70
                } else if u.contains(&q) || b.folder.to_ascii_lowercase().contains(&q) {
                    50
                } else {
                    return None;
                };
                Some((score, b.clone()))
            })
            .collect();
        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.updated_at.cmp(&a.1.updated_at))
        });
        scored.into_iter().take(limit).map(|(_, b)| b).collect()
    }

    pub fn export_html(&self) -> String {
        let items = self.list(None, "");
        export_bookmarks_html(&items)
    }

    pub fn import_html(&self, html: &str, now_secs: u64) -> Result<usize, String> {
        let parsed = parse_bookmarks_html(html, now_secs);
        let mut guard = self.items.lock().unwrap();
        let mut seen: HashSet<String> = guard.iter().map(|b| b.url.clone()).collect();
        let mut added = 0_usize;
        for entry in parsed {
            if seen.insert(entry.url.clone()) {
                guard.push(entry);
                added += 1;
            }
        }
        if added > 0 {
            save_bookmarks_to_disk(&self.path, &guard)?;
        }
        Ok(added)
    }
}

fn load_bookmarks_from_disk(path: &Path) -> Vec<BookmarkEntry> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BookmarkEntry>>(&raw).unwrap_or_default()
}

fn save_bookmarks_to_disk(path: &Path, items: &[BookmarkEntry]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Gagal membuat folder bookmark: {e}"))?;
    }
    let data = serde_json::to_string_pretty(items)
        .map_err(|e| format!("Gagal serialisasi bookmark: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, data).map_err(|e| format!("Gagal menulis file bookmark: {e}"))?;
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("Gagal menyimpan bookmark: {e}"))?;
    Ok(())
}

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_html(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
}

/// Menghasilkan konten berkas Netscape Bookmark HTML standar Chrome/Edge/Firefox.
pub fn export_bookmarks_html(items: &[BookmarkEntry]) -> String {
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
         <!-- This is an automatically generated file.\n\
              It will be read and overwritten.\n\
              DO NOT EDIT! -->\n\
         <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n\
         <TITLE>Bookmarks</TITLE>\n\
         <H1>Bookmarks</H1>\n\
         <DL><p>\n",
    );
    let mut folders = Vec::new();
    let mut seen_folders = HashSet::new();
    for item in items {
        let f = normalize_folder_name(&item.folder);
        if seen_folders.insert(f.clone()) {
            folders.push(f);
        }
    }
    for folder in folders {
        out.push_str(&format!(
            "    <DT><H3>{}</H3>\n    <DL><p>\n",
            escape_html(&folder)
        ));
        for item in items
            .iter()
            .filter(|b| normalize_folder_name(&b.folder) == folder)
        {
            out.push_str(&format!(
                "        <DT><A HREF=\"{}\" ADD_DATE=\"{}\">{}</A>\n",
                escape_html(&item.url),
                item.created_at,
                escape_html(&item.title)
            ));
        }
        out.push_str("    </DL><p>\n");
    }
    out.push_str("</DL><p>\n");
    out
}

/// Mem-parse berkas Netscape Bookmark HTML (Chrome/Edge/Firefox) dan menolak skema non-web berbahaya.
pub fn parse_bookmarks_html(html: &str, now_secs: u64) -> Vec<BookmarkEntry> {
    let mut out = Vec::new();
    let mut folder_stack: Vec<String> = Vec::new();
    let mut pending_folder: Option<String> = None;

    for raw_line in html.lines() {
        let line = raw_line.trim();
        let lower = line.to_ascii_lowercase();

        if let Some(h3_start) = lower.find("<h3") {
            if let Some(gt_rel) = lower[h3_start..].find('>') {
                let after_gt = &line[h3_start + gt_rel + 1..];
                let end_idx = after_gt
                    .to_ascii_lowercase()
                    .find("</h3>")
                    .unwrap_or(after_gt.len());
                let name = unescape_html(after_gt[..end_idx].trim());
                if !name.is_empty() {
                    pending_folder = Some(normalize_folder_name(&name));
                }
            }
        }
        if lower.contains("<dl") {
            if let Some(f) = pending_folder.take() {
                folder_stack.push(f);
            }
        }
        if lower.contains("</dl>") && !folder_stack.is_empty() {
            folder_stack.pop();
        }

        let mut pos = 0_usize;
        while let Some(rel) = lower[pos..].find("<a") {
            let a_start = pos + rel;
            let next_ch = lower.as_bytes().get(a_start + 2).copied();
            if next_ch != Some(b' ') && next_ch != Some(b'\t') {
                pos = a_start + 2;
                continue;
            }
            let tag_region = &line[a_start..];
            let lower_tag = &lower[a_start..];
            let mut advance = a_start + 2;
            if let Some(href_pos) = lower_tag.find("href=") {
                let after_eq = &tag_region[href_pos + 5..];
                let href_val = if let Some(stripped) = after_eq.strip_prefix('"') {
                    stripped.split('"').next().unwrap_or("")
                } else if let Some(stripped) = after_eq.strip_prefix('\'') {
                    stripped.split('\'').next().unwrap_or("")
                } else {
                    after_eq.split([' ', '>']).next().unwrap_or("")
                };
                let href_unescaped = unescape_html(href_val.trim());
                if let Some(gt) = tag_region.find('>') {
                    let after_a = &tag_region[gt + 1..];
                    let end_a = after_a
                        .to_ascii_lowercase()
                        .find("</a>")
                        .unwrap_or(after_a.len());
                    advance = a_start + gt + 1 + end_a;
                    if let Ok(url) = normalize_bookmark_url(&href_unescaped) {
                        let t = unescape_html(after_a[..end_a].trim());
                        let title = if t.is_empty() {
                            url.clone()
                        } else {
                            t.chars().take(120).collect()
                        };
                        let folder = folder_stack
                            .last()
                            .cloned()
                            .unwrap_or_else(|| DEFAULT_BOOKMARK_FOLDER.to_string());
                        out.push(BookmarkEntry {
                            id: Uuid::new_v4().simple().to_string(),
                            title,
                            url,
                            folder,
                            target_profile_id: None,
                            profile_only: false,
                            favicon_url: None,
                            created_at: now_secs,
                            updated_at: now_secs,
                        });
                    }
                }
            }
            pos = advance;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manages_crud_folders_search_and_persistence() {
        let base = std::env::temp_dir().join(format!("roletab_bm_{}", Uuid::new_v4().simple()));
        let path = base.join("bookmarks.json");
        {
            let mgr = BookmarkManager::new(path.clone());
            let b1 = mgr
                .upsert_bookmark(
                    None,
                    "Staging Admin",
                    "https://admin.example.local/login",
                    "Kerja QA",
                    Some("prof_admin".into()),
                    true,
                    None,
                    100,
                )
                .unwrap();
            let _b2 = mgr
                .upsert_bookmark(
                    None,
                    "Rust Docs",
                    "https://doc.rust-lang.org/std/",
                    "",
                    None,
                    false,
                    None,
                    110,
                )
                .unwrap();

            assert!(mgr.is_bookmarked("https://admin.example.local/login"));
            // `profile_only = true` stays hidden from tab `Semua` (`None`), shown only on its profile (`Some("prof_admin")`)
            assert_eq!(mgr.list(None, "").len(), 1);
            assert_eq!(mgr.list(Some("prof_admin"), "").len(), 1);
            assert_eq!(mgr.list(Some("prof_user"), "").len(), 0);
            assert_eq!(mgr.list(None, "rust").len(), 1);
            assert_eq!(mgr.folders(), vec!["Umum".to_string(), "Kerja QA".to_string()]);

            // Omnibox suggestions isolate `profile_only` bookmarks
            assert_eq!(mgr.search_suggestions(Some("prof_admin"), false, "staging", 5).len(), 1);
            assert_eq!(mgr.search_suggestions(Some("prof_user"), false, "staging", 5).len(), 0);
            assert_eq!(mgr.search_suggestions(None, true, "staging", 5).len(), 0);

            // Reject dangerous schemes
            assert!(mgr
                .upsert_bookmark(None, "XSS", "javascript:alert(1)", "Umum", None, false, None, 120)
                .is_err());

            // Update existing bookmark in place (turning off profile_only makes it visible in `Semua`)
            let updated = mgr
                .upsert_bookmark(
                    Some(&b1.id),
                    "Staging Admin v2",
                    "https://admin.example.local/dashboard",
                    "Kerja QA",
                    None,
                    false,
                    None,
                    130,
                )
                .unwrap();
            assert_eq!(updated.id, b1.id);
            assert_eq!(mgr.list(None, "").len(), 2);
        }

        // Reload from disk and verify delete + profile cleanup
        let reloaded = BookmarkManager::new(path);
        assert_eq!(reloaded.list(None, "").len(), 2);
        let hits = reloaded.search_suggestions(None, false, "staging", 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Staging Admin v2");
        assert!(reloaded.remove_bookmark(&hits[0].id).unwrap());
        assert_eq!(reloaded.list(None, "").len(), 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn resolves_bookmark_target_profile_safely() {
        let profiles = vec!["p_admin".to_string(), "p_user".to_string()];

        // Bound to Admin while currently in User -> opens/switches to Admin
        assert_eq!(
            resolve_bookmark_open_profile(Some("p_admin"), &profiles, Some("p_user"), false),
            (Some("p_admin".to_string()), true)
        );
        // Bound to Admin while already in Admin -> navigates active tab
        assert_eq!(
            resolve_bookmark_open_profile(Some("p_admin"), &profiles, Some("p_admin"), false),
            (None, false)
        );
        // Ephemeral tab ignores active match and opens bound profile cleanly
        assert_eq!(
            resolve_bookmark_open_profile(Some("p_admin"), &profiles, Some("p_admin"), true),
            (Some("p_admin".to_string()), true)
        );
        // Deleted profile falls back safely to active tab
        assert_eq!(
            resolve_bookmark_open_profile(Some("deleted_prof"), &profiles, Some("p_user"), false),
            (None, false)
        );
        // Unbound follows active tab
        assert_eq!(
            resolve_bookmark_open_profile(None, &profiles, Some("p_user"), false),
            (None, false)
        );
    }

    #[test]
    fn imports_and_exports_netscape_html_roundtrip_and_rejects_javascript() {
        let base = std::env::temp_dir().join(format!("roletab_bm_html_{}", Uuid::new_v4().simple()));
        let mgr = BookmarkManager::new(base.join("bookmarks.json"));

        let sample_html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<DL><p>
    <DT><H3>Referensi &amp; Tools</H3>
    <DL><p>
        <DT><A HREF="https://github.com/insansimple/browserin">Repo &amp; Release</A>
        <DT><A HREF="javascript:alert(1)">Bad Script</A>
    </DL><p>
    <DT><A HREF="https://example.org/">Top Link</A>
</DL><p>"#;

        let count = mgr.import_html(sample_html, 200).unwrap();
        assert_eq!(count, 2);
        let list = mgr.list(None, "");
        assert!(list.iter().any(|b| b.folder == "Referensi & Tools" && b.title == "Repo & Release"));
        assert!(list.iter().any(|b| b.folder == "Umum" && b.url == "https://example.org/"));

        let exported = mgr.export_html();
        let mgr2 = BookmarkManager::new(base.join("bookmarks2.json"));
        let count2 = mgr2.import_html(&exported, 300).unwrap();
        assert_eq!(count2, 2);
        assert_eq!(mgr2.list(None, "").len(), 2);

        let _ = std::fs::remove_dir_all(&base);
    }
}
