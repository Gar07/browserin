# Build, Verify, and Release

[Bahasa Indonesia](id/RILIS.md) | [Platform Support](PLATFORMS.md)

> **Gar07 fork only** · Windows registers `Gar07BrowserinLabHTML`, Linux installs `browserin-lab`, and macOS uses `Browserin Lab.app`. Check that official Browserin opens with the same test data before and after uninstalling Lab.

## 1. Unified Cross-Platform Release Flow (`ports/desktop-cef`)

Browserin builds and ships one unified desktop application across **Windows (`x64`)**, **Linux (`x64`)**, and **macOS (`arm64`)** from `ports/desktop-cef/` (using workspace crate `roletab_core` in `core/`).

### Prerequisites

- **All platforms**: Stable Rust toolchain matching `ports/desktop-cef/Cargo.lock`, plus `CEF_PATH` pointing to an extracted CEF binary distribution matching `cef-dll-sys` (see [CONTRIBUTING.md](../CONTRIBUTING.md)).
- **Windows (`x64`)**: Visual Studio Build Tools x64 (MSVC), Windows SDK, and Inno Setup 6 (`iscc`) for installer generation.
- **Linux (`x64`)**: `libgtk-3-dev`, `libnss3-dev`, `libasound2-dev`, `libxtst-dev`, `dpkg-deb`, and desktop packaging utilities.
- **macOS (`arm64`)**: Xcode Command Line Tools (`MACOSX_DEPLOYMENT_TARGET=14.0`).

### Local Verification & Packaging

Run unit tests, lints, and runtime bundling from `ports/desktop-cef/`:

```sh
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
```

Choose one build command for your system.

| OS | Cargo |
|---|---|
| Windows x64 | `cargo rustc --locked --release --lib --crate-type=cdylib` |
| Linux x64 | `cargo build --locked --release --bin browserin-cef` |
| macOS arm64 | `cargo build --locked --release --bin browserin-cef --bin browserin-cef-helper` |

On Windows, put CMake and Ninja on `PATH`. The CEF launcher in `dist/browserin-cef.exe` initializes the sandbox and loads `browserin-cef.dll` from the same directory. Report the launcher size, DLL size and total bundle size separately.

On Linux, run as a regular user on a system that permits user namespaces for Browserin. The bundle installs no setuid helper. During `--shell-smoke`, Browserin checks its own process tree via `/proc`. At least one renderer must have a nested PID namespace with `NoNewPrivs=1` and `Seccomp=2`. If distribution policy restricts namespace creation or verification fails, hold the release for that environment. Keep the system security policy and sandbox enabled throughout testing. On Ubuntu 24.04 test the installed DEB. Its AppArmor 4 profile grants `userns` only at the installed binary path under `/opt`. Existing local policy takes precedence.

On macOS, each helper initializes the sandbox before loading the CEF framework. Package checks require `libcef_sandbox.dylib` and distinct helper identities. Record the macOS version, architecture, profile isolation results and signature verification for the same DMG.

```sh
cargo run --locked --bin bundle-app -- --release -o dist
```

Assemble platform installers and archives inside `ports/desktop-cef/`:

- **Windows (`x64`)**: Compress `dist/` into `dist-packages/Browserin-win-x64.zip` and build the per-user installer with `iscc packaging/browserin-cef.iss` (`dist-packages/Browserin-win-x64-setup.exe`).
- **Linux (`x64` `.deb`)**: Run `bash packaging/package-cef.sh <version>` to package `/opt/browserin-lab/`, `/usr/bin/browserin-lab`, desktop entry, icon, and notices into `dist-packages/Browserin-linux-x64.deb`.
- **macOS (`arm64` `.dmg`)**: Run `bash packaging/package-cef.sh <version>` to assemble `Browserin Lab.app` with helpers and icons into `dist-packages/Browserin-macos-arm64.dmg`. Public macOS releases should be signed with an **Apple Developer ID** certificate and **notarized** (`notarytool`) before distribution so Gatekeeper does not block launch.

On an idle Windows test desktop, run `./scripts/test-windows-console.ps1` in PowerShell. It checks that a tab renders without starting a new Windows Terminal or OpenConsole process. It never closes user terminals. On macOS, packaging assigns a distinct identifier to each helper, signs nested code first and tests the signed app before creating the DMG. Ad hoc signatures are for testing only.

Use a dedicated test machine. The script installs Lab, checks that fixtures from other channels remain untouched and are never imported, then tests startup and isolation after a same-version reinstall. It removes Lab at the end. Test upgrades and rollback separately.

```sh
python3 packaging/verify-lifecycle.py <package-path> --version <version>
```

### CI & Draft Release Workflows

- **Tag releases (`v*`)**: Pushing a `v*` tag triggers [`.github/workflows/release.yml`](../.github/workflows/release.yml), which builds and packages Windows (`x64` ZIP + Setup EXE), Linux (`x64` `.deb`), and macOS (`arm64` `.dmg`), generates unified SHA-256 checksums (`SHA256SUMS.txt`), and creates a GitHub Draft Release (with `-rc.N` marked as prerelease).
- **Cross-OS runtime & isolation probe**: Run [`.github/workflows/cef-probe.yml`](../.github/workflows/cef-probe.yml) manually (`workflow_dispatch`) to qualify profile/Ephemeral cookie isolation, popup inheritance, restart and reinstall across Windows, Ubuntu, and macOS runners.
- **Continuous checks**: [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs on pushes/PRs to `main` and [`.github/workflows/advisories.yml`](../.github/workflows/advisories.yml) runs `cargo-audit` weekly.

## 2. Pre-Publish Release Checklist

1. Confirm all CI jobs and `cef-probe.yml` pass on the exact release commit.
2. Verify `--version` / Windows `ProductVersion` and `SHA256SUMS.txt` hashes (`Get-FileHash -Algorithm SHA256`, `sha256sum`, or `shasum -a 256`) on downloaded artifacts.
3. Smoke-test each target OS with disposable profile data: multi-profile cookie separation, Ephemeral tab cleanup, Developer Toolbox Dual-View / Mobile Sim reset to Desktop Normal, password prompt lock/unlock, downloads, bookmarks, and upgrade/rollback migration.
4. For major/minor stable releases, verify keyboard navigation, 100-200% DPI scaling, narrow layouts, and cold-start / memory baselines against the previous release.
5. Publish prereleases (`-rc.N`) first before promoting the GitHub Draft Release to latest.

---

## 3. Legacy `v1.1.x` Reference (Archived Architecture)

> Note: Releases up through `v1.1.0` shipped separate per-OS crates (`desktop/` on Windows and `ports/desktop/` on Linux/macOS) with `packaging/windows/browserin.iss` and `packaging/unix/package.sh`. Those instructions are retained below only for reproducing or rolling back `v1.1.x` builds.

### Legacy Windows (`desktop/`)

```powershell
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked
cargo build --release -p browserin --locked
iscc packaging/windows/browserin.iss
```

Benchmark / lifecycle scripts for legacy comparisons:

```powershell
python packaging/windows/benchmark.py .\baseline\Browserin-win-x64.exe .\candidate\Browserin-win-x64.exe --pairs 5
python packaging/unix/lifecycle.py .\baseline\Browserin-win-x64-setup.exe .\candidate\Browserin-win-x64-setup.exe --official
```

### Legacy Unix (`ports/desktop/` - `browserin-webkit`)

```sh
cargo test --locked -p roletab_core -p browserin-webkit
cargo clippy --locked -p browserin-webkit --all-targets
BROWSERIN_BUILD_VERSION=1.1.0-rc.5 cargo build --release --locked -p browserin-webkit
bash packaging/unix/package.sh 1.1.0-rc.5
```

To return from Lab to a previous channel, close and uninstall Lab. Reopen the previous application with its original data. Keep backups until you have verified profiles and bookmarks. Never copy Lab data into the other channel.
