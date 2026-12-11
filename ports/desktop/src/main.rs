#[cfg(any(target_os = "linux", target_os = "macos"))]
mod browser;

const BUILD_VERSION: &str = match option_env!("BROWSERIN_BUILD_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

fn main() {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--version")
    {
        println!("{BUILD_VERSION}");
        return;
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    if let Err(error) = browser::run() {
        eprintln!("Browserin: {error}");
        std::process::exit(1);
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    eprintln!("Build the browserin crate for Windows.");
}
