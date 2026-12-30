use crate::types::ThemePreference;

/// Resolves whether dark mode should be active given the user's preference
/// and an optional hint from `egui::Context::system_theme()`.
pub fn resolve_dark_mode(pref: ThemePreference, egui_dark_hint: Option<bool>) -> bool {
    match pref {
        ThemePreference::Dark => true,
        ThemePreference::Light => false,
        ThemePreference::Auto => detect_system_dark_mode(egui_dark_hint),
    }
}

/// Detects whether the host OS / desktop environment prefers dark mode.
///
/// Works across Linux desktop environments (GNOME Wayland/X11, KDE Plasma,
/// Hyprland, Sway, Cosmic, XFCE, Cinnamon, i3) via XDG Desktop Portal,
/// `gsettings`, KDE config, `GTK_THEME`, and `egui`'s native hint, as well
/// as Windows via the Personalize registry key.
pub fn detect_system_dark_mode(egui_dark_hint: Option<bool>) -> bool {
    #[cfg(target_os = "linux")]
    {
        if let Some(dark) = detect_linux_dark_mode() {
            return dark;
        }
        if let Some(dark) = egui_dark_hint {
            return dark;
        }
        false
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(dark) = detect_windows_dark_mode() {
            return dark;
        }
        if let Some(dark) = egui_dark_hint {
            return dark;
        }
        false
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        egui_dark_hint.unwrap_or(false)
    }
}

#[cfg(target_os = "linux")]
fn detect_linux_dark_mode() -> Option<bool> {
    // 1. XDG Desktop Portal (works across GNOME Wayland/X11, KDE, Hyprland, Sway, Cosmic, XFCE)
    if let Some(dark) = query_xdg_portal_color_scheme() {
        return Some(dark);
    }

    // 2. GNOME gsettings (color-scheme, then gtk-theme)
    if let Some(dark) = query_gnome_gsettings() {
        return Some(dark);
    }

    // 3. KDE Plasma kdeglobals
    if let Some(dark) = query_kde_color_scheme() {
        return Some(dark);
    }

    // 4. GTK_THEME environment variable
    if let Ok(gtk_theme) = std::env::var("GTK_THEME") {
        let lower = gtk_theme.to_ascii_lowercase();
        if lower.contains("dark") {
            return Some(true);
        }
        if lower.contains("light") {
            return Some(false);
        }
    }

    None
}

#[cfg(target_os = "linux")]
fn query_xdg_portal_color_scheme() -> Option<bool> {
    let output = std::process::Command::new("dbus-send")
        .args([
            "--session",
            "--print-reply=literal",
            "--dest=org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings.Read",
            "string:org.freedesktop.appearance",
            "string:color-scheme",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_portal_color_scheme(&stdout)
}

#[cfg(target_os = "linux")]
fn parse_portal_color_scheme(stdout: &str) -> Option<bool> {
    // XDG Portal specification:
    //   0 = No preference, 1 = Prefer dark, 2 = Prefer light
    let tokens: Vec<&str> = stdout.split_whitespace().collect();
    for (i, tok) in tokens.iter().enumerate() {
        if *tok == "uint32" {
            if let Some(val) = tokens.get(i + 1) {
                return match *val {
                    "1" => Some(true),
                    "2" => Some(false),
                    _ => None,
                };
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn query_gnome_gsettings() -> Option<bool> {
    if let Ok(out) = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
            if s.contains("prefer-dark") {
                return Some(true);
            }
            if s.contains("prefer-light") {
                return Some(false);
            }
        }
    }
    if let Ok(out) = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "gtk-theme"])
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
            if s.contains("dark") {
                return Some(true);
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn query_kde_color_scheme() -> Option<bool> {
    let home = std::env::var_os("HOME")?;
    let path = std::path::PathBuf::from(home).join(".config/kdeglobals");
    let raw = std::fs::read_to_string(path).ok()?;
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(val) = trimmed.strip_prefix("ColorScheme=") {
            let lower = val.to_ascii_lowercase();
            if lower.contains("dark") || lower.contains("obsidian") || lower.contains("night") {
                return Some(true);
            }
            if lower.contains("light") || lower.contains("breeze") {
                return Some(false);
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn detect_windows_dark_mode() -> Option<bool> {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW,
    };

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let value_name = to_wide("AppsUseLightTheme");
    let mut data: u32 = 1;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;

    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value_name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut size,
        )
    };
    if status == 0 {
        Some(data == 0)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_dark_and_light_override_hint() {
        assert!(resolve_dark_mode(ThemePreference::Dark, Some(false)));
        assert!(!resolve_dark_mode(ThemePreference::Light, Some(true)));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn parses_xdg_portal_color_scheme_values() {
        assert_eq!(parse_portal_color_scheme("   variant       variant          uint32 1\n"), Some(true));
        assert_eq!(parse_portal_color_scheme("   variant       variant          uint32 2\n"), Some(false));
        assert_eq!(parse_portal_color_scheme("   variant       variant          uint32 0\n"), None);
    }
}
