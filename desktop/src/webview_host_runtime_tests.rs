use super::*;
use crate::diagnostics::NetworkPreset;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use windows::core::HSTRING;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
};

fn pump_until<T>(mut check: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        let mut msg = MSG::default();
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if let Some(result) = check() {
            return result;
        }
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "WebView2 timed out"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn navigate(view: &TabWebView, url: &str) -> bool {
    navigation_result(view, url, || view.navigate(url))
}

fn reload(view: &TabWebView, url: &str) -> bool {
    navigation_result(view, url, || view.reload())
}

fn navigation_result(view: &TabWebView, url: &str, start: impl FnOnce()) -> bool {
    let current = Rc::new(Cell::new(None));
    let expected_url = url.to_owned();
    let pending = Rc::clone(&current);
    let starting = NavigationStartingEventHandler::create(Box::new(move |_, args| unsafe {
        if let Some(args) = args {
            let mut uri = PWSTR::null();
            args.Uri(&mut uri)?;
            if take_pwstr(uri) == expected_url {
                let mut id = 0;
                args.NavigationId(&mut id)?;
                pending.set(Some(id));
            }
        }
        Ok(())
    }));
    let (tx, rx) = mpsc::channel();
    let completed = NavigationCompletedEventHandler::create(Box::new(move |_, args| unsafe {
        if let Some(args) = args {
            let mut id = 0;
            args.NavigationId(&mut id)?;
            if Some(id) == current.get() {
                let mut success = BOOL::default();
                let mut error = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                args.IsSuccess(&mut success)?;
                args.WebErrorStatus(&mut error)?;
                let _ = tx.send((success.as_bool(), error.0));
            }
        }
        Ok(())
    }));
    let mut start_token = 0;
    let mut finish_token = 0;
    unsafe {
        view.core
            .add_NavigationStarting(&starting, &mut start_token)
            .unwrap();
        view.core
            .add_NavigationCompleted(&completed, &mut finish_token)
            .unwrap();
    }
    start();
    let (success, status) = pump_until(|| rx.try_recv().ok());
    unsafe {
        view.core.remove_NavigationStarting(start_token).unwrap();
        view.core.remove_NavigationCompleted(finish_token).unwrap();
    }
    if !success {
        eprintln!("{url}: WebView2 navigation status {status}");
    }
    success
}

fn script_value(view: &TabWebView, script: &str) -> String {
    let (tx, rx) = mpsc::channel();
    let callback = ExecuteScriptCompletedHandler::create(Box::new(move |status, value| {
        status?;
        let _ = tx.send(value);
        Ok(())
    }));
    unsafe { view.core.ExecuteScript(&HSTRING::from(script), &callback).unwrap() };
    pump_until(|| rx.try_recv().ok())
}

#[test]
#[ignore = "requires installed WebView2 and a Windows desktop session"]
fn samples_real_navigation_and_bounds_network_simulation_to_one_webview() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let requests = Arc::new(std::sync::Mutex::new(std::collections::HashMap::<String, usize>::new()));
    let fixture_requests = Arc::clone(&requests);
    let fixture = thread::spawn(move || {
        while !stopped.load(Ordering::Relaxed) {
            if let Ok((mut connection, _)) = listener.accept() {
                // The listener polls for shutdown, but accepted sockets wait for HTTP headers.
                connection.set_nonblocking(false).unwrap();
                connection
                    .set_read_timeout(Some(Duration::from_millis(500)))
                    .unwrap();
                let mut request = String::new();
                let mut headers = BufReader::new(&mut connection);
                if headers.read_line(&mut request).is_ok() {
                    let Some(path) = request.split_ascii_whitespace().nth(1) else { continue; };
                    let mut header = String::new();
                    loop {
                        header.clear();
                        if headers.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                            break;
                        }
                    }
                    *fixture_requests.lock().unwrap().entry(path.to_owned()).or_default() += 1;
                    let (mime, cache, content) = match path {
                        "/prime-worker" => ("text/html", "no-store", r#"<script>
                            navigator.serviceWorker.register('/worker.js');
                            </script>"#),
                        "/worker.js" => ("application/javascript", "no-store", r#"
                            self.addEventListener('install', () => self.skipWaiting());
                            self.addEventListener('activate', event => event.waitUntil(self.clients.claim()));
                            self.addEventListener('fetch', event => {
                              if (new URL(event.request.url).pathname === '/worker-page') {
                                event.respondWith(new Response('<title>From worker</title>', {
                                  headers: {'Content-Type': 'text/html'}
                                }));
                              }
                            });"#),
                        "/cache-page" => ("text/html", "public, max-age=3600, immutable", "<title>Cached fixture</title>"),
                        _ => ("text/html", "no-store", "<h1>Fixture</h1>"),
                    };
                    thread::sleep(Duration::from_millis(55));
                    let _ = write!(connection, "HTTP/1.1 200 OK\r\nCache-Control: {cache}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{content}", content.len());
                }
            } else {
                thread::sleep(Duration::from_millis(5));
            }
        }
    });
    let profile =
        std::env::temp_dir().join(format!("browserin-webview-qa-{}", uuid::Uuid::new_v4()));
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
    }
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            w!("Browserin WebView2 test"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            650,
            480,
            None,
            None,
            None,
            None,
        )
        .unwrap()
    };
    let user_data = HSTRING::from(profile.as_os_str());
    let (env_tx, env_rx) = mpsc::channel();
    let env_done =
        CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |status, env| {
            let _ = env_tx.send(status.map(|_| env.unwrap()));
            Ok(())
        }));
    unsafe {
        CreateCoreWebView2EnvironmentWithOptions(None, &user_data, None, &env_done).unwrap();
    }
    let env = pump_until(|| env_rx.try_recv().ok()).unwrap();
    let new_view = || {
        let (tx, rx) = mpsc::channel();
        let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |status, controller| {
                let _ = tx.send(status.map(|_| controller.unwrap()));
                Ok(())
            },
        ));
        unsafe {
            env.CreateCoreWebView2Controller(hwnd, &done).unwrap();
        }
        let controller = pump_until(|| rx.try_recv().ok()).unwrap();
        let core = unsafe { controller.CoreWebView2().unwrap() };
        TabWebView::new(controller, core, false, Rc::new(Cell::new(false)), "runtime-test")
    };
    let first = new_view();
    let other = new_view();
    let (tx, rx) = mpsc::channel();
    assert!(navigate(&first, &format!("{base}/timing")));
    let request = uuid::Uuid::new_v4();
    first.sample_web_timing(hwnd, &tx, "first", request);
    assert!(matches!(
        pump_until(|| rx.try_recv().ok()),
        AppEvent::WebTiming { tab_id, request: received, timing: Some(_) }
            if tab_id == "first" && received == request
    ));

    first.set_network_preset(NetworkPreset::Slow3g, hwnd, &tx);
    pump_until(|| (!first.network.get().pending).then_some(()));
    assert_eq!(first.network_preset(), NetworkPreset::Slow3g);
    let started = Instant::now();
    assert!(navigate(&first, &format!("{base}/slow")));
    assert!(started.elapsed() >= Duration::from_millis(300));

    first.set_network_preset(NetworkPreset::Normal, hwnd, &tx);
    pump_until(|| (!first.network.get().pending).then_some(()));
    assert!(navigate(&first, &format!("{base}/cache-page")));
    assert!(navigate(&first, &format!("{base}/prime-worker")));
    pump_until(|| (script_value(&first, "Boolean(navigator.serviceWorker.controller)") == "true").then_some(()));
    let count = |path| requests.lock().unwrap().get(path).copied().unwrap_or(0);
    assert_eq!(count("/cache-page"), 1);

    first.set_network_preset(NetworkPreset::Offline, hwnd, &tx);
    pump_until(|| (!first.network.get().pending).then_some(()));
    assert_eq!(first.network_preset(), NetworkPreset::Offline);
    assert!(!navigate(&first, &format!("{base}/offline")));
    assert!(navigate(&other, &format!("{base}/separate-target")));
    assert_eq!(other.network_preset(), NetworkPreset::Normal);

    assert_eq!(count("/offline"), 0);
    assert!(navigate(&first, &format!("{base}/worker-page")));
    assert!(reload(&first, &format!("{base}/worker-page")));
    assert_eq!(script_value(&first, "document.title"), r#""From worker""#);
    assert_eq!(count("/worker-page"), 0);

    first.set_network_preset(NetworkPreset::StrictOffline, hwnd, &tx);
    pump_until(|| (!first.network.get().pending).then_some(()));
    assert_eq!(first.network_preset(), NetworkPreset::StrictOffline);
    assert!(!reload(&first, &format!("{base}/worker-page")));
    assert!(!navigate(&first, &format!("{base}/cache-page")), "cached document unexpectedly loaded: {}", script_value(&first, "document.title"));
    assert_eq!(count("/cache-page"), 1);
    assert_eq!(count("/worker-page"), 0);

    first.set_network_preset(NetworkPreset::Normal, hwnd, &tx);
    pump_until(|| (!first.network.get().pending).then_some(()));
    assert!(navigate(&first, &format!("{base}/online-again")));
    assert!(navigate(&first, &format!("{base}/worker-page")));
    assert_eq!(script_value(&first, "document.title"), r#""From worker""#);
    assert_eq!(count("/worker-page"), 0);

    assert!(navigate(&first, &format!("{base}/cache-page")));
    let cache_requests = count("/cache-page");
    first.set_network_preset(NetworkPreset::StrictOffline, hwnd, &tx);
    pump_until(|| (!first.network.get().pending).then_some(()));
    assert_eq!(first.network_preset(), NetworkPreset::StrictOffline);
    assert!(!reload(&first, &format!("{base}/cache-page")));
    assert_eq!(count("/cache-page"), cache_requests);

    first.set_network_preset(NetworkPreset::Offline, hwnd, &tx);
    first.set_network_preset(NetworkPreset::Normal, hwnd, &tx);
    pump_until(|| (!first.network.get().pending).then_some(()));
    assert_eq!(first.network_preset(), NetworkPreset::Normal);
    assert!(navigate(&first, &format!("{base}/queued-reset")));
    assert!(!first.network_status().2, "CDP emitted a simulation failure");

    first.close();
    other.close();
    drop((first, other, env));
    unsafe {
        let _ = DestroyWindow(hwnd);
        CoUninitialize();
    }
    stop.store(true, Ordering::Relaxed);
    fixture.join().unwrap();
    let _ = std::fs::remove_dir_all(profile);
}
