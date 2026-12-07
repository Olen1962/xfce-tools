use std::path::{Path, PathBuf};

use eframe::egui;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::PictureType;
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};

use crate::models::{SUPPORTED_EXTENSIONS, Track};

pub fn is_supported_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            let lower = ext.to_ascii_lowercase();
            SUPPORTED_EXTENSIONS.contains(&lower.as_str())
        })
        .unwrap_or(false)
}

pub fn collect_audio_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();

    for path in paths {
        if path.is_dir() {
            collect_audio_files_recursive(&path, out);
        } else if path.is_file() && is_supported_audio_file(&path) {
            out.push(path);
        }
    }
}

pub fn is_m3u_playlist_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            let lower = ext.to_ascii_lowercase();
            lower == "m3u" || lower == "m3u8"
        })
        .unwrap_or(false)
}

pub fn parse_m3u_file(m3u_path: &Path, out: &mut Vec<PathBuf>) {
    let Ok(bytes) = std::fs::read(m3u_path) else {
        return;
    };
    let text = String::from_utf8_lossy(&bytes);
    let base_dir = m3u_path.parent();
    for raw_line in text.lines() {
        let trimmed = raw_line.trim().trim_start_matches('\u{feff}');
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let candidate = PathBuf::from(trimmed);
        let resolved = if candidate.is_absolute() {
            candidate
        } else if let Some(dir) = base_dir {
            dir.join(candidate)
        } else {
            candidate
        };
        if resolved.is_file() && is_supported_audio_file(&resolved) {
            out.push(resolved);
        }
    }
}

fn parse_replaygain_db(raw: &str) -> Option<f32> {
    let cleaned = raw
        .trim()
        .trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != '-' && c != '+')
        .trim();
    let db: f32 = cleaned.parse().ok()?;
    if db.is_finite() {
        Some(db.clamp(-24.0, 18.0))
    } else {
        None
    }
}

fn find_folder_cover_bytes(audio_path: &Path) -> Option<Vec<u8>> {
    let dir = audio_path.parent()?;
    let entries = std::fs::read_dir(dir).ok()?;
    let mut best: Option<(u8, PathBuf)> = None;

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
        if !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp") {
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
            _ => continue,
        };
        if best.as_ref().map(|(bp, _)| priority < *bp).unwrap_or(true) {
            best = Some((priority, p));
        }
    }

    let (_, cover_path) = best?;
    let meta = std::fs::metadata(&cover_path).ok()?;
    if meta.len() > 12 * 1024 * 1024 {
        return None;
    }
    std::fs::read(&cover_path).ok()
}

pub fn read_track_metadata(path: &Path) -> Result<Track, String> {
    let file_stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Faixa sem título")
        .to_string();

    let format_label = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_uppercase())
        .unwrap_or_else(|| "ÁUDIO".to_string());

    let tagged_file = Probe::open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .guess_file_type()
        .map_err(|e| format!("{}: {e}", path.display()))?
        .read()
        .map_err(|e| format!("{}: {e}", path.display()))?;

    let props = tagged_file.properties();
    let duration_secs = props.duration().as_secs_f64();
    let bitrate_kbps = props.audio_bitrate().or_else(|| props.overall_bitrate());
    let tag = tagged_file
        .primary_tag()
        .or_else(|| tagged_file.first_tag());

    let title = tag
        .and_then(|t| t.title().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .unwrap_or(file_stem);

    let artist = tag
        .and_then(|t| t.artist().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Artista Desconhecido".to_string());

    let album = tag
        .and_then(|t| t.album().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Álbum Desconhecido".to_string());

    let file_size_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let year = tag.and_then(|t| t.year());
    let genre = tag
        .and_then(|t| t.genre().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty());
    let track_number = tag.and_then(|t| t.track());

    let replay_gain_db = tag.and_then(|t| {
        t.get(&ItemKey::ReplayGainTrackGain)
            .or_else(|| t.get(&ItemKey::ReplayGainAlbumGain))
            .and_then(|item| item.value().text())
            .and_then(parse_replaygain_db)
    });

    let cover_bytes = tag
        .and_then(|t| {
            t.pictures()
                .iter()
                .find(|p| p.pic_type() == PictureType::CoverFront)
                .or_else(|| t.pictures().first())
                .map(|p| p.data().to_vec())
        })
        .or_else(|| find_folder_cover_bytes(path));

    Ok(Track {
        path: path.to_path_buf(),
        title,
        artist,
        album,
        year,
        genre,
        track_number,
        file_size_bytes,
        duration_secs,
        bitrate_kbps,
        replay_gain_db,
        format_label,
        cover_bytes,
    })
}

pub fn decode_cover_texture(
    ctx: &egui::Context,
    bytes: &[u8],
    key: &str,
) -> Option<(egui::TextureHandle, egui::Color32)> {
    let img = image::load_from_memory(bytes).ok()?;
    let resized = img.thumbnail(512, 512);
    let rgba = resized.to_rgba8();

    let mut r_sum: u64 = 0;
    let mut g_sum: u64 = 0;
    let mut b_sum: u64 = 0;
    let mut count: u64 = 0;
    for px in rgba.pixels().step_by(16) {
        if px[3] > 32 {
            r_sum += px[0] as u64;
            g_sum += px[1] as u64;
            b_sum += px[2] as u64;
            count += 1;
        }
    }
    let avg_color = if count > 0 {
        egui::Color32::from_rgb(
            (r_sum / count) as u8,
            (g_sum / count) as u8,
            (b_sum / count) as u8,
        )
    } else {
        egui::Color32::from_rgb(53, 132, 228)
    };

    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_img =
        egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_flat_samples().as_slice());
    let handle = ctx.load_texture(key, color_img, egui::TextureOptions::LINEAR);
    Some((handle, avg_color))
}
