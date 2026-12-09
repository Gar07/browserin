# Build, verify, and release

## Windows packages

Open an x64 Visual Studio Developer PowerShell with Rust stable, Windows SDK, and Inno Setup 6 installed.

```powershell
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked
cargo build --release -p browserin --locked
iscc packaging/windows/browserin.iss
```

The portable executable is at `target/release/browserin.exe`. Inno Setup puts its installer in `dist/`. Run the same tag-to-package build used by the release workflow when reproducing a published installer.

Record the raw EXE, portable ZIP, and installer sizes in bytes. The raw EXE budget is 10,000,000 bytes and the preferred target is 5,000,000 bytes. The release profile uses symbol stripping, link-time optimization, and size optimization. Measure runtime on the same hardware when changing these flags. The system WebView2 runtime is installed separately from the Browserin packages.

For the Gar07 preview build, pass `--features gar07-preview` to the build command and `/DForkPreview=1` to ISCC. These select the preview install, registry, and app data identity. Push a `release/*` branch to produce candidate artifacts for review. A version tag creates a draft release from the same workflow. The workflow builds one executable for installer and portable packages, tests both installer languages, and writes `SHA256SUMS.txt` for each package. Check a manually downloaded package against this file with `Get-FileHash -Algorithm SHA256`.

The Windows app checks the release metadata for its own repository and opens the version's release page after validating the asset record and published checksum. Download and install from that page once you have verified the package.

## Before publishing

1. Verify CI for the candidate commit. Build the installer and portable package from that commit and confirm their reported version.
2. On clean Windows 10 and 11 x64 test installs, run isolated role login, Ephemeral browsing, popup sign-in, downloads, and restart tests. Test an upgrade from the preceding version and check uninstall and rollback with a copy of persistent data.
3. Check narrow layouts, 100–200% scaling, moving between monitors, keyboard-only interaction, and Narrator. Record the platforms, runtime versions, and results.
4. Benchmark five cold starts against the preceding release on the same machine and runtime. Use the median for time to usable omnibox and tab switching. Compare the application's total private working set with one tab and ten tabs, before and after tab sleep. Record package size and investigate changes above 10%.
5. Verify the package hashes and required licenses and notices. Review the GitHub draft, attach the changelog, and publish the candidate as a prerelease. Keep the last good release available.

For developer tools, use a local HTTP page with a known delayed response. Verify TTFB and load samples, the absence of transport timing for cached phases, and the display of unavailable data for a blank tab. Apply 3G and measure a reload, then test offline failures against an uncached URL. Check that another tab and the Dual-View companion can still load the fixture. Reset to Normal and repeat the request. Repeat with two windows, leaving Developer mode from the window that did not apply the simulation. Confirm that keyboard navigation opens the dialog, the radio options are read aloud, and inactive tabs or stale navigation results do not change the selected tab.

Run the WebView2 runtime smoke test on a Windows desktop with WebView2 installed. It opens two WebViews with the same temporary profile and uses a local server to verify a real sample, added latency, offline isolation, and reset.

```powershell
cargo test -p browserin --locked webview_host::runtime_tests::samples_real_navigation_and_bounds_network_simulation_to_one_webview -- --ignored --exact
```

For rollback, close the application, back up both app data directories, reinstall the previous package, and restore a matching data backup if its schema differs. Confirm role isolation and bookmarks with a disposable copy before using a real profile.
