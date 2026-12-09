# Third-party components

Browserin uses the system Microsoft Edge WebView2 Runtime on Windows. Microsoft distributes that runtime under its own terms. The Windows installer uses Inno Setup. Its [Indonesian message file](packaging/windows/Indonesian.isl) is the unmodified Inno Setup 6.5+ translation from [the Inno Setup repository](https://github.com/jrsoftware/issrc/blob/7f6a8bf77ff99344519f3111cd808963f3bd10a5/Files/Languages/Unofficial/Indonesian.isl), with credits in the source and [license terms](packaging/windows/INNO-LICENSE.txt).

The Rust dependency graph is recorded in the workspace `Cargo.lock`. Run `cargo metadata --locked --format-version 1` to inspect each package's declared license, license file, and source. A release review must inspect the license files from the resolved dependencies and ship any required notices with the package.

The bundled offline filters live in `core/assets/adblock_filters.txt`. Its header describes compatibility with Adblock Plus, EasyList, and EasyPrivacy filter syntax. Confirm the provenance and redistribution terms of any copied rules before adding to or repackaging the list. Keep attribution and license terms with imported material.

The project's logo and screenshots are checked in under `assets/` and `screenshots/`. Confirm with the upstream maintainer which project license and branding permissions apply to them.
