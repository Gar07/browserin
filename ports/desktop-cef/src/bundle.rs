use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let release = args.iter().any(|a| a == "--release");
    let out_dir = args
        .windows(2)
        .find(|pair| pair[0] == "-o" || pair[0] == "--output")
        .map(|pair| PathBuf::from(&pair[1]))
        .unwrap_or_else(|| PathBuf::from("dist"));

    let profile = if release { "release" } else { "debug" };
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let target_dir = manifest_dir.join("target").join(profile);
    let output_path = if out_dir.is_absolute() {
        out_dir
    } else {
        std::env::current_dir()?.join(out_dir)
    };
    std::fs::create_dir_all(&output_path)?;

    #[cfg(target_os = "windows")]
    let bundle_path = {
        // Rust names the client DLL with an underscore. CEF loads the DLL
        // matching the executable name, so rename the pair together.
        cef::build_util::win::bundle(&output_path, &target_dir, "browserin_cef")?;
        for suffix in ["dll", "exe.manifest", "exe"] {
            std::fs::rename(
                output_path.join(format!("browserin_cef.{suffix}")),
                output_path.join(format!("browserin-cef.{suffix}")),
            )?;
        }
        std::fs::remove_file(output_path.join("browserin_cef.pdb"))?;
        output_path.join("browserin-cef.exe")
    };

    #[cfg(target_os = "linux")]
    let bundle_path = {
        let binary = cef::build_util::linux::bundle(&output_path, &target_dir, "browserin-cef")?;
        // Use the unprivileged namespace sandbox. The copied helper is not
        // installed setuid, and Chromium rejects a misconfigured helper.
        let helper = output_path.join("chrome-sandbox");
        if helper.try_exists()? {
            std::fs::remove_file(helper)?;
        }
        binary
    };

    #[cfg(target_os = "macos")]
    let bundle_path = {
        // CEF derives helper names from the application name. Keep the same
        // name for the bundle, main executable and helpers through installation.
        std::fs::copy(target_dir.join("browserin-cef"), target_dir.join("Browserin Lab"))?;
        let info = cef::build_util::mac::BundleInfo::new(
            "Browserin Lab",
            "com.gar07.browserin.lab",
            "Browserin Lab",
            "English",
            semver::Version::parse(env!("CARGO_PKG_VERSION"))?,
        );
        cef::build_util::mac::bundle(
            &output_path,
            &target_dir,
            "Browserin Lab",
            "browserin-cef-helper",
            None,
            info,
        )?
    };

    println!("Bundled browserin-cef at {}", bundle_path.display());
    Ok(())
}
