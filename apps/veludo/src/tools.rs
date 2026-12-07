use std::path::{Path, PathBuf};
use std::process::Command;

use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::{Picture, PictureType};
use lofty::probe::Probe;
use lofty::tag::Tag;

use crate::models::{SourceAudioInfo, Track};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ConvertFormat {
    Opus,
    Flac,
    Mp3,
    OggVorbis,
    Aac,
    Wav,
}

impl ConvertFormat {
    pub const ALL: [Self; 6] = [
        Self::Opus,
        Self::Flac,
        Self::Mp3,
        Self::OggVorbis,
        Self::Aac,
        Self::Wav,
    ];

    pub fn ext(self) -> &'static str {
        match self {
            Self::Opus => "opus",
            Self::Flac => "flac",
            Self::Mp3 => "mp3",
            Self::OggVorbis => "ogg",
            Self::Aac => "m4a",
            Self::Wav => "wav",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Opus => "Opus (.opus)",
            Self::Flac => "FLAC (.flac) — sem perdas",
            Self::Mp3 => "MP3 (.mp3)",
            Self::OggVorbis => "OGG Vorbis (.ogg)",
            Self::Aac => "AAC (.m4a)",
            Self::Wav => "WAV (.wav) — sem compressão",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        let low = label.trim().to_ascii_lowercase();
        for &fmt in &Self::ALL {
            if fmt.label().to_ascii_lowercase() == low || fmt.ext() == low.trim() {
                return Some(fmt);
            }
        }
        None
    }

    pub fn is_lossy(self) -> bool {
        matches!(self, Self::Opus | Self::Mp3 | Self::OggVorbis | Self::Aac)
    }

    pub fn default_bitrate_kbps(self) -> u32 {
        match self {
            Self::Opus => 192,
            Self::Mp3 => 192,
            Self::OggVorbis => 192,
            Self::Aac => 192,
            Self::Flac | Self::Wav => 0,
        }
    }
}

pub const BITRATE_OPTIONS: &[u32] = &[64, 96, 128, 160, 192, 256, 320];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OrganizeMode {
    Copy,
    Move,
}

pub const ORGANIZE_TEMPLATES: &[(&str, &str)] = &[
    ("Álbum / N.º - Título", "{album}/{track} - {title}"),
    ("Álbum / Ficheiro original", "{album}/{file}"),
    (
        "Artista / Álbum / N.º - Título",
        "{artist}/{album}/{track} - {title}",
    ),
    (
        "Artista / Ano - Álbum / N.º - Título",
        "{artist}/{year} - {album}/{track} - {title}",
    ),
    ("Artista / Título", "{artist}/{title}"),
    (
        "Género / Artista / Álbum / N.º - Título",
        "{genre}/{artist}/{album}/{track} - {title}",
    ),
];

#[derive(Clone)]
pub struct OrganizePreviewItem {
    pub src_name: String,
    pub dst_rel: String,
    pub note: Option<String>,
}

pub fn detect_ffmpeg_version() -> Option<String> {
    let output = Command::new("ffmpeg").arg("-version").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let first = text.lines().next()?.trim();
    if first.is_empty() {
        None
    } else {
        Some(first.to_string())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum QualityWarningKind {
    /// Origem com perdas para destino sem perdas (ex: MP3 128k -> FLAC/WAV).
    LossyToLossless,
    /// Origem com perdas para bitrate superior (ex: MP3 128k -> Opus 192k).
    BitrateInflation,
}

#[derive(Clone)]
pub struct QualityWarning {
    pub kind: QualityWarningKind,
    pub file_name: String,
    pub detail: String,
    pub source_bitrate_kbps: Option<u32>,
}

fn is_lossy_extension(ext_lower: &str, bitrate_kbps: Option<u32>) -> bool {
    match ext_lower {
        "flac" | "wav" => false,
        // Ficheiros .m4a podem conter ALAC (sem perdas, tipicamente >= 550 kbps)
        "m4a" => bitrate_kbps.map(|br| br < 550).unwrap_or(true),
        "mp3" | "opus" | "ogg" | "aac" => true,
        _ => false,
    }
}

fn estimate_bitrate_kbps(file_size_bytes: u64, duration_secs: f64) -> Option<u32> {
    if file_size_bytes == 0 || duration_secs <= 1.0 {
        return None;
    }
    let kbps = ((file_size_bytes as f64 * 8.0) / duration_secs / 1000.0).round();
    if kbps.is_finite() && kbps >= 8.0 && kbps <= 10_000.0 {
        Some(kbps as u32)
    } else {
        None
    }
}

pub fn source_audio_info_from_track(track: &Track) -> SourceAudioInfo {
    let ext_lower = track
        .path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    let bitrate_kbps = track
        .bitrate_kbps
        .filter(|&b| b > 0)
        .or_else(|| estimate_bitrate_kbps(track.file_size_bytes, track.duration_secs));
    let is_lossy = is_lossy_extension(&ext_lower, bitrate_kbps);
    SourceAudioInfo {
        format_label: track.format_label.clone(),
        is_lossy,
        bitrate_kbps,
    }
}

pub fn probe_source_audio_info(path: &Path) -> SourceAudioInfo {
    let ext_lower = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    let format_label = if ext_lower.is_empty() {
        "ÁUDIO".to_string()
    } else {
        ext_lower.to_ascii_uppercase()
    };

    let file_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let mut bitrate_kbps: Option<u32> = None;

    if let Ok(probe) = Probe::open(path) {
        if let Ok(guessed) = probe.guess_file_type() {
            if let Ok(tagged) = guessed.read() {
                let props = tagged.properties();
                bitrate_kbps = props
                    .audio_bitrate()
                    .filter(|&b| b > 0)
                    .or_else(|| props.overall_bitrate().filter(|&b| b > 0))
                    .or_else(|| estimate_bitrate_kbps(file_size, props.duration().as_secs_f64()));
            }
        }
    }

    let is_lossy = is_lossy_extension(&ext_lower, bitrate_kbps);
    SourceAudioInfo {
        format_label,
        is_lossy,
        bitrate_kbps,
    }
}

pub fn format_source_quality_badge(info: &SourceAudioInfo) -> String {
    match info.bitrate_kbps {
        Some(br) if br > 0 => format!("{} • {}k", info.format_label, br),
        _ if !info.is_lossy => format!("{} • sem perdas", info.format_label),
        _ => info.format_label.clone(),
    }
}

pub fn evaluate_conversion_quality(
    path: &Path,
    info: &SourceAudioInfo,
    target_format: ConvertFormat,
    target_bitrate_kbps: u32,
) -> Option<QualityWarning> {
    if !info.is_lossy {
        return None;
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("ficheiro")
        .to_string();
    let target_name = target_format.ext().to_ascii_uppercase();

    if !target_format.is_lossy() {
        let src_desc = match info.bitrate_kbps {
            Some(br) if br > 0 => format!("{} {}k", info.format_label, br),
            _ => info.format_label.clone(),
        };
        return Some(QualityWarning {
            kind: QualityWarningKind::LossyToLossless,
            file_name,
            detail: format!("{src_desc} → {target_name} (sem perdas)"),
            source_bitrate_kbps: info.bitrate_kbps,
        });
    }

    if let Some(src_br) = info.bitrate_kbps.filter(|&b| b > 0) {
        // Margem de tolerância para pequenas variações de cabeçalhos VBR (ex: 125k -> 128k).
        let tolerance = (src_br / 10).max(8);
        if target_bitrate_kbps > src_br.saturating_add(tolerance) {
            return Some(QualityWarning {
                kind: QualityWarningKind::BitrateInflation,
                file_name,
                detail: format!(
                    "{} {}k → {} {}k",
                    info.format_label, src_br, target_name, target_bitrate_kbps
                ),
                source_bitrate_kbps: Some(src_br),
            });
        }
    }

    None
}

pub fn suggest_safe_bitrate_kbps(min_source_bitrate: u32) -> u32 {
    BITRATE_OPTIONS
        .iter()
        .copied()
        .rev()
        .find(|&br| br <= min_source_bitrate)
        .unwrap_or(BITRATE_OPTIONS[0])
}

pub fn build_convert_destination(
    src: &Path,
    output_dir: Option<&Path>,
    format: ConvertFormat,
) -> PathBuf {
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("faixa");
    let filename = format!("{stem}.{}", format.ext());
    match output_dir {
        Some(dir) => dir.join(filename),
        None => src
            .parent()
            .map(|p| p.join(&filename))
            .unwrap_or_else(|| PathBuf::from(filename)),
    }
}

/// Retorna `Ok(true)` se converteu, `Ok(false)` se ignorou por já existir ou ser igual à origem.
pub fn convert_file_with_ffmpeg(
    src: &Path,
    dst: &Path,
    format: ConvertFormat,
    bitrate_kbps: u32,
    flac_level: u8,
    overwrite: bool,
    preserve_metadata: bool,
) -> Result<bool, String> {
    if src == dst {
        return Ok(false);
    }
    if dst.exists() && !overwrite {
        return Ok(false);
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Erro ao criar pasta {}: {e}", parent.display()))?;
    }

    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
    cmd.arg(if overwrite { "-y" } else { "-n" });
    cmd.arg("-i").arg(src);
    cmd.args(["-map", "0:a:0"]);

    if preserve_metadata {
        cmd.args(["-map_metadata", "0"]);
        if matches!(
            format,
            ConvertFormat::Flac | ConvertFormat::Mp3 | ConvertFormat::Aac
        ) {
            cmd.args([
                "-map",
                "0:v:0?",
                "-c:v",
                "copy",
                "-disposition:v:0",
                "attached_pic",
            ]);
        }
    } else {
        cmd.args(["-map_metadata", "-1", "-vn"]);
    }

    let br_arg = format!("{}k", bitrate_kbps.clamp(32, 512));
    match format {
        ConvertFormat::Opus => {
            cmd.args(["-c:a", "libopus", "-b:a", &br_arg, "-vbr", "on"]);
        }
        ConvertFormat::Flac => {
            let lvl = flac_level.min(8).to_string();
            cmd.args(["-c:a", "flac", "-compression_level", &lvl]);
        }
        ConvertFormat::Mp3 => {
            cmd.args(["-c:a", "libmp3lame", "-b:a", &br_arg]);
        }
        ConvertFormat::OggVorbis => {
            cmd.args(["-c:a", "libvorbis", "-b:a", &br_arg]);
        }
        ConvertFormat::Aac => {
            cmd.args(["-c:a", "aac", "-b:a", &br_arg]);
        }
        ConvertFormat::Wav => {
            cmd.args(["-c:a", "pcm_s16le"]);
        }
    }

    cmd.arg(dst);

    let output = cmd
        .output()
        .map_err(|e| format!("Erro ao executar ffmpeg: {e}"))?;
    if output.status.success() {
        Ok(true)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let name = src
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("ficheiro");
        if stderr.is_empty() {
            Err(format!(
                "Falha ao converter '{name}' (código {:?}).",
                output.status.code()
            ))
        } else {
            Err(format!("'{name}': {stderr}"))
        }
    }
}

/// Procura a melhor imagem de capa na pasta do ficheiro de áudio original.
/// Prioriza `cover`, `folder`, `front`, `album`/`albumart`/`artwork`, `thumb`,
/// e como último recurso usa a primeira imagem encontrada na pasta (até 16 MB).
pub fn find_cover_image_in_folder(audio_path: &Path) -> Option<PathBuf> {
    let dir = audio_path.parent()?;
    let entries = std::fs::read_dir(dir).ok()?;
    let mut best: Option<(u8, String, PathBuf)> = None;

    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(
            ext.as_str(),
            "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif"
        ) {
            continue;
        }
        let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        if size == 0 || size > 16 * 1024 * 1024 {
            continue;
        }
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        let priority = match stem.as_str() {
            "cover" => 0_u8,
            "folder" => 1,
            "front" => 2,
            "album" | "albumart" | "artwork" => 3,
            "thumb" => 4,
            _ => 5,
        };
        let is_better = match best {
            None => true,
            Some((bp, ref bstem, _)) => priority < bp || (priority == bp && stem < *bstem),
        };
        if is_better {
            best = Some((priority, stem, p));
        }
    }

    best.map(|(_, _, p)| p)
}

/// Embute a imagem de capa no ficheiro de áudio convertido via `lofty`
/// (suporta Opus, OGG Vorbis, FLAC, MP3 e M4A/AAC; ignora WAV).
pub fn embed_cover_into_audio(
    audio_dst: &Path,
    cover_path: &Path,
    format: ConvertFormat,
) -> Result<(), String> {
    if format == ConvertFormat::Wav {
        return Ok(());
    }
    let mut file = std::fs::File::open(cover_path)
        .map_err(|e| format!("Capa '{}': {e}", cover_path.display()))?;
    let mut picture = Picture::from_reader(&mut file)
        .map_err(|e| format!("Imagem de capa inválida '{}': {e}", cover_path.display()))?;
    picture.set_pic_type(PictureType::CoverFront);

    let mut tagged = Probe::open(audio_dst)
        .map_err(|e| format!("Abrir '{}' para capa: {e}", audio_dst.display()))?
        .guess_file_type()
        .map_err(|e| format!("Tipo de '{}': {e}", audio_dst.display()))?
        .read()
        .map_err(|e| format!("Ler tags de '{}': {e}", audio_dst.display()))?;

    let tag = match tagged.primary_tag_mut() {
        Some(t) => t,
        None => {
            let tag_type = tagged.primary_tag_type();
            tagged.insert_tag(Tag::new(tag_type));
            tagged
                .primary_tag_mut()
                .ok_or_else(|| format!("Sem suporte de tags em '{}'", audio_dst.display()))?
        }
    };

    tag.remove_picture_type(PictureType::CoverFront);
    tag.push_picture(picture);

    tagged
        .save_to_path(audio_dst, WriteOptions::default())
        .map_err(|e| format!("Gravar capa em '{}': {e}", audio_dst.display()))?;
    Ok(())
}

/// Copia o ficheiro da imagem de capa para a pasta do ficheiro de áudio convertido.
/// Retorna `Ok(true)` se copiou, `Ok(false)` se já existia ou era o mesmo ficheiro.
pub fn copy_cover_to_dest_folder(
    cover_src: &Path,
    audio_dst: &Path,
    overwrite: bool,
) -> Result<bool, String> {
    let Some(dst_dir) = audio_dst.parent() else {
        return Ok(false);
    };
    let file_name = cover_src
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("cover.jpg");
    let cover_dst = dst_dir.join(file_name);
    if cover_src == cover_dst {
        return Ok(false);
    }
    if cover_dst.exists() && !overwrite {
        return Ok(false);
    }
    std::fs::create_dir_all(dst_dir)
        .map_err(|e| format!("Criar pasta '{}': {e}", dst_dir.display()))?;
    std::fs::copy(cover_src, &cover_dst)
        .map_err(|e| format!("Copiar capa para '{}': {e}", cover_dst.display()))?;
    Ok(true)
}

pub fn sanitize_path_component(raw: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || ch.is_control() {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    let trimmed = out.trim().trim_matches('.');
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn build_organized_destination(track: &Track, dest_root: &Path, template: &str) -> PathBuf {
    build_organized_destination_with_ext(track, dest_root, template, None)
}

pub fn build_organized_destination_with_ext(
    track: &Track,
    dest_root: &Path,
    template: &str,
    ext_override: Option<&str>,
) -> PathBuf {
    let artist = sanitize_path_component(&track.artist, "Artista Desconhecido");
    let album = sanitize_path_component(&track.album, "Álbum Desconhecido");
    let title = sanitize_path_component(&track.title, "Sem Título");
    let raw_stem = track
        .path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&title);
    let file_stem = sanitize_path_component(raw_stem, &title);
    let year = track
        .year
        .map(|y| y.to_string())
        .unwrap_or_else(|| "0000".to_string());
    let genre = track
        .genre
        .as_deref()
        .map(|g| sanitize_path_component(g, "Sem Género"))
        .unwrap_or_else(|| "Sem Género".to_string());
    let track_no = track
        .track_number
        .map(|n| format!("{n:02}"))
        .unwrap_or_else(|| "00".to_string());

    let effective_tpl = if template.trim().is_empty() {
        "{album}/{track} - {title}"
    } else {
        template.trim()
    };

    let ext = ext_override.filter(|e| !e.is_empty()).unwrap_or_else(|| {
        track
            .path
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| !e.is_empty())
            .unwrap_or("audio")
    });

    let mut rel = PathBuf::new();
    let segments: Vec<&str> = effective_tpl
        .split(['/', '\\'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();

    if segments.is_empty() {
        rel.push(format!("{title}.{ext}"));
        return dest_root.join(rel);
    }

    let last_idx = segments.len() - 1;
    for (idx, seg) in segments.into_iter().enumerate() {
        let replaced = seg
            .replace("{artist}", &artist)
            .replace("{album}", &album)
            .replace("{title}", &title)
            .replace("{file}", &file_stem)
            .replace("{year}", &year)
            .replace("{genre}", &genre)
            .replace("{track}", &track_no);
        let clean =
            sanitize_path_component(&replaced, if idx == last_idx { &title } else { "Pasta" });
        if idx == last_idx {
            rel.push(format!("{clean}.{ext}"));
        } else {
            rel.push(clean);
        }
    }

    dest_root.join(rel)
}

/// Retorna `Ok(true)` se copiou/moveu, `Ok(false)` se ignorou por já existir ou ser o mesmo caminho.
pub fn copy_or_move_file(
    src: &Path,
    dst: &Path,
    mode: OrganizeMode,
    overwrite: bool,
) -> Result<bool, String> {
    if src == dst {
        return Ok(false);
    }
    if dst.exists() && !overwrite {
        return Ok(false);
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Erro ao criar pasta {}: {e}", parent.display()))?;
    }

    match mode {
        OrganizeMode::Copy => {
            std::fs::copy(src, dst)
                .map_err(|e| format!("Erro ao copiar '{}': {e}", src.display()))?;
        }
        OrganizeMode::Move => {
            if let Err(_rename_err) = std::fs::rename(src, dst) {
                // Fallback seguro quando origem e destino estão em discos/sistemas de ficheiros diferentes
                std::fs::copy(src, dst)
                    .map_err(|e| format!("Erro ao mover (cópia) '{}': {e}", src.display()))?;
                std::fs::remove_file(src).map_err(|e| {
                    format!(
                        "Copiado para '{}', mas falhou ao remover original: {e}",
                        dst.display()
                    )
                })?;
            }
        }
    }

    Ok(true)
}
