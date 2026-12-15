# Rancangan pengembangan

[English](ROADMAP.en.md) | [Dukungan platform](id/PLATFORM.md)

Rancangan berikut mencatat kemajuan fitur lintas sistem operasi (Windows, Linux, dan macOS) pada arsitektur desktop terpadu Browserin (`ports/desktop-cef`).

| Rancangan | Status dan bukti | Cakupan uji | Tahap berikut |
|---|---|---|---|
| 13 · Simulasi jaringan | Tersedia terpadu di 3 OS: `4G`, `3G`, `Offline`, `Strict Offline`, pilihan pane, dan bypass service worker per pane. [Aturan preset](../core/src/network_simulation.rs) | Unit test preset + verifikasi CDP per pane di Dual-View. | Kualifikasi CI lintas OS dari paket terpasang. |
| 14 · Bukti bug | DevTools per pane tersedia di 3 OS. Penangkapan bukti otomatis terintegrasi Browserin direncanakan. | Uji tangkapan bukti otomatis belum tersedia. | Tangkapan layar aksi pengguna dan ringkasan kesalahan. |
| 15 · Penyimpanan situs | Inspektor situs tersedia serta pembersihan cache profil (`Clear Cache`) dan batas ukuran cache otomatis di 3 OS. [Modul profil](../core/src/profile.rs) | Unit test batas cache memastikan cookie login tetap utuh. | Inspeksi dan reset terarah ke situs terpilih. |
| 16 · Mock API | Editor skenario Browserin direncanakan. | Fixture HTTP tersedia di uji runtime & isolasi. | Mulai dari respons tiruan pada fixture lokal. |
| 17 · Data formulir | Penyimpanan sandi, tangkapan login otomatis, dan autofill per origin tersedia di 3 OS. [Modul vault](../core/src/passwords.rs) | Unit test skrip tangkapan, autofill, dan prompt. | Generator pengisian form uji terarah oleh pengguna. |
| 18 · Lokasi, waktu, bahasa | Mobile Sim menyediakan spoofing koordinat GPS, radius acak, orientasi, virtual keyboard, UA, dan bahasa UI `ID/EN` di 3 OS. [Logika Mobile Sim](../core/src/mobile_sim.rs) | Unit test koordinat, radius, perangkat, payload reset/apply CDP. | Studi spoofing zona waktu & locale situs per pane. |
| 19 · Perekaman aksi | Dual-View menyinkronkan navigasi, scroll, input, dan klik di 3 OS. [Logika responsif](../core/src/responsive.rs) | Unit test skrip sinkronisasi dan guard anti-loop. | Perekaman langkah QA yang diekspor pengguna. |
| 21 · Kinerja API | Web Diagnostics mengukur DNS, TCP, TLS, TTFB, FCP, DOMContentLoaded, dan Load per pane. [Timing](../core/src/navigation_timing.rs) | Unit test parser metrik navigasi. | Benchmark startup & memori lintas paket 3 OS. |
| 25 · Domain mirip | Omnibox menampilkan indikator protokol/keamanan situs. [Omnibox](../core/src/omnibox.rs) | Unit test normalisasi URL & klasifikasi host lokal. | Peringatan domain mirip dengan contoh sintetis. |
| 26 · Pelacak | Ad Blocker offline + EasyPrivacy Agresif + perisai popup + whitelist situs tersedia di 3 OS. [Adblock](../core/src/adblock.rs) | Unit test pencocokan aturan jaringan & kosmetik + OAuth allowlist. | Pembersihan parameter pelacak opsional. |
| 27 · Kesehatan sandi | Vault per profil terlindungi lokal dengan App Lock di 3 OS. [Modul vault](../core/src/passwords.rs) | Unit test isolasi profil, proteksi integritas, dan migrasi `v1.1.x`. | Pemeriksaan lokal sandi lemah/duplikat. |
| 28 · Izin situs | Tab Ephemeral dan profil reguler terisolasi penuh di 3 OS. | Probe isolasi profil, popup, dan restart lintas 3 OS. | Manajemen izin situs terperinci per profil. |
| 29 · Verifikasi peran | Multi-profil + Ephemeral + popup OAuth inheritance + Dual-View siap di 3 OS. [Probe CEF](../ports/desktop-cef/src/isolation_probe.rs) | Uji isolasi cookie/storage, popup, dan migrasi rollback `v1.1.x`. | Uji otorisasi fixture multi-role terotomasi. |
| 30 · Header dan cookie | DevTools Network menampilkan metadata; panel ringkas Browserin direncanakan. | Pengujian redaksi panel belum tersedia. | Pemeriksaan header/cookie pasif dengan redaksi sensitif. |
| 31 · JWT | Inspektor JWT lokal direncanakan. | Parser dan redaksi belum tersedia. | Inspeksi lokal token uji. |
| 32 · Konfigurasi DOM | Pesan UI terisolasi di skema `browserin://shell/`, terpisah dari tab web. | Smoke test & unit test kontrak serialisasi shell. | Peringatan pasif mixed content. |
| 33 · Metadata permintaan | Panel Network DevTools tersedia; ringkasan lokal Browserin direncanakan. | Pengujian redaksi ringkasan belum tersedia. | Ringkasan permintaan dengan redaksi kredensial. |

Langkah cutover `v2.0.0` menandai arsitektur CEF lintas OS sebagai implementasi utama setelah kualifikasi penuh 3 OS selesai. [Platform](id/PLATFORM.md)
