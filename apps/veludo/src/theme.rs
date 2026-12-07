use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;

use xfce_ui::AdwAccent;

pub const ACCENT_PRESETS: &[(&str, &str, AdwAccent)] = &[
    ("blue", "Azul", AdwAccent::Blue),
    ("teal", "Turquesa", AdwAccent::Teal),
    ("green", "Verde", AdwAccent::Green),
    ("yellow", "Amarelo", AdwAccent::Yellow),
    ("orange", "Laranja", AdwAccent::Orange),
    ("red", "Vermelho", AdwAccent::Red),
    ("pink", "Rosa", AdwAccent::Pink),
    ("purple", "Roxo", AdwAccent::Purple),
    ("slate", "Ardósia", AdwAccent::Slate),
];

pub fn accent_preset_by_id(id: &str) -> (&'static str, &'static str, AdwAccent) {
    ACCENT_PRESETS
        .iter()
        .copied()
        .find(|(preset_id, _, _)| *preset_id == id)
        .unwrap_or(ACCENT_PRESETS[0])
}

pub fn detect_system_dark_mode(try_gsettings: bool) -> (Option<bool>, bool) {
    if let Ok(scheme) = std::env::var("ADW_DEBUG_COLOR_SCHEME") {
        let low = scheme.to_ascii_lowercase();
        if low.contains("dark") {
            return (Some(true), try_gsettings);
        }
        if low.contains("light") {
            return (Some(false), try_gsettings);
        }
    }

    if let Ok(gtk_theme) = std::env::var("GTK_THEME") {
        let low = gtk_theme.trim().to_ascii_lowercase();
        if !low.is_empty() {
            if low.ends_with(":dark") || low.contains("-dark") {
                return (Some(true), try_gsettings);
            }
            if low.ends_with(":light") || low.contains("-light") {
                return (Some(false), try_gsettings);
            }
        }
    }

    let mut gsettings_ok = try_gsettings;
    #[cfg(unix)]
    {
        if try_gsettings {
            match std::process::Command::new("gsettings")
                .args(["get", "org.gnome.desktop.interface", "color-scheme"])
                .output()
            {
                Ok(out) => {
                    if out.status.success() {
                        let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
                        if text.contains("prefer-dark") {
                            return (Some(true), true);
                        }
                        if text.contains("prefer-light") {
                            return (Some(false), true);
                        }
                        if let Ok(theme_out) = std::process::Command::new("gsettings")
                            .args(["get", "org.gnome.desktop.interface", "gtk-theme"])
                            .output()
                        {
                            if theme_out.status.success() {
                                let theme_txt =
                                    String::from_utf8_lossy(&theme_out.stdout).to_ascii_lowercase();
                                if theme_txt.contains("-dark") || theme_txt.contains(":dark") {
                                    return (Some(true), true);
                                }
                                if !theme_txt.trim().is_empty() {
                                    return (Some(false), true);
                                }
                            }
                        }
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    gsettings_ok = false;
                }
                Err(_) => {}
            }
        }

        if let Some(cfg_base) = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|h| PathBuf::from(h).join(".config"))
            })
        {
            for rel in ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"] {
                if let Ok(ini) = std::fs::read_to_string(cfg_base.join(rel)) {
                    for line in ini.lines() {
                        let low = line.trim().to_ascii_lowercase();
                        if let Some(rest) = low.strip_prefix("gtk-application-prefer-dark-theme") {
                            if let Some((_, val)) = rest.split_once('=') {
                                let v = val.trim();
                                if v == "1" || v == "true" {
                                    return (Some(true), gsettings_ok);
                                }
                                if v == "0" || v == "false" {
                                    return (Some(false), gsettings_ok);
                                }
                            }
                        }
                        if let Some(rest) = low.strip_prefix("gtk-theme-name") {
                            if let Some((_, val)) = rest.split_once('=') {
                                if val.contains("-dark") || val.contains(":dark") {
                                    return (Some(true), gsettings_ok);
                                }
                            }
                        }
                    }
                }
            }

            if let Ok(kde) = std::fs::read_to_string(cfg_base.join("kdeglobals")) {
                for line in kde.lines() {
                    let low = line.trim().to_ascii_lowercase();
                    if low.starts_with("colorscheme=") && low.contains("dark") {
                        return (Some(true), gsettings_ok);
                    }
                }
            }
        }
    }

    (None, gsettings_ok)
}

pub fn install_system_fallback_fonts(ctx: &egui::Context) {
    let candidates: &[(&str, &str)] = &[
        ("sys_dejavu", "/usr/local/share/fonts/dejavu/DejaVuSans.ttf"),
        (
            "sys_dejavu_linux",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ),
        ("sys_dejavu_arch", "/usr/share/fonts/TTF/DejaVuSans.ttf"),
        (
            "sys_noto_sym",
            "/usr/local/share/fonts/noto/NotoSansSymbols-Regular.ttf",
        ),
        (
            "sys_noto_sym2",
            "/usr/local/share/fonts/noto/NotoSansSymbols2-Regular.ttf",
        ),
        (
            "sys_noto_sym_linux",
            "/usr/share/fonts/truetype/noto/NotoSansSymbols-Regular.ttf",
        ),
        (
            "sys_noto_sym2_linux",
            "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
        ),
        (
            "sys_noto_sans",
            "/usr/local/share/fonts/noto/NotoSans-Regular.ttf",
        ),
        (
            "sys_liberation",
            "/usr/local/share/fonts/liberation-fonts-ttf/LiberationSans-Regular.ttf",
        ),
        ("sys_mac_sym", "/System/Library/Fonts/Apple Symbols.ttf"),
        ("sys_win_sym", "C:\\Windows\\Fonts\\seguisym.ttf"),
    ];

    let mut fonts = egui::FontDefinitions::default();
    let mut loaded_any = false;

    for (name, path) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                (*name).to_string(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                fam.push((*name).to_string());
            }
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                fam.push((*name).to_string());
            }
            loaded_any = true;
        }
    }

    if loaded_any {
        ctx.set_fonts(fonts);
    }
}
