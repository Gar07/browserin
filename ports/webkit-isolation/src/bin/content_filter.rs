use std::{error::Error, path::Path};
use tao::{
    event::Event,
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Window, WindowBuilder},
};
use wry::{NewWindowResponse, WebView, WebViewBuilder};

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[path = "../../../desktop/src/browser/content_filter.rs"]
mod content_filter;

const RULES: &str = r#"[
    {"trigger":{"url-filter":"/tracker"},"action":{"type":"block"}},
    {"trigger":{"url-filter":"/tracker","if-top-url":["/bypass$"]},
     "action":{"type":"ignore-previous-rules"}}
]"#;
const NETWORK_RULE: &str = r#"[{"trigger":{"url-filter":"^https?://"},"action":{"type":"block"}}]"#;

#[cfg(any(target_os = "linux", target_os = "macos"))]
enum ProbeEvent {
    RuleReady(Result<content_filter::Rule, String>),
    PageDone(usize, String),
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
    let network = match arguments.next().as_deref() {
        None => false,
        Some("network") => true,
        _ => return Err("Unknown content-filter probe mode".into()),
    };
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
                    let done = if network {
                        title.starts_with("Browserin network ")
                    } else {
                        title == "Browserin filter case complete"
                    };
                    if done {
                        let _ = proxy.send_event(ProbeEvent::PageDone(index, title));
                    }
                })
        },
        Path::new(&data),
    )?;
    let target = content_filter::Target::new(&views.webviews[1])?;
    content_filter::compile(
        &Path::new(&data).join("rules"),
        if network { NETWORK_RULE } else { RULES }.into(),
        move |result| {
            let _ = proxy.send_event(ProbeEvent::RuleReady(result));
        },
    )?;

    let tests: &[_] = if network {
        &[
            (1, "warm"),
            (1, "blocked"),
            (0, "observer"),
            (1, "reset"),
            (0, "observer-reset"),
        ]
    } else {
        &[(0, "control"), (1, "blocked"), (1, "bypass")]
    };
    let mut index = 0;
    let mut network_rule = None;
    event_loop.run(move |event, _, flow| {
        let _keep_alive = (&views, &windows);
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(ProbeEvent::RuleReady(Ok(rule))) => {
                if network {
                    network_rule = Some(rule);
                } else {
                    target.install(Some(&rule));
                }
            }
            Event::UserEvent(ProbeEvent::RuleReady(Err(error))) => {
                eprintln!("WebKit could not compile the filter: {error}");
                *flow = ControlFlow::ExitWithCode(1);
                return;
            }
            Event::UserEvent(ProbeEvent::PageDone(view, title))
                if tests.get(index).is_some_and(|(expected_view, case)| {
                    *expected_view == view
                        && (!network || title.starts_with(&format!("Browserin network {case} ")))
                }) =>
            {
                if network {
                    println!("{title}");
                }
                index += 1;
                if index == tests.len() {
                    *flow = ControlFlow::Exit;
                    return;
                }
            }
            _ => return,
        }
        let (view, case) = tests[index];
        let result = if network && matches!(case, "blocked" | "reset" | "observer-reset") {
            match case {
                "blocked" => target.install(network_rule.as_ref()),
                "reset" => target.install(None),
                _ => (),
            }
            views.webviews[view].evaluate_script(&format!("window.measureNetwork('{case}')"))
        } else {
            views.webviews[view].load_url(&format!("{origin}/{case}"))
        };
        if let Err(error) = result {
            eprintln!("Could not run fixture case {case}: {error}");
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
