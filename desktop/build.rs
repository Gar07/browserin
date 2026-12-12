fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=../assets/icon.ico");
    println!("cargo:rerun-if-env-changed=BROWSERIN_BUILD_VERSION");
    let version = std::env::var("BROWSERIN_BUILD_VERSION")
        .unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_owned());
    assert!(
        !version.is_empty()
            && version.len() <= 64
            && version
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-')),
        "Invalid build version"
    );
    println!("cargo:rustc-env=BROWSERIN_BUILD_VERSION={version}");

    let mut res = winresource::WindowsResource::new();
    res.set("ProductVersion", &version);
    res.set_icon("../assets/icon.ico");
    res.set_manifest_file("app.manifest");
    if let Err(e) = res.compile() {
        panic!("Failed to compile Windows resources: {e}");
    }
}
