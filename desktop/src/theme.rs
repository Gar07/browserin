//! Chrome-aligned Dark/Light palettes, hex conversion, and density metrics.

use roletab_core::state::{ThemeMode, UiDensity};
use windows::core::w;
use windows::Win32::Foundation::COLORREF;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
};

#[derive(Clone, Copy)]
pub(crate) struct ThemePalette {
    pub is_dark: bool,
    pub frame_bg: D2D1_COLOR_F,
    pub toolbar_bg: D2D1_COLOR_F,
    pub tab_hover_bg: D2D1_COLOR_F,
    pub omnibox_bg: D2D1_COLOR_F,
    pub omnibox_bg_ref: COLORREF,
    pub panel_bg: D2D1_COLOR_F,
    pub surface_bg: D2D1_COLOR_F,
    pub border: D2D1_COLOR_F,
    pub text_main: D2D1_COLOR_F,
    pub text_main_ref: COLORREF,
    pub text_muted: D2D1_COLOR_F,
    pub hover_overlay: D2D1_COLOR_F,
    pub selected_bg: D2D1_COLOR_F,
    pub accent: D2D1_COLOR_F,
    pub danger: D2D1_COLOR_F,
    pub ok: D2D1_COLOR_F,
    pub warn: D2D1_COLOR_F,
}

pub(crate) const fn d2d_rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

pub(crate) const fn d2d_rgba(r: u8, g: u8, b: u8, a: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a as f32 / 255.0,
    }
}

pub(crate) const fn colorref(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

pub(crate) fn parse_hex_color(hex: &str, fallback: D2D1_COLOR_F) -> D2D1_COLOR_F {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 {
        return fallback;
    }
    let Ok(r) = u8::from_str_radix(&s[0..2], 16) else {
        return fallback;
    };
    let Ok(g) = u8::from_str_radix(&s[2..4], 16) else {
        return fallback;
    };
    let Ok(b) = u8::from_str_radix(&s[4..6], 16) else {
        return fallback;
    };
    d2d_rgb(r, g, b)
}

pub(crate) fn is_system_dark() -> bool {
    let mut hkey = HKEY::default();
    let sub = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub, Some(0), KEY_READ, &mut hkey).is_err() {
            return true;
        }
        let mut val_type = REG_DWORD;
        let mut data: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let ok = RegQueryValueExW(
            hkey,
            w!("AppsUseLightTheme"),
            None,
            Some(&mut val_type),
            Some(&mut data as *mut u32 as *mut u8),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if ok {
            return data == 0;
        }
    }
    true
}

pub(crate) fn palette_for(mode: &ThemeMode, accent: Option<&str>) -> ThemePalette {
    // Audit item 14: explicit maximum-contrast palette (pure black/white,
    // thick visible borders, saturated focus accent) independent of the OS
    // light/dark preference. OS forced-colors detection is not wired up;
    // users select this palette explicitly in Settings.
    if *mode == ThemeMode::HighContrast {
        return ThemePalette {
            is_dark: true,
            frame_bg: d2d_rgb(0, 0, 0),
            toolbar_bg: d2d_rgb(0, 0, 0),
            tab_hover_bg: d2d_rgb(40, 40, 40),
            omnibox_bg: d2d_rgb(0, 0, 0),
            omnibox_bg_ref: colorref(0, 0, 0),
            panel_bg: d2d_rgb(0, 0, 0),
            surface_bg: d2d_rgb(0, 0, 0),
            border: d2d_rgb(255, 255, 255),
            text_main: d2d_rgb(255, 255, 255),
            text_main_ref: colorref(255, 255, 255),
            text_muted: d2d_rgb(230, 230, 230),
            hover_overlay: d2d_rgba(255, 255, 255, 51),
            selected_bg: d2d_rgba(255, 235, 59, 89),
            accent: d2d_rgb(255, 235, 59),
            danger: d2d_rgb(255, 82, 82),
            ok: d2d_rgb(105, 255, 160),
            warn: d2d_rgb(255, 213, 79),
        };
    }
    let dark = match mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => is_system_dark(),
        ThemeMode::HighContrast => true,
    };

    if dark {
        let accent_c = accent
            .map(|a| parse_hex_color(a, d2d_rgb(138, 180, 248)))
            .unwrap_or_else(|| d2d_rgb(138, 180, 248));
        ThemePalette {
            is_dark: true,
            frame_bg: d2d_rgb(32, 33, 36),
            toolbar_bg: d2d_rgb(53, 54, 58),
            tab_hover_bg: d2d_rgb(44, 45, 48),
            omnibox_bg: d2d_rgb(32, 33, 36),
            omnibox_bg_ref: colorref(32, 33, 36),
            panel_bg: d2d_rgb(32, 33, 36),
            surface_bg: d2d_rgb(41, 42, 45),
            border: d2d_rgb(60, 64, 67),
            text_main: d2d_rgb(232, 234, 237),
            text_main_ref: colorref(232, 234, 237),
            text_muted: d2d_rgb(154, 160, 166),
            hover_overlay: d2d_rgba(255, 255, 255, 26),
            selected_bg: d2d_rgba(138, 180, 248, 56),
            accent: accent_c,
            danger: d2d_rgb(242, 139, 130),
            ok: d2d_rgb(129, 201, 149),
            warn: d2d_rgb(253, 214, 99),
        }
    } else {
        let accent_c = accent
            .map(|a| parse_hex_color(a, d2d_rgb(26, 115, 232)))
            .unwrap_or_else(|| d2d_rgb(26, 115, 232));
        ThemePalette {
            is_dark: false,
            frame_bg: d2d_rgb(222, 225, 230),
            toolbar_bg: d2d_rgb(255, 255, 255),
            tab_hover_bg: d2d_rgb(232, 234, 237),
            omnibox_bg: d2d_rgb(241, 243, 244),
            omnibox_bg_ref: colorref(241, 243, 244),
            panel_bg: d2d_rgb(241, 243, 244),
            surface_bg: d2d_rgb(255, 255, 255),
            border: d2d_rgb(218, 220, 224),
            text_main: d2d_rgb(32, 33, 36),
            text_main_ref: colorref(32, 33, 36),
            text_muted: d2d_rgb(95, 99, 104),
            hover_overlay: d2d_rgba(32, 33, 36, 20),
            selected_bg: d2d_rgba(26, 115, 232, 40),
            accent: accent_c,
            danger: d2d_rgb(197, 34, 31),
            ok: d2d_rgb(19, 115, 51),
            warn: d2d_rgb(176, 96, 0),
        }
    }
}

/// Returns crisp dark (`#111827`) or white (`#FFFFFF`) foreground text for an accent fill color.
pub(crate) fn contrast_fg(bg: D2D1_COLOR_F) -> D2D1_COLOR_F {
    let lum = 0.2126 * bg.r + 0.7152 * bg.g + 0.0722 * bg.b;
    if lum > 0.45 {
        d2d_rgb(17, 24, 39)
    } else {
        d2d_rgb(255, 255, 255)
    }
}

pub(crate) fn shell_metrics(density: UiDensity) -> (f32, f32) {
    match density {
        UiDensity::Compact => (34.0, 36.0),
        UiDensity::Comfortable => (38.0, 40.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_contrast_palette_is_pure_black_white_with_yellow_accent() {
        let pal = palette_for(&ThemeMode::HighContrast, None);
        assert!(pal.is_dark);
        assert_eq!((pal.frame_bg.r, pal.frame_bg.g, pal.frame_bg.b), (0.0, 0.0, 0.0));
        assert_eq!((pal.text_main.r, pal.text_main.g, pal.text_main.b), (1.0, 1.0, 1.0));
        // Yellow focus accent (#FFEB3B).
        assert!(pal.accent.r > 0.99 && pal.accent.g > 0.9 && pal.accent.b < 0.3);
    }

    #[test]
    fn contrast_fg_picks_readable_text_for_light_and_dark_accents() {
        let light_blue = d2d_rgb(138, 180, 248);
        let dark_blue = d2d_rgb(26, 115, 232);
        let fg_on_light = contrast_fg(light_blue);
        let fg_on_dark = contrast_fg(dark_blue);
        assert!(fg_on_light.r < 0.2 && fg_on_light.g < 0.2);
        assert!((fg_on_dark.r - 1.0).abs() < 0.01 && (fg_on_dark.g - 1.0).abs() < 0.01);
    }
}
