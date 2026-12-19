use super::*;

impl AppPreferences {
    pub fn cycle_theme(&mut self) -> ThemeMode {
        self.theme = match self.theme {
            ThemeMode::System => ThemeMode::Dark,
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::HighContrast,
            ThemeMode::HighContrast => ThemeMode::System,
        };
        self.theme.clone()
    }

    pub fn cycle_density(&mut self) -> UiDensity {
        self.ui_density = match self.ui_density {
            UiDensity::Comfortable => UiDensity::Compact,
            UiDensity::Compact => UiDensity::Comfortable,
        };
        self.ui_density
    }

    pub fn cycle_sleep_idle_minutes(&mut self) -> u32 {
        self.sleep_idle_minutes = match self.sleep_idle_minutes {
            0 => 5,
            5 => 15,
            15 => 30,
            30 => 60,
            _ => 0,
        };
        self.sleep_idle_minutes
    }

    pub fn cycle_history_retention_days(&mut self) -> u32 {
        self.history_retention_days = match self.history_retention_days {
            7 => 30,
            30 => 90,
            90 => 0,
            _ => 7,
        };
        self.history_retention_days
    }

    pub fn cycle_download_threads(&mut self) -> u8 {
        self.download_threads = match self.download_threads {
            1 => 4,
            4 => 8,
            _ => 1,
        };
        self.download_threads
    }

    pub fn set_sound_volume(&mut self, volume: u8) -> u8 {
        self.sound_volume = volume.min(100);
        self.sound_volume
    }

    pub fn effective_audio_state(&self) -> (u8, bool) {
        let vol = self.sound_volume.min(100);
        (vol, self.sound_muted || vol == 0)
    }

    pub fn cycle_auto_lock_minutes(&mut self) -> u32 {
        self.auto_lock_minutes = match self.auto_lock_minutes {
            0 => 5,
            5 => 15,
            15 => 30,
            30 => 60,
            _ => 0,
        };
        self.auto_lock_minutes
    }
}

/// Validates and parses user-entered sound volume percentage (`0`..=`100`).
pub fn parse_sound_volume_input(raw: &str) -> Result<u8, String> {
    let trimmed = raw.trim().trim_end_matches('%').trim();
    if trimmed.is_empty() {
        return Err("Volume suara wajib diisi (0-100).".to_string());
    }
    let val = trimmed
        .parse::<u16>()
        .map_err(|_| "Masukkan angka bulat antara 0 sampai 100.".to_string())?;
    if val > 100 {
        return Err("Volume suara maksimal 100%.".to_string());
    }
    Ok(val as u8)
}