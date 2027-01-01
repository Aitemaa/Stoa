use std::env;

use stoa_core::ThemeMode;

pub fn detect() -> ThemeMode {
    let wanted = env::var("STOA_THEME").unwrap_or_default();
    named(&wanted).unwrap_or_else(system)
}

fn named(name: &str) -> Option<ThemeMode> {
    let name = name.trim().to_ascii_lowercase();
    if name.contains("dark") {
        Some(ThemeMode::Dark)
    } else if name.contains("light") {
        Some(ThemeMode::Light)
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn system() -> ThemeMode {
    let config = env::var_os("XDG_CONFIG_HOME")
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| Some(env::home_dir()?.join(".config")));
    let settings = config
        .and_then(|c| std::fs::read_to_string(c.join("gtk-3.0/settings.ini")).ok())
        .unwrap_or_default();
    from_gtk(&settings)
        .or_else(|| named(&env::var("GTK_THEME").ok()?))
        .unwrap_or(ThemeMode::Dark)
}

#[cfg(any(target_os = "linux", test))]
fn from_gtk(settings: &str) -> Option<ThemeMode> {
    settings.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        match (key.trim(), value.trim()) {
            ("gtk-application-prefer-dark-theme", "1" | "true") => Some(ThemeMode::Dark),
            ("gtk-application-prefer-dark-theme", "0" | "false") => Some(ThemeMode::Light),
            ("gtk-theme-name", name) => named(name),
            _ => None,
        }
    })
}

#[cfg(windows)]
fn system() -> ThemeMode {
    use windows_sys::{
        Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        w,
    };
    let mut value = 0u32;
    let mut size = 4u32;
    // SAFETY: both pointers outlive the call and `size` is the size of `value`.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut value).cast(),
            &raw mut size,
        )
    };
    if status == 0 && value == 1 {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_gtk_settings() {
        let dark = "[Settings]\ngtk-theme-name=Adwaita-dark\n";
        assert_eq!(from_gtk(dark), Some(ThemeMode::Dark));
        let light = "gtk-application-prefer-dark-theme = 0\n";
        assert_eq!(from_gtk(light), Some(ThemeMode::Light));
        assert_eq!(from_gtk("gtk-theme-name=Adwaita"), None);
    }
}
