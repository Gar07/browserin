//! Chrome-aligned Dark/Light palettes, hex conversion, and density metrics.

use roletab_core::state::{ThemeMode, UiDensity};
use windows::core::w;
use windows::Win32::Foundation::COLORREF;
use windows::Win32::Graphics::Gdi::{
    GetSysColor, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_WINDOW,
    COLOR_WINDOWTEXT,
};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
};
use windows::Win32::UI::Accessibility::{HIGHCONTRASTW, HCF_HIGHCONTRASTON};
use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETHIGHCONTRAST};

#[derive(Clone, Copy)]
pub struct ThemePalette {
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

pub const fn d2d_rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

pub const fn d2d_rgba(r: u8, g: u8, b: u8, a: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a as f32 / 255.0,
    }
}

pub const fn colorref(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

pub fn parse_hex_color(hex: &str, fallback: D2D1_COLOR_F) -> D2D1_COLOR_F {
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

pub fn is_system_dark() -> bool {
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

pub fn palette_for(mode: &ThemeMode, accent: Option<&str>) -> ThemePalette {
    if let Some(palette) = high_contrast_palette() {
        return palette;
    }
    let dark = match mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => is_system_dark(),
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

fn high_contrast_palette() -> Option<ThemePalette> {
    let size = std::mem::size_of::<HIGHCONTRASTW>() as u32;
    let mut settings = HIGHCONTRASTW { cbSize: size, ..Default::default() };
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size,
            Some((&mut settings as *mut HIGHCONTRASTW).cast()),
            Default::default(),
        ).ok()?;
    }
    if settings.dwFlags.0 & HCF_HIGHCONTRASTON.0 == 0 {
        return None;
    }
    let bg = unsafe { GetSysColor(COLOR_WINDOW) };
    let fg = unsafe { GetSysColor(COLOR_WINDOWTEXT) };
    let rgb = |color: u32| d2d_rgb(color as u8, (color >> 8) as u8, (color >> 16) as u8);
    let bg_color = rgb(bg);
    let fg_color = rgb(fg);
    let muted = rgb(unsafe { GetSysColor(COLOR_GRAYTEXT) });
    let highlight = rgb(unsafe { GetSysColor(COLOR_HIGHLIGHT) });
    Some(ThemePalette {
        is_dark: bg_color.r + bg_color.g + bg_color.b < 1.5,
        frame_bg: bg_color,
        toolbar_bg: bg_color,
        tab_hover_bg: bg_color,
        omnibox_bg: bg_color,
        omnibox_bg_ref: COLORREF(bg),
        panel_bg: bg_color,
        surface_bg: bg_color,
        border: fg_color,
        text_main: fg_color,
        text_main_ref: COLORREF(fg),
        text_muted: muted,
        hover_overlay: bg_color,
        selected_bg: bg_color,
        accent: highlight,
        danger: fg_color,
        ok: fg_color,
        warn: fg_color,
    })
}

/// Returns crisp dark (`#111827`) or white (`#FFFFFF`) foreground text for an accent fill color.
pub fn contrast_fg(bg: D2D1_COLOR_F) -> D2D1_COLOR_F {
    let lum = 0.2126 * bg.r + 0.7152 * bg.g + 0.0722 * bg.b;
    if lum > 0.45 {
        d2d_rgb(17, 24, 39)
    } else {
        d2d_rgb(255, 255, 255)
    }
}

pub fn shell_metrics(density: UiDensity) -> (f32, f32) {
    match density {
        UiDensity::Compact => (34.0, 36.0),
        UiDensity::Comfortable => (38.0, 40.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
