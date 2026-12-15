use std::ptr;

use cef::args::Args;
use cef::{api_hash, execute_process, sys};

fn main() {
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
    let args = Args::new();
    let code = execute_process(Some(args.as_main_args()), None, ptr::null_mut());
    std::process::exit(if code >= 0 { code } else { 0 });
}
