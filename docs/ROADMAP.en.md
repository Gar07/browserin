# Development roadmap

[Bahasa Indonesia](ROADMAP.md) | [Platform support](PLATFORMS.md)

The proposals below track cross-platform parity across Windows, Linux, and macOS on the unified `ports/desktop-cef` architecture.

| Proposal | Status and evidence | Test coverage | Next stage |
|---|---|---|---|
| 13 · Network simulation | Unified across 3 OSes: `4G`, `3G`, `Offline`, `Strict Offline`, per-pane scope, and service-worker bypass. [Preset rules](../core/src/network_simulation.rs) | Preset unit tests + per-pane Dual-View verification. | Full cross-OS CI package verification. |
| 14 · Bug evidence | Per-pane DevTools is available on all 3 OSes. Integrated Browserin bug evidence capture is planned. | Capture and export tests are pending. | Start with a user-triggered screenshot and error summary. |
| 15 · Site storage | Engine inspector plus per-profile Cache Clear and automatic cache size limits are available on all 3 OSes. [Profile module](../core/src/profile.rs) | Cache limit tests confirm login cookies survive clearing. | Inspect and reset storage for a specific selected site. |
| 16 · API mocks | A Browserin scenario editor is planned. | Local HTTP fixtures are covered by runtime probes. | Begin with mock responses against local QA fixtures. |
| 17 · Form test data | Password storage, auto-capture prompts, and origin-checked autofill work across 3 OSes. [Vault module](../core/src/passwords.rs) | Unit tests cover capture scripts, prompts, and autofill gates. | Add user-triggered synthetic QA form fillers. |
| 18 · Location, time, language | Mobile Sim provides GPS spoofing, random radius, orientation, virtual keyboard, UA, and live `ID/EN` UI switching across 3 OSes. [Mobile Sim logic](../core/src/mobile_sim.rs) | Unit tests cover coordinates, devices, and apply/reset payloads. | Evaluate per-pane timezone and locale overrides. |
| 19 · Action recording | Dual-View synchronizes navigation, scroll, input, and click interactions on all 3 OSes. [Responsive logic](../core/src/responsive.rs) | Tests cover sync scripts and navigation loop guards. | Record user-selected QA interaction steps. |
| 21 · API performance | Web Diagnostics measures DNS, TCP, TLS, TTFB, FCP, DOMContentLoaded, and Load per pane. [Timing](../core/src/navigation_timing.rs) | Navigation timing parser unit tests. | Cross-OS startup and memory regression benchmarks. |
| 25 · Lookalike domains | Omnibox displays protocol/security indicators. [Omnibox](../core/src/omnibox.rs) | Tests cover URL normalization and local host classification. | Add lookalike domain warnings with synthetic fixtures. |
| 26 · Trackers | Offline Ad Blocker + EasyPrivacy Aggressive + pop-up shield + site whitelist work across 3 OSes. [Adblock](../core/src/adblock.rs) | Network/cosmetic rule and OAuth allowlist unit tests. | Evaluate optional tracker query-parameter stripping. |
| 27 · Password health | Locally protected per-profile vault and App Lock work across 3 OSes. [Vault module](../core/src/passwords.rs) | Tests cover isolation, integrity checks, and `v1.1.x` migration. | Local weak and duplicate password checks. |
| 28 · Site permissions | Regular profiles and Ephemeral tabs run in strictly isolated contexts across all 3 OSes. | Isolation probe verifies cookies, storage, popup inheritance, and restart. | Fine-grained per-profile permission controls. |
| 29 · Role verification | Multi-profile, Ephemeral, OAuth popup inheritance, and Dual-View run across all 3 OSes. [CEF probe](../ports/desktop-cef/src/isolation_probe.rs) | Probes verify session isolation, popups, and `v1.1.x` migration + rollback. | Automated multi-role authorization fixture suite. |
| 30 · Headers and cookies | DevTools Network exposes metadata; a redacted Browserin summary panel is planned. | Panel redaction tests are pending. | Passive header/cookie inspection with sensitive redaction. |
| 31 · JWT | A local JWT inspection panel is planned. | Parser and redaction tests are pending. | Inspect user-provided test tokens locally. |
| 32 · DOM configuration | Shell UI runs exclusively on `browserin://shell/`, separated from untrusted web tabs. | Shell smoke tests + serialization contract tests. | Passive mixed-content warnings. |
| 33 · Request metadata | DevTools Network is available; a Browserin redacted summary is planned. | Summary redaction tests are pending. | Summarize completed requests with redacted credentials. |

Final `v2.0.0` cutover promotes the unified cross-OS architecture once full three-OS qualification passes. [Platform matrix](PLATFORMS.md)
