use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub struct ProbeReport {
    pub stage: String,
    pub role: String,
    pub ls: String,
    pub cookie_header: String,
    pub cookie_js: String,
}

#[derive(Default)]
struct TelemetryStore {
    reports: Vec<ProbeReport>,
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = &raw[i + 1..i + 3];
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_query_params(query: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in query.split('&').filter(|s| !s.is_empty()) {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(percent_decode(k), percent_decode(v));
        } else {
            map.insert(percent_decode(pair), String::new());
        }
    }
    map
}

fn parse_http_request(stream: &mut TcpStream) -> Option<(String, String, String)> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).ok()? == 0 {
        return None;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();

    let mut cookie_hdr = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, val)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("cookie") {
                cookie_hdr = val.trim().to_string();
            }
        }
    }

    Some((method, target, cookie_hdr))
}

fn write_http_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    extra_headers: &[(&str, &str)],
    body: &str,
) {
    let mut headers = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        headers.push_str(&format!("{k}: {v}\r\n"));
    }
    headers.push_str("\r\n");
    let _ = stream.write_all(headers.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

fn handle_client(mut stream: TcpStream, store: &Arc<Mutex<TelemetryStore>>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let Some((_method, target, cookie_hdr)) = parse_http_request(&mut stream) else {
        return;
    };
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let params = parse_query_params(query);

    match path {
        "/set" => {
            let role = params.get("role").cloned().unwrap_or_default();
            let val = params.get("val").cloned().unwrap_or_default();
            let set_cookie = format!("session_role={val}; Path=/; SameSite=Lax");
            let body = format!(
                r#"<!doctype html><html><head><title>Set {role}</title></head><body>
<script>
localStorage.setItem('role_ls', {val_json});
location.replace('/check?stage=write&role=' + encodeURIComponent({role_json}));
</script></body></html>"#,
                val_json = serde_json::to_string(&val).unwrap_or_else(|_| "\"\"".into()),
                role_json = serde_json::to_string(&role).unwrap_or_else(|_| "\"\"".into()),
            );
            write_http_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                &[("Set-Cookie", &set_cookie)],
                &body,
            );
        }
        "/check" => {
            let stage = params.get("stage").cloned().unwrap_or_default();
            let role = params.get("role").cloned().unwrap_or_default();
            let popup_btn = if stage == "write" && role == "profile_a" {
                r#"<button id="sso" style="position:fixed;inset:0;width:100vw;height:100vh;" onclick="window.open('/popup-check','sso_popup','width=420,height=320')">SSO</button>"#
            } else {
                ""
            };
            let body = format!(
                r#"<!doctype html><html><head><title>Check {role}</title></head><body>
{popup_btn}
<script>
(async () => {{
  const ls = localStorage.getItem('role_ls') || '';
  const cjs = document.cookie || '';
  await fetch('/report?stage=' + encodeURIComponent({stage_json}) + '&role=' + encodeURIComponent({role_json}) + '&ls=' + encodeURIComponent(ls) + '&cjs=' + encodeURIComponent(cjs));
  document.title = 'PROBE_DONE_' + {stage_json} + '_' + {role_json};
}})();
</script></body></html>"#,
                stage_json = serde_json::to_string(&stage).unwrap_or_else(|_| "\"\"".into()),
                role_json = serde_json::to_string(&role).unwrap_or_else(|_| "\"\"".into()),
            );
            write_http_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                &[],
                &body,
            );
        }
        "/popup-check" => {
            let body = r#"<!doctype html><html><head><title>OAuth Popup</title></head><body>
<script>
(async () => {
  const ls = localStorage.getItem('role_ls') || '';
  const cjs = document.cookie || '';
  await fetch('/report?stage=popup&role=oauth_popup&ls=' + encodeURIComponent(ls) + '&cjs=' + encodeURIComponent(cjs));
  document.title = 'PROBE_DONE_popup_oauth_popup';
  setTimeout(() => window.close(), 50);
})();
</script></body></html>"#;
            write_http_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                &[],
                body,
            );
        }
        "/report" => {
            let report = ProbeReport {
                stage: params.get("stage").cloned().unwrap_or_default(),
                role: params.get("role").cloned().unwrap_or_default(),
                ls: params.get("ls").cloned().unwrap_or_default(),
                cookie_header: cookie_hdr,
                cookie_js: params.get("cjs").cloned().unwrap_or_default(),
            };
            if let Ok(mut guard) = store.lock() {
                guard.reports.push(report);
            }
            write_http_response(&mut stream, "200 OK", "text/plain; charset=utf-8", &[], "OK");
        }
        _ => {
            write_http_response(&mut stream, "404 Not Found", "text/plain; charset=utf-8", &[], "");
        }
    }
}

fn spawn_child_phase(
    exe: &Path,
    phase: &str,
    probe_dir: &Path,
    base_url: &str,
) -> Result<(), String> {
    eprintln!("[probe] launching phase={phase}");
    let mut child = Command::new(exe)
        .arg(format!("--isolation-probe-phase={phase}"))
        .arg(format!("--probe-dir={}", probe_dir.display()))
        .arg(format!("--probe-url={base_url}"))
        .spawn()
        .map_err(|e| format!("Gagal menjalankan fase probe '{phase}': {e}"))?;

    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    return Ok(());
                }
                return Err(format!("Fase probe '{phase}' keluar dengan status {status}"));
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("Fase probe '{phase}' timeout setelah 60 detik"));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                return Err(format!("Gagal memantau proses probe '{phase}': {e}"));
            }
        }
    }
}

fn find_report<'a>(
    reports: &'a [ProbeReport],
    stage: &str,
    role: &str,
) -> Option<&'a ProbeReport> {
    reports
        .iter()
        .rev()
        .find(|r| r.stage == stage && r.role == role)
}

pub fn validate_probe_reports(reports: &[ProbeReport]) -> Result<(), String> {
    let expected_write = [
        ("profile_a", "val_a"),
        ("profile_b", "val_b"),
        ("eph_1", "val_e1"),
        ("eph_2", "val_e2"),
    ];
    for (role, val) in expected_write {
        let rep = find_report(reports, "write", role)
            .ok_or_else(|| format!("Telemetry write tidak ditemukan untuk {role}"))?;
        let expected_cookie = format!("session_role={val}");
        if !rep.cookie_header.contains(&expected_cookie) || rep.ls != val {
            return Err(format!(
                "Isolasi write gagal untuk {role}: cookie_hdr={:?}, ls={:?} (harapan {val})",
                rep.cookie_header, rep.ls
            ));
        }
        // Pastikan tidak ada kebocoran nilai role lain pada cookie_header.
        for (other_role, other_val) in expected_write {
            if other_role != role && rep.cookie_header.contains(&format!("session_role={other_val}")) {
                return Err(format!(
                    "Kebocoran cookie terdeteksi pada {role}: melihat {other_val}"
                ));
            }
        }
    }

    let popup = find_report(reports, "popup", "oauth_popup")
        .ok_or_else(|| "Telemetry popup OAuth tidak ditemukan".to_string())?;
    if !popup.cookie_header.contains("session_role=val_a") || popup.ls != "val_a" {
        return Err(format!(
            "Popup tidak mewarisi konteks Profile A: cookie_hdr={:?}, ls={:?}",
            popup.cookie_header, popup.ls
        ));
    }

    let rep_a = find_report(reports, "verify", "profile_a")
        .ok_or_else(|| "Telemetry verify tidak ditemukan untuk profile_a".to_string())?;
    if !rep_a.cookie_header.contains("session_role=val_a") || rep_a.ls != "val_a" {
        return Err(format!(
            "Persistensi setelah restart gagal untuk profile_a: cookie_hdr={:?}, ls={:?}",
            rep_a.cookie_header, rep_a.ls
        ));
    }

    let rep_b = find_report(reports, "verify", "profile_b")
        .ok_or_else(|| "Telemetry verify tidak ditemukan untuk profile_b".to_string())?;
    if !rep_b.cookie_header.contains("session_role=val_b") || rep_b.ls != "val_b" {
        return Err(format!(
            "Persistensi setelah restart gagal untuk profile_b: cookie_hdr={:?}, ls={:?}",
            rep_b.cookie_header, rep_b.ls
        ));
    }

    let rep_eph = find_report(reports, "verify", "eph_new")
        .ok_or_else(|| "Telemetry verify tidak ditemukan untuk eph_new".to_string())?;
    if !rep_eph.cookie_header.is_empty() || !rep_eph.cookie_js.is_empty() || !rep_eph.ls.is_empty()
    {
        return Err(format!(
            "Tab Ephemeral setelah restart tidak kosong: cookie={:?}, ls={:?}",
            rep_eph.cookie_header, rep_eph.ls
        ));
    }

    Ok(())
}

pub fn run_orchestrator() -> i32 {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => {
            eprintln!("ISOLATION_PROBE_FAIL: bind error: {e}");
            return 1;
        }
    };
    let port = match listener.local_addr() {
        Ok(a) => a.port(),
        Err(e) => {
            eprintln!("ISOLATION_PROBE_FAIL: addr error: {e}");
            return 1;
        }
    };
    let _ = listener.set_nonblocking(true);

    let base_url = format!("http://127.0.0.1:{port}");
    let probe_dir = std::env::temp_dir().join(format!("browserin-cef-probe-{}", uuid::Uuid::new_v4()));
    if let Err(e) = std::fs::create_dir_all(&probe_dir) {
        eprintln!("ISOLATION_PROBE_FAIL: mkdir error: {e}");
        return 1;
    }

    let store = Arc::new(Mutex::new(TelemetryStore::default()));
    let stop_flag = Arc::new(AtomicBool::new(false));
    let server_store = Arc::clone(&store);
    let server_stop = Arc::clone(&stop_flag);
    let server_handle = std::thread::spawn(move || {
        while !server_stop.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let s = Arc::clone(&server_store);
                    std::thread::spawn(move || handle_client(stream, &s));
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
    });

    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("ISOLATION_PROBE_FAIL: current_exe error: {e}");
            stop_flag.store(true, Ordering::Relaxed);
            let _ = server_handle.join();
            let _ = std::fs::remove_dir_all(&probe_dir);
            return 1;
        }
    };

    let res = spawn_child_phase(&exe, "write", &probe_dir, &base_url)
        .and_then(|()| spawn_child_phase(&exe, "verify", &probe_dir, &base_url))
        .and_then(|()| {
            let guard = store
                .lock()
                .map_err(|_| "Telemetry lock poisoned".to_string())?;
            validate_probe_reports(&guard.reports)
        });

    stop_flag.store(true, Ordering::Relaxed);
    let _ = server_handle.join();

    // Beri jeda singkat pada Windows jika helper process baru saja melepas lock cache.
    if std::fs::remove_dir_all(&probe_dir).is_err() {
        std::thread::sleep(Duration::from_millis(200));
        let _ = std::fs::remove_dir_all(&probe_dir);
    }

    match res {
        Ok(()) => {
            println!("ISOLATION_PROBE_OK: profiles=2 ephemeral=2 popup_inherited=true restart_persisted=true");
            let _ = std::io::stdout().flush();
            0
        }
        Err(err) => {
            eprintln!("ISOLATION_PROBE_FAIL: {err}");
            let _ = std::io::stderr().flush();
            1
        }
    }
}

/// Membantu fase anak melacak label selesai yang unik.
pub fn extract_done_marker(title: &str) -> Option<String> {
    title.strip_prefix("PROBE_DONE_").map(ToOwned::to_owned)
}

pub fn expected_write_markers() -> HashSet<&'static str> {
    HashSet::from([
        "write_profile_a",
        "write_profile_b",
        "write_eph_1",
        "write_eph_2",
        "popup_oauth_popup",
    ])
}

pub fn expected_verify_markers() -> HashSet<&'static str> {
    HashSet::from([
        "verify_profile_a",
        "verify_profile_b",
        "verify_eph_new",
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_isolation_and_rejects_cross_profile_leaks() {
        let valid = vec![
            ProbeReport {
                stage: "write".into(),
                role: "profile_a".into(),
                ls: "val_a".into(),
                cookie_header: "session_role=val_a".into(),
                cookie_js: "session_role=val_a".into(),
            },
            ProbeReport {
                stage: "write".into(),
                role: "profile_b".into(),
                ls: "val_b".into(),
                cookie_header: "session_role=val_b".into(),
                cookie_js: "session_role=val_b".into(),
            },
            ProbeReport {
                stage: "write".into(),
                role: "eph_1".into(),
                ls: "val_e1".into(),
                cookie_header: "session_role=val_e1".into(),
                cookie_js: "session_role=val_e1".into(),
            },
            ProbeReport {
                stage: "write".into(),
                role: "eph_2".into(),
                ls: "val_e2".into(),
                cookie_header: "session_role=val_e2".into(),
                cookie_js: "session_role=val_e2".into(),
            },
            ProbeReport {
                stage: "popup".into(),
                role: "oauth_popup".into(),
                ls: "val_a".into(),
                cookie_header: "session_role=val_a".into(),
                cookie_js: "session_role=val_a".into(),
            },
            ProbeReport {
                stage: "verify".into(),
                role: "profile_a".into(),
                ls: "val_a".into(),
                cookie_header: "session_role=val_a".into(),
                cookie_js: "session_role=val_a".into(),
            },
            ProbeReport {
                stage: "verify".into(),
                role: "profile_b".into(),
                ls: "val_b".into(),
                cookie_header: "session_role=val_b".into(),
                cookie_js: "session_role=val_b".into(),
            },
            ProbeReport {
                stage: "verify".into(),
                role: "eph_new".into(),
                ls: "".into(),
                cookie_header: "".into(),
                cookie_js: "".into(),
            },
        ];
        assert!(validate_probe_reports(&valid).is_ok());

        let mut leaked = valid.clone();
        leaked[7].cookie_header = "session_role=val_a".into();
        assert!(validate_probe_reports(&leaked).is_err());

        let mut wrong_popup = valid;
        wrong_popup[4].ls = "val_b".into();
        assert!(validate_probe_reports(&wrong_popup).is_err());
    }

    #[test]
    fn parses_percent_encoded_query_params() {
        let parsed = parse_query_params("stage=write&role=profile_a&ls=hello%20world%2B1");
        assert_eq!(parsed.get("stage").map(String::as_str), Some("write"));
        assert_eq!(parsed.get("role").map(String::as_str), Some("profile_a"));
        assert_eq!(parsed.get("ls").map(String::as_str), Some("hello world+1"));
    }
}
