use super::*;
use super::super::*;
use super::super::filter::*;
use super::super::widgets::*;
use super::super::widgets2::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_monitor_settings_a(
    rt: &ID2D1HwndRenderTarget,
    f: &D2dFactorySet,
    pal: ThemePalette,
    body_hover: Option<(f32, f32)>,
    data: &DrawerSnapshot,
    x: f32,
    card_w: f32,
    scroll_top: f32,
    clip_bottom: f32,
    hits: &mut Vec<DrawerHit>,
    tooltips: &mut Vec<DrawerTooltip>,
    mut y: f32,
    mut unscroll_h: f32,
) -> (f32, f32) {
    let mode_val = match data.prefs.app_mode {
        AppMode::Casual => "Kasual",
        AppMode::Developer => "Developer",
    };
    let theme_val = match data.prefs.theme {
        ThemeMode::System => "Sistem",
        ThemeMode::Dark => "Gelap",
        ThemeMode::Light => "Terang",
        ThemeMode::HighContrast => "Kontras Tinggi",
    };
    let dens_val = match data.prefs.ui_density {
        UiDensity::Comfortable => "Nyaman",
        UiDensity::Compact => "Ringkas",
    };
    let sleep_val = if data.prefs.sleep_idle_minutes == 0 {
        "Mati".to_string()
    } else {
        format!("{} menit", data.prefs.sleep_idle_minutes)
    };
    let hist_val = if data.prefs.save_history { "Aktif" } else { "Mati" };
    let ret_val = if data.prefs.history_retention_days == 0 {
        "Selamanya".to_string()
    } else {
        format!("{} Hari", data.prefs.history_retention_days)
    };
    let pw_val = if data.prefs.save_passwords { "Aktif" } else { "Mati" };
    let search_val = data.prefs.search_engine.label();
    let session_val = if data.prefs.session_restore_enabled { "Aktif" } else { "Mati" };

    // 0. Mode Aplikasi
    let h0 = draw_setting_group_card(
        rt,
        f,
        pal,
        x,
        y,
        card_w,
        "Mode Aplikasi",
        Some("Mode Developer membuka Developer Toolbox & F12."),
        vec![SettingGroupRow {
            label: "Mode Saat Ini",
            tooltip_key: "set_mode",
            tooltip: "Kasual menyembunyikan alat debug; Developer membuka Developer Toolbox dan Dual-View.".into(),
            value: mode_val.into(),
            badge_color: if data.prefs.app_mode == AppMode::Developer {
                Some("#2563EB")
            } else {
                None
            },
            dropdown: DropdownKind::AppMode,
        }],
        scroll_top,
        clip_bottom,
        body_hover,
        &mut hits,
        &mut tooltips,
    );
    y += h0 + 10.0;
    unscroll_h += h0 + 10.0;

    // 1. Tampilan & Tab
    let h1 = draw_setting_group_card(
        rt,
        f,
        pal,
        x,
        y,
        card_w,
        "Tampilan & Tab",
        None,
        vec![
            SettingGroupRow {
                label: "Tema Tampilan",
                tooltip_key: "set_theme",
                tooltip: "Pilih warna tema gelap, terang, atau mengikuti sistem Windows.".into(),
                value: theme_val.into(),
                badge_color: None,
                dropdown: DropdownKind::Theme,
            },
            SettingGroupRow {
                label: "Kepadatan UI",
                tooltip_key: "set_density",
                tooltip: "Atur tinggi bilah tab dan toolbar atas (Nyaman atau Ringkas).".into(),
                value: dens_val.into(),
                badge_color: None,
                dropdown: DropdownKind::Density,
            },
            SettingGroupRow {
                label: "Sleep Otomatis",
                tooltip_key: "set_sleep",
                tooltip: "Tidurkan tab latar belakang yang diam otomatis untuk menghemat RAM.".into(),
                value: sleep_val,
                badge_color: None,
                dropdown: DropdownKind::SleepMinutes,
            },
        ],
        scroll_top,
        clip_bottom,
        body_hover,
        &mut hits,
        &mut tooltips,
    );
    y += h1 + 10.0;
    unscroll_h += h1 + 10.0;

    // 2. Privasi & Kata Sandi
    let h2 = draw_setting_group_card(
        rt,
        f,
        pal,
        x,
        y,
        card_w,
        "Privasi & Data",
        None,
        vec![
            SettingGroupRow {
                label: "Simpan Riwayat",
                tooltip_key: "set_hist",
                tooltip: "Catat halaman kunjungan per profil untuk saran Address Bar.".into(),
                value: hist_val.into(),
                badge_color: None,
                dropdown: DropdownKind::SaveHistory,
            },
            SettingGroupRow {
                label: "Retensi Riwayat",
                tooltip_key: "set_ret",
                tooltip: "Lama penyimpanan riwayat kunjungan sebelum dibersihkan otomatis.".into(),
                value: ret_val,
                badge_color: None,
                dropdown: DropdownKind::HistoryRetention,
            },
            SettingGroupRow {
                label: "Simpan Sandi",
                tooltip_key: "set_pw",
                tooltip: "Tawarkan simpan kredensial login dan isi form otomatis terenkripsi.".into(),
                value: pw_val.into(),
                badge_color: None,
                dropdown: DropdownKind::SavePasswords,
            },
            SettingGroupRow {
                label: "Batas Cache Profil",
                tooltip_key: "set_cache_limit",
                tooltip: "Bersihkan otomatis Cache, Code Cache, dan GPUCache saat ukuran profil melebihi batas tanpa menghapus login.".into(),
                value: format_cache_limit_label(data.prefs.cache_limit_mb),
                badge_color: None,
                dropdown: DropdownKind::CacheLimitMb,
            },
            SettingGroupRow {
                label: "Mesin Pencari",
                tooltip_key: "set_search_engine",
                tooltip: "Mesin untuk kata kunci di Address Bar. Tanpa Pencarian: Address Bar hanya membuka URL, tidak ada pencarian keluar.".into(),
                value: search_val.into(),
                badge_color: None,
                dropdown: DropdownKind::SearchEngine,
            },
            SettingGroupRow {
                label: "Pulihkan Sesi",
                tooltip_key: "set_session_restore",
                tooltip: "Simpan tab reguler (tanpa tab Ephemeral) dan tawarkan pemulihan saat aplikasi dibuka berikutnya. Mati secara default.".into(),
                value: session_val.into(),
                badge_color: None,
                dropdown: DropdownKind::SessionRestore,
            },
        ],
        scroll_top,
        clip_bottom,
        body_hover,
        &mut hits,
        &mut tooltips,
    );
    y += h2 + 10.0;
    unscroll_h += h2 + 10.0;

    (y, unscroll_h)
}
