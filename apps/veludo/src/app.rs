use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui;

use crate::audio::dsp::{
    EQ_BAND_COUNT, EqPreset, SPECTRUM_BARS, detect_eq_preset_id, normalize_preset_id,
    slugify_preset_id,
};
use crate::audio::{AudioEngine, enumerate_audio_outputs};
use crate::cli::CliOptions;
use crate::config::{
    ConfigDirSource, PersistedConfig, app_config_dir, default_config_dir, default_music_dir_path,
    expand_tilde, load_config, load_eq_presets, load_saved_playlist_paths, migrate_config_files,
    read_location_pointer, reset_eq_presets_to_defaults, resolve_config_dir_with_source,
    resolve_eq_presets_path, resolve_music_dir, resolve_playlist_path, save_config,
    save_eq_presets, save_playlist_paths, write_location_pointer,
};
use crate::instance::SingleInstance;
use crate::library::{
    collect_audio_files_recursive, decode_cover_texture, is_m3u_playlist_file,
    is_supported_audio_file, parse_m3u_file, read_track_metadata,
};
use crate::models::{
    AudioCommand, AudioEvent, AudioOutputOption, ConverterPrefs, ConverterPrefsTab, LibraryEvent,
    PathTarget, PrefSection, RepeatMode, SUPPORTED_EXTENSIONS, SourceAudioInfo, ThemeMode,
    ToolEvent, ToolSection, Track, next_random_index,
};
use crate::theme::{accent_preset_by_id, detect_system_dark_mode, install_system_fallback_fonts};
use crate::tools::{
    ConvertFormat, OrganizeMode, OrganizePreviewItem, build_convert_destination,
    build_organized_destination, build_organized_destination_with_ext, convert_file_with_ffmpeg,
    copy_cover_to_dest_folder, copy_or_move_file, detect_ffmpeg_version, embed_cover_into_audio,
    find_cover_image_in_folder, probe_source_audio_info, source_audio_info_from_track,
};
use crate::ui::{self, UiActions};
use xfce_ui::{Gtk4Config, gtk4};

pub struct VeludoPlayerApp {
    pub(crate) gtk_cfg: Gtk4Config,
    pub(crate) theme_mode: ThemeMode,
    pub(crate) system_is_dark: bool,
    last_theme_poll: Instant,
    gsettings_supported: bool,
    pub(crate) is_dark: bool,
    pub(crate) accent_id: String,
    pub(crate) show_preferences: bool,
    pub(crate) pref_section: PrefSection,
    pub(crate) show_tools: bool,
    pub(crate) tool_section: ToolSection,
    pub(crate) ffmpeg_version: Option<String>,
    pub(crate) conv_files: Vec<PathBuf>,
    pub(crate) conv_file_info: HashMap<PathBuf, SourceAudioInfo>,
    pub(crate) conv_format: ConvertFormat,
    pub(crate) conv_bitrate_kbps: u32,
    pub(crate) conv_flac_level: u8,
    pub(crate) conv_same_folder: bool,
    pub(crate) conv_output_dir: String,
    pub(crate) conv_organize: bool,
    pub(crate) conv_template: String,
    pub(crate) conv_preview: Vec<OrganizePreviewItem>,
    pub(crate) conv_preserve_metadata: bool,
    pub(crate) conv_embed_cover: bool,
    pub(crate) conv_copy_cover: bool,
    pub(crate) conv_cover_path: String,
    pub(crate) conv_detected_cover: Option<String>,
    pub(crate) conv_last_output_dir: Option<PathBuf>,
    pub(crate) conv_overwrite: bool,
    pub(crate) conv_prefs_open: bool,
    pub(crate) conv_prefs_tab: ConverterPrefsTab,
    pub(crate) conv_prefs: ConverterPrefs,
    pub(crate) org_files: Vec<PathBuf>,
    pub(crate) org_mode: OrganizeMode,
    pub(crate) org_output_dir: String,
    pub(crate) org_template: String,
    pub(crate) custom_org_templates: Vec<(String, String)>,
    pub(crate) new_template_name: String,
    pub(crate) org_overwrite: bool,
    pub(crate) org_preview: Vec<OrganizePreviewItem>,
    pub(crate) tool_running: bool,
    pub(crate) tool_active_is_organizer: bool,
    pub(crate) tool_done: usize,
    pub(crate) tool_total: usize,
    pub(crate) tool_current_index: usize,
    pub(crate) tool_current_label: String,
    pub(crate) tool_last_summary: Option<String>,
    pub(crate) tool_last_errors: Vec<String>,
    tool_cancel: Arc<AtomicBool>,
    tool_tx: mpsc::Sender<ToolEvent>,
    tool_rx: mpsc::Receiver<ToolEvent>,

    pub(crate) playlist: Vec<Track>,
    pub(crate) current_index: Option<usize>,
    history: Vec<usize>,
    pub(crate) search_query: String,
    pub(crate) repeat_mode: RepeatMode,
    pub(crate) shuffle: bool,
    pub(crate) autoplay_on_add: bool,
    pub(crate) remember_playlist: bool,
    pub(crate) adaptive_tint: bool,
    pub(crate) show_visualizer: bool,
    rng_state: u64,

    pub(crate) volume: f32,
    pub(crate) preamp: f32,
    pub(crate) replaygain_enabled: bool,
    pub(crate) muted: bool,
    pub(crate) balance: f32,
    pub(crate) smooth_fade: bool,
    pub(crate) eq_enabled: bool,
    pub(crate) eq_preset_id: String,
    pub(crate) eq_preamp_db: f32,
    pub(crate) eq_bands: [f32; EQ_BAND_COUNT],
    pub(crate) eq_presets: Vec<EqPreset>,
    pub(crate) eq_new_preset_name: String,
    pub(crate) eq_presets_path: Option<String>,
    pub(crate) playlist_path: Option<String>,
    pub(crate) default_music_dir: Option<String>,
    pub(crate) config_dir_input: String,
    pub(crate) eq_presets_path_input: String,
    pub(crate) playlist_path_input: String,
    pub(crate) music_dir_input: String,
    pub(crate) vis_bars: [f32; SPECTRUM_BARS],
    pub(crate) scrubbing_secs: Option<f64>,
    pub(crate) pending_resume_secs: Option<f64>,

    pub(crate) sleep_timer_end: Option<Instant>,
    pub(crate) sleep_timer_total_secs: u64,
    pub(crate) sleep_pre_fade_vol: Option<f32>,
    pub(crate) sleep_after_track: bool,
    pub(crate) inspect_track_index: Option<usize>,
    last_window_title: String,

    pub(crate) audio: Option<AudioEngine>,
    pub(crate) audio_outputs: Vec<AudioOutputOption>,
    pub(crate) selected_output_id: String,
    pub(crate) audio_error: Option<String>,
    playback_generation: u64,
    pub(crate) active_sample_rate: Option<u32>,
    pub(crate) active_channels: Option<usize>,

    pub(crate) cover_texture: Option<egui::TextureHandle>,
    pub(crate) cover_accent: Option<egui::Color32>,
    pub(crate) cover_track_path: Option<PathBuf>,

    lib_tx: mpsc::Sender<LibraryEvent>,
    lib_rx: mpsc::Receiver<LibraryEvent>,
    single_instance: SingleInstance,
    is_scanning: bool,
    cli_play_on_restore: bool,
    pending_toast: Option<String>,
    pub(crate) config_dirty: bool,
    pub(crate) playlist_dirty: bool,
    pub(crate) scroll_to_active: bool,
    pub(crate) search_focused: bool,
}

impl VeludoPlayerApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        cli: CliOptions,
        single_instance: SingleInstance,
    ) -> Self {
        single_instance.attach_egui_context(cc.egui_ctx.clone());
        let mut cfg = load_config();
        let eq_presets = load_eq_presets(cfg.eq_presets_path.as_deref());
        let mut cli_toast: Option<String> = None;

        if let Some(sh) = cli.shuffle {
            cfg.shuffle = sh;
        }
        if let Some(rep) = cli.repeat {
            cfg.repeat_mode = rep;
        }
        if let Some(vol) = cli.volume {
            cfg.volume = vol.clamp(0.0, 1.0);
            cfg.muted = false;
        }
        if let Some(ref wanted_eq) = cli.eq_preset {
            let low = wanted_eq.trim().to_ascii_lowercase();
            if matches!(low.as_str(), "off" | "desligado" | "none" | "0") {
                cfg.eq_enabled = false;
            } else {
                let norm = normalize_preset_id(wanted_eq);
                if let Some(found) = eq_presets.iter().find(|p| {
                    p.id.eq_ignore_ascii_case(norm)
                        || p.id.eq_ignore_ascii_case(wanted_eq)
                        || p.name.eq_ignore_ascii_case(wanted_eq)
                }) {
                    cfg.eq_enabled = true;
                    cfg.eq_preamp_db = found.preamp_db;
                    cfg.eq_bands = found.bands;
                } else {
                    cli_toast = Some(format!("Preset EQ '{wanted_eq}' não encontrado."));
                }
            }
        }

        let eq_preset_id = detect_eq_preset_id(&eq_presets, &cfg.eq_bands, cfg.eq_preamp_db);
        let (canonical_accent_id, _, accent_enum) = accent_preset_by_id(&cfg.accent_id);
        let (detected_dark, gsettings_supported) = detect_system_dark_mode(true);
        let system_is_dark = detected_dark.unwrap_or(false);
        let effective_dark = cfg.theme_mode.resolve_is_dark(system_is_dark);
        let gtk_cfg = if effective_dark {
            Gtk4Config::adwaita_dark()
        } else {
            Gtk4Config::adwaita_light()
        }
        .with_accent(accent_enum)
        .with_csd(true);
        gtk_cfg.apply_to_ctx(&cc.egui_ctx);
        install_system_fallback_fonts(&cc.egui_ctx);

        let (lib_tx, lib_rx) = mpsc::channel();
        let (tool_tx, tool_rx) = mpsc::channel();
        let audio_outputs = enumerate_audio_outputs();
        let selected_output_id = if audio_outputs.iter().any(|o| o.id == cfg.selected_output_id) {
            cfg.selected_output_id.clone()
        } else {
            "auto".to_string()
        };

        let (audio, audio_error, audio_toast) = match AudioEngine::start(
            Some(&selected_output_id),
            cfg.volume,
            cfg.preamp,
            cfg.balance,
            cfg.muted,
            cfg.smooth_fade,
        ) {
            Ok(engine) => {
                engine
                    .shared
                    .set_eq(cfg.eq_enabled, cfg.eq_preamp_db, &cfg.eq_bands);
                (Some(engine), None, None)
            }
            Err(err) => (None, Some(err.clone()), Some(err)),
        };
        let pending_toast = audio_toast.or(cli_toast);

        let saved_paths = if cfg.remember_playlist && !cli.replace_playlist {
            load_saved_playlist_paths(cfg.playlist_path.as_deref())
        } else {
            Vec::new()
        };
        let cli_inputs = cli.inputs;
        let cli_auto_play = cli.autoplay_override.unwrap_or(true);
        let cli_play_on_restore = cli_inputs.is_empty() && cli.autoplay_override == Some(true);

        let is_scanning = !saved_paths.is_empty() || !cli_inputs.is_empty();
        if is_scanning {
            let tx = lib_tx.clone();
            let last_track_path = cfg.last_track_path.clone();
            let last_position_secs = cfg.last_position_secs;
            thread::spawn(move || {
                if !saved_paths.is_empty() {
                    let mut tracks = Vec::new();
                    for path in saved_paths {
                        if let Ok(t) = read_track_metadata(&path) {
                            tracks.push(t);
                        }
                    }
                    let _ = tx.send(LibraryEvent::Restored {
                        tracks,
                        last_track_path,
                        last_position_secs,
                    });
                }

                if !cli_inputs.is_empty() {
                    let mut expanded = Vec::new();
                    let mut errors = Vec::new();
                    for input in cli_inputs {
                        if input.is_dir() {
                            let before = expanded.len();
                            collect_audio_files_recursive(&input, &mut expanded);
                            if expanded.len() == before {
                                errors.push(format!(
                                    "Nenhuma música suportada em {}.",
                                    input.display()
                                ));
                            }
                        } else if input.is_file() && is_m3u_playlist_file(&input) {
                            let before = expanded.len();
                            parse_m3u_file(&input, &mut expanded);
                            if expanded.len() == before {
                                errors.push(format!(
                                    "Lista .m3u vazia ou inválida: {}.",
                                    input.display()
                                ));
                            }
                        } else if input.is_file() && is_supported_audio_file(&input) {
                            expanded.push(input);
                        } else {
                            errors.push(format!(
                                "Ficheiro/pasta não encontrado ou formato não suportado: {}.",
                                input.display()
                            ));
                        }
                    }
                    let mut tracks = Vec::new();
                    for path in expanded {
                        match read_track_metadata(&path) {
                            Ok(t) => tracks.push(t),
                            Err(e) => errors.push(e),
                        }
                    }
                    let _ = tx.send(LibraryEvent::CliLoaded {
                        tracks,
                        errors,
                        auto_play: cli_auto_play,
                    });
                }
            });
        }

        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0xCAFE_BABE_1234_5678);

        Self {
            gtk_cfg,
            theme_mode: cfg.theme_mode,
            system_is_dark,
            last_theme_poll: Instant::now(),
            gsettings_supported,
            is_dark: effective_dark,
            accent_id: canonical_accent_id.to_string(),
            show_preferences: false,
            pref_section: PrefSection::Appearance,
            show_tools: false,
            tool_section: ToolSection::Converter,
            ffmpeg_version: None,
            conv_files: Vec::new(),
            conv_file_info: HashMap::new(),
            conv_format: ConvertFormat::Opus,
            conv_bitrate_kbps: 192,
            conv_flac_level: 5,
            conv_same_folder: false,
            conv_output_dir: String::new(),
            conv_organize: cfg.conv_organize,
            conv_template: cfg.conv_template.clone(),
            conv_preview: Vec::new(),
            conv_preserve_metadata: true,
            conv_embed_cover: true,
            conv_copy_cover: true,
            conv_cover_path: String::new(),
            conv_detected_cover: None,
            conv_overwrite: cfg.conv_overwrite,
            conv_last_output_dir: None,
            conv_prefs_open: false,
            conv_prefs_tab: ConverterPrefsTab::default(),
            conv_prefs: ConverterPrefs {
                same_folder: cfg.conv_same_folder,
                output_dir: cfg.conv_output_dir.clone(),
                format: cfg.conv_format.clone(),
                bitrate_kbps: cfg.conv_bitrate_kbps,
                flac_level: cfg.conv_flac_level,
                overwrite: cfg.conv_overwrite,
                organize: cfg.conv_organize,
                template: cfg.conv_template.clone(),
                preserve_metadata: cfg.conv_preserve_metadata,
                embed_cover: cfg.conv_embed_cover,
                copy_cover: cfg.conv_copy_cover,
                cover_path: cfg.conv_cover_path.clone(),
            },
            org_files: Vec::new(),
            org_mode: OrganizeMode::Copy,
            org_output_dir: String::new(),
            org_template: cfg.org_template,
            custom_org_templates: cfg.custom_org_templates,
            new_template_name: String::new(),
            org_overwrite: false,
            org_preview: Vec::new(),
            tool_running: false,
            tool_active_is_organizer: false,
            tool_done: 0,
            tool_total: 0,
            tool_current_index: 0,
            tool_current_label: String::new(),
            tool_last_summary: None,
            tool_last_errors: Vec::new(),
            tool_cancel: Arc::new(AtomicBool::new(false)),
            tool_tx,
            tool_rx,
            playlist: Vec::new(),
            current_index: None,
            history: Vec::new(),
            search_query: String::new(),
            repeat_mode: cfg.repeat_mode,
            shuffle: cfg.shuffle,
            autoplay_on_add: cfg.autoplay_on_add,
            remember_playlist: cfg.remember_playlist,
            adaptive_tint: cfg.adaptive_tint,
            show_visualizer: cfg.show_visualizer,
            rng_state: seed,
            volume: cfg.volume,
            preamp: cfg.preamp,
            replaygain_enabled: cfg.replaygain_enabled,
            muted: cfg.muted,
            balance: cfg.balance,
            smooth_fade: cfg.smooth_fade,
            eq_enabled: cfg.eq_enabled,
            eq_preset_id,
            eq_preamp_db: cfg.eq_preamp_db,
            eq_bands: cfg.eq_bands,
            eq_presets,
            eq_new_preset_name: String::new(),
            config_dir_input: read_location_pointer()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            eq_presets_path_input: cfg.eq_presets_path.clone().unwrap_or_default(),
            playlist_path_input: cfg.playlist_path.clone().unwrap_or_default(),
            music_dir_input: cfg.default_music_dir.clone().unwrap_or_default(),
            eq_presets_path: cfg.eq_presets_path,
            playlist_path: cfg.playlist_path,
            default_music_dir: cfg.default_music_dir,
            vis_bars: [0.0; SPECTRUM_BARS],
            scrubbing_secs: None,
            pending_resume_secs: None,
            sleep_timer_end: None,
            sleep_timer_total_secs: 0,
            sleep_pre_fade_vol: None,
            sleep_after_track: false,
            inspect_track_index: None,
            last_window_title: "Veludo".to_string(),
            audio,
            audio_outputs,
            selected_output_id,
            audio_error,
            playback_generation: 0,
            active_sample_rate: None,
            active_channels: None,
            cover_texture: None,
            cover_accent: None,
            cover_track_path: None,
            lib_tx,
            lib_rx,
            single_instance,
            is_scanning,
            cli_play_on_restore,
            pending_toast,
            config_dirty: false,
            playlist_dirty: false,
            scroll_to_active: false,
            search_focused: false,
        }
    }

    fn handle_remote_cli_command(&mut self, ctx: &egui::Context, cmd: CliOptions) {
        let mut sound_changed = false;
        let mut config_changed = false;

        if let Some(sh) = cmd.shuffle {
            self.shuffle = sh;
            config_changed = true;
        }
        if let Some(rep) = cmd.repeat {
            self.repeat_mode = rep;
            config_changed = true;
        }
        if let Some(vol) = cmd.volume {
            self.volume = vol.clamp(0.0, 1.0);
            self.muted = false;
            sound_changed = true;
            config_changed = true;
        }
        if let Some(ref wanted_eq) = cmd.eq_preset {
            let low = wanted_eq.trim().to_ascii_lowercase();
            if matches!(low.as_str(), "off" | "desligado" | "none" | "0") {
                self.eq_enabled = false;
                sound_changed = true;
                config_changed = true;
            } else {
                let norm = normalize_preset_id(wanted_eq);
                if let Some(found) = self
                    .eq_presets
                    .iter()
                    .find(|p| {
                        p.id.eq_ignore_ascii_case(norm)
                            || p.id.eq_ignore_ascii_case(wanted_eq)
                            || p.name.eq_ignore_ascii_case(wanted_eq)
                    })
                    .cloned()
                {
                    self.eq_enabled = true;
                    self.eq_preamp_db = found.preamp_db;
                    self.eq_bands = found.bands;
                    self.eq_preset_id = found.id;
                    sound_changed = true;
                    config_changed = true;
                } else {
                    gtk4::adw_toast(ctx, &format!("Preset EQ '{wanted_eq}' não encontrado."));
                }
            }
        }
        if sound_changed {
            self.sync_sound_params_to_engine();
        }
        if config_changed {
            self.config_dirty = true;
        }

        if cmd.inputs.is_empty() {
            if cmd.autoplay_override == Some(true) {
                if let Some(idx) = self.current_index {
                    self.play_index(ctx, idx);
                } else if !self.playlist.is_empty() {
                    self.play_index(ctx, 0);
                }
            }
            return;
        }

        // Voltar ao ecrã do leitor para mostrar a faixa recebida do Thunar/CLI.
        self.show_preferences = false;
        self.show_tools = false;

        let auto_play = cmd.autoplay_override.unwrap_or(true);
        if cmd.replace_playlist {
            self.clear_playlist(ctx);
        }

        // Atalho instantâneo se for um único ficheiro já presente na fila (sem --replace).
        if !cmd.replace_playlist && cmd.inputs.len() == 1 {
            let single = &cmd.inputs[0];
            if let Some(existing_idx) = self.playlist.iter().position(|t| t.path == *single) {
                if auto_play {
                    self.play_index(ctx, existing_idx);
                    self.scroll_to_active = true;
                } else {
                    gtk4::adw_toast(ctx, "A faixa já está na fila de reprodução.");
                }
                return;
            }
        }

        let tx = self.lib_tx.clone();
        let inputs = cmd.inputs;
        let ctx_clone = ctx.clone();
        self.is_scanning = true;
        thread::spawn(move || {
            let mut expanded = Vec::new();
            let mut errors = Vec::new();
            for input in inputs {
                if input.is_dir() {
                    let before = expanded.len();
                    collect_audio_files_recursive(&input, &mut expanded);
                    if expanded.len() == before {
                        errors.push(format!("Nenhuma música suportada em {}.", input.display()));
                    }
                } else if input.is_file() && is_m3u_playlist_file(&input) {
                    let before = expanded.len();
                    parse_m3u_file(&input, &mut expanded);
                    if expanded.len() == before {
                        errors.push(format!(
                            "Lista .m3u vazia ou inválida: {}.",
                            input.display()
                        ));
                    }
                } else if input.is_file() && is_supported_audio_file(&input) {
                    expanded.push(input);
                } else {
                    errors.push(format!(
                        "Ficheiro/pasta não encontrado ou formato não suportado: {}.",
                        input.display()
                    ));
                }
            }
            let mut tracks = Vec::new();
            for path in expanded {
                match read_track_metadata(&path) {
                    Ok(t) => tracks.push(t),
                    Err(e) => errors.push(e),
                }
            }
            let _ = tx.send(LibraryEvent::CliLoaded {
                tracks,
                errors,
                auto_play,
            });
            ctx_clone.request_repaint();
        });
    }

    fn sync_theme_to_ctx(&mut self, ctx: &egui::Context) {
        let target_dark = self.theme_mode.resolve_is_dark(self.system_is_dark);
        let (_, _, accent_enum) = accent_preset_by_id(&self.accent_id);
        let new_cfg = if target_dark {
            Gtk4Config::adwaita_dark()
        } else {
            Gtk4Config::adwaita_light()
        }
        .with_accent(accent_enum)
        .with_csd(true);
        self.is_dark = target_dark;
        self.gtk_cfg = new_cfg;
        self.gtk_cfg.apply_to_ctx(ctx);
    }

    fn current_persisted_config(&self) -> PersistedConfig {
        let last_track_path = if self.remember_playlist {
            self.current_index
                .and_then(|idx| self.playlist.get(idx))
                .map(|t| t.path.to_string_lossy().into_owned())
        } else {
            None
        };
        let last_position_secs = if self.remember_playlist {
            if let Some(ref audio) = self.audio {
                if audio.shared.has_active_decoder.load(Ordering::Relaxed) {
                    audio.shared.position_secs()
                } else {
                    self.pending_resume_secs.unwrap_or(0.0)
                }
            } else {
                self.pending_resume_secs.unwrap_or(0.0)
            }
        } else {
            0.0
        };
        PersistedConfig {
            theme_mode: self.theme_mode,
            is_dark: self.is_dark,
            accent_id: self.accent_id.clone(),
            volume: self.sleep_pre_fade_vol.unwrap_or(self.volume),
            preamp: self.preamp,
            replaygain_enabled: self.replaygain_enabled,
            balance: self.balance,
            muted: self.muted,
            smooth_fade: self.smooth_fade,
            eq_enabled: self.eq_enabled,
            eq_preset_id: self.eq_preset_id.clone(),
            eq_preamp_db: self.eq_preamp_db,
            eq_bands: self.eq_bands,
            show_visualizer: self.show_visualizer,
            autoplay_on_add: self.autoplay_on_add,
            remember_playlist: self.remember_playlist,
            adaptive_tint: self.adaptive_tint,
            repeat_mode: self.repeat_mode,
            shuffle: self.shuffle,
            selected_output_id: self.selected_output_id.clone(),
            last_track_path,
            last_position_secs,
            eq_presets_path: self.eq_presets_path.clone(),
            playlist_path: self.playlist_path.clone(),
            default_music_dir: self.default_music_dir.clone(),
            conv_organize: self.conv_organize,
            conv_template: self.conv_template.clone(),
            conv_same_folder: self.conv_same_folder,
            conv_output_dir: self.conv_output_dir.clone(),
            conv_format: self.conv_format.label().to_string(),
            conv_bitrate_kbps: self.conv_bitrate_kbps,
            conv_flac_level: self.conv_flac_level,
            conv_overwrite: self.conv_overwrite,
            conv_preserve_metadata: self.conv_preserve_metadata,
            conv_embed_cover: self.conv_embed_cover,
            conv_copy_cover: self.conv_copy_cover,
            conv_cover_path: self.conv_cover_path.clone(),
            org_template: self.org_template.clone(),
            custom_org_templates: self.custom_org_templates.clone(),
        }
    }

    pub(crate) fn save_custom_org_template(&mut self, ctx: &egui::Context, tpl_raw: &str) {
        let name = self.new_template_name.trim().replace(['\r', '\n', '|'], "");
        let tpl = tpl_raw.trim().replace(['\r', '\n', '|'], "");
        if name.is_empty() {
            gtk4::adw_toast(ctx, "Escreve um nome para o estilo antes de guardar.");
            return;
        }
        if tpl.is_empty() {
            gtk4::adw_toast(ctx, "O modelo de organização não pode estar vazio.");
            return;
        }
        let updated = if let Some(existing) = self
            .custom_org_templates
            .iter_mut()
            .find(|(n, _)| n.eq_ignore_ascii_case(&name))
        {
            existing.0 = name.clone();
            existing.1 = tpl;
            true
        } else {
            self.custom_org_templates.push((name.clone(), tpl));
            false
        };
        self.new_template_name.clear();
        self.config_dirty = true;
        let msg = if updated {
            format!("Estilo '{name}' atualizado em config.ini.")
        } else {
            format!("Estilo '{name}' guardado em config.ini.")
        };
        gtk4::adw_toast(ctx, &msg);
    }

    pub(crate) fn delete_custom_org_template(&mut self, ctx: &egui::Context, name: &str) {
        let before = self.custom_org_templates.len();
        self.custom_org_templates
            .retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        if self.custom_org_templates.len() < before {
            self.config_dirty = true;
            gtk4::adw_toast(ctx, &format!("Estilo '{name}' removido."));
        }
    }

    fn flush_config_if_dirty(&mut self) {
        if self.config_dirty {
            save_config(&self.current_persisted_config());
            self.config_dirty = false;
        }
        if self.playlist_dirty {
            if self.remember_playlist {
                save_playlist_paths(self.playlist_path.as_deref(), &self.playlist);
            } else {
                save_playlist_paths(self.playlist_path.as_deref(), &[]);
            }
            self.playlist_dirty = false;
        }
    }

    pub(crate) fn cancel_sleep_timer(&mut self) {
        self.sleep_timer_end = None;
        self.sleep_timer_total_secs = 0;
        self.sleep_after_track = false;
        if let Some(orig_vol) = self.sleep_pre_fade_vol.take() {
            self.volume = orig_vol;
            if let Some(ref audio) = self.audio {
                audio.shared.set_volume(self.volume);
            }
        }
    }

    pub(crate) fn sync_sound_params_to_engine(&mut self) {
        let rg_linear = if self.replaygain_enabled {
            self.current_index
                .and_then(|idx| self.playlist.get(idx))
                .and_then(|t| t.replay_gain_db)
                .map(|db| 10.0_f32.powf(db / 20.0).clamp(0.15, 2.0))
                .unwrap_or(1.0)
        } else {
            1.0
        };
        if let Some(ref audio) = self.audio {
            audio.shared.set_volume(self.volume);
            audio.shared.set_preamp(self.preamp);
            audio.shared.set_replaygain(rg_linear);
            audio.shared.set_balance(self.balance);
            audio.shared.set_muted(self.muted);
            audio.shared.set_smooth_fade(self.smooth_fade);
            audio
                .shared
                .set_eq(self.eq_enabled, self.eq_preamp_db, &self.eq_bands);
        }
        self.config_dirty = true;
    }

    pub(crate) fn reload_eq_presets(&mut self, ctx: &egui::Context) {
        self.eq_presets = load_eq_presets(self.eq_presets_path.as_deref());
        self.eq_preset_id =
            detect_eq_preset_id(&self.eq_presets, &self.eq_bands, self.eq_preamp_db);
        let count = self.eq_presets.len();
        gtk4::adw_toast(ctx, &format!("{count} predefinições carregadas."));
    }

    pub(crate) fn save_current_eq_preset(&mut self, ctx: &egui::Context) {
        let trimmed = self.eq_new_preset_name.trim().to_string();
        if trimmed.is_empty() {
            gtk4::adw_toast(ctx, "Escreve um nome para o preset antes de guardar.");
            return;
        }
        let target_id = slugify_preset_id(&trimmed);
        if target_id == "flat" {
            gtk4::adw_toast(ctx, "O preset 'Plano' é reservado. Escolhe outro nome.");
            return;
        }
        let entry = EqPreset {
            id: target_id.clone(),
            name: trimmed.clone(),
            preamp_db: self.eq_preamp_db.clamp(-6.0, 6.0),
            bands: self.eq_bands,
        };
        let updated = if let Some(existing) = self.eq_presets.iter_mut().find(|p| {
            p.id.eq_ignore_ascii_case(&target_id) || p.name.eq_ignore_ascii_case(&trimmed)
        }) {
            let keep_id = existing.id.clone();
            *existing = EqPreset {
                id: keep_id.clone(),
                ..entry
            };
            self.eq_preset_id = keep_id;
            true
        } else {
            self.eq_presets.push(entry);
            self.eq_preset_id = target_id;
            false
        };

        match save_eq_presets(self.eq_presets_path.as_deref(), &self.eq_presets) {
            Ok(()) => {
                self.eq_new_preset_name.clear();
                self.config_dirty = true;
                let msg = if updated {
                    format!("Preset '{trimmed}' atualizado.")
                } else {
                    format!("Preset '{trimmed}' guardado.")
                };
                gtk4::adw_toast(ctx, &msg);
            }
            Err(err) => {
                gtk4::adw_toast(ctx, &err);
            }
        }
    }

    pub(crate) fn delete_selected_eq_preset(&mut self, ctx: &egui::Context) {
        let target_id = self.eq_preset_id.clone();
        if target_id.eq_ignore_ascii_case("flat") || target_id.eq_ignore_ascii_case("custom") {
            return;
        }
        let Some(pos) = self
            .eq_presets
            .iter()
            .position(|p| p.id.eq_ignore_ascii_case(&target_id))
        else {
            return;
        };
        let removed_name = self.eq_presets.remove(pos).name;
        self.eq_preset_id = "custom".to_string();
        match save_eq_presets(self.eq_presets_path.as_deref(), &self.eq_presets) {
            Ok(()) => {
                self.config_dirty = true;
                gtk4::adw_toast(ctx, &format!("Preset '{removed_name}' removido."));
            }
            Err(err) => {
                gtk4::adw_toast(ctx, &err);
            }
        }
    }

    pub(crate) fn reset_eq_presets(&mut self, ctx: &egui::Context) {
        match reset_eq_presets_to_defaults(self.eq_presets_path.as_deref()) {
            Ok(presets) => {
                let count = presets.len();
                self.eq_presets = presets;
                self.eq_preset_id =
                    detect_eq_preset_id(&self.eq_presets, &self.eq_bands, self.eq_preamp_db);
                gtk4::adw_toast(
                    ctx,
                    &format!("Predefinições restauradas ({count} presets padrão)."),
                );
            }
            Err(err) => {
                gtk4::adw_toast(ctx, &err);
            }
        }
    }

    pub(crate) fn apply_eq_presets_path(&mut self, ctx: &egui::Context, new_val: Option<String>) {
        let cleaned = new_val
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let Some(resolved) = resolve_eq_presets_path(cleaned.as_deref()) else {
            gtk4::adw_toast(ctx, "Caminho de presets inválido.");
            return;
        };
        let existed = resolved.is_file();
        self.eq_presets_path = cleaned.clone();
        self.eq_presets_path_input = cleaned.unwrap_or_default();
        self.config_dirty = true;

        if existed {
            self.eq_presets = load_eq_presets(self.eq_presets_path.as_deref());
            self.eq_preset_id =
                detect_eq_preset_id(&self.eq_presets, &self.eq_bands, self.eq_preamp_db);
            gtk4::adw_toast(
                ctx,
                &format!(
                    "Caminho de presets atualizado ({} carregados).",
                    self.eq_presets.len()
                ),
            );
        } else {
            match save_eq_presets(self.eq_presets_path.as_deref(), &self.eq_presets) {
                Ok(()) => gtk4::adw_toast(
                    ctx,
                    &format!("Presets atuais gravados em {}.", resolved.display()),
                ),
                Err(err) => gtk4::adw_toast(ctx, &err),
            }
        }
    }

    pub(crate) fn apply_playlist_path(&mut self, ctx: &egui::Context, new_val: Option<String>) {
        let cleaned = new_val
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let is_default = cleaned.is_none();
        self.playlist_path = cleaned.clone();
        self.playlist_path_input = cleaned.unwrap_or_default();
        self.config_dirty = true;
        self.playlist_dirty = true;
        if is_default {
            gtk4::adw_toast(ctx, "Caminho da lista reposto para o padrão.");
        } else if let Some(resolved) = resolve_playlist_path(self.playlist_path.as_deref()) {
            gtk4::adw_toast(
                ctx,
                &format!(
                    "Lista de sessão passará a ser gravada em {}.",
                    resolved.display()
                ),
            );
        }
    }

    pub(crate) fn apply_music_dir(&mut self, ctx: &egui::Context, new_val: Option<String>) {
        let cleaned = new_val
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(ref raw) = cleaned {
            if let Some(resolved) = resolve_music_dir(Some(raw)) {
                if !resolved.is_dir() {
                    gtk4::adw_toast(
                        ctx,
                        &format!("Pasta não encontrada: {}", resolved.display()),
                    );
                    return;
                }
            }
        }
        let is_default = cleaned.is_none();
        self.default_music_dir = cleaned.clone();
        self.music_dir_input = cleaned.unwrap_or_default();
        self.config_dirty = true;
        if is_default {
            gtk4::adw_toast(
                ctx,
                "Pasta inicial de música reposta para o padrão do sistema.",
            );
        } else {
            gtk4::adw_toast(ctx, "Pasta inicial de música atualizada.");
        }
    }

    pub(crate) fn apply_config_dir(&mut self, ctx: &egui::Context, new_val: Option<String>) {
        let cleaned = new_val
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let prev_dir = app_config_dir();
        let target_override = cleaned.as_deref().map(expand_tilde);
        let target_dir = target_override.clone().or_else(default_config_dir);

        let Some(dest_dir) = target_dir else {
            gtk4::adw_toast(ctx, "Pasta de configuração indisponível.");
            return;
        };

        if let Some(ref prev) = prev_dir {
            if let Err(err) = migrate_config_files(prev, &dest_dir) {
                gtk4::adw_toast(ctx, &err);
                return;
            }
        } else if let Err(err) = std::fs::create_dir_all(&dest_dir) {
            gtk4::adw_toast(ctx, &format!("Erro ao criar {}: {err}", dest_dir.display()));
            return;
        }

        if let Err(err) = write_location_pointer(target_override.as_deref()) {
            gtk4::adw_toast(ctx, &err);
            return;
        }

        self.config_dir_input = cleaned.unwrap_or_default();

        // Garante eq_presets.ini e config.ini na nova pasta (carrega se já existir lá)
        if self.eq_presets_path.is_none() {
            let eq_file = dest_dir.join("eq_presets.ini");
            if eq_file.is_file() {
                self.eq_presets = load_eq_presets(None);
                self.eq_preset_id =
                    detect_eq_preset_id(&self.eq_presets, &self.eq_bands, self.eq_preamp_db);
            } else {
                let _ = save_eq_presets(None, &self.eq_presets);
            }
        }
        self.config_dirty = true;
        self.playlist_dirty = true;
        save_config(&self.current_persisted_config());

        let overridden = matches!(
            resolve_config_dir_with_source().map(|(_, s)| s),
            Some(ConfigDirSource::CliArg | ConfigDirSource::EnvVar)
        );
        let msg = if overridden {
            format!(
                "location.toml atualizado ({}), mas esta sessão usa CLI/VELUDO_CONFIG_DIR.",
                dest_dir.display()
            )
        } else if target_override.is_none() {
            format!(
                "Pasta de configuração reposta para o padrão ({}).",
                dest_dir.display()
            )
        } else {
            format!(
                "Pasta de configuração alterada para {} (ficheiros migrados).",
                dest_dir.display()
            )
        };
        gtk4::adw_toast(ctx, &msg);
    }

    fn spawn_pick_path(&self, target: PathTarget) {
        let tx = self.lib_tx.clone();
        let start_dir = match target {
            PathTarget::ConfigDir => app_config_dir(),
            PathTarget::EqPresets => resolve_eq_presets_path(self.eq_presets_path.as_deref())
                .and_then(|p| p.parent().map(PathBuf::from)),
            PathTarget::Playlist => resolve_playlist_path(self.playlist_path.as_deref())
                .and_then(|p| p.parent().map(PathBuf::from)),
            PathTarget::MusicDir => resolve_music_dir(self.default_music_dir.as_deref()),
            PathTarget::ConverterOutputDir => {
                if self.conv_output_dir.trim().is_empty() {
                    resolve_music_dir(self.default_music_dir.as_deref())
                } else {
                    Some(expand_tilde(&self.conv_output_dir))
                }
            }
            PathTarget::ConverterCoverImage => {
                if !self.conv_cover_path.trim().is_empty() {
                    expand_tilde(&self.conv_cover_path)
                        .parent()
                        .map(PathBuf::from)
                } else {
                    self.conv_files
                        .first()
                        .and_then(|p| p.parent().map(PathBuf::from))
                        .or_else(|| resolve_music_dir(self.default_music_dir.as_deref()))
                }
            }
            PathTarget::OrganizerOutputDir => {
                if self.org_output_dir.trim().is_empty() {
                    resolve_music_dir(self.default_music_dir.as_deref())
                } else {
                    Some(expand_tilde(&self.org_output_dir))
                }
            }
        };

        thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new();
            if let Some(ref dir) = start_dir {
                if dir.is_dir() {
                    dialog = dialog.set_directory(dir);
                }
            }
            let picked = match target {
                PathTarget::ConfigDir => dialog
                    .set_title("Escolher pasta de configuração do Veludo")
                    .pick_folder(),
                PathTarget::EqPresets => dialog
                    .set_title("Escolher ficheiro de presets EQ (.ini)")
                    .add_filter("Predefinições EQ (.ini)", &["ini"])
                    .set_file_name("eq_presets.ini")
                    .save_file(),
                PathTarget::Playlist => dialog
                    .set_title("Escolher ficheiro da lista de sessão (.txt)")
                    .add_filter("Lista de texto (.txt)", &["txt"])
                    .set_file_name("playlist.txt")
                    .save_file(),
                PathTarget::MusicDir => dialog
                    .set_title("Escolher pasta inicial de música")
                    .pick_folder(),
                PathTarget::ConverterOutputDir => dialog
                    .set_title("Escolher pasta de destino da conversão")
                    .pick_folder(),
                PathTarget::ConverterCoverImage => dialog
                    .set_title("Escolher imagem de capa")
                    .add_filter("Imagens", &["jpg", "jpeg", "png", "webp", "bmp", "gif"])
                    .pick_file(),
                PathTarget::OrganizerOutputDir => dialog
                    .set_title("Escolher pasta raiz da biblioteca organizada")
                    .pick_folder(),
            };
            if let Some(path) = picked {
                let _ = tx.send(LibraryEvent::PathPicked { target, path });
            }
        });
    }

    pub(crate) fn refresh_detected_converter_cover(&mut self) {
        self.conv_detected_cover = self
            .conv_files
            .first()
            .and_then(|p| find_cover_image_in_folder(p))
            .and_then(|p| p.file_name().and_then(|n| n.to_str()).map(String::from));
    }

    fn tool_load_from_playlist(&mut self, ctx: &egui::Context, for_organizer: bool) {
        if self.playlist.is_empty() {
            gtk4::adw_toast(ctx, "A fila de reprodução está vazia.");
            return;
        }
        let mut added = 0_usize;
        if for_organizer {
            let paths: Vec<PathBuf> = self.playlist.iter().map(|t| t.path.clone()).collect();
            for p in paths {
                if !self.org_files.contains(&p) {
                    self.org_files.push(p);
                    added += 1;
                }
            }
            self.org_preview.clear();
        } else {
            let entries: Vec<(PathBuf, SourceAudioInfo)> = self
                .playlist
                .iter()
                .map(|t| (t.path.clone(), source_audio_info_from_track(t)))
                .collect();
            for (p, info) in entries {
                self.conv_file_info.entry(p.clone()).or_insert(info);
                if !self.conv_files.contains(&p) {
                    self.conv_files.push(p);
                    added += 1;
                }
            }
            self.conv_preview.clear();
            self.refresh_detected_converter_cover();
        }
        gtk4::adw_toast(
            ctx,
            &format!("{added} ficheiro(s) adicionados a partir da fila."),
        );
    }

    fn spawn_tool_pick_files(&self, for_organizer: bool) {
        let tx = self.tool_tx.clone();
        let initial_dir = resolve_music_dir(self.default_music_dir.as_deref());
        thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new()
                .set_title("Selecionar ficheiros de áudio")
                .add_filter("Áudio Suportado", SUPPORTED_EXTENSIONS);
            if let Some(ref dir) = initial_dir {
                if dir.is_dir() {
                    dialog = dialog.set_directory(dir);
                }
            }
            if let Some(files) = dialog.pick_files() {
                let valid: Vec<PathBuf> = files
                    .into_iter()
                    .filter(|p| p.is_file() && is_supported_audio_file(p))
                    .collect();
                if !valid.is_empty() {
                    let infos = if for_organizer {
                        Vec::new()
                    } else {
                        valid
                            .iter()
                            .map(|p| (p.clone(), probe_source_audio_info(p)))
                            .collect()
                    };
                    let _ = tx.send(ToolEvent::FilesAdded {
                        for_organizer,
                        paths: valid,
                        infos,
                    });
                }
            }
        });
    }

    fn spawn_tool_pick_folder(&self, for_organizer: bool) {
        let tx = self.tool_tx.clone();
        let initial_dir = resolve_music_dir(self.default_music_dir.as_deref());
        thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new().set_title("Selecionar pasta de músicas");
            if let Some(ref dir) = initial_dir {
                if dir.is_dir() {
                    dialog = dialog.set_directory(dir);
                }
            }
            if let Some(folder) = dialog.pick_folder() {
                let mut paths = Vec::new();
                collect_audio_files_recursive(&folder, &mut paths);
                if !paths.is_empty() {
                    let infos = if for_organizer {
                        Vec::new()
                    } else {
                        paths
                            .iter()
                            .map(|p| (p.clone(), probe_source_audio_info(p)))
                            .collect()
                    };
                    let _ = tx.send(ToolEvent::FilesAdded {
                        for_organizer,
                        paths,
                        infos,
                    });
                }
            }
        });
    }

    fn resolve_converter_root(&self) -> Option<PathBuf> {
        let trimmed = self.conv_output_dir.trim();
        if trimmed.is_empty() {
            resolve_music_dir(self.default_music_dir.as_deref()).or_else(default_music_dir_path)
        } else {
            Some(expand_tilde(trimmed))
        }
    }

    /// Abre a sub-janela de preferências do conversor numa aba específica,
    /// copiando as preferências ativas para uma cópia temporária.
    fn open_conv_prefs(&mut self, tab: ConverterPrefsTab) {
        self.conv_prefs_open = true;
        self.conv_prefs_tab = tab;
        self.conv_prefs = ConverterPrefs {
            same_folder: self.conv_same_folder,
            output_dir: self.conv_output_dir.clone(),
            format: self.conv_format.label().to_string(),
            bitrate_kbps: self.conv_bitrate_kbps,
            flac_level: self.conv_flac_level,
            overwrite: self.conv_overwrite,
            organize: self.conv_organize,
            template: self.conv_template.clone(),
            preserve_metadata: self.conv_preserve_metadata,
            embed_cover: self.conv_embed_cover,
            copy_cover: self.conv_copy_cover,
            cover_path: self.conv_cover_path.clone(),
        };
    }

    /// Aplica as preferências temporárias na configuração ativa e fecha a
    /// sub-janela de preferências.
    fn apply_conv_prefs(&mut self) {
        self.conv_same_folder = self.conv_prefs.same_folder;
        self.conv_output_dir = self.conv_prefs.output_dir.clone();
        // Restaurar formato a partir da string guardada.
        if let Some(fmt) = ConvertFormat::from_label(&self.conv_prefs.format) {
            self.conv_format = fmt;
        }
        self.conv_bitrate_kbps = self.conv_prefs.bitrate_kbps;
        self.conv_flac_level = self.conv_prefs.flac_level;
        self.conv_overwrite = self.conv_prefs.overwrite;
        self.conv_organize = self.conv_prefs.organize;
        self.conv_template = self.conv_prefs.template.clone();
        self.conv_preserve_metadata = self.conv_prefs.preserve_metadata;
        self.conv_embed_cover = self.conv_prefs.embed_cover;
        self.conv_copy_cover = self.conv_prefs.copy_cover;
        self.conv_cover_path = self.conv_prefs.cover_path.clone();
        self.conv_prefs_open = false;
        self.config_dirty = true;
    }

    /// Descarta as alterações temporárias e fecha a sub-janela de preferências.
    fn cancel_conv_prefs(&mut self) {
        self.conv_prefs_open = false;
    }

    fn build_convert_preview(&mut self, ctx: &egui::Context) {
        let output_dir = if self.conv_same_folder {
            None
        } else {
            match self.resolve_converter_root() {
                Some(dir) => Some(dir),
                None => {
                    gtk4::adw_toast(ctx, "Define uma pasta de destino ou ativa 'mesma pasta'.");
                    return;
                }
            }
        };

        let ext = self.conv_format.ext();
        let mut items = Vec::new();
        for path in self.conv_files.iter().take(60) {
            let src_name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("ficheiro")
                .to_string();
            let base_dir = output_dir
                .as_deref()
                .or_else(|| path.parent())
                .unwrap_or_else(|| Path::new("."));

            let (dst, meta_note) = if self.conv_organize {
                match read_track_metadata(path) {
                    Ok(meta) => (
                        build_organized_destination_with_ext(
                            &meta,
                            base_dir,
                            &self.conv_template,
                            Some(ext),
                        ),
                        None,
                    ),
                    Err(_) => (
                        build_convert_destination(path, output_dir.as_deref(), self.conv_format),
                        Some("sem metadados — nome original".to_string()),
                    ),
                }
            } else {
                (
                    build_convert_destination(path, output_dir.as_deref(), self.conv_format),
                    None,
                )
            };

            let dst_rel = dst
                .strip_prefix(base_dir)
                .unwrap_or(&dst)
                .display()
                .to_string();
            let note = if *path == dst {
                Some("igual — será ignorado".to_string())
            } else if dst.exists() && !self.conv_overwrite {
                Some("já existe — será ignorado".to_string())
            } else if dst.exists() {
                Some("será sobrescrito".to_string())
            } else {
                meta_note
            };
            items.push(OrganizePreviewItem {
                src_name,
                dst_rel,
                note,
            });
        }
        self.conv_preview = items;
    }

    fn spawn_convert(&mut self, ctx: &egui::Context) {
        if self.tool_running || self.conv_files.is_empty() {
            return;
        }
        if self.ffmpeg_version.is_none() {
            gtk4::adw_toast(ctx, "ffmpeg não encontrado no PATH.");
            return;
        }
        let output_dir = if self.conv_same_folder {
            None
        } else {
            match self.resolve_converter_root() {
                Some(dir) => Some(dir),
                None => {
                    gtk4::adw_toast(ctx, "Define uma pasta de destino ou ativa 'mesma pasta'.");
                    return;
                }
            }
        };

        let files = self.conv_files.clone();
        let total = files.len();
        let format = self.conv_format;
        let bitrate = self.conv_bitrate_kbps;
        let flac_level = self.conv_flac_level;
        let overwrite = self.conv_overwrite;
        let preserve_meta = self.conv_preserve_metadata;
        let embed_cover = self.conv_embed_cover;
        let copy_cover = self.conv_copy_cover;
        let custom_cover = {
            let trimmed = self.conv_cover_path.trim();
            if trimmed.is_empty() {
                None
            } else {
                let p = expand_tilde(trimmed);
                if p.is_file() {
                    Some(p)
                } else {
                    gtk4::adw_toast(ctx, "A imagem de capa escolhida não foi encontrada.");
                    return;
                }
            }
        };
        let organize = self.conv_organize;
        let template = self.conv_template.clone();
        let tx = self.tool_tx.clone();
        let cancel = self.tool_cancel.clone();
        cancel.store(false, Ordering::SeqCst);

        self.tool_running = true;
        self.tool_active_is_organizer = false;
        self.conv_last_output_dir = output_dir
            .clone()
            .or_else(|| files.first().and_then(|p| p.parent().map(PathBuf::from)));
        self.tool_done = 0;
        self.tool_total = total;
        self.tool_current_label = "A iniciar conversão...".to_string();
        self.tool_last_summary = None;
        self.tool_last_errors.clear();

        thread::spawn(move || {
            let mut ok = 0_usize;
            let mut skipped = 0_usize;
            let mut covers_copied = 0_usize;
            let mut copied_cover_dirs: HashSet<PathBuf> = HashSet::new();
            let mut errors = Vec::new();
            let mut cancelled = false;

            for (idx, src) in files.iter().enumerate() {
                if cancel.load(Ordering::SeqCst) {
                    cancelled = true;
                    break;
                }
                let label = src
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("ficheiro")
                    .to_string();
                let _ = tx.send(ToolEvent::Progress {
                    done: idx,
                    total,
                    current_index: idx,
                    current_label: label,
                });
                let dst = if organize {
                    let base_dir = output_dir
                        .as_deref()
                        .or_else(|| src.parent())
                        .unwrap_or_else(|| Path::new("."));
                    match read_track_metadata(src) {
                        Ok(meta) => build_organized_destination_with_ext(
                            &meta,
                            base_dir,
                            &template,
                            Some(format.ext()),
                        ),
                        Err(_) => build_convert_destination(src, output_dir.as_deref(), format),
                    }
                } else {
                    build_convert_destination(src, output_dir.as_deref(), format)
                };
                match convert_file_with_ffmpeg(
                    src,
                    &dst,
                    format,
                    bitrate,
                    flac_level,
                    overwrite,
                    preserve_meta,
                ) {
                    Ok(true) => {
                        ok += 1;
                        if embed_cover || copy_cover {
                            let resolved_cover = custom_cover
                                .clone()
                                .or_else(|| find_cover_image_in_folder(src));
                            if let Some(ref cover_src) = resolved_cover {
                                if embed_cover {
                                    if let Err(e) = embed_cover_into_audio(&dst, cover_src, format)
                                    {
                                        errors.push(e);
                                    }
                                }
                                if copy_cover {
                                    if let Some(dir) = dst.parent() {
                                        let dir_buf = dir.to_path_buf();
                                        if copied_cover_dirs.insert(dir_buf) {
                                            match copy_cover_to_dest_folder(
                                                cover_src, &dst, overwrite,
                                            ) {
                                                Ok(true) => covers_copied += 1,
                                                Ok(false) => {}
                                                Err(e) => errors.push(e),
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Ok(false) => skipped += 1,
                    Err(e) => errors.push(e),
                }
            }

            let prefix = if cancelled {
                "Conversão cancelada"
            } else {
                "Conversão concluída"
            };
            let cover_note = if covers_copied > 0 {
                format!(", {covers_copied} capa(s) copiada(s)")
            } else {
                String::new()
            };
            let summary = format!(
                "{prefix}: {ok} convertido(s){cover_note}, {skipped} ignorado(s), {} erro(s).",
                errors.len()
            );
            let _ = tx.send(ToolEvent::Finished { summary, errors });
        });
    }

    fn resolve_organizer_root(&self) -> Option<PathBuf> {
        let trimmed = self.org_output_dir.trim();
        if trimmed.is_empty() {
            resolve_music_dir(self.default_music_dir.as_deref()).or_else(default_music_dir_path)
        } else {
            Some(expand_tilde(trimmed))
        }
    }

    fn build_organize_preview(&mut self, ctx: &egui::Context) {
        let Some(root) = self.resolve_organizer_root() else {
            gtk4::adw_toast(ctx, "Define uma pasta raiz de destino.");
            return;
        };
        let mut items = Vec::new();
        for path in self.org_files.iter().take(60) {
            let src_name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("ficheiro")
                .to_string();
            match read_track_metadata(path) {
                Ok(meta) => {
                    let dst = build_organized_destination(&meta, &root, &self.org_template);
                    let dst_rel = dst
                        .strip_prefix(&root)
                        .unwrap_or(&dst)
                        .display()
                        .to_string();
                    let note = if *path == dst {
                        Some("igual".to_string())
                    } else if dst.exists() && !self.org_overwrite {
                        Some("já existe — será ignorado".to_string())
                    } else if dst.exists() {
                        Some("será sobrescrito".to_string())
                    } else {
                        None
                    };
                    items.push(OrganizePreviewItem {
                        src_name,
                        dst_rel,
                        note,
                    });
                }
                Err(e) => items.push(OrganizePreviewItem {
                    src_name,
                    dst_rel: String::new(),
                    note: Some(format!("erro metadados: {e}")),
                }),
            }
        }
        self.org_preview = items;
        if self.org_files.len() > 60 {
            gtk4::adw_toast(
                ctx,
                &format!(
                    "A mostrar os primeiros 60 de {} ficheiros.",
                    self.org_files.len()
                ),
            );
        }
    }

    fn spawn_organize(&mut self, ctx: &egui::Context) {
        if self.tool_running || self.org_files.is_empty() {
            return;
        }
        let Some(root) = self.resolve_organizer_root() else {
            gtk4::adw_toast(ctx, "Define uma pasta raiz de destino.");
            return;
        };

        let files = self.org_files.clone();
        let total = files.len();
        let mode = self.org_mode;
        let template = self.org_template.clone();
        let overwrite = self.org_overwrite;
        let tx = self.tool_tx.clone();
        let cancel = self.tool_cancel.clone();
        cancel.store(false, Ordering::SeqCst);

        self.tool_running = true;
        self.tool_active_is_organizer = true;
        self.tool_done = 0;
        self.tool_total = total;
        self.tool_current_label = "A iniciar organização...".to_string();
        self.tool_last_summary = None;
        self.tool_last_errors.clear();

        thread::spawn(move || {
            let mut ok = 0_usize;
            let mut skipped = 0_usize;
            let mut errors = Vec::new();
            let mut cancelled = false;

            for (idx, src) in files.iter().enumerate() {
                if cancel.load(Ordering::SeqCst) {
                    cancelled = true;
                    break;
                }
                let label = src
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("ficheiro")
                    .to_string();
                let _ = tx.send(ToolEvent::Progress {
                    done: idx,
                    total,
                    current_index: idx,
                    current_label: label,
                });
                match read_track_metadata(src) {
                    Ok(meta) => {
                        let dst = build_organized_destination(&meta, &root, &template);
                        match copy_or_move_file(src, &dst, mode, overwrite) {
                            Ok(true) => ok += 1,
                            Ok(false) => skipped += 1,
                            Err(e) => errors.push(e),
                        }
                    }
                    Err(e) => errors.push(e),
                }
            }

            let action_lbl = match (mode, cancelled) {
                (OrganizeMode::Copy, false) => "Cópia concluída",
                (OrganizeMode::Copy, true) => "Cópia cancelada",
                (OrganizeMode::Move, false) => "Movimentação concluída",
                (OrganizeMode::Move, true) => "Movimentação cancelada",
            };
            let summary = format!(
                "{action_lbl}: {ok} processado(s), {skipped} ignorado(s), {} erro(s).",
                errors.len()
            );
            let _ = tx.send(ToolEvent::Finished { summary, errors });
        });
    }

    fn reinit_audio(&mut self, ctx: &egui::Context, preferred_id: Option<&str>) -> bool {
        if let Some(id) = preferred_id {
            self.selected_output_id = id.to_string();
            self.config_dirty = true;
        }
        self.audio_outputs = enumerate_audio_outputs();

        let was_playing = self
            .audio
            .as_ref()
            .map(|a| a.shared.is_playing.load(Ordering::Relaxed))
            .unwrap_or(false);
        let resume_pos = self
            .audio
            .as_ref()
            .map(|a| a.shared.position_secs())
            .unwrap_or(0.0);

        self.audio = None;

        match AudioEngine::start(
            Some(&self.selected_output_id),
            self.volume,
            self.preamp,
            self.balance,
            self.muted,
            self.smooth_fade,
        ) {
            Ok(engine) => {
                let label = engine.backend_label.clone();
                engine
                    .shared
                    .set_eq(self.eq_enabled, self.eq_preamp_db, &self.eq_bands);
                self.audio = Some(engine);
                self.audio_error = None;
                gtk4::adw_toast(ctx, &format!("Saída de áudio ativa: {label}"));

                if was_playing {
                    if let Some(idx) = self.current_index {
                        if resume_pos > 1.0 {
                            self.play_index_at(ctx, idx, resume_pos, false);
                        } else {
                            self.play_index_at(ctx, idx, 0.0, false);
                        }
                    }
                }
                true
            }
            Err(err) => {
                self.audio_error = Some(err.clone());
                gtk4::adw_toast(ctx, &err);
                false
            }
        }
    }

    fn spawn_open_files(&mut self) {
        if self.is_scanning {
            return;
        }
        self.is_scanning = true;
        let tx = self.lib_tx.clone();
        let initial_dir = resolve_music_dir(self.default_music_dir.as_deref());

        thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new()
                .set_title("Abrir Ficheiros de Áudio ou Listas")
                .add_filter(
                    "Áudio e Listas",
                    &[
                        "opus", "flac", "mp3", "ogg", "wav", "m4a", "aac", "m3u", "m3u8",
                    ],
                )
                .add_filter("Áudio Suportado", SUPPORTED_EXTENSIONS)
                .add_filter("Listas (.m3u, .m3u8)", &["m3u", "m3u8"]);
            if let Some(ref dir) = initial_dir {
                if dir.is_dir() {
                    dialog = dialog.set_directory(dir);
                }
            }
            let files = dialog.pick_files();

            let Some(paths) = files else {
                let _ = tx.send(LibraryEvent::Loaded {
                    tracks: Vec::new(),
                    errors: Vec::new(),
                });
                return;
            };

            let mut expanded = Vec::new();
            for path in paths {
                if is_m3u_playlist_file(&path) {
                    parse_m3u_file(&path, &mut expanded);
                } else if is_supported_audio_file(&path) {
                    expanded.push(path);
                }
            }

            let mut tracks = Vec::new();
            let mut errors = Vec::new();
            for path in expanded {
                match read_track_metadata(&path) {
                    Ok(t) => tracks.push(t),
                    Err(e) => errors.push(e),
                }
            }

            let _ = tx.send(LibraryEvent::Loaded { tracks, errors });
        });
    }

    fn spawn_import_m3u(&mut self) {
        if self.is_scanning {
            return;
        }
        self.is_scanning = true;
        let tx = self.lib_tx.clone();
        let initial_dir = resolve_music_dir(self.default_music_dir.as_deref());

        thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new()
                .set_title("Importar Lista .m3u / .m3u8")
                .add_filter("Listas M3U", &["m3u", "m3u8"]);
            if let Some(ref dir) = initial_dir {
                if dir.is_dir() {
                    dialog = dialog.set_directory(dir);
                }
            }
            let files = dialog.pick_files();

            let Some(paths) = files else {
                let _ = tx.send(LibraryEvent::Loaded {
                    tracks: Vec::new(),
                    errors: Vec::new(),
                });
                return;
            };

            let mut expanded = Vec::new();
            for p in paths {
                if is_m3u_playlist_file(&p) {
                    parse_m3u_file(&p, &mut expanded);
                }
            }

            let mut tracks = Vec::new();
            let mut errors = Vec::new();
            if expanded.is_empty() {
                errors.push("Nenhuma faixa válida encontrada na lista .m3u selecionada.".into());
            } else {
                for path in expanded {
                    match read_track_metadata(&path) {
                        Ok(t) => tracks.push(t),
                        Err(e) => errors.push(e),
                    }
                }
            }

            let _ = tx.send(LibraryEvent::Loaded { tracks, errors });
        });
    }

    fn spawn_export_m3u(&self, ctx: &egui::Context) {
        if self.playlist.is_empty() {
            gtk4::adw_toast(ctx, "A lista está vazia para exportar.");
            return;
        }
        let tx = self.lib_tx.clone();
        let snapshot: Vec<(String, String, f64, String)> = self
            .playlist
            .iter()
            .map(|t| {
                (
                    t.artist.clone(),
                    t.title.clone(),
                    t.duration_secs,
                    t.path.to_string_lossy().into_owned(),
                )
            })
            .collect();

        let initial_dir = resolve_music_dir(self.default_music_dir.as_deref());

        thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new()
                .set_title("Exportar Lista .m3u8")
                .add_filter("Lista M3U8", &["m3u8", "m3u"])
                .set_file_name("veludo_lista.m3u8");
            if let Some(ref dir) = initial_dir {
                if dir.is_dir() {
                    dialog = dialog.set_directory(dir);
                }
            }
            let Some(dest) = dialog.save_file() else {
                return;
            };

            let mut content = String::from("#EXTM3U\n");
            for (artist, title, dur, path_str) in snapshot {
                let secs = if dur > 0.0 { dur.round() as i64 } else { -1 };
                content.push_str(&format!("#EXTINF:{secs},{artist} - {title}\n{path_str}\n"));
            }

            match std::fs::write(&dest, content) {
                Ok(()) => {
                    let name = dest
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("lista.m3u8");
                    let _ = tx.send(LibraryEvent::Toast(format!("Lista exportada para {name}.")));
                }
                Err(err) => {
                    let _ = tx.send(LibraryEvent::Toast(format!(
                        "Erro ao exportar lista: {err}"
                    )));
                }
            }
        });
    }

    fn spawn_open_folder(&mut self) {
        if self.is_scanning {
            return;
        }
        self.is_scanning = true;
        let tx = self.lib_tx.clone();
        let initial_dir = resolve_music_dir(self.default_music_dir.as_deref());

        thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new().set_title("Abrir Pasta de Músicas");
            if let Some(ref dir) = initial_dir {
                if dir.is_dir() {
                    dialog = dialog.set_directory(dir);
                }
            }
            let folder = dialog.pick_folder();

            let Some(dir) = folder else {
                let _ = tx.send(LibraryEvent::Loaded {
                    tracks: Vec::new(),
                    errors: Vec::new(),
                });
                return;
            };

            let mut paths = Vec::new();
            collect_audio_files_recursive(&dir, &mut paths);

            let mut tracks = Vec::new();
            let mut errors = Vec::new();
            if paths.is_empty() {
                errors.push("Nenhuma música compatível encontrada na pasta selecionada.".into());
            } else {
                for path in paths {
                    match read_track_metadata(&path) {
                        Ok(t) => tracks.push(t),
                        Err(e) => errors.push(e),
                    }
                }
            }

            let _ = tx.send(LibraryEvent::Loaded { tracks, errors });
        });
    }

    fn collect_dropped_audio_paths(dropped: Vec<PathBuf>) -> Vec<PathBuf> {
        let mut file_paths = Vec::new();
        for p in dropped {
            if p.is_dir() {
                collect_audio_files_recursive(&p, &mut file_paths);
            } else if p.is_file() && is_m3u_playlist_file(&p) {
                parse_m3u_file(&p, &mut file_paths);
            } else if p.is_file() && is_supported_audio_file(&p) {
                file_paths.push(p);
            }
        }
        file_paths
    }

    fn spawn_drop_paths(&mut self, dropped: Vec<PathBuf>) {
        if dropped.is_empty() {
            return;
        }

        // Quando o Conversor está ativo (lista principal, sem conversão a correr
        // e sem resultado a mostrar), largar ficheiros/pastas adiciona-os à lista
        // do conversor em vez da fila de reprodução.
        let converter_accepts_drop = self.show_tools
            && self.tool_section == ToolSection::Converter
            && !self.tool_running
            && self.tool_last_summary.is_none();

        if converter_accepts_drop {
            let tx = self.tool_tx.clone();
            thread::spawn(move || {
                let paths = Self::collect_dropped_audio_paths(dropped);
                if paths.is_empty() {
                    return;
                }
                let infos = paths
                    .iter()
                    .map(|p| (p.clone(), probe_source_audio_info(p)))
                    .collect();
                let _ = tx.send(ToolEvent::FilesAdded {
                    for_organizer: false,
                    paths,
                    infos,
                });
            });
            return;
        }

        // Organizador: aceita drops na lista do organizador quando ativo.
        let organizer_accepts_drop =
            self.show_tools && self.tool_section == ToolSection::Organizer && !self.tool_running;

        if organizer_accepts_drop {
            let tx = self.tool_tx.clone();
            thread::spawn(move || {
                let paths = Self::collect_dropped_audio_paths(dropped);
                if paths.is_empty() {
                    return;
                }
                let _ = tx.send(ToolEvent::FilesAdded {
                    for_organizer: true,
                    paths,
                    infos: Vec::new(),
                });
            });
            return;
        }

        if self.is_scanning {
            return;
        }
        self.is_scanning = true;
        let tx = self.lib_tx.clone();

        thread::spawn(move || {
            let file_paths = Self::collect_dropped_audio_paths(dropped);

            let mut tracks = Vec::new();
            let mut errors = Vec::new();
            if file_paths.is_empty() {
                errors.push("Nenhum ficheiro de áudio compatível nos itens largados.".into());
            } else {
                for path in file_paths {
                    match read_track_metadata(&path) {
                        Ok(t) => tracks.push(t),
                        Err(e) => errors.push(e),
                    }
                }
            }

            let _ = tx.send(LibraryEvent::Loaded { tracks, errors });
        });
    }

    fn clear_playlist(&mut self, ctx: &egui::Context) {
        if let Some(ref audio) = self.audio {
            let _ = audio.cmd_tx.send(AudioCommand::Stop);
        }
        self.playlist.clear();
        self.current_index = None;
        self.history.clear();
        self.playback_generation += 1;
        self.active_sample_rate = None;
        self.active_channels = None;
        self.cover_texture = None;
        self.cover_accent = None;
        self.cover_track_path = None;
        self.scrubbing_secs = None;
        self.pending_resume_secs = None;
        self.playlist_dirty = true;
        self.config_dirty = true;
        gtk4::adw_toast(ctx, "Lista de reprodução limpa.");
    }

    fn load_cover_for_track(&mut self, ctx: &egui::Context, track: &Track) {
        if self.cover_track_path.as_ref() != Some(&track.path) {
            self.cover_track_path = Some(track.path.clone());
            if let Some((tex, avg)) = track.cover_bytes.as_deref().and_then(|bytes| {
                let key = format!("cover_{}", track.path.display());
                decode_cover_texture(ctx, bytes, &key)
            }) {
                self.cover_texture = Some(tex);
                self.cover_accent = Some(avg);
            } else {
                self.cover_texture = None;
                self.cover_accent = None;
            }
        }
    }

    fn select_track_without_play(&mut self, ctx: &egui::Context, idx: usize) {
        let Some(track) = self.playlist.get(idx).cloned() else {
            return;
        };
        self.current_index = Some(idx);
        self.scroll_to_active = true;
        self.config_dirty = true;
        self.load_cover_for_track(ctx, &track);
        self.sync_sound_params_to_engine();
    }

    fn move_track(&mut self, from: usize, to: usize) {
        if from >= self.playlist.len() || to >= self.playlist.len() || from == to {
            return;
        }
        let current_path = self
            .current_index
            .and_then(|i| self.playlist.get(i))
            .map(|t| t.path.clone());
        let item = self.playlist.remove(from);
        self.playlist.insert(to, item);
        if let Some(ref path) = current_path {
            self.current_index = self.playlist.iter().position(|t| &t.path == path);
        }
        self.history.clear();
        self.playlist_dirty = true;
    }

    fn play_track_next(&mut self, ctx: &egui::Context, idx: usize) {
        if idx >= self.playlist.len() {
            return;
        }
        let target = match self.current_index {
            Some(cur) if cur == idx => return,
            Some(cur) if idx < cur => cur,
            Some(cur) => (cur + 1).min(self.playlist.len() - 1),
            None => 0,
        };
        self.move_track(idx, target);
        gtk4::adw_toast(ctx, "Movida para tocar a seguir.");
    }

    fn remove_track(&mut self, ctx: &egui::Context, idx: usize) {
        if idx >= self.playlist.len() {
            return;
        }
        let removing_current = self.current_index == Some(idx);
        let was_playing = removing_current
            && self
                .audio
                .as_ref()
                .map(|a| a.shared.is_playing.load(Ordering::Relaxed))
                .unwrap_or(false);

        self.playlist.remove(idx);
        self.history.clear();
        self.playlist_dirty = true;
        self.config_dirty = true;

        if self.playlist.is_empty() {
            self.stop_playback();
            self.current_index = None;
            self.active_sample_rate = None;
            self.active_channels = None;
            self.cover_texture = None;
            self.cover_accent = None;
            self.cover_track_path = None;
            return;
        }

        if removing_current {
            self.pending_resume_secs = None;
            let next_idx = idx.min(self.playlist.len() - 1);
            if was_playing {
                self.current_index = None;
                self.play_index_at(ctx, next_idx, 0.0, false);
            } else {
                self.stop_playback();
                self.select_track_without_play(ctx, next_idx);
            }
        } else if let Some(cur) = self.current_index {
            if idx < cur {
                self.current_index = Some(cur - 1);
            }
        }
    }

    fn sort_playlist_by_title(&mut self, ctx: &egui::Context) {
        if self.playlist.len() <= 1 {
            return;
        }
        let current_path = self
            .current_index
            .and_then(|i| self.playlist.get(i))
            .map(|t| t.path.clone());
        self.playlist.sort_by(|a, b| {
            a.title
                .to_lowercase()
                .cmp(&b.title.to_lowercase())
                .then_with(|| a.artist.to_lowercase().cmp(&b.artist.to_lowercase()))
        });
        if let Some(ref path) = current_path {
            self.current_index = self.playlist.iter().position(|t| &t.path == path);
        }
        self.history.clear();
        self.playlist_dirty = true;
        gtk4::adw_toast(ctx, "Lista ordenada alfabeticamente (A-Z).");
    }

    fn shuffle_playlist_queue(&mut self, ctx: &egui::Context) {
        let len = self.playlist.len();
        if len <= 1 {
            return;
        }
        let current_path = self
            .current_index
            .and_then(|i| self.playlist.get(i))
            .map(|t| t.path.clone());
        for i in (1..len).rev() {
            let j = next_random_index(&mut self.rng_state, i + 1, None);
            self.playlist.swap(i, j);
        }
        if let Some(ref path) = current_path {
            self.current_index = self.playlist.iter().position(|t| &t.path == path);
        }
        self.history.clear();
        self.playlist_dirty = true;
        gtk4::adw_toast(ctx, "Ordem da fila baralhada.");
    }

    fn play_index(&mut self, ctx: &egui::Context, idx: usize) {
        self.play_index_at(ctx, idx, 0.0, true);
    }

    fn play_index_at(
        &mut self,
        ctx: &egui::Context,
        idx: usize,
        start_secs: f64,
        record_history: bool,
    ) {
        let Some(track) = self.playlist.get(idx).cloned() else {
            return;
        };

        if self.audio.is_none() && !self.reinit_audio(ctx, None) {
            return;
        }

        if record_history {
            if let Some(prev_idx) = self.current_index {
                if prev_idx != idx && self.history.last().copied() != Some(prev_idx) {
                    self.history.push(prev_idx);
                    if self.history.len() > 64 {
                        self.history.remove(0);
                    }
                }
            }
        }

        self.current_index = Some(idx);
        self.scroll_to_active = true;
        self.playback_generation += 1;
        self.scrubbing_secs = None;
        self.pending_resume_secs = None;
        let generation = self.playback_generation;

        self.load_cover_for_track(ctx, &track);
        self.sync_sound_params_to_engine();

        if let Some(ref audio) = self.audio {
            self.audio_error = None;
            let cmd = if start_secs > 0.15 {
                AudioCommand::LoadAndSeek {
                    path: track.path,
                    generation,
                    target_secs: start_secs,
                }
            } else {
                AudioCommand::LoadAndPlay {
                    path: track.path,
                    generation,
                }
            };
            if let Err(err) = audio.cmd_tx.send(cmd) {
                let msg = format!("Erro ao comunicar com o motor de áudio: {err}");
                self.audio_error = Some(msg.clone());
                gtk4::adw_toast(ctx, &msg);
            }
        }
    }

    fn seek_to_secs(&mut self, ctx: &egui::Context, target_secs: f64) {
        let Some(idx) = self.current_index else {
            return;
        };
        if self.audio.is_none() && !self.reinit_audio(ctx, None) {
            return;
        }
        let has_loaded = self
            .audio
            .as_ref()
            .map(|a| a.shared.has_active_decoder.load(Ordering::Acquire))
            .unwrap_or(false);

        if has_loaded {
            if let Some(ref audio) = self.audio {
                let _ = audio.cmd_tx.send(AudioCommand::Seek(target_secs));
            }
        } else {
            self.play_index_at(ctx, idx, target_secs, false);
        }
    }

    fn toggle_play_pause(&mut self, ctx: &egui::Context) {
        let Some(idx) = self.current_index else {
            if !self.playlist.is_empty() {
                self.play_index(ctx, 0);
            } else {
                gtk4::adw_toast(ctx, "Adiciona uma música primeiro para reproduzir.");
            }
            return;
        };

        if self.audio.is_none() {
            if self.reinit_audio(ctx, None) {
                let resume = self.pending_resume_secs.take().unwrap_or(0.0);
                self.play_index_at(ctx, idx, resume, false);
            }
            return;
        }

        let is_playing = self
            .audio
            .as_ref()
            .map(|a| a.shared.is_playing.load(Ordering::Relaxed))
            .unwrap_or(false);
        let has_decoder = self
            .audio
            .as_ref()
            .map(|a| a.shared.has_active_decoder.load(Ordering::Acquire))
            .unwrap_or(false);

        if is_playing {
            if let Some(ref audio) = self.audio {
                let _ = audio.cmd_tx.send(AudioCommand::Pause);
            }
            self.config_dirty = true;
        } else if !has_decoder {
            // Se estava parado, no fim da faixa ou a retomar sessão anterior, carrega no ponto guardado
            let resume = self.pending_resume_secs.take().unwrap_or(0.0);
            self.play_index_at(ctx, idx, resume, false);
        } else if let Some(ref audio) = self.audio {
            let _ = audio.cmd_tx.send(AudioCommand::Play);
        }
    }

    fn stop_playback(&mut self) {
        self.scrubbing_secs = None;
        self.pending_resume_secs = None;
        self.config_dirty = true;
        if let Some(ref audio) = self.audio {
            let _ = audio.cmd_tx.send(AudioCommand::Stop);
        }
    }

    fn play_next(&mut self, ctx: &egui::Context) {
        if self.playlist.is_empty() {
            return;
        }
        let next = if self.shuffle && self.playlist.len() > 1 {
            next_random_index(&mut self.rng_state, self.playlist.len(), self.current_index)
        } else {
            match self.current_index {
                Some(i) if i + 1 < self.playlist.len() => i + 1,
                _ => 0,
            }
        };
        self.play_index(ctx, next);
    }

    fn play_previous(&mut self, ctx: &egui::Context) {
        if self.playlist.is_empty() {
            return;
        }
        if let Some(ref audio) = self.audio {
            if audio.shared.position_secs() > 3.0 {
                let _ = audio.cmd_tx.send(AudioCommand::Seek(0.0));
                return;
            }
        }
        if let Some(prev_from_hist) = self.history.pop() {
            if prev_from_hist < self.playlist.len() {
                self.play_index_at(ctx, prev_from_hist, 0.0, false);
                return;
            }
        }
        let prev = match self.current_index {
            Some(0) | None => self.playlist.len() - 1,
            Some(i) => i - 1,
        };
        self.play_index_at(ctx, prev, 0.0, false);
    }

    fn poll_background_events(&mut self, ctx: &egui::Context) {
        if let Some(msg) = self.pending_toast.take() {
            gtk4::adw_toast(ctx, &msg);
        }

        while let Ok(evt) = self.lib_rx.try_recv() {
            match evt {
                LibraryEvent::Loaded { tracks, errors } => {
                    self.is_scanning = false;
                    let was_empty = self.playlist.is_empty();
                    let mut added = 0_usize;

                    for t in tracks {
                        if !self.playlist.iter().any(|existing| existing.path == t.path) {
                            self.playlist.push(t);
                            added += 1;
                        }
                    }

                    if added > 0 {
                        self.playlist_dirty = true;
                        let msg = if added == 1 {
                            "1 faixa adicionada à biblioteca.".to_string()
                        } else {
                            format!("{added} faixas adicionadas à biblioteca.")
                        };
                        gtk4::adw_toast(ctx, &msg);

                        if was_empty && !self.playlist.is_empty() {
                            if self.autoplay_on_add {
                                self.play_index(ctx, 0);
                            } else {
                                self.select_track_without_play(ctx, 0);
                            }
                        }
                    } else if let Some(first_err) = errors.first() {
                        gtk4::adw_toast(ctx, first_err);
                    }

                    if added > 0 && !errors.is_empty() {
                        gtk4::adw_toast(
                            ctx,
                            &format!(
                                "{} ficheiro(s) ignorado(s) por erro de leitura.",
                                errors.len()
                            ),
                        );
                    }
                }
                LibraryEvent::Restored {
                    tracks,
                    last_track_path,
                    last_position_secs,
                } => {
                    self.is_scanning = false;
                    let mut added = 0_usize;
                    for t in tracks {
                        if !self.playlist.iter().any(|existing| existing.path == t.path) {
                            self.playlist.push(t);
                            added += 1;
                        }
                    }
                    if added > 0 && self.current_index.is_none() {
                        let matched_saved = last_track_path.as_deref().and_then(|saved| {
                            self.playlist
                                .iter()
                                .position(|t| t.path.to_string_lossy() == saved)
                        });
                        let target_idx = matched_saved.unwrap_or(0);
                        let resume_secs = if matched_saved.is_some() && last_position_secs > 1.0 {
                            let dur = self.playlist[target_idx].duration_secs;
                            if dur <= 0.0 || last_position_secs < dur - 1.0 {
                                Some(last_position_secs)
                            } else {
                                None
                            }
                        } else {
                            None
                        };
                        if self.cli_play_on_restore {
                            self.cli_play_on_restore = false;
                            self.play_index_at(ctx, target_idx, resume_secs.unwrap_or(0.0), false);
                            self.scroll_to_active = true;
                        } else {
                            self.select_track_without_play(ctx, target_idx);
                            if let Some(pos) = resume_secs {
                                self.pending_resume_secs = Some(pos);
                            }
                        }
                    }
                }
                LibraryEvent::CliLoaded {
                    tracks,
                    errors,
                    auto_play,
                } => {
                    self.is_scanning = false;
                    let mut added = 0_usize;
                    let mut first_idx: Option<usize> = None;

                    for t in tracks {
                        if let Some(existing_idx) =
                            self.playlist.iter().position(|e| e.path == t.path)
                        {
                            if first_idx.is_none() {
                                first_idx = Some(existing_idx);
                            }
                        } else {
                            let idx = self.playlist.len();
                            self.playlist.push(t);
                            added += 1;
                            if first_idx.is_none() {
                                first_idx = Some(idx);
                            }
                        }
                    }

                    if added > 0 {
                        self.playlist_dirty = true;
                        let msg = if added == 1 {
                            "1 faixa aberta via linha de comandos.".to_string()
                        } else {
                            format!("{added} faixas abertas via linha de comandos.")
                        };
                        gtk4::adw_toast(ctx, &msg);
                    }

                    if let Some(idx) = first_idx {
                        if auto_play {
                            self.play_index(ctx, idx);
                            self.scroll_to_active = true;
                        } else if self.current_index.is_none() {
                            self.select_track_without_play(ctx, idx);
                            self.scroll_to_active = true;
                        }
                    } else if let Some(first_err) = errors.first() {
                        gtk4::adw_toast(ctx, first_err);
                    }

                    if first_idx.is_some() && !errors.is_empty() {
                        gtk4::adw_toast(
                            ctx,
                            &format!(
                                "{} item(ns) CLI ignorado(s) por erro ou formato.",
                                errors.len()
                            ),
                        );
                    }
                }
                LibraryEvent::PathPicked { target, path } => {
                    let s = path.to_string_lossy().into_owned();
                    match target {
                        PathTarget::ConfigDir => self.apply_config_dir(ctx, Some(s)),
                        PathTarget::EqPresets => self.apply_eq_presets_path(ctx, Some(s)),
                        PathTarget::Playlist => self.apply_playlist_path(ctx, Some(s)),
                        PathTarget::MusicDir => self.apply_music_dir(ctx, Some(s)),
                        PathTarget::ConverterOutputDir => {
                            if self.conv_prefs_open {
                                self.conv_prefs.output_dir = s;
                            } else {
                                self.conv_output_dir = s;
                                self.conv_preview.clear();
                            }
                        }
                        PathTarget::ConverterCoverImage => {
                            if self.conv_prefs_open {
                                self.conv_prefs.cover_path = s;
                            } else {
                                self.conv_cover_path = s;
                            }
                        }
                        PathTarget::OrganizerOutputDir => {
                            self.org_output_dir = s;
                            self.org_preview.clear();
                        }
                    }
                }
                LibraryEvent::Toast(msg) => {
                    gtk4::adw_toast(ctx, &msg);
                }
            }
        }

        let mut remote_cmds = Vec::new();
        while let Ok(cmd) = self.single_instance.rx.try_recv() {
            remote_cmds.push(cmd);
        }
        for cmd in remote_cmds {
            self.handle_remote_cli_command(ctx, cmd);
        }

        while let Ok(evt) = self.tool_rx.try_recv() {
            match evt {
                ToolEvent::FilesAdded {
                    for_organizer,
                    paths,
                    infos,
                } => {
                    if !for_organizer {
                        for (p, info) in infos {
                            self.conv_file_info.insert(p, info);
                        }
                    }
                    let target_list = if for_organizer {
                        &mut self.org_files
                    } else {
                        &mut self.conv_files
                    };
                    let mut added = 0_usize;
                    for p in paths {
                        if !target_list.contains(&p) {
                            target_list.push(p);
                            added += 1;
                        }
                    }
                    if for_organizer {
                        self.org_preview.clear();
                    } else {
                        self.conv_preview.clear();
                        self.refresh_detected_converter_cover();
                    }
                    if added > 0 {
                        gtk4::adw_toast(ctx, &format!("{added} ficheiro(s) adicionados."));
                    }
                }
                ToolEvent::Progress {
                    done,
                    total,
                    current_index,
                    current_label,
                } => {
                    self.tool_done = done;
                    self.tool_total = total;
                    self.tool_current_index = current_index;
                    self.tool_current_label = current_label;
                }
                ToolEvent::Finished { summary, errors } => {
                    self.tool_running = false;
                    self.tool_done = self.tool_total;
                    self.tool_current_label.clear();
                    self.tool_last_errors = errors;
                    gtk4::adw_toast(ctx, &summary);
                    self.tool_last_summary = Some(summary);
                }
            }
        }

        let mut finished_gen: Option<u64> = None;
        let mut audio_events = Vec::new();
        if let Some(ref audio) = self.audio {
            while let Ok(evt) = audio.evt_rx.try_recv() {
                audio_events.push(evt);
            }
        }

        for evt in audio_events {
            match evt {
                AudioEvent::TrackStarted {
                    generation,
                    sample_rate,
                    channels,
                } => {
                    if generation == self.playback_generation {
                        self.active_sample_rate = Some(sample_rate);
                        self.active_channels = Some(channels);
                        self.audio_error = None;
                    }
                }
                AudioEvent::TrackFinished { generation } => {
                    if generation == self.playback_generation {
                        finished_gen = Some(generation);
                    }
                }
                AudioEvent::Info(msg) => {
                    gtk4::adw_toast(ctx, &msg);
                }
                AudioEvent::Error(err) => {
                    self.audio_error = Some(err.clone());
                    gtk4::adw_toast(ctx, &err);
                }
            }
        }

        if finished_gen.is_some() {
            if self.sleep_after_track {
                self.sleep_after_track = false;
                if let Some(ref audio) = self.audio {
                    let _ = audio.cmd_tx.send(AudioCommand::Stop);
                }
                gtk4::adw_toast(
                    ctx,
                    "Temporizador de sono: reprodução terminada no fim da faixa.",
                );
                return;
            }
            if let Some(idx) = self.current_index {
                match self.repeat_mode {
                    RepeatMode::Track => {
                        self.play_index_at(ctx, idx, 0.0, false);
                    }
                    RepeatMode::Playlist => {
                        let next = if self.shuffle && self.playlist.len() > 1 {
                            next_random_index(&mut self.rng_state, self.playlist.len(), Some(idx))
                        } else if idx + 1 < self.playlist.len() {
                            idx + 1
                        } else {
                            0
                        };
                        self.play_index(ctx, next);
                    }
                    RepeatMode::Off => {
                        if self.shuffle && self.playlist.len() > 1 {
                            let next = next_random_index(
                                &mut self.rng_state,
                                self.playlist.len(),
                                Some(idx),
                            );
                            self.play_index(ctx, next);
                        } else if idx + 1 < self.playlist.len() {
                            self.play_index(ctx, idx + 1);
                        } else if let Some(ref audio) = self.audio {
                            let _ = audio.cmd_tx.send(AudioCommand::Stop);
                        }
                    }
                }
            }
        }
    }

    fn update_sleep_timer(&mut self, ctx: &egui::Context, is_playing: bool) -> Option<String> {
        if self.sleep_after_track {
            return Some("🌙 Fim da faixa".to_string());
        }
        let end = self.sleep_timer_end?;
        let now = Instant::now();
        if now >= end {
            self.sleep_timer_end = None;
            self.sleep_timer_total_secs = 0;
            if let Some(orig_vol) = self.sleep_pre_fade_vol.take() {
                self.volume = orig_vol;
            }
            if let Some(ref audio) = self.audio {
                let _ = audio.cmd_tx.send(AudioCommand::Pause);
            }
            self.sync_sound_params_to_engine();
            gtk4::adw_toast(ctx, "Temporizador de sono concluído. Reprodução pausada.");
            None
        } else {
            let rem = end.saturating_duration_since(now);
            let rem_secs_f = rem.as_secs_f32();
            if rem_secs_f <= 5.0 && is_playing {
                let orig_vol = *self.sleep_pre_fade_vol.get_or_insert(self.volume);
                let factor = (rem_secs_f / 5.0).clamp(0.0, 1.0);
                if let Some(ref audio) = self.audio {
                    audio.shared.set_volume(orig_vol * factor);
                }
            }
            let rem_ceil = rem.as_secs() + u64::from(rem.subsec_nanos() > 0);
            let mins = rem_ceil / 60;
            let secs = rem_ceil % 60;
            Some(format!("🌙 {mins:02}:{secs:02}"))
        }
    }

    fn handle_keyboard_shortcuts(
        &mut self,
        ctx: &egui::Context,
        current_track: Option<&Track>,
        has_loaded: bool,
        actions: &mut UiActions,
    ) {
        let mut kb_seek_delta = 0.0_f64;
        if !self.search_focused && !ctx.wants_keyboard_input() {
            ctx.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Space) {
                    actions.toggle_play = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::S) {
                    actions.stop = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::M) {
                    self.muted = !self.muted;
                    self.sync_sound_params_to_engine();
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::N) {
                    actions.next = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::P) {
                    actions.prev = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                    kb_seek_delta = -5.0;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                    kb_seek_delta = 5.0;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    self.sleep_pre_fade_vol = None;
                    self.muted = false;
                    self.volume = (self.volume + 0.05).min(1.0);
                    self.sync_sound_params_to_engine();
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    self.sleep_pre_fade_vol = None;
                    self.volume = (self.volume - 0.05).max(0.0);
                    self.sync_sound_params_to_engine();
                }
            });
        }

        ctx.input(|i| {
            if i.modifiers.command && i.key_pressed(egui::Key::O) {
                if i.modifiers.shift {
                    actions.open_folder = true;
                } else {
                    actions.open_files = true;
                }
            }
            if i.modifiers.command && i.key_pressed(egui::Key::Comma) {
                self.show_preferences = !self.show_preferences;
                if self.show_preferences {
                    self.show_tools = false;
                }
            }
            if i.modifiers.command && i.key_pressed(egui::Key::L) {
                self.show_preferences = false;
                self.show_tools = false;
                self.scroll_to_active = true;
            }
        });

        if (self.inspect_track_index.is_some() || self.show_preferences || self.show_tools)
            && !self.search_focused
            && !ctx.wants_keyboard_input()
            && !ctx.memory(|m| m.any_popup_open())
        {
            ctx.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                    if self.inspect_track_index.is_some() {
                        self.inspect_track_index = None;
                    } else if self.show_tools {
                        self.show_tools = false;
                    } else {
                        self.show_preferences = false;
                    }
                }
            });
        }

        if kb_seek_delta != 0.0 {
            if let Some(track) = current_track {
                let total = track.duration_secs.max(0.0);
                let cur = if has_loaded {
                    self.audio
                        .as_ref()
                        .map(|a| a.shared.position_secs())
                        .unwrap_or(0.0)
                } else {
                    self.pending_resume_secs.unwrap_or(0.0)
                };
                if kb_seek_delta > 0.0 && total > 0.5 && cur + kb_seek_delta >= total - 0.25 {
                    actions.next = true;
                } else {
                    let max_dur = if total > 0.5 { total - 0.25 } else { f64::MAX };
                    actions.seek_secs = Some((cur + kb_seek_delta).clamp(0.0, max_dur));
                }
            }
        }
    }

    fn apply_ui_actions(&mut self, ctx: &egui::Context, actions: UiActions) -> bool {
        if actions.exit {
            if self.remember_playlist {
                self.config_dirty = true;
            }
            self.flush_config_if_dirty();
            self.stop_playback();
            self.audio = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return true;
        }
        if actions.toggle_theme {
            self.theme_mode = if self.is_dark {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
            self.sync_theme_to_ctx(ctx);
            self.config_dirty = true;
        }
        if let Some(new_mode) = actions.set_theme_mode {
            self.theme_mode = new_mode;
            if new_mode == ThemeMode::System {
                let (detected, gsettings_ok) = detect_system_dark_mode(self.gsettings_supported);
                self.gsettings_supported = gsettings_ok;
                if let Some(sys_dark) = detected {
                    self.system_is_dark = sys_dark;
                }
                self.last_theme_poll = Instant::now();
            }
            self.sync_theme_to_ctx(ctx);
            self.config_dirty = true;
        }
        if let Some(new_accent_id) = actions.set_accent {
            let (canonical_id, _, accent_enum) = accent_preset_by_id(&new_accent_id);
            self.accent_id = canonical_id.to_string();
            self.gtk_cfg = self.gtk_cfg.clone().with_accent(accent_enum);
            self.gtk_cfg.apply_to_ctx(ctx);
            self.config_dirty = true;
        }
        if actions.reset_prefs {
            self.cancel_sleep_timer();
            self.theme_mode = ThemeMode::System;
            let (detected, gsettings_ok) = detect_system_dark_mode(self.gsettings_supported);
            self.gsettings_supported = gsettings_ok;
            self.system_is_dark = detected.unwrap_or(false);
            self.last_theme_poll = Instant::now();
            self.accent_id = "blue".to_string();
            self.sync_theme_to_ctx(ctx);
            self.volume = 0.85;
            self.preamp = 1.0;
            self.replaygain_enabled = true;
            self.balance = 0.0;
            self.muted = false;
            self.smooth_fade = true;
            self.eq_enabled = false;
            self.eq_preset_id = "flat".to_string();
            self.eq_preamp_db = 0.0;
            self.eq_bands = [0.0; EQ_BAND_COUNT];
            self.show_visualizer = true;
            self.autoplay_on_add = true;
            self.remember_playlist = true;
            self.adaptive_tint = true;
            self.repeat_mode = RepeatMode::Off;
            self.shuffle = false;
            self.config_dirty = true;
            self.playlist_dirty = true;
            self.sync_sound_params_to_engine();
            gtk4::adw_toast(ctx, "Predefinições repostas.");
        }
        if let Some(idx) = actions.inspect_index {
            self.inspect_track_index = Some(idx);
        }
        if actions.open_folder {
            self.spawn_open_folder();
        }
        if actions.open_files {
            self.spawn_open_files();
        }
        if actions.import_m3u {
            self.spawn_import_m3u();
        }
        if actions.export_m3u {
            self.spawn_export_m3u(ctx);
        }
        if let Some(target) = actions.pick_path {
            self.spawn_pick_path(target);
        }
        if actions.recheck_ffmpeg {
            self.ffmpeg_version = detect_ffmpeg_version();
        }
        if let Some(for_org) = actions.tool_use_playlist {
            self.tool_load_from_playlist(ctx, for_org);
        }
        if let Some(for_org) = actions.tool_pick_files {
            self.spawn_tool_pick_files(for_org);
        }
        if let Some(for_org) = actions.tool_pick_folder {
            self.spawn_tool_pick_folder(for_org);
        }
        if actions.preview_convert {
            self.build_convert_preview(ctx);
        }
        if actions.start_convert {
            self.spawn_convert(ctx);
        }
        if let Some(tab) = actions.open_conv_prefs {
            self.open_conv_prefs(tab);
        }
        if actions.apply_conv_prefs {
            self.apply_conv_prefs();
        }
        if actions.cancel_conv_prefs {
            self.cancel_conv_prefs();
        }
        if actions.preview_organize {
            self.build_organize_preview(ctx);
        }
        if actions.start_organize {
            self.spawn_organize(ctx);
        }
        if actions.cancel_tool {
            self.tool_cancel.store(true, Ordering::SeqCst);
            gtk4::adw_toast(ctx, "A cancelar operação após o ficheiro atual...");
        }
        if actions.sort_az {
            self.sort_playlist_by_title(ctx);
        }
        if actions.shuffle_queue {
            self.shuffle_playlist_queue(ctx);
        }
        if actions.clear_playlist {
            self.clear_playlist(ctx);
        }
        if let Some(next_idx) = actions.play_next_idx {
            self.play_track_next(ctx, next_idx);
        }
        if let Some((from, to)) = actions.move_track {
            self.move_track(from, to);
        }
        if let Some(rm_idx) = actions.remove_index {
            self.remove_track(ctx, rm_idx);
        }
        if let Some(new_id) = actions.switch_output {
            self.reinit_audio(ctx, Some(&new_id));
        } else if actions.reinit_audio {
            self.reinit_audio(ctx, None);
        }
        if actions.test_tone {
            if self.audio.is_none() {
                self.reinit_audio(ctx, None);
            }
            if let Some(ref audio) = self.audio {
                let _ = audio.cmd_tx.send(AudioCommand::PlayTestTone);
            }
        }
        if let Some(idx) = actions.select_index {
            self.play_index(ctx, idx);
        }
        if actions.toggle_play {
            self.toggle_play_pause(ctx);
        }
        if actions.stop {
            self.stop_playback();
        }
        if actions.prev {
            self.play_previous(ctx);
        }
        if actions.next {
            self.play_next(ctx);
        }
        if let Some(target_secs) = actions.seek_secs {
            self.seek_to_secs(ctx, target_secs);
        }
        false
    }
}

impl eframe::App for VeludoPlayerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background_events(ctx);

        if self.theme_mode == ThemeMode::System
            && self.last_theme_poll.elapsed() >= Duration::from_secs(3)
        {
            self.last_theme_poll = Instant::now();
            let (detected, gsettings_ok) = detect_system_dark_mode(self.gsettings_supported);
            self.gsettings_supported = gsettings_ok;
            if let Some(sys_dark) = detected {
                if sys_dark != self.system_is_dark || sys_dark != self.is_dark {
                    self.system_is_dark = sys_dark;
                    self.sync_theme_to_ctx(ctx);
                }
            }
        }

        // Suporte para arrastar e largar ficheiros ou pastas
        let dropped_paths: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped_paths.is_empty() {
            self.spawn_drop_paths(dropped_paths);
        }

        let is_playing = self
            .audio
            .as_ref()
            .map(|a| a.shared.is_playing.load(Ordering::Relaxed))
            .unwrap_or(false);
        let has_loaded = self
            .audio
            .as_ref()
            .map(|a| a.shared.has_active_decoder.load(Ordering::Relaxed))
            .unwrap_or(false);

        if is_playing || self.scrubbing_secs.is_some() {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.is_scanning || self.sleep_timer_end.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        let current_track = self
            .current_index
            .and_then(|idx| self.playlist.get(idx))
            .cloned();

        // Atualiza título dinâmico da janela no gestor de janelas / barra de tarefas
        let desired_window_title = if let Some(ref t) = current_track {
            let state_sym = if is_playing {
                "▶"
            } else if has_loaded {
                "⏸"
            } else {
                "⏹"
            };
            format!("{state_sym} {} — {} • Veludo", t.title, t.artist)
        } else {
            "Veludo".to_string()
        };
        if desired_window_title != self.last_window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(desired_window_title.clone()));
            self.last_window_title = desired_window_title;
        }

        let sleep_badge = self.update_sleep_timer(ctx, is_playing);
        let mut actions = UiActions::default();
        self.handle_keyboard_shortcuts(ctx, current_track.as_ref(), has_loaded, &mut actions);

        let is_hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());

        let header_title = current_track
            .as_ref()
            .map(|t| t.title.as_str())
            .unwrap_or("Veludo");
        let header_subtitle_owned = match (&current_track, &sleep_badge) {
            (Some(t), Some(badge)) => {
                let status = if is_playing {
                    "A reproduzir"
                } else if has_loaded {
                    "Em pausa"
                } else {
                    "Parado"
                };
                Some(format!("{status} • {} • {badge}", t.artist))
            }
            (Some(t), None) => {
                let status = if is_playing {
                    "A reproduzir"
                } else if has_loaded {
                    "Em pausa"
                } else {
                    "Parado"
                };
                Some(format!("{status} • {}", t.artist))
            }
            (None, Some(badge)) => Some(format!("Leitor de Música • {badge}")),
            (None, None) => None,
        };
        let header_subtitle = header_subtitle_owned
            .as_deref()
            .unwrap_or("Leitor de Música");

        let panel_border = if self.is_dark {
            egui::Color32::from_rgb(66, 66, 76)
        } else {
            egui::Color32::from_rgb(208, 213, 222)
        };
        let list_box_fill = if self.is_dark {
            egui::Color32::from_rgb(33, 33, 38)
        } else {
            egui::Color32::from_rgb(250, 251, 253)
        };
        let dock_fill = if self.is_dark {
            egui::Color32::from_rgb(29, 30, 36)
        } else {
            egui::Color32::from_rgb(252, 253, 255)
        };
        let dock_border = if self.is_dark {
            egui::Color32::from_rgb(82, 86, 100)
        } else {
            egui::Color32::from_rgb(184, 192, 206)
        };

        gtk4::adw_application_window(ctx, |ui| {
            gtk4::adw_header_bar(
                ui,
                header_title,
                Some(header_subtitle),
                |ui| {
                    if gtk4::gtk_button_flat(ui, "📁 Abrir Pasta").clicked() {
                        actions.open_folder = true;
                    }
                    if gtk4::gtk_button_flat(ui, "🎵 Abrir Ficheiros").clicked() {
                        actions.open_files = true;
                    }
                },
                |ui| {
                    let (theme_btn, theme_tooltip) = if self.is_dark {
                        (
                            "☀ Claro",
                            "Alternar para tema claro (Adwaita Light) — também em Preferências → Aparência → Tema",
                        )
                    } else {
                        (
                            "🌙 Escuro",
                            "Alternar para tema escuro (Adwaita Dark) — também em Preferências → Aparência → Tema",
                        )
                    };
                    if gtk4::gtk_button_flat(ui, theme_btn)
                        .on_hover_text(theme_tooltip)
                        .clicked()
                    {
                        actions.toggle_theme = true;
                    }
                },
            );

            let mut split = gtk4::AdwSplitView::begin(ui, 286.0);
            split.sidebar(|ui| {
                ui::sidebar::render(
                    ui,
                    self,
                    is_playing,
                    has_loaded,
                    panel_border,
                    list_box_fill,
                    &mut actions,
                );
            });

            split.content(|ui| {
                if !self.show_preferences && !self.show_tools && current_track.is_some() {
                    ui::player::render_adaptive_tint(ui, self);
                }

                if self.show_tools {
                    if self.tool_running {
                        ctx.request_repaint_after(Duration::from_millis(120));
                    }
                    ui::tools::render(ctx, ui, self, &mut actions);
                } else if self.show_preferences {
                    ui::preferences::render(
                        ctx,
                        ui,
                        self,
                        current_track.as_ref(),
                        has_loaded,
                        &mut actions,
                    );
                } else if let Some(ref track) = current_track {
                    ui::player::render_active_track(
                        ctx,
                        ui,
                        self,
                        track,
                        is_playing,
                        has_loaded,
                        dock_fill,
                        dock_border,
                        &mut actions,
                    );
                } else {
                    ui::player::render_empty_state(ui, dock_fill, dock_border, &mut actions);
                }
            });
        });

        if is_hovering_files {
            let target_label = if self.show_tools
                && self.tool_section == ToolSection::Converter
                && !self.tool_running
                && self.tool_last_summary.is_none()
            {
                "Larga aqui para adicionar à lista do Conversor"
            } else if self.show_tools
                && self.tool_section == ToolSection::Organizer
                && !self.tool_running
            {
                "Larga aqui para adicionar à lista do Organizador"
            } else {
                "Larga aqui os ficheiros ou pastas de áudio"
            };
            ui::widgets::render_drop_overlay(ctx, self.is_dark, target_label);
        }

        ui::widgets::render_track_details_window(ctx, self);

        if self.apply_ui_actions(ctx, actions) {
            return;
        }

        if (self.config_dirty || self.playlist_dirty) && !ctx.input(|i| i.pointer.any_down()) {
            self.flush_config_if_dirty();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.remember_playlist {
            self.config_dirty = true;
        }
        self.flush_config_if_dirty();
    }
}
