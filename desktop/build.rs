fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=../assets/icon.ico");

    let mut res = winresource::WindowsResource::new();
    res.set_icon("../assets/icon.ico");
    res.set_manifest_file("app.manifest");
    if let Err(e) = res.compile() {
        panic!("Failed to compile Windows resources: {e}");
    }
}
