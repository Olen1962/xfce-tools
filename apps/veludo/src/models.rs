use std::path::PathBuf;

pub const SUPPORTED_EXTENSIONS: &[&str] = &["opus", "flac", "mp3", "ogg", "wav", "m4a", "aac"];

#[derive(Clone)]
pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub track_number: Option<u32>,
    pub file_size_bytes: u64,
    pub duration_secs: f64,
    pub bitrate_kbps: Option<u32>,
    pub replay_gain_db: Option<f32>,
    pub format_label: String,
    pub cover_bytes: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct AudioOutputOption {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RepeatMode {
    Off,
    Track,
    Playlist,
}

impl RepeatMode {
    pub fn next(self) -> Self {
        match self {
            RepeatMode::Off => RepeatMode::Playlist,
            RepeatMode::Playlist => RepeatMode::Track,
            RepeatMode::Track => RepeatMode::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RepeatMode::Off => "🔁 Sem Repetição",
            RepeatMode::Playlist => "🔁 Repetir Lista",
            RepeatMode::Track => "🔂 Repetir Faixa",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn from_str(val: &str) -> Option<Self> {
        match val.trim().to_ascii_lowercase().as_str() {
            "system" | "sistema" | "auto" => Some(Self::System),
            "light" | "claro" => Some(Self::Light),
            "dark" | "escuro" => Some(Self::Dark),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Sistema",
            Self::Light => "Claro",
            Self::Dark => "Escuro",
        }
    }

    pub fn resolve_is_dark(self, system_is_dark: bool) -> bool {
        match self {
            Self::System => system_is_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PrefSection {
    Appearance,
    Audio,
    Equalizer,
    SleepTimer,
    Library,
    Shortcuts,
}

impl PrefSection {
    pub const ALL: [Self; 6] = [
        Self::Appearance,
        Self::Audio,
        Self::Equalizer,
        Self::SleepTimer,
        Self::Library,
        Self::Shortcuts,
    ];

    pub fn sidebar_label(self) -> &'static str {
        match self {
            Self::Appearance => "☀ Aparência e Tema",
            Self::Audio => "🔊 Som e Áudio",
            Self::Equalizer => "🎵 Equalizador",
            Self::SleepTimer => "🌙 Temporizador de Sono",
            Self::Library => "📁 Biblioteca e Listas",
            Self::Shortcuts => "⚙ Atalhos de Teclado",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToolSection {
    Converter,
    Organizer,
}

impl ToolSection {
    pub const ALL: [Self; 2] = [Self::Converter, Self::Organizer];

    pub fn sidebar_label(self) -> &'static str {
        match self {
            Self::Converter => "⇄ Conversor de Áudio",
            Self::Organizer => "▤ Organizador de Biblioteca",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ConverterStep {
    FilesAndDest,
    FormatAndQuality,
    OrganizeAndCover,
    ReviewAndRun,
    Done,
}

impl ConverterStep {
    pub const ALL: [Self; 5] = [
        Self::FilesAndDest,
        Self::FormatAndQuality,
        Self::OrganizeAndCover,
        Self::ReviewAndRun,
        Self::Done,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::FilesAndDest => 0,
            Self::FormatAndQuality => 1,
            Self::OrganizeAndCover => 2,
            Self::ReviewAndRun => 3,
            Self::Done => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::FilesAndDest => "1. Origem",
            Self::FormatAndQuality => "2. Formato",
            Self::OrganizeAndCover => "3. Pastas e Capa",
            Self::ReviewAndRun => "4. Converter",
            Self::Done => "5. Resultado",
        }
    }
}

pub enum AudioCommand {
    LoadAndPlay { path: PathBuf, generation: u64 },
    LoadAndSeek { path: PathBuf, generation: u64, target_secs: f64 },
    Play,
    Pause,
    Stop,
    Seek(f64),
    PlayTestTone,
}

pub enum AudioEvent {
    TrackStarted {
        generation: u64,
        sample_rate: u32,
        channels: usize,
    },
    TrackFinished {
        generation: u64,
    },
    Info(String),
    Error(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PathTarget {
    ConfigDir,
    EqPresets,
    Playlist,
    MusicDir,
    ConverterOutputDir,
    ConverterCoverImage,
    OrganizerOutputDir,
}

#[derive(Clone)]
pub struct SourceAudioInfo {
    pub format_label: String,
    pub is_lossy: bool,
    pub bitrate_kbps: Option<u32>,
}

pub enum ToolEvent {
    FilesAdded {
        for_organizer: bool,
        paths: Vec<PathBuf>,
        infos: Vec<(PathBuf, SourceAudioInfo)>,
    },
    Progress {
        done: usize,
        total: usize,
        current_label: String,
    },
    Finished {
        summary: String,
        errors: Vec<String>,
    },
}

pub enum LibraryEvent {
    Loaded {
        tracks: Vec<Track>,
        errors: Vec<String>,
    },
    Restored {
        tracks: Vec<Track>,
        last_track_path: Option<String>,
        last_position_secs: f64,
    },
    CliLoaded {
        tracks: Vec<Track>,
        errors: Vec<String>,
        auto_play: bool,
    },
    PathPicked {
        target: PathTarget,
        path: PathBuf,
    },
    Toast(String),
}

pub fn format_time(secs: f64) -> String {
    let total = secs.max(0.0).floor() as u64;
    let mins = total / 60;
    let rem = total % 60;
    format!("{mins:02}:{rem:02}")
}

pub fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

pub fn next_random_index(rng_state: &mut u64, len: usize, current: Option<usize>) -> usize {
    if len <= 1 {
        return 0;
    }
    let mut x = *rng_state;
    if x == 0 {
        x = 0x9E37_79B9_7F4A_7C15;
    }
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *rng_state = x;

    let mut candidate = (x as usize) % len;
    if Some(candidate) == current {
        candidate = (candidate + 1) % len;
    }
    candidate
}
