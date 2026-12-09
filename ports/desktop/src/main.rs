#[cfg(any(target_os = "linux", target_os = "macos"))]
mod browser;

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn main() {
    if let Err(error) = browser::run() {
        eprintln!("Browserin: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn main() {
    eprintln!("Build the browserin crate for Windows.");
}
