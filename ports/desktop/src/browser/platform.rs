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
    #[cfg(target_os = "linux")]
    download_contexts: std::collections::HashSet<String>,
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
                download_contexts: Default::default(),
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
        configure: impl for<'a> FnOnce(WebViewBuilder<'a>) -> WebViewBuilder<'a>,
    ) -> wry::Result<WebView> {
        #[cfg(target_os = "linux")]
        {
            use roletab_core::profile::profile_data_dir;
            use wry::WebViewBuilderExtUnix;
            let _ = window;
            let builder = if let Some(profile) = profile {
                let context = self.contexts.entry(profile.into()).or_insert_with(|| {
                    wry::WebContext::new(Some(profile_data_dir(&data.join("profiles"), profile)))
                });
                WebViewBuilder::new_with_web_context(context)
            } else {
                WebViewBuilder::new()
            };
            configure(builder).build_gtk(&self.container)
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
            configure(builder).build_as_child(window)
        }
    }

    #[cfg(target_os = "linux")]
    pub fn attach_downloads(
        &mut self,
        view: &WebView,
        profile: Option<&str>,
        on_complete: impl Fn(Result<std::path::PathBuf, String>) + 'static,
    ) -> wry::Result<()> {
        use webkit2gtk::WebViewExt;
        use wry::WebViewExtUnix;

        let context = view
            .webview()
            .context()
            .ok_or_else(|| std::io::Error::other("Missing WebKit download context"))?;
        // GTK emits download-started on the profile context shared across tabs.
        if profile.is_none_or(|id| self.download_contexts.insert(id.to_owned())) {
            super::downloads::attach_linux(&context, on_complete);
        }
        Ok(())
    }
}

pub fn navigate(view: &WebView, command: Command) {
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
