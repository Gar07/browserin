# Contributing to Browserin

For a bug report, include the Browserin version, operating system, and reproducible steps using a disposable profile. For larger changes, open a discussion or proposal first so maintainers can review impacts on profile isolation, startup responsiveness, and cross-OS packaging.

1. Fork the repository and create a topic branch from `main`.
2. Install Rust stable (`Cargo.lock`), configure `CEF_PATH` with the Chromium Embedded Framework runtime for your OS, and prepare platform build tools (MSVC x64 + Windows SDK on Windows, GTK 3/NSS/X11 dev libraries on Linux, or Xcode Command Line Tools on macOS).
3. Put shared business logic, parsers, and state transitions in `core/` (`roletab_core`) so Windows, Linux, and macOS share one source of truth.
4. Add unit tests (`#[cfg(test)]`) for every bug fix, state transition, parser/serializer, or pure helper change. During development, run targeted unit tests (`cargo test -p roletab_core ...` or `cargo test --manifest-path ports/desktop-cef/Cargo.toml --bin browserin-cef --locked`).
5. Before opening a PR or committing for release, verify the full suite (`cargo test --locked`, `cargo clippy --all-targets --locked -- -D warnings`, runtime probes `--smoke-test`, `--shell-smoke`, `--isolation-probe`, and `--migrate-check`). Format new Rust code cleanly and keep unrelated formatting edits in separate commits.
6. Keep test data in disposable directories/localhost fixtures, preserve zero internal security-algorithm/framework exposure in user-facing UI, and document any effects on saved data or packaging.

See the [project guide](PROJECTS.md), [architecture notes](docs/ARCHITECTURE.md), [release guide](docs/RELEASE.md), [code of conduct](CODE_OF_CONDUCT.md), and [security policy](SECURITY.md).

By contributing, you agree that your contribution is licensed under the same [Apache License 2.0](LICENSE) as this project. Indonesian version: [CONTRIBUTING.id.md](CONTRIBUTING.id.md).
