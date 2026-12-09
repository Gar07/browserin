use super::*;
use crate::diagnostics::NetworkPreset;
use std::io::{Read, Write};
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
    let (tx, rx) = mpsc::channel();
    let handler = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
        let mut success = BOOL::default();
        if let Some(args) = args {
            unsafe {
                args.IsSuccess(&mut success)?;
            }
        }
        let _ = tx.send(success.as_bool());
        Ok(())
    }));
    let mut token = 0;
    unsafe {
        view.core
            .add_NavigationCompleted(&handler, &mut token)
            .unwrap();
    }
    view.navigate(url);
    let result = pump_until(|| rx.try_recv().ok());
    unsafe {
        view.core.remove_NavigationCompleted(token).unwrap();
    }
    result
}

#[test]
#[ignore = "requires installed WebView2 and a Windows desktop session"]
fn samples_real_navigation_and_bounds_network_simulation_to_one_webview() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let fixture = thread::spawn(move || {
        while !stopped.load(Ordering::Relaxed) {
            if let Ok((mut connection, _)) = listener.accept() {
                connection
                    .set_read_timeout(Some(Duration::from_millis(500)))
                    .unwrap();
                let mut request = [0; 2048];
                if connection.read(&mut request).is_ok_and(|len| len > 0) {
                    thread::sleep(Duration::from_millis(55));
                    let _ = connection.write_all(
                        b"HTTP/1.1 200 OK\r\nCache-Control: no-store\r\nContent-Type: text/html\r\nContent-Length: 16\r\nConnection: close\r\n\r\n<h1>Fixture</h1>",
                    );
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
        TabWebView::new(controller, core, false, Rc::new(Cell::new(false)))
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

    first.set_network_preset(NetworkPreset::Offline, hwnd, &tx);
    pump_until(|| (!first.network.get().pending).then_some(()));
    assert_eq!(first.network_preset(), NetworkPreset::Offline);
    assert!(!navigate(&first, &format!("{base}/offline")));
    assert!(navigate(&other, &format!("{base}/separate-target")));
    assert_eq!(other.network_preset(), NetworkPreset::Normal);

    first.set_network_preset(NetworkPreset::Normal, hwnd, &tx);
    pump_until(|| (!first.network.get().pending).then_some(()));
    assert!(navigate(&first, &format!("{base}/online-again")));

    first.set_network_preset(NetworkPreset::Offline, hwnd, &tx);
    first.set_network_preset(NetworkPreset::Normal, hwnd, &tx);
    pump_until(|| (!first.network.get().pending).then_some(()));
    assert_eq!(first.network_preset(), NetworkPreset::Normal);
    assert!(navigate(&first, &format!("{base}/queued-reset")));
    assert!(rx.try_recv().is_err(), "CDP emitted a simulation failure");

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
