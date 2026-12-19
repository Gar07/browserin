# Contributing to Browserin

Thank you for wanting to contribute. For a bug report, include the Browserin version, your operating system, and reproducible steps using a disposable profile. For larger changes, open a discussion or proposal first so impacts on profile isolation, startup responsiveness, and release packaging can be reviewed together.

1. Fork this repository and create a topic branch from `main`.
2. Install Rust stable and the Microsoft Edge WebView2 Runtime (Windows 10/11 x64). The Windows build needs MSVC x64 + the Windows SDK; the `.iss` installer needs Inno Setup 6.
3. Put shared business logic, parsers, and state transitions in `core/` (`roletab_core`) so shells do not duplicate them. The native Windows shell lives in `desktop/`.
4. Add unit tests (`#[cfg(test)]`) for every bug fix, state transition, parser/serializer, or pure helper change. During development, run targeted tests such as `cargo test -p roletab_core ...`.
5. Before opening a pull request, verify the full suite: `cargo test --workspace`, then `cargo clippy --workspace --all-targets -- -D warnings` when available in your toolchain. Format new Rust code cleanly and keep unrelated formatting edits in separate commits.
6. Keep test data in disposable directories / `localhost` fixtures, preserve **zero internal security-algorithm/framework exposure** in user-facing UI (use generic public labels such as "Encrypted Locally"), and document any effect on saved data or packaging.

By contributing, you agree that your contribution is licensed under the same [Apache License 2.0](LICENSE) as this project.

See also the [security policy](SECURITY.en.md) and [code of conduct](CODE_OF_CONDUCT.md).
