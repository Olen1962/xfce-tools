use std::sync::atomic::Ordering;

use super::AudioSharedState;

pub const EQ_BAND_COUNT: usize = 10;

pub const EQ_BAND_FREQS: [f32; EQ_BAND_COUNT] = [
    31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

pub const EQ_BAND_LABELS: [&str; EQ_BAND_COUNT] = [
    "31 Hz", "62 Hz", "125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz", "16 kHz",
];

pub const DEFAULT_EQ_PRESETS_INI: &str = include_str!("eq_presets.ini");

pub const SPECTRUM_BARS: usize = 20;
const SPECTRUM_WIN: usize = 512;

#[derive(Debug, Clone)]
pub struct EqPreset {
    pub id: String,
    pub name: String,
    pub preamp_db: f32,
    pub bands: [f32; EQ_BAND_COUNT],
}

pub fn slugify_preset_id(name: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = true;
    for ch in name.trim().chars() {
        let mapped = match ch.to_ascii_lowercase() {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c if c.is_ascii_alphanumeric() => c,
            _ => '_',
        };
        if mapped == '_' {
            if !prev_sep && !out.is_empty() {
                out.push('_');
                prev_sep = true;
            }
        } else {
            out.push(mapped);
            prev_sep = false;
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() || trimmed == "custom" {
        "meu_preset".to_string()
    } else {
        trimmed
    }
}

pub fn serialize_eq_presets_ini(presets: &[EqPreset]) -> String {
    let mut out = String::from(
        "# Predefinições do Equalizador de 10 Bandas — Veludo\n\
         # Frequências (Hz): 31, 62, 125, 250, 500, 1k, 2k, 4k, 8k, 16k\n\
         # Valores em dB no intervalo [-12.0, +12.0], separados por vírgulas.\n\
         # Campo opcional: preamp = ganho em dB no intervalo [-6.0, +6.0].\n\
         # Podes editar os valores ou adicionar novas secções [id_unico] abaixo.\n\n",
    );
    for preset in presets {
        let safe_id = preset.id.replace(['\r', '\n', '[', ']'], "");
        let safe_name = preset.name.replace(['\r', '\n'], "");
        if safe_id.is_empty() || safe_id.eq_ignore_ascii_case("custom") {
            continue;
        }
        let bands_str = preset
            .bands
            .iter()
            .map(|v| format!("{:.1}", v.clamp(-12.0, 12.0)))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!("[{safe_id}]\n"));
        out.push_str(&format!("name = {safe_name}\n"));
        if preset.preamp_db.abs() >= 0.05 {
            out.push_str(&format!(
                "preamp = {:.1}\n",
                preset.preamp_db.clamp(-6.0, 6.0)
            ));
        }
        out.push_str(&format!("bands = {bands_str}\n\n"));
    }
    out
}

pub fn parse_eq_bands_csv(raw: &str) -> Option<[f32; EQ_BAND_COUNT]> {
    let vals: Vec<f32> = raw
        .split(',')
        .filter_map(|p| p.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(-12.0, 12.0))
        .collect();

    if vals.len() >= EQ_BAND_COUNT {
        let mut out = [0.0_f32; EQ_BAND_COUNT];
        out.copy_from_slice(&vals[..EQ_BAND_COUNT]);
        return Some(out);
    }

    // Compatibilidade com ficheiros antigos de 5 bandas (60, 230, 910, 3600, 14000 Hz)
    if vals.len() == 5 {
        return Some([
            vals[0],
            vals[0],
            (vals[0] + vals[1]) * 0.5,
            vals[1],
            (vals[1] + vals[2]) * 0.5,
            vals[2],
            (vals[2] + vals[3]) * 0.5,
            vals[3],
            (vals[3] + vals[4]) * 0.5,
            vals[4],
        ]);
    }

    None
}

pub fn parse_eq_presets_ini(raw: &str) -> Vec<EqPreset> {
    let mut presets = Vec::new();
    let mut cur_id: Option<String> = None;
    let mut cur_name: Option<String> = None;
    let mut cur_preamp: f32 = 0.0;
    let mut cur_bands: Option<[f32; EQ_BAND_COUNT]> = None;

    let flush = |presets: &mut Vec<EqPreset>,
                 id: &mut Option<String>,
                 name: &mut Option<String>,
                 preamp: &mut f32,
                 bands: &mut Option<[f32; EQ_BAND_COUNT]>| {
        if let (Some(pid), Some(pbands)) = (id.take(), bands.take()) {
            let pname = name.take().unwrap_or_else(|| pid.clone());
            if !pid.eq_ignore_ascii_case("custom") {
                presets.push(EqPreset {
                    id: pid,
                    name: pname,
                    preamp_db: (*preamp).clamp(-6.0, 6.0),
                    bands: pbands,
                });
            }
        } else {
            *id = None;
            *name = None;
            *bands = None;
        }
        *preamp = 0.0;
    };

    for line in raw.lines() {
        let trimmed = line.trim().trim_start_matches('\u{feff}');
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            flush(
                &mut presets,
                &mut cur_id,
                &mut cur_name,
                &mut cur_preamp,
                &mut cur_bands,
            );
            let sec = trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase();
            if !sec.is_empty() {
                cur_id = Some(sec);
            }
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "name" | "nome" => {
                    if !val.is_empty() {
                        cur_name = Some(val.to_string());
                    }
                }
                "preamp" | "pre_ganho" | "gain" => {
                    if let Ok(db) = val.parse::<f32>() {
                        if db.is_finite() {
                            cur_preamp = db.clamp(-6.0, 6.0);
                        }
                    }
                }
                "bands" | "bandas" => {
                    if let Some(parsed) = parse_eq_bands_csv(val) {
                        cur_bands = Some(parsed);
                    }
                }
                _ => {}
            }
        }
    }
    flush(
        &mut presets,
        &mut cur_id,
        &mut cur_name,
        &mut cur_preamp,
        &mut cur_bands,
    );

    if presets.is_empty() {
        presets.push(EqPreset {
            id: "flat".to_string(),
            name: "Plano".to_string(),
            preamp_db: 0.0,
            bands: [0.0; EQ_BAND_COUNT],
        });
    }
    presets
}

pub fn default_eq_presets() -> Vec<EqPreset> {
    parse_eq_presets_ini(DEFAULT_EQ_PRESETS_INI)
}

pub fn normalize_preset_id(id: &str) -> &str {
    match id.trim() {
        "bass" => "bass_boost",
        "voice" => "vocal",
        other => other,
    }
}

pub fn find_eq_preset<'a>(presets: &'a [EqPreset], id: &str) -> Option<&'a EqPreset> {
    let norm = normalize_preset_id(id);
    presets.iter().find(|p| p.id.eq_ignore_ascii_case(norm))
}

pub fn eq_preset_display_name<'a>(presets: &'a [EqPreset], id: &str) -> &'a str {
    if id.eq_ignore_ascii_case("custom") {
        return "Personalizado";
    }
    find_eq_preset(presets, id)
        .map(|p| p.name.as_str())
        .unwrap_or("Personalizado")
}

pub fn detect_eq_preset_id(
    presets: &[EqPreset],
    bands: &[f32; EQ_BAND_COUNT],
    preamp_db: f32,
) -> String {
    for preset in presets {
        let preamp_match = (preset.preamp_db - preamp_db).abs() < 0.15;
        let bands_match = bands
            .iter()
            .zip(preset.bands.iter())
            .all(|(a, b)| (a - b).abs() < 0.15);
        if preamp_match && bands_match {
            return preset.id.clone();
        }
    }
    "custom".to_string()
}

#[inline]
pub fn shape_audio_sample(sample: f32, gain: f32) -> f32 {
    let x = sample * gain;
    let ax = x.abs();
    if ax <= 0.85 {
        x
    } else {
        x.signum() * (0.85 + 0.15 * ((ax - 0.85) / 0.15).tanh())
    }
}

#[derive(Clone, Copy)]
struct BiquadFilter {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
    bypass: bool,
}

impl Default for BiquadFilter {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
            bypass: true,
        }
    }
}

impl BiquadFilter {
    fn update_peaking(&mut self, freq: f32, q: f32, gain_db: f32, sample_rate: f32) {
        if gain_db.abs() < 0.05 || freq >= sample_rate * 0.46 {
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            self.a1 = 0.0;
            self.a2 = 0.0;
            self.z1 = 0.0;
            self.z2 = 0.0;
            self.bypass = true;
            return;
        }
        let sr = sample_rate.max(8_000.0);
        let a = 10.0_f32.powf(gain_db.clamp(-12.0, 12.0) / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * (freq / sr);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.2));

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;
        let inv_a0 = 1.0 / a0;

        self.b0 = b0 * inv_a0;
        self.b1 = b1 * inv_a0;
        self.b2 = b2 * inv_a0;
        self.a1 = a1 * inv_a0;
        self.a2 = a2 * inv_a0;
        self.bypass = false;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        if self.bypass {
            return x;
        }
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        if !y.is_finite() {
            self.z1 = 0.0;
            self.z2 = 0.0;
            return x;
        }
        y
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

pub struct EqProcessor {
    bands: [[BiquadFilter; EQ_BAND_COUNT]; 8],
    sample_rate: f32,
    enabled: bool,
    preamp_gain: f32,
    last_gen: u64,
}

impl EqProcessor {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            bands: [[BiquadFilter::default(); EQ_BAND_COUNT]; 8],
            sample_rate: sample_rate.max(8_000) as f32,
            enabled: false,
            preamp_gain: 1.0,
            last_gen: 0,
        }
    }

    pub fn sync(&mut self, shared: &AudioSharedState) {
        let eq_gen = shared.eq_generation.load(Ordering::Acquire);
        if eq_gen == self.last_gen {
            return;
        }
        self.last_gen = eq_gen;
        self.enabled = shared.eq_enabled.load(Ordering::Relaxed);
        let preamp_db = f32::from_bits(shared.eq_preamp_bits.load(Ordering::Relaxed));
        self.preamp_gain = 10.0_f32.powf(preamp_db.clamp(-6.0, 6.0) / 20.0);
        for band_idx in 0..EQ_BAND_COUNT {
            let db = f32::from_bits(shared.eq_bands_bits[band_idx].load(Ordering::Relaxed));
            let freq = EQ_BAND_FREQS[band_idx];
            for ch in 0..8 {
                self.bands[ch][band_idx].update_peaking(freq, 1.41, db, self.sample_rate);
            }
        }
    }

    pub fn reset(&mut self) {
        for ch in 0..8 {
            for band in 0..EQ_BAND_COUNT {
                self.bands[ch][band].reset();
            }
        }
    }

    #[inline]
    pub fn process(&mut self, ch_idx: usize, mut s: f32) -> f32 {
        if !self.enabled || ch_idx >= 8 {
            return s;
        }
        s *= self.preamp_gain;
        for band in &mut self.bands[ch_idx] {
            s = band.process(s);
        }
        s
    }
}

pub struct SpectrumAnalyzer {
    ring: [f32; SPECTRUM_WIN],
    hann: [f32; SPECTRUM_WIN],
    coeffs: [f32; SPECTRUM_BARS],
    pos: usize,
    levels: [f32; SPECTRUM_BARS],
}

impl SpectrumAnalyzer {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(8_000) as f32;
        let mut hann = [0.0_f32; SPECTRUM_WIN];
        for (i, w) in hann.iter_mut().enumerate() {
            let phase = (2.0 * std::f32::consts::PI * i as f32) / (SPECTRUM_WIN - 1) as f32;
            *w = 0.5 * (1.0 - phase.cos());
        }
        let mut coeffs = [0.0_f32; SPECTRUM_BARS];
        for (b, coeff) in coeffs.iter_mut().enumerate() {
            let t = b as f32 / (SPECTRUM_BARS - 1) as f32;
            let freq = (55.0_f32 * (14_000.0_f32 / 55.0_f32).powf(t)).min(sr * 0.46);
            let omega = 2.0 * std::f32::consts::PI * freq / sr;
            *coeff = 2.0 * omega.cos();
        }
        Self {
            ring: [0.0; SPECTRUM_WIN],
            hann,
            coeffs,
            pos: 0,
            levels: [0.0; SPECTRUM_BARS],
        }
    }

    #[inline]
    pub fn push_mono(&mut self, sample: f32, shared: &AudioSharedState) {
        self.ring[self.pos] = sample;
        self.pos += 1;
        if self.pos < SPECTRUM_WIN {
            return;
        }
        self.pos = 0;

        for b in 0..SPECTRUM_BARS {
            let coeff = self.coeffs[b];
            let mut s1 = 0.0_f32;
            let mut s2 = 0.0_f32;
            for i in 0..SPECTRUM_WIN {
                let x = self.ring[i] * self.hann[i];
                let s0 = x + coeff * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            let power = (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0);
            let mag = power.sqrt() / 128.0;
            let db = 20.0 * (mag + 1e-5_f32).log10();
            let tilt = 0.85 + 0.35 * (b as f32 / (SPECTRUM_BARS - 1) as f32);
            let target = (((db + 54.0) / 50.0) * tilt).clamp(0.0, 1.0);
            let alpha = if target > self.levels[b] { 0.65 } else { 0.32 };
            self.levels[b] += (target - self.levels[b]) * alpha;
            shared.spectrum_bits[b].store(self.levels[b].to_bits(), Ordering::Relaxed);
        }
    }

    pub fn reset(&mut self, shared: &AudioSharedState) {
        self.ring = [0.0; SPECTRUM_WIN];
        self.pos = 0;
        self.levels = [0.0; SPECTRUM_BARS];
        shared.clear_spectrum();
    }
}
