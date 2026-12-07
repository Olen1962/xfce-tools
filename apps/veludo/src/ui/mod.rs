pub mod player;
pub mod preferences;
pub mod sidebar;
pub mod tools;
pub mod widgets;

use crate::models::{ConverterPrefsTab, PathTarget, ThemeMode};

#[derive(Default)]
pub struct UiActions {
    pub open_folder: bool,
    pub open_files: bool,
    pub import_m3u: bool,
    pub export_m3u: bool,
    pub pick_path: Option<PathTarget>,
    pub recheck_ffmpeg: bool,
    /// `Some(false)` = Conversor, `Some(true)` = Organizador.
    pub tool_use_playlist: Option<bool>,
    pub tool_pick_files: Option<bool>,
    pub tool_pick_folder: Option<bool>,
    pub preview_convert: bool,
    pub start_convert: bool,
    pub open_conv_prefs: Option<ConverterPrefsTab>,
    pub apply_conv_prefs: bool,
    pub cancel_conv_prefs: bool,
    pub preview_organize: bool,
    pub start_organize: bool,
    pub cancel_tool: bool,
    pub toggle_theme: bool,
    pub set_theme_mode: Option<ThemeMode>,
    pub set_accent: Option<String>,
    pub clear_playlist: bool,
    pub sort_az: bool,
    pub shuffle_queue: bool,
    pub move_track: Option<(usize, usize)>,
    pub play_next_idx: Option<usize>,
    pub inspect_index: Option<usize>,
    pub remove_index: Option<usize>,
    pub select_index: Option<usize>,
    pub toggle_play: bool,
    pub stop: bool,
    pub prev: bool,
    pub next: bool,
    pub seek_secs: Option<f64>,
    pub switch_output: Option<String>,
    pub reinit_audio: bool,
    pub test_tone: bool,
    pub reset_prefs: bool,
    pub exit: bool,
}
