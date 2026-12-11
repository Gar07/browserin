# Development roadmap

[Bahasa Indonesia](ROADMAP.md) | [Platform support](PLATFORMS.md)

The owner proposals below are tracked by platform and current test coverage. Parity requires proof of the user workflow and profile isolation from the installed packages on every claimed platform.

| Proposal | Status and evidence | Test coverage | Next stage |
|---|---|---|---|
| 13 · Network simulation | Windows has the unified panel, Offline, Strict Offline, and pane selection. WebKit has navigation timing. [Preset rules](../core/src/network_simulation.rs) | The WebView2 fixture checks latency, cache, service workers, isolation, and reset. | Prove each engine's simulation and pane scope before exposing the controls in WebKit. |
| 14 · Bug evidence | All three OSes have the engine inspector. Browserin evidence capture is planned. | Capture and export tests are pending. | Start with a user-triggered screenshot and error summary. |
| 15 · Site storage | The engine inspector is available. Windows can clear a profile's cache. [Profile module](../core/src/profile.rs) | The cache test checks that cookies survive. | Inspect and reset data for a selected site and profile. |
| 16 · API mocks | A Browserin scenario editor is planned. | Runtime tests provide HTTP fixtures. | Begin with mock responses and functional failure scenarios against local fixtures. |
| 17 · Form test data | Windows can fill passwords from the vault. [Vault module](../core/src/passwords.rs) | Tests cover filling scripts and save prompts. | Fill test forms with synthetic data at the user's request. |
| 18 · Location, time, language | Windows Mobile Sim provides test locations and checks site permissions. [Mobile Sim logic](../core/src/mobile_sim.rs) | Tests cover coordinates, radius, devices, and CDP payloads. | Port location with site permissions, then evaluate time zone and language per engine. |
| 19 · Action recording | Windows Dual-View synchronizes navigation and selected interactions. [Responsive logic](../core/src/responsive.rs) | Tests cover synchronization scripts and navigation loop prevention. | Record user-selected steps on QA fixtures. |
| 21 · API performance | Web Diagnostics measures navigation. [WebView2 test](../desktop/src/webview_host_runtime_tests.rs) | The loopback fixture measures timing against a delayed response. | Benchmark latency and concurrency against a local test service. |
| 25 · Lookalike domains | Windows shows connection status. [Omnibox](../core/src/omnibox.rs) | Tests cover URL normalization and local host classification. | Add a domain warning with synthetic fixtures and clear domain display. |
| 26 · Trackers | Windows Aggressive mode uses EasyPrivacy. WebKit development builds filter bundled third-party domains with site exceptions. [WebKit rules](../core/src/webkit_filter.rs) | The package fixture counts requests for a tracker, a lookalike domain, and a subdomain exception. [Fixture](../packaging/unix/check_content_filter.py) | Verify popup coverage and extend EasyPrivacy support with its compatibility exceptions, then evaluate tracker parameter cleanup. |
| 27 · Password health | Windows has a per-profile DPAPI-backed vault. [Vault module](../core/src/passwords.rs) | Tests cover isolation, tampering, and vault migration. | Add Keychain and Secret Service, then local weak and duplicate password checks. |
| 28 · Site permissions | Windows handles Mobile Sim location permissions. Ephemeral browsing uses separate contexts on all three OSes. | Mobile Sim payload tests and WebKit restart isolation probes. | Add user-initiated permission management and reset. |
| 29 · Role verification | Regular and Ephemeral profiles support multi-account QA. [WebKit probe](../ports/webkit-isolation/) | Probes cover separate cookies, local storage, popup inheritance, and restart. | Test expected authorization outcomes on application-owned fixtures. |
| 30 · Headers and cookies | The engine inspectors show network metadata. A Browserin panel is planned. | Panel redaction tests are pending. | Inspect observed headers and cookie flags with sensitive values redacted. |
| 31 · JWT | A Browserin inspection panel is planned. | Parser and redaction tests are pending. | Inspect user-provided test tokens locally. |
| 32 · DOM configuration | Windows validates messages from the current document. [WebView2 adapter](../desktop/src/webview_host.rs) | Tests cover the current document sender and absence of the host bridge in site WebViews. | Add passive mixed-content and observable configuration warnings. |
| 33 · Request metadata | Engine inspectors provide a Network panel. A Browserin summary is planned. | Summary redaction tests are pending. | Summarize completed requests with credentials and form contents redacted. |

Use reviewable PRs for repository foundations, the Windows Toolbox, navigation and library parity, web testing parity, privacy, and OS integration. Keep the last known good packages for rollback. [Platform matrix](PLATFORMS.md) | [Repository audit](REPOSITORY_AUDIT.md)
