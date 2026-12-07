use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::audio::dsp::{
    DEFAULT_EQ_PRESETS_INI, EQ_BAND_COUNT, EqPreset, default_eq_presets, normalize_preset_id,
    parse_eq_bands_csv, parse_eq_presets_ini, serialize_eq_presets_ini,
};
use crate::library::is_supported_audio_file;
use crate::models::{RepeatMode, ThemeMode, Track};
use crate::theme::accent_preset_by_id;

#[derive(Clone)]
pub struct PersistedConfig {
    pub theme_mode: ThemeMode,
    pub is_dark: bool,
    pub accent_id: String,
    pub volume: f32,
    pub preamp: f32,
    pub replaygain_enabled: bool,
    pub balance: f32,
    pub muted: bool,
    pub smooth_fade: bool,
    pub eq_enabled: bool,
    pub eq_preset_id: String,
    pub eq_preamp_db: f32,
    pub eq_bands: [f32; EQ_BAND_COUNT],
    pub show_visualizer: bool,
    pub autoplay_on_add: bool,
    pub remember_playlist: bool,
    pub adaptive_tint: bool,
    pub repeat_mode: RepeatMode,
    pub shuffle: bool,
    pub selected_output_id: String,
    pub last_track_path: Option<String>,
    pub last_position_secs: f64,
    pub eq_presets_path: Option<String>,
    pub playlist_path: Option<String>,
    pub default_music_dir: Option<String>,
    pub conv_organize: bool,
    pub conv_template: String,
    pub conv_same_folder: bool,
    pub conv_output_dir: String,
    pub conv_format: String,
    pub conv_bitrate_kbps: u32,
    pub conv_flac_level: u8,
    pub conv_overwrite: bool,
    pub conv_preserve_metadata: bool,
    pub conv_embed_cover: bool,
    pub conv_copy_cover: bool,
    pub conv_cover_path: String,
    pub org_template: String,
    pub custom_org_templates: Vec<(String, String)>,
}

impl Default for PersistedConfig {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::System,
            is_dark: false,
            accent_id: "blue".to_string(),
            volume: 0.85,
            preamp: 1.0,
            replaygain_enabled: true,
            balance: 0.0,
            muted: false,
            smooth_fade: true,
            eq_enabled: false,
            eq_preset_id: "flat".to_string(),
            eq_preamp_db: 0.0,
            eq_bands: [0.0; EQ_BAND_COUNT],
            show_visualizer: true,
            autoplay_on_add: true,
            remember_playlist: true,
            adaptive_tint: true,
            repeat_mode: RepeatMode::Off,
            shuffle: false,
            selected_output_id: "auto".to_string(),
            last_track_path: None,
            last_position_secs: 0.0,
            eq_presets_path: None,
            playlist_path: None,
            default_music_dir: None,
            conv_organize: true,
            conv_template: "{album}/{track} - {title}".to_string(),
            conv_same_folder: false,
            conv_output_dir: String::new(),
            conv_format: "opus".to_string(),
            conv_bitrate_kbps: 192,
            conv_flac_level: 5,
            conv_overwrite: false,
            conv_preserve_metadata: true,
            conv_embed_cover: true,
            conv_copy_cover: true,
            conv_cover_path: String::new(),
            org_template: "{artist}/{album}/{track} - {title}".to_string(),
            custom_org_templates: Vec::new(),
        }
    }
}

pub fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home);
        }
    } else if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(trimmed)
}

static CLI_CONFIG_DIR: OnceLock<Option<PathBuf>> = OnceLock::new();

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ConfigDirSource {
    CliArg,
    EnvVar,
    LocationFile,
    Default,
}

impl ConfigDirSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::CliArg => "argumento CLI (--config-dir)",
            Self::EnvVar => "variável VELUDO_CONFIG_DIR",
            Self::LocationFile => "ficheiro ponteiro location.toml",
            Self::Default => "padrão XDG do sistema",
        }
    }
}

pub fn set_cli_config_dir(dir: Option<PathBuf>) {
    let _ = CLI_CONFIG_DIR.set(dir);
}

fn xdg_config_root() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    #[cfg(not(target_os = "windows"))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".config"))
        });
    base
}

pub fn default_config_dir() -> Option<PathBuf> {
    xdg_config_root().map(|dir| dir.join("veludo"))
}

pub fn location_pointer_path() -> Option<PathBuf> {
    default_config_dir().map(|dir| dir.join("location.toml"))
}

fn unquote_toml_string(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return inner.replace("\\\"", "\"").replace("\\\\", "\\");
    }
    if let Some(inner) = trimmed
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
    {
        return inner.to_string();
    }
    trimmed.to_string()
}

pub fn read_location_pointer() -> Option<PathBuf> {
    let path = location_pointer_path()?;
    let raw = std::fs::read_to_string(path).ok()?;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == "config_dir" {
                let val = unquote_toml_string(v);
                if !val.trim().is_empty() {
                    return Some(expand_tilde(&val));
                }
            }
        }
    }
    None
}

pub fn write_location_pointer(custom_dir: Option<&Path>) -> Result<(), String> {
    let pointer =
        location_pointer_path().ok_or_else(|| "Pasta base XDG indisponível.".to_string())?;
    match custom_dir {
        Some(dir) => {
            if let Some(parent) = pointer.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Erro ao criar {}: {e}", parent.display()))?;
            }
            let escaped = dir
                .to_string_lossy()
                .replace(['\r', '\n'], "")
                .replace('\\', "\\\\")
                .replace('"', "\\\"");
            let content = format!(
                "# Localização personalizada da pasta de configuração — Veludo\n\
                 # Prioridade: --config-dir > VELUDO_CONFIG_DIR > este ficheiro > padrão XDG\n\
                 config_dir = \"{escaped}\"\n"
            );
            std::fs::write(&pointer, content)
                .map_err(|e| format!("Erro ao gravar {}: {e}", pointer.display()))
        }
        None => {
            if pointer.exists() {
                std::fs::remove_file(&pointer)
                    .map_err(|e| format!("Erro ao remover {}: {e}", pointer.display()))?;
            }
            Ok(())
        }
    }
}

pub fn resolve_config_dir_with_source() -> Option<(PathBuf, ConfigDirSource)> {
    if let Some(Some(cli_dir)) = CLI_CONFIG_DIR.get() {
        return Some((cli_dir.clone(), ConfigDirSource::CliArg));
    }
    if let Some(env_val) = std::env::var_os("VELUDO_CONFIG_DIR") {
        let s = env_val.to_string_lossy();
        if !s.trim().is_empty() {
            return Some((expand_tilde(&s), ConfigDirSource::EnvVar));
        }
    }
    if let Some(ptr_dir) = read_location_pointer() {
        return Some((ptr_dir, ConfigDirSource::LocationFile));
    }
    default_config_dir().map(|d| (d, ConfigDirSource::Default))
}

pub fn app_config_dir() -> Option<PathBuf> {
    resolve_config_dir_with_source().map(|(dir, _)| dir)
}

pub fn migrate_legacy_amberol_dir_if_needed() {
    let Some((active_dir, source)) = resolve_config_dir_with_source() else {
        return;
    };
    if source != ConfigDirSource::Default {
        return;
    }
    if active_dir.join("config.ini").exists() || active_dir.join("eq_presets.ini").exists() {
        return;
    }
    let Some(legacy_dir) = xdg_config_root().map(|d| d.join("amberol_rs")) else {
        return;
    };
    if !legacy_dir.is_dir() {
        return;
    }
    let _ = migrate_config_files(&legacy_dir, &active_dir);
}

pub fn migrate_config_files(from_dir: &Path, to_dir: &Path) -> Result<usize, String> {
    if from_dir == to_dir {
        return Ok(0);
    }
    std::fs::create_dir_all(to_dir)
        .map_err(|e| format!("Erro ao criar pasta {}: {e}", to_dir.display()))?;
    let mut copied = 0_usize;
    for filename in ["config.ini", "eq_presets.ini", "playlist.txt"] {
        let src = from_dir.join(filename);
        let dst = to_dir.join(filename);
        if src.is_file() && !dst.exists() {
            std::fs::copy(&src, &dst).map_err(|e| format!("Erro ao copiar {filename}: {e}"))?;
            copied += 1;
        }
    }
    Ok(copied)
}

pub fn config_file_path() -> Option<PathBuf> {
    app_config_dir().map(|dir| dir.join("config.ini"))
}

pub fn default_playlist_file_path() -> Option<PathBuf> {
    app_config_dir().map(|dir| dir.join("playlist.txt"))
}

pub fn default_eq_presets_file_path() -> Option<PathBuf> {
    app_config_dir().map(|dir| dir.join("eq_presets.ini"))
}

pub fn resolve_eq_presets_path(custom: Option<&str>) -> Option<PathBuf> {
    custom
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(expand_tilde)
        .or_else(default_eq_presets_file_path)
}

pub fn resolve_playlist_path(custom: Option<&str>) -> Option<PathBuf> {
    custom
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(expand_tilde)
        .or_else(default_playlist_file_path)
}

pub fn default_music_dir_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        return std::env::var_os("USERPROFILE")
            .filter(|v| !v.is_empty())
            .map(|h| PathBuf::from(h).join("Music"));
    }
    #[cfg(not(target_os = "windows"))]
    {
        let home = std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);

        if let Some(env_val) = std::env::var_os("XDG_MUSIC_DIR") {
            let s = env_val.to_string_lossy();
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(expand_tilde(trimmed));
            }
        }

        if let Some(cfg_root) = xdg_config_root() {
            let user_dirs = cfg_root.join("user-dirs.dirs");
            if let Ok(raw) = std::fs::read_to_string(user_dirs) {
                for line in raw.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() || trimmed.starts_with('#') {
                        continue;
                    }
                    if let Some(rest) = trimmed.strip_prefix("XDG_MUSIC_DIR=") {
                        let val = unquote_toml_string(rest);
                        if !val.trim().is_empty() {
                            if let Some(ref h) = home {
                                let h_str = h.to_string_lossy();
                                let expanded =
                                    val.replace("${HOME}", &h_str).replace("$HOME", &h_str);
                                return Some(expand_tilde(&expanded));
                            }
                            return Some(expand_tilde(&val));
                        }
                    }
                }
            }
        }

        if let Some(h) = home {
            let pt = h.join("Música");
            if pt.is_dir() {
                return Some(pt);
            }
            let en = h.join("Music");
            if en.is_dir() {
                return Some(en);
            }
            return Some(pt);
        }
        None
    }
}

pub fn resolve_music_dir(custom: Option<&str>) -> Option<PathBuf> {
    custom
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(expand_tilde)
        .or_else(default_music_dir_path)
}

pub fn open_folder_in_system(path: &Path) -> Result<(), String> {
    let dir = if path.is_dir() {
        path.to_path_buf()
    } else if let Some(parent) = path.parent() {
        parent.to_path_buf()
    } else {
        return Err("Pasta inválida.".to_string());
    };
    if !dir.exists() {
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Não foi possível criar {}: {e}", dir.display()))?;
    }
    #[cfg(target_os = "windows")]
    let mut cmd = std::process::Command::new("explorer");
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let mut cmd = std::process::Command::new("xdg-open");

    cmd.arg(&dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Não foi possível abrir a pasta ({}): {e}", dir.display()))
}

pub fn load_eq_presets(custom: Option<&str>) -> Vec<EqPreset> {
    let Some(path) = resolve_eq_presets_path(custom) else {
        return default_eq_presets();
    };
    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, DEFAULT_EQ_PRESETS_INI);
    }
    match std::fs::read_to_string(&path) {
        Ok(raw) => parse_eq_presets_ini(&raw),
        Err(_) => default_eq_presets(),
    }
}

pub fn save_eq_presets(custom: Option<&str>, presets: &[EqPreset]) -> Result<(), String> {
    let path = resolve_eq_presets_path(custom)
        .ok_or_else(|| "Pasta de configuração indisponível.".to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Erro ao criar pasta de presets: {e}"))?;
    }
    let content = serialize_eq_presets_ini(presets);
    std::fs::write(&path, content).map_err(|e| format!("Erro ao gravar {}: {e}", path.display()))
}

pub fn reset_eq_presets_to_defaults(custom: Option<&str>) -> Result<Vec<EqPreset>, String> {
    let presets = default_eq_presets();
    if let Some(path) = resolve_eq_presets_path(custom) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Erro ao criar pasta de presets: {e}"))?;
        }
        std::fs::write(&path, DEFAULT_EQ_PRESETS_INI)
            .map_err(|e| format!("Erro ao restaurar {}: {e}", path.display()))?;
    }
    Ok(presets)
}

pub fn load_saved_playlist_paths(custom: Option<&str>) -> Vec<PathBuf> {
    let Some(path) = resolve_playlist_path(custom) else {
        return Vec::new();
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    raw.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_file() && is_supported_audio_file(p))
        .collect()
}

pub fn save_playlist_paths(custom: Option<&str>, playlist: &[Track]) {
    let Some(path) = resolve_playlist_path(custom) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut out = String::new();
    for track in playlist {
        let line = track.path.to_string_lossy().replace(['\r', '\n'], "");
        if !line.is_empty() {
            out.push_str(&line);
            out.push('\n');
        }
    }
    let _ = std::fs::write(path, out);
}

pub fn load_config() -> PersistedConfig {
    let mut cfg = PersistedConfig::default();
    let Some(path) = config_file_path() else {
        return cfg;
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return cfg;
    };

    let mut has_explicit_theme_mode = false;
    let mut saw_is_dark = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "theme_mode" => {
                if let Some(mode) = ThemeMode::from_str(val) {
                    cfg.theme_mode = mode;
                    has_explicit_theme_mode = true;
                }
            }
            "is_dark" => {
                cfg.is_dark = val == "true" || val == "1";
                saw_is_dark = true;
            }
            "accent_id" => {
                let (canonical_id, _, _) = accent_preset_by_id(val);
                cfg.accent_id = canonical_id.to_string();
            }
            "volume" => {
                if let Ok(n) = val.parse::<f32>() {
                    if n.is_finite() {
                        cfg.volume = n.clamp(0.0, 1.0);
                    }
                }
            }
            "preamp" => {
                if let Ok(n) = val.parse::<f32>() {
                    if n.is_finite() {
                        cfg.preamp = n.clamp(0.5, 1.5);
                    }
                }
            }
            "replaygain_enabled" => cfg.replaygain_enabled = val == "true" || val == "1",
            "balance" => {
                if let Ok(n) = val.parse::<f32>() {
                    if n.is_finite() {
                        cfg.balance = n.clamp(-1.0, 1.0);
                    }
                }
            }
            "muted" => cfg.muted = val == "true" || val == "1",
            "smooth_fade" => cfg.smooth_fade = val == "true" || val == "1",
            "eq_enabled" => cfg.eq_enabled = val == "true" || val == "1",
            "eq_preset_id" => {
                if !val.is_empty() {
                    cfg.eq_preset_id = normalize_preset_id(val).to_ascii_lowercase();
                }
            }
            "eq_preamp_db" => {
                if let Ok(n) = val.parse::<f32>() {
                    if n.is_finite() {
                        cfg.eq_preamp_db = n.clamp(-6.0, 6.0);
                    }
                }
            }
            "eq_bands" => {
                if let Some(parsed) = parse_eq_bands_csv(val) {
                    cfg.eq_bands = parsed;
                }
            }
            "show_visualizer" => cfg.show_visualizer = val == "true" || val == "1",
            "autoplay_on_add" => cfg.autoplay_on_add = val == "true" || val == "1",
            "remember_playlist" => cfg.remember_playlist = val == "true" || val == "1",
            "adaptive_tint" => cfg.adaptive_tint = val == "true" || val == "1",
            "repeat_mode" => {
                cfg.repeat_mode = match val {
                    "track" => RepeatMode::Track,
                    "playlist" => RepeatMode::Playlist,
                    _ => RepeatMode::Off,
                };
            }
            "shuffle" => cfg.shuffle = val == "true" || val == "1",
            "selected_output_id" => {
                if !val.is_empty() {
                    cfg.selected_output_id = val.to_string();
                }
            }
            "last_track_path" => {
                if !val.is_empty() {
                    cfg.last_track_path = Some(val.to_string());
                }
            }
            "last_position_secs" => {
                if let Ok(n) = val.parse::<f64>() {
                    if n.is_finite() && n >= 0.0 {
                        cfg.last_position_secs = n;
                    }
                }
            }
            "eq_presets_path" => {
                if !val.is_empty() {
                    cfg.eq_presets_path = Some(val.to_string());
                }
            }
            "playlist_path" => {
                if !val.is_empty() {
                    cfg.playlist_path = Some(val.to_string());
                }
            }
            "default_music_dir" => {
                if !val.is_empty() {
                    cfg.default_music_dir = Some(val.to_string());
                }
            }
            "conv_organize" => {
                cfg.conv_organize = val.eq_ignore_ascii_case("true") || val == "1";
            }
            "conv_same_folder" => {
                cfg.conv_same_folder = val.eq_ignore_ascii_case("true") || val == "1";
            }
            "conv_output_dir" => {
                if !val.is_empty() {
                    cfg.conv_output_dir = val.to_string();
                }
            }
            "conv_format" => {
                if !val.is_empty() {
                    cfg.conv_format = val.to_string();
                }
            }
            "conv_bitrate_kbps" => {
                if let Ok(n) = val.parse::<u32>() {
                    cfg.conv_bitrate_kbps = n;
                }
            }
            "conv_flac_level" => {
                if let Ok(n) = val.parse::<u8>() {
                    cfg.conv_flac_level = n.clamp(0, 8);
                }
            }
            "conv_overwrite" => {
                cfg.conv_overwrite = val.eq_ignore_ascii_case("true") || val == "1";
            }
            "conv_preserve_metadata" => {
                cfg.conv_preserve_metadata = val.eq_ignore_ascii_case("true") || val == "1";
            }
            "conv_embed_cover" => {
                cfg.conv_embed_cover = val.eq_ignore_ascii_case("true") || val == "1";
            }
            "conv_copy_cover" => {
                cfg.conv_copy_cover = val.eq_ignore_ascii_case("true") || val == "1";
            }
            "conv_cover_path" => {
                if !val.is_empty() {
                    cfg.conv_cover_path = val.to_string();
                }
            }
            "conv_template" => {
                let t = val.trim();
                if !t.is_empty() {
                    cfg.conv_template = t.to_string();
                }
            }
            "org_template" => {
                let t = val.trim();
                if !t.is_empty() {
                    cfg.org_template = t.to_string();
                }
            }
            "custom_template" => {
                if let Some((raw_name, raw_tpl)) = val.split_once('|') {
                    let name = raw_name.trim();
                    let tpl = raw_tpl.trim();
                    if !name.is_empty() && !tpl.is_empty() {
                        if let Some(existing) = cfg
                            .custom_org_templates
                            .iter_mut()
                            .find(|(n, _)| n.eq_ignore_ascii_case(name))
                        {
                            existing.1 = tpl.to_string();
                        } else {
                            cfg.custom_org_templates
                                .push((name.to_string(), tpl.to_string()));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    if !has_explicit_theme_mode && saw_is_dark {
        cfg.theme_mode = if cfg.is_dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
    }
    cfg
}

pub fn save_config(cfg: &PersistedConfig) {
    let Some(path) = config_file_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let repeat_str = match cfg.repeat_mode {
        RepeatMode::Off => "off",
        RepeatMode::Track => "track",
        RepeatMode::Playlist => "playlist",
    };
    let safe_output = cfg.selected_output_id.replace(['\r', '\n'], "");
    let safe_last_track = cfg
        .last_track_path
        .as_deref()
        .unwrap_or("")
        .replace(['\r', '\n'], "");
    let safe_accent = cfg.accent_id.replace(['\r', '\n'], "");
    let safe_eq_preset = cfg.eq_preset_id.replace(['\r', '\n'], "");
    let eq_bands_csv = cfg
        .eq_bands
        .iter()
        .map(|v| format!("{v:.2}"))
        .collect::<Vec<_>>()
        .join(",");
    let safe_eq_presets_path = cfg
        .eq_presets_path
        .as_deref()
        .unwrap_or("")
        .replace(['\r', '\n'], "");
    let safe_playlist_path = cfg
        .playlist_path
        .as_deref()
        .unwrap_or("")
        .replace(['\r', '\n'], "");
    let safe_music_dir = cfg
        .default_music_dir
        .as_deref()
        .unwrap_or("")
        .replace(['\r', '\n'], "");
    let safe_conv_template = cfg.conv_template.trim().replace(['\r', '\n'], "");
    let safe_conv_output_dir = cfg.conv_output_dir.trim().replace(['\r', '\n'], "");
    let safe_conv_format = cfg.conv_format.trim().replace(['\r', '\n'], "");
    let safe_conv_cover_path = cfg.conv_cover_path.trim().replace(['\r', '\n'], "");
    let safe_org_template = cfg.org_template.trim().replace(['\r', '\n'], "");
    let mut content = format!(
        "theme_mode={}\nis_dark={}\naccent_id={}\nvolume={:.4}\npreamp={:.4}\nreplaygain_enabled={}\nbalance={:.4}\nmuted={}\nsmooth_fade={}\neq_enabled={}\neq_preset_id={}\neq_preamp_db={:.2}\neq_bands={}\nshow_visualizer={}\nautoplay_on_add={}\nremember_playlist={}\nadaptive_tint={}\nrepeat_mode={}\nshuffle={}\nselected_output_id={}\nlast_track_path={}\nlast_position_secs={:.2}\neq_presets_path={}\nplaylist_path={}\ndefault_music_dir={}\nconv_organize={}\nconv_same_folder={}\nconv_output_dir={}\nconv_format={}\nconv_bitrate_kbps={}\nconv_flac_level={}\nconv_overwrite={}\nconv_preserve_metadata={}\nconv_embed_cover={}\nconv_copy_cover={}\nconv_cover_path={}\nconv_template={}\norg_template={}\n",
        cfg.theme_mode.as_str(),
        cfg.is_dark,
        safe_accent,
        cfg.volume,
        cfg.preamp,
        cfg.replaygain_enabled,
        cfg.balance,
        cfg.muted,
        cfg.smooth_fade,
        cfg.eq_enabled,
        safe_eq_preset,
        cfg.eq_preamp_db,
        eq_bands_csv,
        cfg.show_visualizer,
        cfg.autoplay_on_add,
        cfg.remember_playlist,
        cfg.adaptive_tint,
        repeat_str,
        cfg.shuffle,
        safe_output,
        safe_last_track,
        cfg.last_position_secs,
        safe_eq_presets_path,
        safe_playlist_path,
        safe_music_dir,
        cfg.conv_organize,
        cfg.conv_same_folder,
        safe_conv_output_dir,
        safe_conv_format,
        cfg.conv_bitrate_kbps,
        cfg.conv_flac_level,
        cfg.conv_overwrite,
        cfg.conv_preserve_metadata,
        cfg.conv_embed_cover,
        cfg.conv_copy_cover,
        safe_conv_cover_path,
        safe_conv_template,
        safe_org_template,
    );
    for (name, tpl) in &cfg.custom_org_templates {
        let clean_name = name.trim().replace(['\r', '\n', '|'], "");
        let clean_tpl = tpl.trim().replace(['\r', '\n', '|'], "");
        if !clean_name.is_empty() && !clean_tpl.is_empty() {
            content.push_str(&format!("custom_template={clean_name}|{clean_tpl}\n"));
        }
    }
    let _ = std::fs::write(path, content);
}
