use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::io::AsRawFd;
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

use ringbuf::traits::{Consumer, Observer};

use crate::models::AudioEvent;

use super::dsp::{shape_audio_sample, EqProcessor, SpectrumAnalyzer};
use super::AudioSharedState;

const SNDCTL_DSP_SPEED: libc::c_ulong = 0xc004_5002;
const SNDCTL_DSP_SETFMT: libc::c_ulong = 0xc004_5005;
const SNDCTL_DSP_CHANNELS: libc::c_ulong = 0xc004_5006;
const AFMT_S16_LE: libc::c_int = 0x0000_0010;

fn ioctl_int(fd: libc::c_int, req: libc::c_ulong, val: &mut libc::c_int) -> Result<(), String> {
    let ret = unsafe { libc::ioctl(fd, req, val as *mut libc::c_int) };
    if ret < 0 {
        Err(std::io::Error::last_os_error().to_string())
    } else {
        Ok(())
    }
}

pub struct OssStreamConfig {
    pub file: std::fs::File,
    pub sample_rate: u32,
    pub channels: usize,
}

pub fn open_oss_device(path: &str) -> Result<OssStreamConfig, String> {
    let file = OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(|e| format!("Não foi possível abrir {path}: {e}"))?;

    let fd = file.as_raw_fd();

    let mut fmt: libc::c_int = AFMT_S16_LE;
    ioctl_int(fd, SNDCTL_DSP_SETFMT, &mut fmt)
        .map_err(|e| format!("OSS SETFMT falhou em {path}: {e}"))?;
    if fmt != AFMT_S16_LE {
        return Err(format!(
            "O dispositivo {path} não aceitou PCM 16-bit LE (formato 0x{fmt:x})."
        ));
    }

    let mut channels: libc::c_int = 2;
    if ioctl_int(fd, SNDCTL_DSP_CHANNELS, &mut channels).is_err() || channels <= 0 {
        channels = 1;
        ioctl_int(fd, SNDCTL_DSP_CHANNELS, &mut channels)
            .map_err(|e| format!("OSS CHANNELS falhou em {path}: {e}"))?;
    }

    let mut speed: libc::c_int = 48_000;
    if ioctl_int(fd, SNDCTL_DSP_SPEED, &mut speed).is_err() || speed < 8_000 {
        speed = 44_100;
        ioctl_int(fd, SNDCTL_DSP_SPEED, &mut speed)
            .map_err(|e| format!("OSS SPEED falhou em {path}: {e}"))?;
    }

    Ok(OssStreamConfig {
        file,
        sample_rate: (speed as u32).max(8_000),
        channels: (channels as usize).max(1),
    })
}

pub fn spawn_oss_writer(
    mut cfg: OssStreamConfig,
    mut cons: ringbuf::HeapCons<f32>,
    shared: Arc<AudioSharedState>,
    evt_tx: mpsc::Sender<AudioEvent>,
) -> Result<(), String> {
    thread::Builder::new()
        .name("oss-audio-output".into())
        .spawn(move || {
            let channels = cfg.channels;
            let max_frames = 512usize;
            let mut pcm_f32 = vec![0.0_f32; max_frames * channels];
            let mut pcm_bytes = Vec::with_capacity(max_frames * channels * 2);
            let mut fade_env: f32 = 0.0;
            let ramp_step = 1.0 / (cfg.sample_rate as f32 * 0.014).max(1.0);
            let mut eq = EqProcessor::new(cfg.sample_rate);
            let mut spectrum = SpectrumAnalyzer::new(cfg.sample_rate);

            while !shared.shutdown.load(Ordering::Relaxed) {
                if shared.clear_buffer.swap(false, Ordering::AcqRel) {
                    while cons.try_pop().is_some() {}
                    fade_env = 0.0;
                    eq.reset();
                    spectrum.reset(&shared);
                }

                if !shared.is_playing.load(Ordering::Relaxed) {
                    fade_env = 0.0;
                    shared.clear_spectrum();
                    thread::sleep(Duration::from_millis(8));
                    continue;
                }

                let available = cons.occupied_len();
                let available_frames = available / channels;
                if available_frames == 0 {
                    thread::sleep(Duration::from_millis(4));
                    continue;
                }

                let frames_to_read = available_frames.min(max_frames);
                let samples_to_read = frames_to_read * channels;
                let popped = cons.pop_slice(&mut pcm_f32[..samples_to_read]);
                let popped_frames = popped / channels;
                if popped_frames == 0 {
                    thread::sleep(Duration::from_millis(4));
                    continue;
                }

                eq.sync(&shared);
                let is_muted = shared.muted.load(Ordering::Relaxed);
                let (left_gain, right_gain) = shared.effective_channel_gains();
                let smooth_fade = shared.smooth_fade.load(Ordering::Relaxed);
                pcm_bytes.clear();

                for frame in pcm_f32[..popped_frames * channels].chunks_exact(channels) {
                    if smooth_fade {
                        fade_env = (fade_env + ramp_step).min(1.0);
                    } else {
                        fade_env = 1.0;
                    }
                    let mut mono_sum = 0.0_f32;
                    for (ch_idx, &s) in frame.iter().enumerate() {
                        let eq_s = eq.process(ch_idx, s);
                        mono_sum += eq_s;
                        let gain = match ch_idx {
                            0 => left_gain * fade_env,
                            1 => right_gain * fade_env,
                            _ => (left_gain + right_gain) * 0.5 * fade_env,
                        };
                        let shaped = shape_audio_sample(eq_s, gain);
                        let sample_i16 = (shaped * 32767.0).round() as i16;
                        pcm_bytes.extend_from_slice(&sample_i16.to_le_bytes());
                    }
                    let mono = if is_muted {
                        0.0
                    } else {
                        (mono_sum / channels.max(1) as f32) * fade_env
                    };
                    spectrum.push_mono(mono, &shared);
                }

                if let Err(err) = cfg.file.write_all(&pcm_bytes) {
                    let _ = evt_tx.send(AudioEvent::Error(format!(
                        "Erro de escrita OSS: {err}"
                    )));
                    shared.is_playing.store(false, Ordering::Relaxed);
                    thread::sleep(Duration::from_millis(50));
                    continue;
                }

                shared
                    .played_frames
                    .fetch_add(popped_frames as u64, Ordering::Relaxed);
            }
        })
        .map_err(|e| format!("Falha ao iniciar thread OSS: {e}"))?;

    Ok(())
}
