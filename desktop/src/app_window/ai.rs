use super::*;

/// Bottom-left rect inside `vp` for the temporarily visible
/// image controller: at most the preferred size, shrunk to fit
/// small viewports, never empty.
pub(super) fn ai_image_visible_rect_px(vp: RECT, dpi: u32) -> RECT {
    let vw = (vp.right - vp.left).max(0);
    let vh = (vp.bottom - vp.top).max(0);
    let w = dip_to_px(AI_IMAGE_VISIBLE_W_DIP, dpi).min(vw).max(1);
    let h = dip_to_px(AI_IMAGE_VISIBLE_H_DIP, dpi).min(vh).max(1);
    RECT {
        left: vp.left,
        top: vp.bottom - h,
        right: vp.left + w,
        bottom: vp.bottom,
    }
}

pub(super) fn is_ai_text_url(url: &str) -> bool {
    url.contains("browserin-text-generator")
}

pub(super) fn is_ai_image_url(url: &str) -> bool {
    url.contains("browserin-img-generator")
}

pub(super) fn is_ai_url(url: &str) -> bool {
    is_ai_text_url(url) || is_ai_image_url(url)
}

/// Minimal RFC 3986 component percent-encoding for the image
/// generator's `?prompt=` query parameter.
pub(super) fn percent_encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub(super) fn build_ai_image_url(prompt: &str) -> String {
    format!(
        "{AI_IMAGE_GENERATOR_URL}?prompt={}&count=1&auto=1",
        percent_encode_component(prompt)
    )
}

/// Short host label for AI status diagnostics (`a.b.c` from a URL).
pub(super) fn ai_host_label(url: &str) -> String {
    let after_scheme = url.split("://").nth(1).unwrap_or(url);
    let host = after_scheme.split('/').next().unwrap_or(after_scheme);
    host.chars().take(48).collect()
}

/// URL for the text generator's own auto-send (`?prompt=&auto=1`):
/// the page waits for its AI plugin internally before sending.
pub(super) fn build_ai_text_url(prompt: &str) -> String {
    format!(
        "{AI_TEXT_GENERATOR_URL}?prompt={}&auto=1",
        percent_encode_component(prompt)
    )
}

pub(super) fn ai_text_send_now_js(prompt: &str) -> String {
    let json = serde_json::to_string(prompt).unwrap_or_else(|_| "\"\"".into());
    format!("(function(){{if(window.browserinText)window.browserinText.sendPrompt({json});}})();")
}

/// Script that starts one image generation through the image
/// generator's public `imgGen.generate({prompt, count})` API.
pub(super) fn ai_image_generate_js(prompt: &str) -> String {
    let json = serde_json::to_string(prompt).unwrap_or_else(|_| "\"\"".into());
    format!("(function(){{if(window.imgGen)window.imgGen.generate({{prompt:{json},count:1}});}})();")
}

pub(super) fn decode_base64(s: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut vals: Vec<u32> = Vec::with_capacity(clean.len());
    for b in &clean {
        if *b == b'=' {
            break;
        }
        vals.push(val(*b)?);
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for chunk in vals.chunks(4) {
        match chunk.len() {
            4 => {
                let n = (chunk[0] << 18) | (chunk[1] << 12) | (chunk[2] << 6) | chunk[3];
                out.push((n >> 16) as u8);
                out.push((n >> 8) as u8);
                out.push(n as u8);
            }
            3 => {
                let n = (chunk[0] << 18) | (chunk[1] << 12) | (chunk[2] << 6);
                out.push((n >> 16) as u8);
                out.push((n >> 8) as u8);
            }
            2 => {
                let n = (chunk[0] << 18) | (chunk[1] << 12);
                out.push((n >> 16) as u8);
            }
            _ => return None,
        }
    }
    Some(out)
}

/// Decodes a `data:image/<kind>;base64,...` URL into bytes + file ext.
pub(super) fn decode_image_data_url(s: &str) -> Option<(Vec<u8>, &'static str)> {
    let comma = s.find(',')?;
    let header = &s[..comma];
    let ext = if header.contains("jpeg") || header.contains("jpg") {
        "jpg"
    } else if header.contains("gif") {
        "gif"
    } else if header.contains("webp") {
        "webp"
    } else {
        "png"
    };
    let bytes = decode_base64(&s[comma + 1..])?;
    if bytes.is_empty() {
        return None;
    }
    Some((bytes, ext))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AiContextMode {
    Text,
    Image,
}

pub(super) struct PendingAiContext {
    pub(super) source_tab_id: String,
    pub(super) mode: AiContextMode,
}

