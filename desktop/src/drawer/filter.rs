use super::*;

pub(super) enum UnifiedDownloadRow<'a> {
    Http(&'a DownloadEntry),
    Torrent(&'a TorrentTaskEntry),
}

impl<'a> UnifiedDownloadRow<'a> {
    fn sort_ts(&self) -> u64 {
        match self {
            Self::Http(d) => d.started_at,
            Self::Torrent(t) => t.added_at_secs,
        }
    }
}

pub(super) fn filter_profiles<'a>(profiles: &'a [ProfileSummary], query: &str) -> Vec<&'a ProfileSummary> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return profiles.iter().collect();
    }
    profiles
        .iter()
        .filter(|p| {
            let dns_s = p.dns_mode.label().to_ascii_lowercase();
            let px_s = match p.proxy_mode {
                ProxyMode::Direct => "direct",
                ProxyMode::Http => "http",
                ProxyMode::Socks5 => "socks5",
            };
            p.name.to_ascii_lowercase().contains(&q)
                || p.default_url
                    .as_deref()
                    .is_some_and(|u| u.to_ascii_lowercase().contains(&q))
                || dns_s.contains(&q)
                || px_s.contains(&q)
        })
        .collect()
}

pub(super) fn filter_unified_downloads<'a>(
    downloads: &'a [DownloadEntry],
    torrents: &'a [TorrentTaskEntry],
    filter: DownloadFilter,
    query: &str,
) -> Vec<UnifiedDownloadRow<'a>> {
    let q = query.trim().to_ascii_lowercase();
    let mut rows = Vec::new();
    for d in downloads {
        let tab_ok = match filter {
            DownloadFilter::All => true,
            DownloadFilter::Active => {
                d.status == DownloadStatus::InProgress || d.status == DownloadStatus::Paused
            }
            DownloadFilter::Completed => d.status == DownloadStatus::Completed,
        };
        if !tab_ok {
            continue;
        }
        let q_ok = q.is_empty()
            || d.file_name.to_ascii_lowercase().contains(&q)
            || d.url.to_ascii_lowercase().contains(&q)
            || d.profile_name.to_ascii_lowercase().contains(&q);
        if q_ok {
            rows.push(UnifiedDownloadRow::Http(d));
        }
    }
    for t in torrents {
        let tab_ok = match filter {
            DownloadFilter::All => true,
            DownloadFilter::Active => matches!(
                t.state,
                TorrentState::Initializing
                    | TorrentState::Downloading
                    | TorrentState::Seeding
                    | TorrentState::Paused
            ),
            DownloadFilter::Completed => t.state == TorrentState::Completed,
        };
        if !tab_ok {
            continue;
        }
        let q_ok = q.is_empty()
            || t.name.to_ascii_lowercase().contains(&q)
            || t.info_hash.to_ascii_lowercase().contains(&q)
            || t.source_uri.to_ascii_lowercase().contains(&q)
            || t.profile_name.to_ascii_lowercase().contains(&q)
            || (q.len() >= 3 && "torrent".starts_with(&q));
        if q_ok {
            rows.push(UnifiedDownloadRow::Torrent(t));
        }
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.sort_ts()));
    rows
}

#[cfg(test)]
pub(super) fn filter_downloads<'a>(
    downloads: &'a [DownloadEntry],
    filter: DownloadFilter,
    query: &str,
) -> Vec<&'a DownloadEntry> {
    filter_unified_downloads(downloads, &[], filter, query)
        .into_iter()
        .filter_map(|row| match row {
            UnifiedDownloadRow::Http(d) => Some(d),
            UnifiedDownloadRow::Torrent(_) => None,
        })
        .collect()
}

pub(super) fn push_clipped_hit(
    hits: &mut Vec<DrawerHit>,
    r: LogicalRect,
    action: DrawerAction,
    clip_top: f32,
    clip_bottom: f32,
) {
    let top = r.y.max(clip_top);
    let bottom = (r.y + r.h).min(clip_bottom);
    if bottom > top + 1.0 {
        hits.push(DrawerHit {
            rect: LogicalRect::new(r.x, top, r.w, bottom - top),
            action,
        });
    }
}

pub(super) fn push_clipped_tooltip(
    tooltips: &mut Vec<DrawerTooltip>,
    r: LogicalRect,
    key: &'static str,
    text: String,
    clip_top: f32,
    clip_bottom: f32,
) {
    let top = r.y.max(clip_top);
    let bottom = (r.y + r.h).min(clip_bottom);
    if bottom > top + 1.0 {
        tooltips.push(DrawerTooltip {
            rect: LogicalRect::new(r.x, top, r.w, bottom - top),
            key,
            text,
        });
    }
}

/// Stable `&'static str` tooltip keys for AI image grid cells.
/// `DrawerTooltip.key` is `&'static str`, so per-index keys are
/// interned once (one small leak per distinct index, ever) and
/// reused for every subsequent paint.
pub(super) fn ai_image_tooltip_key(index: usize) -> &'static str {
    static KEYS: std::sync::OnceLock<std::sync::Mutex<HashMap<usize, &'static str>>> =
        std::sync::OnceLock::new();
    let map = KEYS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let mut map = map.lock().unwrap_or_else(|e| e.into_inner());
    map.entry(index)
        .or_insert_with(|| Box::leak(format!("ai_img_{index}").into_boxed_str()))
}

