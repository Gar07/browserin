#[cfg(not(windows))]
fn main() {
    browserin_cef::run();
}

#[cfg(windows)]
fn main() {
    eprintln!("Launch the bundled browserin-cef.exe to initialize the CEF sandbox.");
    std::process::exit(1);
}
