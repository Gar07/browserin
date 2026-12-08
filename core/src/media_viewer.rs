//! Platform-neutral classification, URI normalization, and lightweight HTML5/image
//! enhancement scripts for Browserin's built-in local PDF, image, video, and audio viewer.

use std::path::{Path, PathBuf};

/// Supported local file classes rendered inside an isolated Browserin viewer tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalMediaKind {
    Pdf,
    Image,
    Video,
    Audio,
    Html,
}

impl LocalMediaKind {
    /// Returns true for non-HTML rich media & document files opened in the viewer.
    pub fn is_rich_media(self) -> bool {
        !matches!(self, Self::Html)
    }
}

/// Classifies a local file path by lowercase extension against an explicit safe allowlist.
pub fn classify_local_media_file(path: &Path) -> Option<LocalMediaKind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => Some(LocalMediaKind::Pdf),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" | "ico" | "avif" => {
            Some(LocalMediaKind::Image)
        }
        "mp4" | "webm" | "m4v" | "mov" => Some(LocalMediaKind::Video),
        "mp3" | "wav" | "ogg" | "m4a" | "flac" | "aac" => Some(LocalMediaKind::Audio),
        "html" | "htm" => Some(LocalMediaKind::Html),
        _ => None,
    }
}

/// Classifies a `file:///...` URL when it targets a supported local media/document file.
pub fn classify_local_media_url(raw_url: &str) -> Option<LocalMediaKind> {
    let parsed = url::Url::parse(raw_url.trim()).ok()?;
    if parsed.scheme() != "file" {
        return None;
    }
    if let Ok(path) = parsed.to_file_path() {
        return classify_local_media_file(&path);
    }
    let last = parsed.path_segments()?.rfind(|s| !s.is_empty())?;
    classify_local_media_file(Path::new(last))
}

/// Returns true if `path` can be displayed safely inside a Browserin tab.
pub fn is_browser_viewable_file(path: &Path) -> bool {
    classify_local_media_file(path).is_some()
}

/// Converts a local viewable file path into a `file:///...` URL, rejecting unsafe/unsupported extensions.
pub fn local_path_to_file_url(path: &Path) -> Result<String, String> {
    if !is_browser_viewable_file(path) {
        return Err("Tipe berkas tidak didukung untuk dibuka di tab Browserin".to_string());
    }
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else if path.exists() {
        std::fs::canonicalize(path).map_err(|e| format!("Path berkas tidak valid: {e}"))?
    } else {
        return Err("Berkas lokal tidak ditemukan".to_string());
    };
    url::Url::from_file_path(&abs)
        .map(|u| u.to_string())
        .map_err(|_| "Gagal mengonversi path lokal ke file URL".to_string())
}

/// Extracts a clean display file name from a local path or `file:///...` URL for the tab title.
pub fn extract_local_media_display_title(path_or_url: &str) -> Option<String> {
    let trimmed = path_or_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.to_ascii_lowercase().starts_with("file://") {
        let parsed = url::Url::parse(trimmed).ok()?;
        if let Ok(p) = parsed.to_file_path() {
            if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                let t = name.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            }
        }
        let seg = parsed.path_segments()?.rfind(|s| !s.trim().is_empty())?;
        let decoded = crate::downloads::percent_decode_utf8(seg);
        let t = decoded.trim();
        return (!t.is_empty()).then(|| t.to_string());
    }
    let p = Path::new(trimmed);
    p.file_name()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Collects viewable rich media files (`Pdf`, `Image`, `Video`, `Audio`) from a torrent file or directory.
pub fn resolve_torrent_media_targets(root_path: &Path) -> Vec<PathBuf> {
    if root_path.is_file() {
        if classify_local_media_file(root_path).is_some_and(LocalMediaKind::is_rich_media) {
            return vec![root_path.to_path_buf()];
        }
        return Vec::new();
    }
    if !root_path.is_dir() {
        return Vec::new();
    }
    let mut found: Vec<(u64, PathBuf)> = Vec::new();
    collect_media_files_bounded(root_path, 0, 3, &mut found);
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found.into_iter().map(|(_, p)| p).collect()
}

fn collect_media_files_bounded(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    out: &mut Vec<(u64, PathBuf)>,
) {
    if depth > max_depth || out.len() >= 128 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        if out.len() >= 128 {
            break;
        }
        let p = entry.path();
        if p.is_file() {
            if classify_local_media_file(&p).is_some_and(LocalMediaKind::is_rich_media) {
                let sz = entry.metadata().map(|m| m.len()).unwrap_or(0);
                out.push((sz, p));
            }
        } else if p.is_dir() && depth < max_depth {
            collect_media_files_bounded(&p, depth + 1, max_depth, out);
        }
    }
}

/// Builds a lightweight DOM enhancement script for local `file:///...` images (fit, zoom, rotate).
pub fn build_local_image_viewer_script(is_dark: bool) -> String {
    let (bg, fg, panel, border) = if is_dark {
        ("#111318", "#e5e7eb", "rgba(28,32,40,0.92)", "rgba(255,255,255,0.14)")
    } else {
        ("#f4f6f9", "#111827", "rgba(255,255,255,0.94)", "rgba(15,23,42,0.14)")
    };
    format!(
        r#"(function(){{
if(window.__brImgInit)return;window.__brImgInit=true;
var img=document.querySelector('img');if(!img)return;
document.documentElement.style.cssText='height:100%;margin:0;background:{bg};';
document.body.style.cssText='height:100%;margin:0;display:flex;align-items:center;justify-content:center;overflow:auto;background:{bg};color:{fg};font-family:"Segoe UI",sans-serif;user-select:none;';
var zoom=1,rot=0,fit=true;
img.style.cssText='max-width:96vw;max-height:92vh;object-fit:contain;transition:transform .12s ease;cursor:zoom-in;box-shadow:0 6px 24px rgba(0,0,0,0.18);';
function apply(){{
 if(fit){{img.style.maxWidth='96vw';img.style.maxHeight='92vh';img.style.cursor='zoom-in';}}
 else{{img.style.maxWidth='none';img.style.maxHeight='none';img.style.cursor='zoom-out';}}
 img.style.transform='scale('+zoom+') rotate('+rot+'deg)';
 pct.textContent=Math.round(zoom*100)+'%';
}}
img.addEventListener('click',function(){{fit=!fit;zoom=fit?1:1.25;apply();}});
window.addEventListener('wheel',function(e){{if(!e.ctrlKey&&Math.abs(e.deltaY)>0){{e.preventDefault();fit=false;zoom=Math.min(5,Math.max(0.2,zoom+(e.deltaY<0?0.15:-0.15)));apply();}}}},{{passive:false}});
var bar=document.createElement('div');
bar.style.cssText='position:fixed;bottom:14px;left:50%;transform:translateX(-50%);display:flex;align-items:center;gap:6px;padding:5px 10px;border-radius:10px;background:{panel};border:1px solid {border};font-size:12px;z-index:99999;';
function mkBtn(txt,fn){{var b=document.createElement('button');b.textContent=txt;b.style.cssText='background:transparent;color:{fg};border:1px solid {border};border-radius:6px;padding:3px 9px;cursor:pointer;font-size:12px;white-space:nowrap;';b.onclick=fn;return b;}}
var pct=document.createElement('span');pct.style.cssText='min-width:40px;text-align:center;opacity:0.85;';
bar.appendChild(mkBtn('Fit',function(){{fit=true;zoom=1;apply();}}));
bar.appendChild(mkBtn('-',function(){{fit=false;zoom=Math.max(0.2,zoom-0.2);apply();}}));
bar.appendChild(pct);
bar.appendChild(mkBtn('+',function(){{fit=false;zoom=Math.min(5,zoom+0.2);apply();}}));
bar.appendChild(mkBtn('Putar',function(){{rot=(rot+90)%360;apply();}}));
document.body.appendChild(bar);apply();
}})();"#
    )
}

/// Builds a lightweight HTML5 enhancement script for local `file:///...` video & audio playback.
pub fn build_local_media_player_script(is_dark: bool, is_video: bool) -> String {
    let (bg, fg, panel, border, warn_bg, warn_fg) = if is_dark {
        (
            "#0f1116",
            "#e5e7eb",
            "rgba(24,28,36,0.92)",
            "rgba(255,255,255,0.14)",
            "#3f1d1d",
            "#fecaca",
        )
    } else {
        (
            "#f4f6f9",
            "#111827",
            "rgba(255,255,255,0.94)",
            "rgba(15,23,42,0.14)",
            "#fee2e2",
            "#991b1b",
        )
    };
    let media_css = if is_video {
        "max-width:96vw;max-height:calc(100vh - 68px);width:auto;height:auto;border-radius:8px;outline:none;background:#000;"
    } else {
        "width:min(480px,90vw);outline:none;"
    };
    format!(
        r#"(function(){{
if(window.__brMediaInit)return;window.__brMediaInit=true;
var m=document.querySelector('video,audio');if(!m)return;
document.documentElement.style.cssText='height:100%;margin:0;background:{bg};';
document.body.style.cssText='height:100%;margin:0;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:12px;background:{bg};color:{fg};font-family:"Segoe UI",sans-serif;';
m.style.cssText='{media_css}';
var bar=document.createElement('div');
bar.style.cssText='display:flex;align-items:center;gap:6px;padding:5px 10px;border-radius:10px;background:{panel};border:1px solid {border};font-size:12px;';
[0.5,1,1.25,1.5,2].forEach(function(r){{
 var b=document.createElement('button');b.textContent=r+'x';
 b.style.cssText='background:transparent;color:{fg};border:1px solid {border};border-radius:6px;padding:3px 8px;cursor:pointer;font-size:12px;white-space:nowrap;';
 b.onclick=function(){{m.playbackRate=r;}};bar.appendChild(b);
}});
document.body.appendChild(bar);
m.addEventListener('error',function(){{
 if(document.getElementById('__br_codec_err'))return;
 var box=document.createElement('div');box.id='__br_codec_err';
 box.style.cssText='max-width:460px;padding:10px 14px;border-radius:8px;background:{warn_bg};color:{warn_fg};border:1px solid {border};font-size:13px;text-align:center;';
 box.textContent='Format atau codec media ini tidak didukung pemutar bawaan. Gunakan link "Aplikasi OS" di sidebar Unduhan.';
 document.body.appendChild(box);
}});
}})();"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_all_supported_local_media_types_and_rejects_unsafe_files() {
        assert_eq!(classify_local_media_file(Path::new("C:\\Docs\\Report.PDF")), Some(LocalMediaKind::Pdf));
        for img in ["a.png", "b.jpg", "c.jpeg", "d.webp", "e.gif", "f.svg", "g.bmp", "h.ico", "i.avif"] {
            assert_eq!(classify_local_media_file(Path::new(img)), Some(LocalMediaKind::Image), "{img}");
        }
        for vid in ["v.mp4", "v.webm", "v.m4v", "v.mov"] {
            assert_eq!(classify_local_media_file(Path::new(vid)), Some(LocalMediaKind::Video), "{vid}");
        }
        for aud in ["s.mp3", "s.wav", "s.ogg", "s.m4a", "s.flac", "s.aac"] {
            assert_eq!(classify_local_media_file(Path::new(aud)), Some(LocalMediaKind::Audio), "{aud}");
        }
        assert_eq!(classify_local_media_file(Path::new("index.html")), Some(LocalMediaKind::Html));

        for bad in ["setup.exe", "run.bat", "s.cmd", "evil.ps1", "old.vbs", "inst.msi", "archive.zip", "movie.mkv"] {
            assert_eq!(classify_local_media_file(Path::new(bad)), None, "must reject {bad}");
            assert!(!is_browser_viewable_file(Path::new(bad)));
        }
    }

    #[test]
    fn converts_spaced_local_media_paths_and_extracts_display_title() {
        let root = std::env::temp_dir().join(format!("browserin media {}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&root).unwrap();
        let pdf = root.join("Laporan Keuangan Q4.pdf");
        std::fs::write(&pdf, b"%PDF-1.4").unwrap();

        let file_url = local_path_to_file_url(&pdf).unwrap();
        assert!(file_url.starts_with("file:///"));
        assert_eq!(classify_local_media_url(&file_url), Some(LocalMediaKind::Pdf));
        assert_eq!(
            extract_local_media_display_title(&file_url).as_deref(),
            Some("Laporan Keuangan Q4.pdf")
        );
        assert_eq!(
            extract_local_media_display_title(&pdf.display().to_string()).as_deref(),
            Some("Laporan Keuangan Q4.pdf")
        );

        let exe = root.join("bad.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        assert!(local_path_to_file_url(&exe).is_err());

        let targets = resolve_torrent_media_targets(&root);
        assert_eq!(targets, vec![pdf]);

        let _ = std::fs::remove_dir_all(root);
    }
}
