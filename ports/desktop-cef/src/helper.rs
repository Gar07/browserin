mod registration;

use std::ptr;

use cef::args::Args;
use cef::*;

wrap_app! {
    struct HelperApp {}

    impl App {
        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            registration::register_browserin(registrar);
        }
    }
}

fn main() {
    let args = Args::new();
    // CEF requires the helper sandbox before loading the framework. Keep
    // the context alive for the entire lifetime of the child process.
    #[cfg(target_os = "macos")]
    let mut sandbox = cef::sandbox::Sandbox::new();
    #[cfg(target_os = "macos")]
    sandbox.initialize(args.as_main_args());

    #[cfg(target_os = "macos")]
    let _loader = {
        let exe = std::env::current_exe().expect("failed to resolve helper executable path");
        let loader = cef::library_loader::LibraryLoader::new(&exe, true);
        if !loader.load() {
            std::process::exit(1);
        }
        loader
    };

    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let mut app = HelperApp::new();
    let code = execute_process(Some(args.as_main_args()), Some(&mut app), ptr::null_mut());
    std::process::exit(if code >= 0 { code } else { 0 });
}
