use std::error::Error;
use std::path::Path;
use tao::window::Window;
use wry::{WebView, WebViewBuilder};

use super::Command;

pub struct Surface {
    #[cfg(target_os = "linux")]
    container: gtk::Fixed,
    #[cfg(target_os = "linux")]
    contexts: std::collections::HashMap<String, wry::WebContext>,
}

impl Surface {
    pub fn new(window: &Window) -> Result<Self, Box<dyn Error>> {
        #[cfg(target_os = "linux")]
        {
            use gtk::prelude::{BoxExt, WidgetExt};
            use tao::platform::unix::WindowExtUnix;
            let container = gtk::Fixed::new();
            window
                .default_vbox()
                .ok_or("GTK window container unavailable")?
                .pack_start(&container, true, true, 0);
            container.show();
            Ok(Self {
                container,
                contexts: Default::default(),
            })
        }
        #[cfg(target_os = "macos")]
        {
            let _ = window;
            Ok(Self {})
        }
    }

    pub fn build(
        &mut self,
        window: &Window,
        profile: Option<&str>,
        data: &Path,
        on_download: Option<super::downloads::Completion>,
        configure: impl for<'a> FnOnce(WebViewBuilder<'a>) -> WebViewBuilder<'a>,
    ) -> wry::Result<WebView> {
        #[cfg(target_os = "linux")]
        {
            use roletab_core::profile::profile_data_dir;
            use wry::WebViewBuilderExtUnix;
            let _ = window;
            if let Some(profile) = profile {
                if let Some(context) = self.contexts.get_mut(profile) {
                    return configure(WebViewBuilder::new_with_web_context(context))
                        .build_gtk(&self.container);
                }
                let mut context =
                    wry::WebContext::new(Some(profile_data_dir(&data.join("profiles"), profile)));
                let view = configure(WebViewBuilder::new_with_web_context(&mut context))
                    .build_gtk(&self.container)?;
                attach_downloads(&view, on_download)?;
                self.contexts.insert(profile.into(), context);
                Ok(view)
            } else {
                let view = configure(WebViewBuilder::new()).build_gtk(&self.container)?;
                attach_downloads(&view, on_download)?;
                Ok(view)
            }
        }
        #[cfg(target_os = "macos")]
        {
            use wry::WebViewBuilderExtDarwin;
            let _ = data;
            let mut builder = WebViewBuilder::new();
            if let Some(profile) = profile {
                let id = uuid::Uuid::parse_str(profile)
                    .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
                builder = builder.with_data_store_identifier(*id.as_bytes());
            }
            if let Some(on_download) = on_download {
                builder = super::downloads::attach_macos(builder, on_download);
            }
            configure(builder).build_as_child(window)
        }
    }

    pub fn build_companion<'a>(
        &'a self,
        window: &'a Window,
        primary: &WebView,
        builder: WebViewBuilder<'a>,
        on_download: super::downloads::Completion,
    ) -> wry::Result<WebView> {
        #[cfg(target_os = "linux")]
        {
            use wry::{WebViewBuilderExtUnix, WebViewExtUnix};
            let _ = (window, on_download);
            // The primary view already registered the handler on this context.
            builder
                .with_related_view(primary.webview())
                .build_gtk(&self.container)
        }
        #[cfg(target_os = "macos")]
        {
            use wry::{WebViewBuilderExtMacos, WebViewExtMacOS};
            // The primary is a site view. Its configuration carries the tab's data store.
            let configuration = unsafe { primary.webview().configuration() };
            super::downloads::attach_macos(builder, on_download)
                .with_webview_configuration(configuration)
                .build_as_child(window)
        }
    }
}

#[cfg(target_os = "linux")]
fn attach_downloads(
    view: &WebView,
    on_download: Option<super::downloads::Completion>,
) -> wry::Result<()> {
    use webkit2gtk::WebViewExt;
    use wry::WebViewExtUnix;

    if let Some(on_download) = on_download {
        let context = view
            .webview()
            .context()
            .ok_or_else(|| std::io::Error::other("Missing WebKit download context"))?;
        super::downloads::attach_linux(&context, on_download);
    }
    Ok(())
}

pub fn set_user_agent(view: &WebView, user_agent: Option<&str>) -> bool {
    #[cfg(target_os = "linux")]
    {
        use webkit2gtk::{SettingsExt, WebViewExt};
        use wry::WebViewExtUnix;

        let Some(settings) = view.webview().settings() else {
            return false;
        };
        settings.set_user_agent(user_agent);
        user_agent.is_none_or(|expected| settings.user_agent().as_deref() == Some(expected))
    }
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::NSString;
        use wry::WebViewExtMacOS;

        let user_agent = user_agent.map(NSString::from_str);
        let view = view.webview();
        // Tao calls this adapter on the same UI thread that owns the WKWebView.
        unsafe {
            view.setCustomUserAgent(user_agent.as_deref());
            view.customUserAgent().as_deref() == user_agent.as_deref()
        }
    }
}

pub fn navigate(view: &WebView, command: &Command) {
    #[cfg(target_os = "linux")]
    {
        use webkit2gtk::WebViewExt;
        use wry::WebViewExtUnix;
        let view = view.webview();
        match command {
            Command::Back => view.go_back(),
            Command::Forward => view.go_forward(),
            Command::Reload => view.reload(),
            _ => {}
        }
    }
    #[cfg(target_os = "macos")]
    {
        use wry::WebViewExtMacOS;
        let view = view.webview();
        unsafe {
            match command {
                Command::Back => {
                    let _ = view.goBack();
                }
                Command::Forward => {
                    let _ = view.goForward();
                }
                Command::Reload => {
                    let _ = view.reload();
                }
                _ => {}
            }
        }
    }
}

pub fn check_runtime() -> Result<(), Box<dyn Error>> {
    #[cfg(target_os = "macos")]
    {
        let version = std::process::Command::new("/usr/bin/sw_vers")
            .arg("-productVersion")
            .output()?;
        let major = String::from_utf8(version.stdout)?
            .split('.')
            .next()
            .unwrap_or("")
            .parse::<u32>()?;
        if !version.status.success() || major < 14 {
            return Err("macOS 14 or later is required for isolated profiles".into());
        }
    }
    Ok(())
}
