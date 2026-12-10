use std::error::Error;
use std::path::PathBuf;
use tao::{
    dpi::LogicalSize,
    event::Event,
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use wry::{NewWindowResponse, WebViewBuilder};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let origin = args.next().ok_or("missing loopback origin")?;
    let port = origin
        .strip_prefix("http://127.0.0.1:")
        .ok_or("the probe only accepts a loopback origin")?
        .parse::<u16>()?;
    let origin = format!("http://127.0.0.1:{port}");
    let phase = args.next().ok_or("missing phase")?;
    if !matches!(phase.as_str(), "seed" | "reopen" | "cleanup") {
        return Err("invalid phase".into());
    }
    let data_path = PathBuf::from(args.next().ok_or("missing disposable data path")?);
    let store_ids = [
        args.next().ok_or("missing store ID")?,
        args.next().ok_or("missing store ID")?,
    ];

    if phase == "cleanup" {
        #[cfg(target_os = "macos")]
        return cleanup([
            *uuid::Uuid::parse_str(&store_ids[0])?.as_bytes(),
            *uuid::Uuid::parse_str(&store_ids[1])?.as_bytes(),
        ]);
        #[cfg(not(target_os = "macos"))]
        return Ok(());
    }
    let event_loop = EventLoopBuilder::<usize>::with_user_event().build();
    let mut views = Vec::new();
    #[cfg(target_os = "linux")]
    let mut contexts = Vec::new();
    let roles = ["regular-a", "regular-b", "temporary-a", "temporary-b"];
    for (index, role) in roles.into_iter().enumerate() {
        let temporary = index >= 2;
        let window = WindowBuilder::new()
            .with_title(format!("Browserin isolation fixture – {role}"))
            .with_inner_size(LogicalSize::new(480, 280))
            .build(&event_loop)?;

        #[cfg(target_os = "linux")]
        let mut context = wry::WebContext::new(Some(data_path.join(role)));
        #[cfg(target_os = "linux")]
        let builder = WebViewBuilder::new_with_web_context(&mut context);
        #[cfg(target_os = "macos")]
        let builder = {
            use wry::WebViewBuilderExtDarwin;
            let builder = WebViewBuilder::new();
            if temporary {
                builder
            } else {
                builder.with_data_store_identifier(
                    *uuid::Uuid::parse_str(&store_ids[index])?.as_bytes(),
                )
            }
        };
        #[cfg(target_os = "windows")]
        let builder = WebViewBuilder::new();

        let _ = (&data_path, &store_ids);
        let proxy = event_loop.create_proxy();
        let allowed_popup = format!("{origin}/popup?role={role}&phase={phase}");
        let allowed_navigation = format!("{origin}/");
        let builder = builder
            .with_incognito(temporary)
            .with_navigation_handler(move |url| {
                url == "about:blank" || url.starts_with(&allowed_navigation)
            })
            .with_new_window_req_handler(move |url, _| {
                if url == allowed_popup {
                    NewWindowResponse::Allow
                } else {
                    NewWindowResponse::Deny
                }
            })
            .with_document_title_changed_handler(move |title| {
                if title == "Browserin fixture complete" {
                    let _ = proxy.send_event(index * 2);
                }
            });
        #[cfg(target_os = "linux")]
        let view = {
            use tao::platform::unix::WindowExtUnix;
            use webkit2gtk::{SettingsExt, WebViewExt};
            use wry::{WebViewBuilderExtUnix, WebViewExtUnix};
            let view = builder.build_gtk(window.default_vbox().ok_or("missing GTK container")?)?;
            view.webview()
                .settings()
                .ok_or("missing WebKit settings")?
                .set_javascript_can_open_windows_automatically(true);
            view
        };
        #[cfg(target_os = "macos")]
        let view = {
            use wry::WebViewExtMacOS;
            let view = builder.build(&window)?;
            unsafe {
                view.webview()
                    .configuration()
                    .preferences()
                    .setJavaScriptCanOpenWindowsAutomatically(true);
            }
            view
        };
        #[cfg(target_os = "windows")]
        let view = builder.build(&window)?;

        let companion_window = WindowBuilder::new()
            .with_title(format!("Browserin companion fixture – {role}"))
            .with_inner_size(LogicalSize::new(360, 280))
            .build(&event_loop)?;
        let proxy = event_loop.create_proxy();
        let allowed_navigation = format!("{origin}/");
        let companion = WebViewBuilder::new()
            .with_navigation_handler(move |url| {
                url == "about:blank" || url.starts_with(&allowed_navigation)
            })
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_document_title_changed_handler(move |title| {
                if title == "Browserin companion complete" {
                    let _ = proxy.send_event(index * 2 + 1);
                }
            });
        #[cfg(target_os = "linux")]
        let companion = {
            use tao::platform::unix::WindowExtUnix;
            use wry::{WebViewBuilderExtUnix, WebViewExtUnix};
            companion.with_related_view(view.webview()).build_gtk(
                companion_window
                    .default_vbox()
                    .ok_or("missing companion GTK container")?,
            )?
        };
        #[cfg(target_os = "macos")]
        let companion = {
            use wry::{WebViewBuilderExtMacos, WebViewExtMacOS};
            companion
                .with_webview_configuration(unsafe { view.webview().configuration() })
                .build(&companion_window)?
        };
        #[cfg(target_os = "windows")]
        let companion = companion
            .with_incognito(temporary)
            .build(&companion_window)?;

        views.push((view, window));
        views.push((companion, companion_window));
        #[cfg(target_os = "linux")]
        contexts.push(context);
    }
    let mut next = 0;
    let mut started = false;
    event_loop.run(move |event, _, flow| {
        #[cfg(target_os = "linux")]
        let _keep_contexts_alive = &contexts;
        *flow = ControlFlow::Wait;
        match event {
            // A companion reads its primary pane after that pane and its login popup finish.
            Event::MainEventsCleared if !started => {
                let role = roles[next / 2];
                let stage = if next % 2 == 0 { "probe" } else { "companion" };
                let url = format!("{origin}/{stage}?role={role}&phase={phase}");
                println!("Loading {phase}/{role}/{stage}");
                started = true;
                if let Err(error) = views[next].0.load_url(&url) {
                    eprintln!("Could not load {phase}/{role}/{stage}: {error}");
                    *flow = ControlFlow::ExitWithCode(1);
                }
            }
            Event::UserEvent(index) if started && index == next => {
                next += 1;
                if next == views.len() {
                    *flow = ControlFlow::Exit;
                } else {
                    started = false;
                    *flow = ControlFlow::Poll;
                }
            }
            _ => {}
        }
    });
}

#[cfg(target_os = "macos")]
fn cleanup(stores: [[u8; 16]; 2]) -> Result<(), Box<dyn Error>> {
    use wry::{WebView, WebViewExtDarwin};

    let event_loop = EventLoopBuilder::<bool>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_visible(false)
        .build(&event_loop)?;
    let view = WebViewBuilder::new().with_incognito(true).build(&window)?;
    let proxy = event_loop.create_proxy();
    let mut completed = 0;
    let mut pending = false;
    event_loop.run(move |event, _, flow| {
        let _keep_alive = (&view, &window);
        *flow = ControlFlow::Wait;
        match event {
            Event::MainEventsCleared if !pending && completed < stores.len() => {
                pending = true;
                let proxy = proxy.clone();
                println!("Removing temporary WebKit store {}", completed + 1);
                WebView::remove_data_store(&stores[completed], move |result| {
                    if let Err(error) = &result {
                        eprintln!("Unable to remove temporary WebKit store: {error}");
                    }
                    let _ = proxy.send_event(result.is_ok());
                });
            }
            Event::UserEvent(removed) => {
                if !removed {
                    *flow = ControlFlow::ExitWithCode(1);
                    return;
                }
                pending = false;
                completed += 1;
                if completed == stores.len() {
                    *flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    });
}
