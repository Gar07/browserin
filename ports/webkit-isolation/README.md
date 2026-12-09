# WebKit profile isolation

This test application runs the same local fixture in two persistent profiles and two temporary WebViews. It checks cookies and localStorage in their opener and popup, exits the process, and verifies which values survive the restart. Every WebView points to the same origin. Site code has no Browserin IPC or host API. The test restricts top-level navigation and popups to its loopback fixture.

## Ubuntu 24.04 x64

Install Rust stable, Python 3, GTK 3 and WebKitGTK 4.1 development packages. Run from this directory in a desktop session. CI uses Xvfb.

```sh
cargo build --locked
python3 isolation.py target/debug/browserin-webkit-isolation
```

## macOS 14+ Apple Silicon

Use Rust stable, Xcode Command Line Tools, Python 3, and an active desktop session. Run the same commands. The fixture allocates two disposable WebKit store identifiers and removes them after the test.

The runner output records the OS, architecture, and each role's storage result. This probe exercises isolation before a desktop shell, OS integration or packages are introduced.
