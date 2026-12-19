use super::*;

pub fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let slash_pos = header_val.rfind('/')?;
    let total_str = header_val[slash_pos + 1..].trim();
    if total_str == "*" {
        return None;
    }
    total_str.parse::<u64>().ok()
}

/// Parses a `Content-Range: bytes <start>-<end>/<total>` header into
/// `(start, end, total)`; `total` is `None` for `*`. Also accepts the
/// unsatisfiable form `bytes */<total>`, reported as `(u64::MAX, 0, total)`.
pub fn parse_content_range(header_val: &str) -> Option<(u64, u64, Option<u64>)> {
    let rest = header_val.trim().strip_prefix("bytes")?.trim();
    let (range_part, total_part) = rest.split_once('/')?;
    let total = parse_content_range_total(header_val);
    if range_part.trim() == "*" {
        return Some((u64::MAX, 0, total));
    }
    let (start_s, end_s) = range_part.split_once('-')?;
    let start: u64 = start_s.trim().parse().ok()?;
    let end: u64 = end_s.trim().parse().ok()?;
    if end < start {
        return None;
    }
    let _ = total_part;
    Some((start, end, total))
}

/// True when both URLs parse and share scheme, host, and port (audit
/// item 11 cookie scoping: cookies only ever go to the download origin).
pub fn same_origin_str(a: &str, b: &str) -> bool {
    let (Ok(ua), Ok(ub)) = (url::Url::parse(a), url::Url::parse(b)) else {
        return false;
    };
    ua.scheme() == ub.scheme()
        && ua.host_str() == ub.host_str()
        && ua.port_or_known_default() == ub.port_or_known_default()
}

/// True when navigating from `from` to `to` downgrades HTTPS to HTTP.
pub fn is_https_downgrade(from: &str, to: &str) -> bool {
    let parse = |s: &str| url::Url::parse(s).ok().map(|u| u.scheme().to_string());
    matches!((parse(from), parse(to)), (Some(f), Some(t)) if f == "https" && t == "http")
}

pub(super) fn resolve_redirect_url(current: &str, location: &str) -> Option<String> {
    url::Url::parse(current).ok()?.join(location).ok().map(|u| u.to_string())
}

pub(super) fn is_redirect_status(code: u16) -> bool {
    matches!(code, 301 | 302 | 303 | 307 | 308)
}

/// Errors from [`call_following_redirects`]: transport-level failures map
/// back to the original `ureq::Error`; guard violations (HTTPS downgrade,
/// redirect loops, bad locations) are terminal messages.
#[derive(Debug)]
pub(crate) enum RedirectGuardError {
    Ureq(Box<ureq::Error>),
    Message(String),
}

/// Executes a request built by `make_request(url, scoped_cookie)`, manually
/// following up to 10 redirects (audit item 11): HTTPS→HTTP downgrades are
/// rejected, and the `Cookie` header is dropped as soon as a redirect
/// leaves the original download origin. The agent must be built with
/// redirects disabled ([`build_http_agent`] does this).
pub(crate) fn call_following_redirects<F>(
    start_url: &str,
    cookie_header: Option<&str>,
    mut make_request: F,
) -> Result<ureq::Response, RedirectGuardError>
where
    F: FnMut(&str, Option<&str>) -> ureq::Request,
{
    let mut current = start_url.to_string();
    let mut cookie = cookie_header.map(str::to_string);
    for hop in 0..=10_u32 {
        let resp_result = make_request(&current, cookie.as_deref()).call();
        let location = match &resp_result {
            Ok(resp) if is_redirect_status(resp.status()) => {
                resp.header("Location").map(str::to_string)
            }
            Err(ureq::Error::Status(code, resp)) if is_redirect_status(*code) => {
                resp.header("Location").map(str::to_string)
            }
            _ => None,
        };
        let Some(location) = location else {
            return resp_result.map_err(|e| RedirectGuardError::Ureq(Box::new(e)));
        };
        if hop == 10 {
            return Err(RedirectGuardError::Message(
                "Terlalu banyak redirect unduhan (maks. 10).".to_string(),
            ));
        }
        let Some(next) = resolve_redirect_url(&current, &location) else {
            return Err(RedirectGuardError::Message(format!(
                "Lokasi redirect tidak valid: {location}"
            )));
        };
        if is_https_downgrade(&current, &next) {
            return Err(RedirectGuardError::Message(
                "Redirect HTTPS ke HTTP ditolak demi keamanan unduhan.".to_string(),
            ));
        }
        if !same_origin_str(start_url, &next) {
            cookie = None;
        }
        current = next;
    }
    Err(RedirectGuardError::Message(
        "Terlalu banyak redirect unduhan (maks. 10).".to_string(),
    ))
}

pub fn parse_content_disposition_filename(header_val: &str) -> Option<String> {
    for part in header_val.split(';') {
        let p = part.trim();
        if let Some(rest) = p.strip_prefix("filename*=").or_else(|| p.strip_prefix("FILENAME*=")) {
            let v = rest.trim().trim_matches('"');
            let decoded = v.split("''").nth(1).unwrap_or(v);
            let clean = percent_decode_utf8(decoded);
            let fname = clean.trim();
            if !fname.is_empty() {
                return Some(sanitize_windows_folder_name(fname));
            }
        }
    }
    for part in header_val.split(';') {
        let p = part.trim();
        if let Some(rest) = p.strip_prefix("filename=").or_else(|| p.strip_prefix("FILENAME=")) {
            let fname = rest.trim().trim_matches('"');
            if !fname.is_empty() {
                return Some(sanitize_windows_folder_name(fname));
            }
        }
    }
    None
}

pub(crate) fn percent_decode_utf8(raw: &str) -> String {
    let mut bytes = Vec::with_capacity(raw.len());
    let src = raw.as_bytes();
    let mut i = 0;
    while i < src.len() {
        if src[i] == b'%' && i + 2 < src.len() {
            if let Ok(hex) = std::str::from_utf8(&src[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    bytes.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        bytes.push(src[i]);
        i += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn infer_filename_from_url(url_str: &str) -> String {
    if let Ok(u) = url::Url::parse(url_str) {
        if let Some(last) = u.path_segments().and_then(|mut s| s.rfind(|seg| !seg.trim().is_empty())) {
            let decoded = percent_decode_utf8(last);
            let clean = sanitize_windows_folder_name(&decoded);
            if !clean.is_empty() && clean != "Default" {
                return clean;
            }
        }
    }
    "download.bin".to_string()
}

/// Resolves a `.torrent` file name from `url_str`, falling back to `torrent_name` when the URL lacks `.torrent`.
pub fn infer_torrent_save_filename(url_str: &str, torrent_name: &str) -> String {
    let from_url = infer_filename_from_url(url_str);
    if from_url.to_ascii_lowercase().ends_with(".torrent") {
        return from_url;
    }
    let clean_base = if torrent_name.trim().is_empty() {
        "unduhan".to_string()
    } else {
        sanitize_windows_folder_name(torrent_name)
    };
    if clean_base.to_ascii_lowercase().ends_with(".torrent") {
        clean_base
    } else {
        format!("{clean_base}.torrent")
    }
}

const DEFAULT_BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

pub(crate) fn build_http_agent(proxy_url: Option<&str>, overall_timeout_secs: Option<u64>) -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new()
        .map_err(|e| format!("Gagal inisialisasi TLS: {e}"))?;
    let mut builder = ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(20))
        .timeout_write(Duration::from_secs(20))
        // Redirects are followed manually (see `call_following_redirects`)
        // so cookie scoping + HTTPS-downgrade rejection apply per hop.
        .redirects(0);
    if let Some(secs) = overall_timeout_secs {
        builder = builder.timeout(Duration::from_secs(secs));
    }
    if let Some(px) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        let proxy = ureq::Proxy::new(px).map_err(|e| format!("Proxy tidak valid: {e}"))?;
        builder = builder.proxy(proxy);
    }
    Ok(builder.build())
}

pub(super) fn rename_with_retry(src: &Path, dest: &Path, attempts: u32, delay: Duration) -> std::io::Result<()> {
    let mut last_err = None;
    for i in 0..attempts {
        match fs::rename(src, dest) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if i + 1 < attempts {
                    std::thread::sleep(delay);
                }
            }
        }
    }
    Err(last_err.unwrap_or_else(|| std::io::Error::other("rename gagal")))
}

pub(crate) fn apply_common_headers(
    mut req: ureq::Request,
    cookie_header: Option<&str>,
    user_agent: Option<&str>,
) -> ureq::Request {
    if let Some(ua) = user_agent.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.set("User-Agent", ua);
    } else {
        req = req.set("User-Agent", DEFAULT_BROWSER_UA);
    }
    if let Some(ck) = cookie_header.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.set("Cookie", ck);
    }
    req.set("Accept", "*/*").set("Accept-Encoding", "identity")
}

/// Probes an HTTP(S) URL for size, Range capability, and filename (`HEAD` -> `GET Range: 0-0` -> plain `GET`).
pub fn probe_http_download(
    url_str: &str,
    cookie_header: Option<&str>,
    user_agent: Option<&str>,
    proxy_url: Option<&str>,
) -> Result<HttpProbeInfo, String> {
    let agent = build_http_agent(proxy_url, Some(15))?;
    let head_res = match call_following_redirects(url_str, cookie_header, |u, ck| {
        apply_common_headers(agent.head(u), ck, user_agent)
    }) {
        Ok(r) => Ok(r),
        Err(RedirectGuardError::Ureq(e)) => Err(*e),
        Err(RedirectGuardError::Message(m)) => return Err(m),
    };

    let header_opt = |resp: &ureq::Response, name: &str| {
        resp.header(name)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let (status, final_url, content_len, accept_ranges, content_disp, etag_head, lm_head) =
        match head_res {
            Ok(resp) => (
                resp.status(),
                resp.get_url().to_string(),
                resp.header("Content-Length")
                    .and_then(|s| s.trim().parse::<u64>().ok())
                    .filter(|&v| v > 0),
                resp.header("Accept-Ranges")
                    .is_some_and(|v| v.to_ascii_lowercase().contains("bytes")),
                resp.header("Content-Disposition")
                    .and_then(parse_content_disposition_filename),
                header_opt(&resp, "ETag"),
                header_opt(&resp, "Last-Modified"),
            ),
            Err(ureq::Error::Status(code, resp))
                if matches!(code, 400 | 403 | 404 | 405 | 406 | 501) =>
            {
                (
                    code,
                    resp.get_url().to_string(),
                    None,
                    false,
                    resp.header("Content-Disposition")
                        .and_then(parse_content_disposition_filename),
                    header_opt(&resp, "ETag"),
                    header_opt(&resp, "Last-Modified"),
                )
            }
            Err(ureq::Error::Status(code, _)) => {
                return Err(format!("HTTP {code}"));
            }
            Err(e) => return Err(format!("Gagal probe: {e}")),
        };

    let head_ok = (status < 400).then(|| HttpProbeInfo {
        final_url: final_url.clone(),
        status,
        total_bytes: content_len,
        supports_range: accept_ranges,
        suggested_name: content_disp.clone(),
        etag: etag_head.clone(),
        last_modified: lm_head.clone(),
    });

    // Step 2: GET Range: bytes=0-0 verifies genuine 206 Range support & size even when HEAD omits/fakes it
    let range_res = match call_following_redirects(url_str, cookie_header, |u, ck| {
        apply_common_headers(agent.get(u).set("Range", "bytes=0-0"), ck, user_agent)
    }) {
        Ok(r) => Ok(r),
        Err(RedirectGuardError::Ureq(e)) => Err(*e),
        Err(RedirectGuardError::Message(m)) => {
            if let Some(info) = head_ok {
                return Ok(info);
            }
            return Err(m);
        }
    };
    match range_res {
        Ok(resp) => {
            let st = resp.status();
            let f_url = resp.get_url().to_string();
            let cr_total = resp
                .header("Content-Range")
                .and_then(parse_content_range_total)
                .filter(|&v| v > 0);
            let cl = resp
                .header("Content-Length")
                .and_then(|s| s.trim().parse::<u64>().ok())
                .filter(|&v| v > 0);
            let disp = resp
                .header("Content-Disposition")
                .and_then(parse_content_disposition_filename)
                .or(content_disp);
            let supports_range = st == 206
                || (st < 400
                    && resp
                        .header("Accept-Ranges")
                        .is_some_and(|v| v.to_ascii_lowercase().contains("bytes"))
                    && accept_ranges);
            let total = if st == 206 {
                cr_total.or(content_len)
            } else {
                cl.or(cr_total).or(content_len)
            };
            return Ok(HttpProbeInfo {
                final_url: f_url,
                status: st,
                total_bytes: total,
                supports_range,
                suggested_name: disp,
                etag: header_opt(&resp, "ETag").or_else(|| etag_head.clone()),
                last_modified: header_opt(&resp, "Last-Modified")
                    .or_else(|| lm_head.clone()),
            });
        }
        Err(ureq::Error::Status(400 | 403 | 404 | 405 | 406 | 416 | 501, _)) =>
        {
            if let Some(info) = head_ok {
                return Ok(info);
            }
        }
        Err(ureq::Error::Status(code, _)) => {
            if let Some(info) = head_ok {
                return Ok(info);
            }
            return Err(format!("HTTP {code}"));
        }
        Err(e) => {
            if let Some(info) = head_ok {
                return Ok(info);
            }
            return Err(format!("Gagal probe: {e}"));
        }
    }

    // Step 3: Plain GET (no Range) for servers that reject both HEAD and Range: bytes=0-0
    let plain_res = match call_following_redirects(url_str, cookie_header, |u, ck| {
        apply_common_headers(agent.get(u), ck, user_agent)
    }) {
        Ok(r) => Ok(r),
        Err(RedirectGuardError::Ureq(e)) => Err(*e),
        Err(RedirectGuardError::Message(m)) => return Err(m),
    };
    match plain_res {
        Ok(resp) => {
            let st = resp.status();
            let f_url = resp.get_url().to_string();
            let cl = resp
                .header("Content-Length")
                .and_then(|s| s.trim().parse::<u64>().ok())
                .filter(|&v| v > 0);
            let disp = resp
                .header("Content-Disposition")
                .and_then(parse_content_disposition_filename)
                .or(content_disp);
            Ok(HttpProbeInfo {
                final_url: f_url,
                status: st,
                total_bytes: cl,
                supports_range: false,
                suggested_name: disp,
                etag: header_opt(&resp, "ETag").or_else(|| etag_head.clone()),
                last_modified: header_opt(&resp, "Last-Modified")
                    .or_else(|| lm_head.clone()),
            })
        }
        Err(ureq::Error::Status(code, _)) => Err(format!("HTTP {code}")),
        Err(e) => Err(format!("Gagal probe: {e}")),
    }
}