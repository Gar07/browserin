use std::{error::Error, path::Path};
use tao::{
    event::Event,
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Window, WindowBuilder},
};
use wry::{NewWindowResponse, WebView, WebViewBuilder};

const RULES: &str = r#"[
    {"trigger":{"url-filter":"/tracker"},"action":{"type":"block"}},
    {"trigger":{"url-filter":"/tracker","if-top-url":["/bypass$"]},
     "action":{"type":"ignore-previous-rules"}}
]"#;

enum ProbeEvent {
    RuleReady(Result<(), String>),
    PageDone(usize),
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn main() {
    eprintln!("The content-filter probe requires WebKitGTK or WKWebView");
    std::process::exit(1);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args().skip(1);
    let port = arguments
        .next()
        .ok_or("Missing loopback port")?
        .parse::<u16>()?;
    let data = arguments.next().ok_or("Missing filter store directory")?;
    let origin = format!("http://127.0.0.1:{port}");
    let event_loop = EventLoopBuilder::<ProbeEvent>::with_user_event().build();
    let windows = [
        WindowBuilder::new()
            .with_title("Control WebView")
            .build(&event_loop)?,
        WindowBuilder::new()
            .with_title("Filtered WebView")
            .build(&event_loop)?,
    ];
    let proxy = event_loop.create_proxy();
    let views = views(
        &windows,
        |builder, index| {
            let allowed = format!("{origin}/");
            let proxy = proxy.clone();
            builder
                .with_navigation_handler(move |url| {
                    url == "about:blank" || url.starts_with(&allowed)
                })
                .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
                .with_document_title_changed_handler(move |title| {
                    if title == "Browserin filter case complete" {
                        let _ = proxy.send_event(ProbeEvent::PageDone(index));
                    }
                })
        },
        Path::new(&data),
    )?;
    install_filter(&views.webviews[1], Path::new(&data), move |result| {
        let _ = proxy.send_event(ProbeEvent::RuleReady(result));
    })?;

    let tests = [(0, "control"), (1, "blocked"), (1, "bypass")];
    let mut index = 0;
    event_loop.run(move |event, _, flow| {
        let _keep_alive = (&views, &windows);
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(ProbeEvent::RuleReady(Ok(()))) => {}
            Event::UserEvent(ProbeEvent::RuleReady(Err(error))) => {
                eprintln!("WebKit could not compile the filter: {error}");
                *flow = ControlFlow::ExitWithCode(1);
                return;
            }
            Event::UserEvent(ProbeEvent::PageDone(view))
                if tests.get(index).is_some_and(|test| test.0 == view) =>
            {
                index += 1;
                if index == tests.len() {
                    *flow = ControlFlow::Exit;
                    return;
                }
            }
            _ => return,
        }
        let (view, case) = tests[index];
        if let Err(error) = views.webviews[view].load_url(&format!("{origin}/{case}")) {
            eprintln!("Could not load fixture case {case}: {error}");
            *flow = ControlFlow::ExitWithCode(1);
        }
    });
}

struct Views {
    webviews: [WebView; 2],
    #[cfg(target_os = "linux")]
    _context: wry::WebContext,
}

#[cfg(target_os = "linux")]
fn views(
    windows: &[Window; 2],
    configure: impl for<'a> Fn(WebViewBuilder<'a>, usize) -> WebViewBuilder<'a>,
    data: &Path,
) -> Result<Views, Box<dyn Error>> {
    use tao::platform::unix::WindowExtUnix;
    use wry::WebViewBuilderExtUnix;

    let mut context = wry::WebContext::new(Some(data.join("webkit")));
    let [control_window, filtered_window] = windows;
    let control = configure(WebViewBuilder::new_with_web_context(&mut context), 0).build_gtk(
        control_window
            .default_vbox()
            .ok_or("Missing GTK container")?,
    )?;
    let filtered = configure(WebViewBuilder::new_with_web_context(&mut context), 1).build_gtk(
        filtered_window
            .default_vbox()
            .ok_or("Missing GTK container")?,
    )?;
    Ok(Views {
        webviews: [control, filtered],
        _context: context,
    })
}

#[cfg(target_os = "macos")]
fn views(
    windows: &[Window; 2],
    configure: impl for<'a> Fn(WebViewBuilder<'a>, usize) -> WebViewBuilder<'a>,
    _: &Path,
) -> Result<Views, Box<dyn Error>> {
    use objc2::MainThreadMarker;
    use objc2_web_kit::{WKWebViewConfiguration, WKWebsiteDataStore};
    use wry::WebViewBuilderExtMacos;

    let main = MainThreadMarker::new().ok_or("WebKit needs the main thread")?;
    // Both views share a data store and have distinct user-content controllers.
    let (control_config, filtered_config) = unsafe {
        let store = WKWebsiteDataStore::nonPersistentDataStore(main);
        let control = WKWebViewConfiguration::new(main);
        let filtered = WKWebViewConfiguration::new(main);
        control.setWebsiteDataStore(&store);
        filtered.setWebsiteDataStore(&store);
        (control, filtered)
    };
    let control = configure(WebViewBuilder::new(), 0)
        .with_webview_configuration(control_config)
        .build(&windows[0])?;
    let filtered = configure(WebViewBuilder::new(), 1)
        .with_webview_configuration(filtered_config)
        .build(&windows[1])?;
    Ok(Views {
        webviews: [control, filtered],
    })
}

#[cfg(target_os = "linux")]
fn install_filter<F: FnOnce(Result<(), String>) + 'static>(
    view: &WebView,
    data: &Path,
    completion: F,
) -> Result<(), Box<dyn Error>> {
    use gtk::{
        gio::ffi::GAsyncResult,
        glib::{
            self, gobject_ffi,
            translate::{from_glib_full, ToGlibPtr},
        },
    };
    use std::{
        ffi::{c_void, CString},
        os::unix::ffi::OsStrExt,
        ptr,
    };
    use webkit2gtk::{ffi, UserContentManager, WebViewExt};
    use wry::WebViewExtUnix;

    unsafe extern "C" fn compiled<F: FnOnce(Result<(), String>)>(
        source: *mut gobject_ffi::GObject,
        result: *mut GAsyncResult,
        context: *mut c_void,
    ) {
        // GLib holds the store through this callback and calls it once on the main context.
        let (manager, complete) =
            unsafe { *Box::from_raw(context as *mut (UserContentManager, F)) };
        let status = unsafe {
            let mut error = ptr::null_mut();
            let rule = ffi::webkit_user_content_filter_store_save_finish(
                source.cast(),
                result,
                &mut error,
            );
            if !error.is_null() {
                let error: glib::Error = from_glib_full(error);
                Err(error.to_string())
            } else if rule.is_null() {
                Err("WebKit returned no rule handle".into())
            } else {
                ffi::webkit_user_content_manager_add_filter(manager.to_glib_none().0, rule);
                ffi::webkit_user_content_filter_unref(rule);
                Ok(())
            }
        };
        complete(status);
    }

    let manager = view
        .webview()
        .user_content_manager()
        .ok_or("Missing WebKit content manager")?;
    let directory = data.join("rules");
    std::fs::create_dir(&directory)?;
    let path = CString::new(directory.as_os_str().as_bytes())?;
    let bytes = glib::Bytes::from_static(RULES.as_bytes());
    // The async API retains its inputs until the completion handler returns.
    unsafe {
        let store = ffi::webkit_user_content_filter_store_new(path.as_ptr());
        if store.is_null() {
            return Err("Could not open the WebKit content-rule store".into());
        }
        let context = Box::into_raw(Box::new((manager, completion))).cast();
        ffi::webkit_user_content_filter_store_save(
            store,
            c"browserin-probe".as_ptr(),
            bytes.to_glib_none().0,
            ptr::null_mut(),
            Some(compiled::<F>),
            context,
        );
        gobject_ffi::g_object_unref(store.cast());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn install_filter(
    view: &WebView,
    data: &Path,
    completion: impl FnOnce(Result<(), String>) + 'static,
) -> Result<(), Box<dyn Error>> {
    use block2::RcBlock;
    use objc2::MainThreadMarker;
    use objc2_foundation::{NSError, NSString, NSURL};
    use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore};
    use std::cell::RefCell;
    use wry::WebViewExtMacOS;

    let main = MainThreadMarker::new().ok_or("WebKit needs the main thread")?;
    let path = data.join("rules");
    std::fs::create_dir(&path)?;
    let directory = NSString::from_str(path.to_str().ok_or("Rule store path is not UTF-8")?);
    let url = NSURL::fileURLWithPath_isDirectory(&directory, true);
    let store = unsafe { WKContentRuleListStore::storeWithURL(Some(&url), main) }
        .ok_or("Could not open the WebKit content-rule store")?;
    let controller = unsafe { view.webview().configuration().userContentController() };
    let completion = RefCell::new(Some(completion));
    let compiled = RcBlock::new(move |rule: *mut WKContentRuleList, error: *mut NSError| {
        let Some(complete) = completion.borrow_mut().take() else {
            return;
        };
        // The completion runs on AppKit's main thread and owns its arguments for this call.
        let status = unsafe {
            if let Some(error) = error.as_ref() {
                Err(error.localizedDescription().to_string())
            } else if let Some(rule) = rule.as_ref() {
                controller.addContentRuleList(rule);
                Ok(())
            } else {
                Err("WebKit returned no compiled rules".into())
            }
        };
        complete(status);
    });
    let identifier = NSString::from_str("browserin-probe");
    let rules = NSString::from_str(RULES);
    unsafe {
        store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
            Some(&identifier),
            Some(&rules),
            Some(&compiled),
        );
    }
    Ok(())
}
