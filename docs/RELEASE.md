# Build, verify, and release

## Windows packages

Open an x64 Visual Studio Developer PowerShell with Rust stable, Windows SDK, and Inno Setup 6 installed.

```powershell
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked
cargo build --release -p browserin --locked
iscc packaging/windows/browserin.iss
```

The portable executable is at `target/release/browserin.exe`. Inno Setup puts its installer in `dist/`. Set `BROWSERIN_BUILD_VERSION` to the exact release version when compiling a candidate. The packaging job compares the executable's Windows `ProductVersion` with that version and checks that the installed executable has the same SHA-256 as the portable one.

Record the raw EXE, portable ZIP, and installer sizes in bytes. The Windows packaging job fails above the raw EXE budget of 10,000,000 bytes. The preferred target is 5,000,000 bytes. The release profile uses symbol stripping, link-time optimization, and size optimization. Measure runtime on the same hardware when changing these flags. The system WebView2 runtime is installed separately from the Browserin packages.

The x64 MSVC build links the Visual C++ runtime statically. Packaging checks the executable imports for redistributable DLLs. Verify the installer and portable build on a fresh VM with WebView2 Evergreen and no separately installed Visual C++ Redistributable.

For the Gar07 Windows preview build, pass `--features gar07-preview` to the build command and `/DForkPreview=1` to ISCC. These select its install, registry, and app data identity. Push a `release/*` branch to build the release candidate for review. The Windows job builds one executable for the installer and portable packages, tests both installer languages, and writes Windows checksums. Check a manually downloaded package against the published manifest with `Get-FileHash -Algorithm SHA256`.

The Windows app checks the release metadata for its own repository and opens the version's release page after validating the asset record and published checksum. Download and install from that page once you have verified the package.

## Native Linux and macOS packages

Use stable Rust. On Ubuntu 24.04, install `libgtk-3-dev libwebkit2gtk-4.1-dev libx11-dev`. On Apple Silicon, install Xcode Command Line Tools and build with `MACOSX_DEPLOYMENT_TARGET=14.0`.

```sh
cargo test --locked -p roletab_core -p browserin-webkit
cargo clippy --locked -p browserin-webkit --all-targets
BROWSERIN_BUILD_VERSION=1.1.0-rc.5 cargo build --release --locked -p browserin-webkit
bash packaging/unix/package.sh 1.1.0-rc.5
```

The native package script checks the binary's `--version` output against the requested package version. The installed Linux and macOS binaries report the same version in Settings.

The fork workflow builds with `browserin-webkit/gar07-preview` and passes the `preview` channel to `package.sh`. It installs as `browserin-preview` on Linux or `Browserin Preview.app` on macOS and uses the separate `com.gar07.browserin.preview` data directory. The default build and package command select the official identity.

The package job installs and removes the same Debian artifact on Ubuntu 24.04 and 22.04. On macOS it mounts the disk image and copies out the app. The installed apps run an HTTP fixture that verifies site JavaScript, downloading an attachment, and absence of the host bridge inside site WebViews. The separate WebKit workflow covers persistent and Ephemeral isolation, popup inheritance, and restart.

In the Gar07 fork, run **WebKit isolation probe** with the two successful **Package Browserin** run IDs to test an upgrade and rollback. The hosted matrix includes Windows, Ubuntu 22.04 and 24.04, and macOS 15 and 26. Record separate results on each Windows desktop version claimed for the release.

For `v1.1.0`, qualify the macOS package on Apple Silicon running macOS 15 and 26. The package retains its macOS 14 deployment target. Direct qualification on macOS 14 is pending. In a Windows 10 VM, record the guest version and build from `winver`. The qualification target is Windows 10 22H2 x64, build 19045, with a current Evergreen WebView2 runtime. Record it separately from Windows 11 and the hosted Windows Server CI results.

The macOS app uses an ad-hoc signature. Public prerelease notes must identify the Gatekeeper implications and the tested hardware. Developer ID signing and notarization require the publisher's Apple identity.

## Before publishing

1. Verify CI for the candidate commit. Build the installer and portable package from that commit and confirm their reported version.
2. Run candidate smoke tests on the three packaged targets and record the Windows version tested. For stable support across Windows 10 and 11, cover both versions. Use disposable profile data for isolated login, Ephemeral browsing, popup sign-in, upgrade, rollback, download, and restart tests.
3. For stable support, check narrow layouts, 100–200% scaling, moving between monitors, keyboard-only interaction, and Narrator. Record the platforms, runtime versions, and results.
4. Benchmark five cold starts against the preceding release on the same machine and runtime. Use the median for time to usable omnibox and tab switching. Compare the application's total private working set with one tab and ten tabs, before and after tab sleep. Record package size and investigate changes above 10%.
5. Collect all three platform artifacts from one successful packaging run. Verify their digests and notices, write a single SHA-256 manifest, and attach the five packages and manifest to a GitHub draft. Confirm the tag points at the same commit the workflow tested. Publish the candidate as a prerelease and retain the last good release.

On a Windows desktop with Python 3.10+ and `psutil` installed, compare two extracted executables. Use `--preview` when both builds use the Gar07 identity.

```powershell
python packaging/windows/benchmark.py .\baseline\Browserin-win-x64.exe .\candidate\Browserin-win-x64.exe --pairs 5 --preview
```

The benchmark alternates build order and uses a fresh data directory and the same loopback site for each run. It records startup until the enabled omnibox shows the restored address, first and warm tab switches until the displayed address changes, private resident memory for the browser and its process tree with two tabs, and the raw EXE size. The summary includes the OS build and the observed WebView2 runtime. Record one-tab, ten-tab, and post-sleep memory separately.

Use `--open-urls` when the baseline predates session restoration, such as `v1.0.9`. Each executable opens the first fixture URL at launch and receives the second through its normal external link handling. Under this setup, the first switch measures returning to the first loaded page. Close other Browserin windows before running the benchmark.

For Windows Developer QA, use a local HTTP fixture with a known response delay, a cacheable document, and a service worker that can serve another document. Record navigation timing and server request counts. Verify 3G latency, Offline behavior with an uncached URL and a primed service worker, and Strict Offline against the cached document and the worker. After selecting Normal, confirm the fixture and its worker still work. Exercise Desktop, Mobile, and Both in Dual-View, including a newly created pane. Repeat the reset by leaving Developer mode from another window.

Open Web Diagnostics with the Toolbox card and with `Ctrl+Shift+Y`. Both paths should focus Tool Configuration. Check keyboard focus, dropdown labels with Narrator, configuration tabs when two tools are active, and readability in a narrow or high-contrast window. Switch browser tabs and navigate during measurement to confirm late samples stay out of the current panel.

Run the WebView2 runtime smoke test on a Windows desktop with WebView2 installed. It opens two WebViews with the same temporary profile and uses a local server to verify a real sample, added latency, offline isolation, and reset.

```powershell
cargo test -p browserin --locked webview_host::runtime_tests::samples_real_navigation_and_bounds_network_simulation_to_one_webview -- --ignored --exact
```

For rollback, close the application, back up both app data directories, reinstall the previous package, and restore a matching data backup if its schema differs. Confirm role isolation and bookmarks with a disposable copy before using a real profile.

To qualify Windows upgrades from the official channel, put each verified installer beside its portable executable in separate directories. Run the lifecycle fixture on a disposable Windows user without an existing official installation.

```powershell
python packaging/unix/lifecycle.py .\baseline\Browserin-win-x64-setup.exe .\candidate\Browserin-win-x64-setup.exe --official
```
