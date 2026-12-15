# Third-party components

The unified cross-platform Browserin desktop build (`ports/desktop-cef`) bundles the Chromium Embedded Framework (CEF) and Chromium open-source runtime under their respective BSD-style and third-party open-source licenses. Legacy `v1.1.x` Windows builds use the system Microsoft Edge WebView2 Runtime distributed under Microsoft's license terms, while legacy `v1.1.x` Linux/macOS preview builds use system WebKitGTK / WKWebView.

The Windows installer uses Inno Setup. Its [Indonesian message file](packaging/windows/Indonesian.isl) is the unmodified Inno Setup 6.5+ translation from [the Inno Setup repository](https://github.com/jrsoftware/issrc/blob/7f6a8bf77ff99344519f3111cd808963f3bd10a5/Files/Languages/Unofficial/Indonesian.isl), with credits in the source and [license terms](packaging/windows/INNO-LICENSE.txt).

Rust dependency graphs are pinned in `Cargo.lock` and `ports/desktop-cef/Cargo.lock`. Run `cargo metadata --locked --format-version 1` to inspect each dependency's declared license, license file, and source, and ensure all required third-party notices ship alongside release packages.

Bundled offline ad-blocking filters live in `core/assets/adblock_filters.txt` (compatible with Adblock Plus, EasyList, and EasyPrivacy syntax). Aggressive mode supplements those rules with EasyPrivacy third-party tracking-server rules and both compatibility allowlists by The EasyList authors, redistributed unchanged under CC BY-SA 3.0 Unported. See [EasyPrivacy notice](core/assets/easyprivacy/EASYPRIVACY-NOTICE.txt) for source revisions, SHA-256 digests, and redistribution requirements.

The project license is in `LICENSE`. Application icons and documentation media live under `assets/`, `screenshots/`, and `docs/media/`.
