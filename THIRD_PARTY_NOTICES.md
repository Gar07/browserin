# Third-Party Notices

Browserin itself is licensed under the Apache License, Version 2.0 (see
`LICENSE` and `NOTICE`). This file inventories the third-party
components distributed with Browserin and records where their authoritative
license texts can be obtained.

## How to audit the complete dependency set

`Cargo.lock` pins every resolved crate (name + exact version) but does not
carry license identifiers. The authoritative per-crate license for each
entry below is the `license` field reported by Cargo metadata for the
locked resolution:

```sh
cargo metadata --locked --format-version 1
# packages[].name / packages[].version / packages[].license
```

Run that command in a checkout of this repository (Rust toolchain required)
to reproduce the full license inventory, e.g. to confirm that copyleft
(MPL-2.0 / GPL / LGPL) components are limited to the ones noted here.
Run `cargo audit` to check the locked dependency graph. Browserin pins
[librqbit-utp](https://github.com/ikatson/librqbit-utp/commit/f119a999657d66fe2c2322613428241ce8a69f23)
to use a fixed version of ringbuf without ignoring RUSTSEC-2026-0293.

## Direct dependencies (licenses as declared by their crates)

| Component | License |
|---|---|
| roletab_core (workspace) | Apache-2.0 — proyek ini |
| browserin (workspace, desktop) | Apache-2.0 — proyek ini |
| adblock | MPL-2.0 |
| argon2 | MIT OR Apache-2.0 |
| chacha20poly1305 | MIT OR Apache-2.0 |
| getrandom | MIT OR Apache-2.0 |
| librqbit | MIT OR Apache-2.0 |
| native-tls | MIT OR Apache-2.0 |
| serde / serde_json | MIT OR Apache-2.0 |
| tokio | MIT |
| ureq | MIT OR Apache-2.0 |
| url | MIT OR Apache-2.0 |
| uuid | MIT OR Apache-2.0 |
| webview2-com | MIT OR Apache-2.0 |
| windows / windows-core / windows-numerics | MIT OR Apache-2.0 |
| winresource (build) | MIT OR Apache-2.0 |
| zip | MIT |
| zeroize | MIT OR Apache-2.0 |

Notes:

- `adblock` (MPL-2.0) is the one copyleft component in the direct set; its
  MPL-2.0 terms apply to that crate's own code, and its license text ships
  with the crate source.
- `webview2-com`, the `windows` crates, and the WebView2 Runtime loader
  are Microsoft components. The WebView2 Runtime itself is a separate
  Microsoft Evergreen redistributable and is not vendored by this project.
- Inno Setup (installer tooling, `packaging/windows/browserin.iss`) is
  used only at build time and is not part of the shipped binary.

## Complete locked inventory (from Cargo.lock)

410 packages resolved in `Cargo.lock` at the time of writing.
Source `registry+...` means the public crates.io registry; workspace
members are this project itself.

| Package | Version |
|---|---|
| adblock | 0.13.7 |
| addr | 0.15.6 |
| adler2 | 2.0.1 |
| aead | 0.5.2 |
| aho-corasick | 1.1.5 |
| allocator-api2 | 0.2.22 |
| android_system_properties | 0.1.7 |
| anyhow | 1.0.105 |
| arc-swap | 1.9.5 |
| argon2 | 0.5.3 |
| arrayvec | 0.7.9 |
| assert_cfg | 0.1.0 |
| async-compression | 0.4.54 |
| async-stream | 0.3.6 |
| async-stream-impl | 0.3.6 |
| async-trait | 0.1.92 |
| atoi | 3.1.1 |
| atomic-waker | 1.1.2 |
| autocfg | 1.5.1 |
| aws-lc-rs | 1.19.0 |
| aws-lc-sys | 0.47.0 |
| axum | 0.8.9 |
| axum-core | 0.5.6 |
| axum-extra | 0.12.6 |
| backon | 1.7.0 |
| base64 | 0.22.1 |
| base64 | 0.23.1 |
| base64ct | 1.8.3 |
| bitflags | 2.13.2 |
| bitvec | 1.1.1 |
| blake2 | 0.10.6 |
| block-buffer | 0.10.4 |
| browserin | 1.0.9 |
| bs58 | 0.5.1 |
| bstr | 1.14.0 |
| bumpalo | 3.20.4 |
| byteorder | 1.5.1 |
| bytes | 1.12.2 |
| cc | 1.13.0 |
| cfg_aliases | 0.2.2 |
| cfg-if | 1.0.5 |
| chacha20 | 0.10.2 |
| chacha20 | 0.9.1 |
| chacha20poly1305 | 0.10.1 |
| chardetng | 1.0.0 |
| chrono | 0.4.45 |
| cipher | 0.4.4 |
| cmake | 0.1.58 |
| combine | 4.6.9 |
| commoncrypto | 0.2.0 |
| commoncrypto-sys | 0.2.0 |
| compression-codecs | 0.4.49 |
| compression-core | 0.4.34 |
| const_panic | 0.2.17 |
| constant_time_eq | 0.6.2 |
| core_detect | 1.0.0 |
| core-foundation | 0.10.1 |
| core-foundation-sys | 0.8.7 |
| cpufeatures | 0.2.17 |
| cpufeatures | 0.3.1 |
| crc32fast | 1.5.6 |
| crossbeam-utils | 0.8.23 |
| crypto-common | 0.1.7 |
| crypto-hash | 0.3.4 |
| darling | 0.24.1 |
| darling_core | 0.24.1 |
| darling_macro | 0.24.1 |
| dashmap | 6.2.1 |
| data-encoding | 2.11.1 |
| deranged | 0.5.9 |
| digest | 0.10.7 |
| directories | 6.0.0 |
| dirs-sys | 0.5.0 |
| displaydoc | 0.2.7 |
| dontfrag | 1.0.2 |
| dunce | 1.0.5 |
| dyn-clone | 1.0.20 |
| either | 1.19.0 |
| encoding_rs | 0.8.44 |
| equivalent | 1.0.3 |
| errno | 0.3.15 |
| fastrand | 2.5.0 |
| find-msvc-tools | 0.1.17 |
| flatbuffers | 25.12.19 |
| flate2 | 1.1.11 |
| foldhash | 0.2.0 |
| foreign-types | 0.3.2 |
| foreign-types-shared | 0.1.1 |
| form_urlencoded | 1.2.3 |
| fs_extra | 1.3.0 |
| funty | 2.0.0 |
| futures | 0.3.34 |
| futures-channel | 0.3.34 |
| futures-core | 0.3.34 |
| futures-executor | 0.3.34 |
| futures-io | 0.3.34 |
| futures-macro | 0.3.34 |
| futures-sink | 0.3.34 |
| futures-task | 0.3.34 |
| futures-timer | 3.0.4 |
| futures-util | 0.3.34 |
| generic-array | 0.12.4 |
| generic-array | 0.14.7 |
| getrandom | 0.2.17 |
| getrandom | 0.3.4 |
| getrandom | 0.4.3 |
| gloo-timers | 0.4.1 |
| governor | 0.10.4 |
| hashbrown | 0.12.3 |
| hashbrown | 0.14.5 |
| hashbrown | 0.16.1 |
| hashbrown | 0.17.2 |
| hex | 0.3.2 |
| hex | 0.4.3 |
| http | 1.6.0 |
| http-body | 1.1.0 |
| http-body-util | 0.1.5 |
| httparse | 1.10.1 |
| httpdate | 1.0.3 |
| hyper | 1.13.0 |
| hyper-rustls | 0.27.10 |
| hyper-util | 0.1.21 |
| iana-time-zone | 0.1.65 |
| iana-time-zone-haiku | 0.1.2 |
| icu_collections | 2.4.0 |
| icu_locale_core | 2.4.0 |
| icu_normalizer | 2.4.0 |
| icu_normalizer_data | 2.4.0 |
| icu_properties | 2.4.0 |
| icu_properties_data | 2.4.0 |
| icu_provider | 2.4.0 |
| ident_case | 1.0.1 |
| idna | 1.1.0 |
| idna_adapter | 1.2.2 |
| indexmap | 1.9.3 |
| indexmap | 2.14.2 |
| inout | 0.1.4 |
| intervaltree | 0.2.7 |
| ipnet | 2.12.3 |
| itertools | 0.14.0 |
| itertools | 0.15.0 |
| itoa | 1.0.19 |
| jiff | 0.2.46 |
| jiff | 1.1.0 |
| jiff-core | 0.1.8 |
| jiff-core | 1.1.0 |
| jiff-static | 0.2.46 |
| jiff-static | 1.1.0 |
| jiff-tzdb | 0.1.10 |
| jiff-tzdb | 1.0.0 |
| jiff-tzdb-platform | 0.1.3 |
| jiff-tzdb-platform | 1.0.0 |
| jni | 0.22.4 |
| jni-macros | 0.22.4 |
| jni-sys | 0.4.1 |
| jni-sys-macros | 0.4.1 |
| jobserver | 0.1.35 |
| js-sys | 0.3.107 |
| lazy_static | 1.5.1 |
| leaky-bucket | 1.1.3 |
| libc | 0.2.191 |
| libredox | 0.1.25 |
| librqbit | 9.1.0 |
| librqbit-bencode | 9.1.0 |
| librqbit-buffers | 9.1.0 |
| librqbit-clone-to-owned | 9.1.0 |
| librqbit-core | 9.1.0 |
| librqbit-dht | 9.1.0 |
| librqbit-dualstack-sockets | 0.7.0 |
| librqbit-lsd | 9.1.0 |
| librqbit-peer-protocol | 9.1.0 |
| librqbit-sha1-wrapper | 9.1.0 |
| librqbit-tracker-comms | 9.1.0 |
| librqbit-upnp | 9.1.0 |
| librqbit-utp | 0.7.0 |
| linux-raw-sys | 0.12.1 |
| litemap | 0.8.3 |
| lock_api | 0.4.14 |
| lock_api | 0.5.0 |
| log | 0.4.35 |
| lru-slab | 0.1.3 |
| matchit | 0.8.4 |
| memchr | 2.8.3 |
| memmap2 | 0.9.12 |
| metrics | 0.24.6 |
| mime | 0.3.18 |
| mime_guess | 2.0.5 |
| miniz_oxide | 0.9.1 |
| mio | 1.2.5 |
| multiversion_no_op | 1.0.0 |
| native-tls | 0.2.18 |
| network-interface | 2.0.5 |
| nix | 0.30.1 |
| nix | 0.32.0 |
| nonzero_ext | 0.3.0 |
| num | 0.2.1 |
| num-complex | 0.2.4 |
| num-conv | 0.2.2 |
| num-integer | 0.1.47 |
| num-iter | 0.1.46 |
| num-rational | 0.2.4 |
| num-traits | 0.2.19 |
| once_cell | 1.21.4 |
| opaque-debug | 0.3.1 |
| openssl | 0.10.82 |
| openssl-macros | 0.1.1 |
| openssl-probe | 0.2.2 |
| openssl-sys | 0.9.118 |
| option-ext | 0.2.0 |
| parking_lot | 0.12.5 |
| parking_lot | 0.13.0 |
| parking_lot_core | 0.10.0 |
| parking_lot_core | 0.9.12 |
| password-hash | 0.5.0 |
| percent-encoding | 2.3.2 |
| pin-project-lite | 0.2.19 |
| pkg-config | 0.3.34 |
| poly1305 | 0.8.0 |
| portable-atomic | 1.15.0 |
| portable-atomic-util | 0.2.8 |
| potential_utf | 0.1.6 |
| powerfmt | 0.2.1 |
| ppv-lite86 | 0.2.21 |
| proc-macro2 | 1.0.107 |
| psl | 2.1.273 |
| psl-types | 2.0.11 |
| quanta | 0.12.6 |
| quick-xml | 0.41.0 |
| quinn | 0.11.12 |
| quinn-proto | 0.11.19 |
| quinn-udp | 0.5.16 |
| quote | 1.0.47 |
| r-efi | 5.3.0 |
| r-efi | 6.0.0 |
| radium | 0.7.0 |
| rand | 0.10.4 |
| rand | 0.9.5 |
| rand_chacha | 0.9.0 |
| rand_core | 0.10.1 |
| rand_core | 0.6.4 |
| rand_core | 0.9.5 |
| rand_pcg | 0.10.3 |
| rapidhash | 4.5.1 |
| raw-cpuid | 11.6.0 |
| redox_syscall | 0.5.18 |
| redox_syscall | 0.9.5 |
| redox_users | 0.5.3 |
| ref-cast | 1.0.27 |
| ref-cast-impl | 1.0.27 |
| regex | 1.13.2 |
| regex-automata | 0.4.19 |
| regex-syntax | 0.8.12 |
| reqwest | 0.13.5 |
| ring | 0.17.14 |
| ringbuf | 0.5.3 |
| rlimit | 0.11.0 |
| roletab_core | 1.0.9 |
| rustc_version | 0.4.1 |
| rustc-hash | 2.1.4 |
| rustix | 1.1.6 |
| rustls | 0.23.48 |
| rustls-native-certs | 0.8.5 |
| rustls-pki-types | 1.16.0 |
| rustls-platform-verifier | 0.7.1 |
| rustls-platform-verifier-android | 0.2.0 |
| rustls-webpki | 0.103.17 |
| rustversion | 1.0.23 |
| ryu | 1.0.23 |
| same-file | 1.0.6 |
| schannel | 0.1.30 |
| schemars | 0.9.0 |
| schemars | 1.2.3 |
| scopeguard | 1.2.0 |
| seahash | 4.1.0 |
| security-framework | 3.7.0 |
| security-framework-sys | 2.17.0 |
| semver | 1.0.28 |
| serde | 1.0.230 |
| serde_core | 1.0.230 |
| serde_derive | 1.0.230 |
| serde_html_form | 0.2.8 |
| serde_json | 1.0.157 |
| serde_path_to_error | 0.1.20 |
| serde_spanned | 1.1.3 |
| serde_urlencoded | 0.7.1 |
| serde_with | 3.25.0 |
| serde_with_macros | 3.25.0 |
| shlex | 2.0.1 |
| simd_cesu8 | 1.2.0 |
| simd-adler32 | 0.3.10 |
| simdutf8 | 0.1.5 |
| size_format | 1.0.2 |
| slab | 0.4.12 |
| smallvec | 1.16.6 |
| socket2 | 0.6.5 |
| socks | 0.3.4 |
| spinning_top | 0.3.1 |
| stable_deref_trait | 1.2.1 |
| strsim | 0.11.1 |
| subtle | 2.6.1 |
| syn | 2.0.119 |
| syn | 3.0.10 |
| sync_wrapper | 1.0.3 |
| synstructure | 0.14.0 |
| tap | 1.0.1 |
| tempfile | 3.27.0 |
| thiserror | 1.0.69 |
| thiserror | 2.0.21 |
| thiserror-impl | 1.0.69 |
| thiserror-impl | 2.0.21 |
| time | 0.3.55 |
| time-core | 0.1.9 |
| time-macros | 0.2.32 |
| tinystr | 0.8.5 |
| tinyvec | 1.13.3 |
| tokio | 1.54.1 |
| tokio-macros | 2.7.2 |
| tokio-rustls | 0.26.6 |
| tokio-socks | 0.5.3 |
| tokio-stream | 0.1.19 |
| tokio-util | 0.7.20 |
| toml | 1.2.3+spec-1.1.0 |
| toml_datetime | 1.1.3+spec-1.1.0 |
| toml_parser | 1.1.7+spec-1.1.0 |
| toml_writer | 1.2.0+spec-1.1.0 |
| tower | 0.5.3 |
| tower-http | 0.6.11 |
| tower-layer | 0.3.3 |
| tower-service | 0.3.3 |
| tracing | 0.1.44 |
| tracing-attributes | 0.1.31 |
| tracing-core | 0.1.36 |
| try-lock | 0.2.5 |
| typed-path | 0.13.0 |
| typenum | 1.20.1 |
| typewit | 1.15.2 |
| unicase | 2.10.0 |
| unicode-ident | 1.0.27 |
| universal-hash | 0.5.1 |
| untrusted | 0.9.0 |
| ureq | 2.12.1 |
| url | 2.5.9 |
| urlencoding | 2.1.3 |
| utf_types | 1.0.0 |
| utf8_iter | 1.1.0 |
| uuid | 1.29.3 |
| vcpkg | 0.2.15 |
| version_check | 0.9.5 |
| walkdir | 2.5.1 |
| want | 0.3.2 |
| wasi | 0.11.1+wasi-snapshot-preview1 |
| wasip2 | 1.0.4+wasi-0.2.12 |
| wasm-bindgen | 0.2.130 |
| wasm-bindgen-futures | 0.4.80 |
| wasm-bindgen-macro | 0.2.130 |
| wasm-bindgen-macro-support | 0.2.130 |
| wasm-bindgen-shared | 0.2.130 |
| wasm-streams | 0.5.0 |
| web-sys | 0.3.107 |
| web-time | 1.1.0 |
| webpki-root-certs | 1.0.12 |
| webview2-com | 0.39.1 |
| webview2-com-macros | 0.8.1 |
| webview2-com-sys | 0.39.1 |
| winapi | 0.3.9 |
| winapi-i686-pc-windows-gnu | 0.4.0 |
| winapi-util | 0.1.11 |
| winapi-x86_64-pc-windows-gnu | 0.4.0 |
| windows | 0.62.2 |
| windows_aarch64_gnullvm | 0.52.6 |
| windows_aarch64_msvc | 0.52.6 |
| windows_i686_gnu | 0.52.6 |
| windows_i686_gnullvm | 0.52.6 |
| windows_i686_msvc | 0.52.6 |
| windows_x86_64_gnu | 0.52.6 |
| windows_x86_64_gnullvm | 0.52.6 |
| windows_x86_64_msvc | 0.52.6 |
| windows-collections | 0.3.2 |
| windows-core | 0.62.2 |
| windows-future | 0.3.2 |
| windows-implement | 0.60.2 |
| windows-interface | 0.59.3 |
| windows-link | 0.2.1 |
| windows-numerics | 0.3.1 |
| windows-result | 0.4.1 |
| windows-strings | 0.5.1 |
| windows-sys | 0.52.0 |
| windows-sys | 0.61.2 |
| windows-targets | 0.52.6 |
| windows-threading | 0.2.1 |
| winnow | 1.0.5 |
| winresource | 0.1.34 |
| wit-bindgen | 0.57.1 |
| writeable | 0.6.4 |
| wyz | 0.5.1 |
| yoke | 0.8.4 |
| yoke-derive | 0.8.4 |
| zerocopy | 0.8.66 |
| zerocopy-derive | 0.8.66 |
| zerofrom | 0.1.8 |
| zerofrom-derive | 0.1.8 |
| zeroize | 1.9.2 |
| zeroize_derive | 1.5.0 |
| zerotrie | 0.2.5 |
| zerovec | 0.11.9 |
| zerovec-derive | 0.11.7 |
| zip | 9.9.0 |
| zlib-rs | 0.6.9 |
| zmij | 1.0.23 |
| zopfli | 0.8.4 |

## License texts

Each component remains under its own license. Full texts for the
crates above are included in their published crate packages (crates.io) and
in the `LICENSE` files of their source repositories; `cargo metadata`
above gives the exact SPDX identifier Cargo recorded for every locked
version. Browserin's own Apache-2.0 text is the `LICENSE` file in this
repository root.
