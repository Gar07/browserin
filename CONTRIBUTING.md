# Contributing to Browserin

For a bug, record the Browserin version, OS, WebView runtime version, and steps to reproduce with a test profile. For a larger change, start with a proposal so the maintainer can review its effect on profile isolation, startup time, and supported platforms.

1. Fork the repository and create a topic branch from upstream `main`.
2. Install Rust stable, the Windows SDK, MSVC x64 build tools, and WebView2 Runtime. Run `cargo test --workspace --locked` before changing desktop code. On Linux and macOS use `cargo test -p roletab_core --locked` for the shared core.
3. Exercise the normal entry point in the app. Keep test state in temporary profiles and use localhost fixtures for browser and download behavior.
4. Run the relevant tests and `cargo clippy --workspace --all-targets --locked` on Windows. Format new Rust code. Keep existing formatting cleanup in separate commits.
5. Open a pull request against upstream `main`. Include the user-facing change, test results, supported platforms, and any effects on saved data or packaging.

See the [project guide](PROJECTS.md), [architecture notes](docs/ARCHITECTURE.md), [release guide](docs/RELEASE.md), [project rules](AGENTS.md), [code of conduct](CODE_OF_CONDUCT.md), and [security policy](SECURITY.md).
