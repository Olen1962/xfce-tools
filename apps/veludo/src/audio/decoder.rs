use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

use ringbuf::traits::{Observer, Producer};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::errors::{Error as SymphoniaError, SeekErrorKind};
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;
use symphonia_opus::OpusDecoder;

use crate::models::{AudioCommand, AudioEvent};

use super::AudioSharedState;

struct ActiveDecoder {
    path: PathBuf,
    format: Box<dyn symphonia::core::formats::FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::audio::AudioDecoder>,
    track_id: u32,
    src_rate: u32,
    src_channels: usize,
    generation: u64,
    eof_reached: bool,
}

fn build_codec_registry() -> CodecRegistry {
    let mut codecs = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut codecs);
    codecs.register_audio_decoder_at_tier::<OpusDecoder>(Tier::Fallback);
    codecs
}

fn open_decoder(
    path: &Path,
    generation: u64,
    codecs: &CodecRegistry,
) -> Result<ActiveDecoder, String> {
    let file = File::open(path).map_err(|e| format!("Não foi possível abrir o ficheiro: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| format!("Formato de áudio não reconhecido: {e}"))?;

    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| "Nenhuma faixa de áudio encontrada.".to_string())?;

    let track_id = track.id;
    let codec_params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| "O ficheiro não contém parâmetros de áudio válidos.".to_string())?
        .clone();

    let src_rate = codec_params.sample_rate.unwrap_or(44_100);
    let src_channels = codec_params
        .channels
        .as_ref()
        .map(|c| c.count())
        .unwrap_or(2)
        .max(1);

    let decoder = codecs
        .make_audio_decoder(&codec_params, &AudioDecoderOptions::default())
        .map_err(|e| format!("Codec não suportado para esta faixa: {e}"))?;

    Ok(ActiveDecoder {
        path: path.to_path_buf(),
        format,
        decoder,
        track_id,
        src_rate,
        src_channels,
        generation,
        eof_reached: false,
    })
}

fn adapt_and_resample(
    interleaved: &[f32],
    src_channels: usize,
    dst_channels: usize,
    src_rate: u32,
    dst_rate: u32,
) -> Vec<f32> {
    if interleaved.is_empty() || src_channels == 0 || dst_channels == 0 {
        return Vec::new();
    }

    let src_frames = interleaved.len() / src_channels;
    if src_frames == 0 {
        return Vec::new();
    }

    let read_channel = |frame_idx: usize, dst_ch: usize| -> f32 {
        let base = frame_idx * src_channels;
        if src_channels == 1 {
            interleaved[base]
        } else if dst_ch < src_channels {
            interleaved[base + dst_ch]
        } else {
            interleaved[base + (dst_ch % src_channels)]
        }
    };

    if src_rate == dst_rate && src_channels == dst_channels {
        return interleaved.to_vec();
    }

    if src_rate == dst_rate {
        let mut out = Vec::with_capacity(src_frames * dst_channels);
        for f in 0..src_frames {
            for ch in 0..dst_channels {
                out.push(read_channel(f, ch));
            }
        }
        return out;
    }

    let ratio = src_rate as f64 / dst_rate as f64;
    let dst_frames = ((src_frames as f64) / ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(dst_frames * dst_channels);

    for out_f in 0..dst_frames {
        let src_pos = out_f as f64 * ratio;
        let idx0 = (src_pos.floor() as usize).min(src_frames - 1);
        let idx1 = (idx0 + 1).min(src_frames - 1);
        let frac = (src_pos - idx0 as f64) as f32;

        for ch in 0..dst_channels {
            let s0 = read_channel(idx0, ch);
            let s1 = read_channel(idx1, ch);
            out.push(s0 + (s1 - s0) * frac);
        }
    }

    out
}

fn flush_output_ringbuf(prod: &ringbuf::HeapProd<f32>, shared: &AudioSharedState) {
    shared.clear_buffer.store(true, Ordering::Release);
    for _ in 0..20 {
        if !shared.clear_buffer.load(Ordering::Acquire) || prod.occupied_len() == 0 {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
}

fn push_all_samples(
    prod: &mut ringbuf::HeapProd<f32>,
    samples: &[f32],
    cmd_rx: &mpsc::Receiver<AudioCommand>,
    pending_cmd: &mut Option<AudioCommand>,
    shared: &AudioSharedState,
) {
    let mut idx = 0;
    while idx < samples.len() && !shared.shutdown.load(Ordering::Relaxed) {
        if let Ok(cmd) = cmd_rx.try_recv() {
            *pending_cmd = Some(cmd);
            return;
        }
        let pushed = prod.push_slice(&samples[idx..]);
        idx += pushed;
        if pushed == 0 {
            thread::sleep(Duration::from_millis(4));
        }
    }
}

fn generate_test_chime(sample_rate: u32, channels: usize) -> Vec<f32> {
    let duration_secs = 0.45_f32;
    let total_frames = (sample_rate as f32 * duration_secs) as usize;
    let mut out = Vec::with_capacity(total_frames * channels);

    for f in 0..total_frames {
        let t = f as f32 / sample_rate as f32;
        let attack = (t / 0.025).min(1.0);
        let decay = (-t * 5.0).exp();
        let tail = ((duration_secs - t) / 0.06).clamp(0.0, 1.0);
        let env = attack * decay * tail;

        let wave = (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.45
            + (2.0 * std::f32::consts::PI * 554.37 * t).sin() * 0.30
            + (2.0 * std::f32::consts::PI * 659.25 * t).sin() * 0.25;

        let sample = wave * env * 0.35;
        for _ in 0..channels {
            out.push(sample);
        }
    }

    out
}

pub fn decoder_thread_loop(
    cmd_rx: mpsc::Receiver<AudioCommand>,
    evt_tx: mpsc::Sender<AudioEvent>,
    mut prod: ringbuf::HeapProd<f32>,
    shared: Arc<AudioSharedState>,
    device_sample_rate: u32,
    device_channels: usize,
) {
    let codecs = build_codec_registry();
    let mut active: Option<ActiveDecoder> = None;
    let mut pending_cmd: Option<AudioCommand> = None;
    let mut raw_samples: Vec<f32> = Vec::new();
    let mut test_tone_pending_drain = false;

    while !shared.shutdown.load(Ordering::Relaxed) {
        let next_cmd = if let Some(cmd) = pending_cmd.take() {
            Some(cmd)
        } else if (active.is_none() && !test_tone_pending_drain)
            || !shared.is_playing.load(Ordering::Relaxed)
        {
            match cmd_rx.recv_timeout(Duration::from_millis(50)) {
                Ok(cmd) => Some(cmd),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match cmd_rx.try_recv() {
                Ok(cmd) => Some(cmd),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        };

        if let Some(cmd) = next_cmd {
            match cmd {
                AudioCommand::LoadAndPlay { path, generation } => {
                    test_tone_pending_drain = false;
                    shared.is_playing.store(false, Ordering::Release);
                    shared.has_active_decoder.store(false, Ordering::Release);
                    active = None;
                    flush_output_ringbuf(&prod, &shared);
                    shared.played_frames.store(0, Ordering::Release);

                    match open_decoder(&path, generation, &codecs) {
                        Ok(dec) => {
                            let _ = evt_tx.send(AudioEvent::TrackStarted {
                                generation,
                                sample_rate: dec.src_rate,
                                channels: dec.src_channels,
                            });
                            active = Some(dec);
                            shared.has_active_decoder.store(true, Ordering::Release);
                            shared.is_playing.store(true, Ordering::Release);
                        }
                        Err(err) => {
                            let _ = evt_tx.send(AudioEvent::Error(err));
                        }
                    }
                }
                AudioCommand::LoadAndSeek {
                    path,
                    generation,
                    target_secs,
                } => {
                    test_tone_pending_drain = false;
                    shared.is_playing.store(false, Ordering::Release);
                    shared.has_active_decoder.store(false, Ordering::Release);
                    active = None;
                    flush_output_ringbuf(&prod, &shared);
                    shared.played_frames.store(0, Ordering::Release);

                    match open_decoder(&path, generation, &codecs) {
                        Ok(mut dec) => {
                            let clamped = target_secs.max(0.0);
                            if clamped > 0.15 {
                                if let Some(time) = Time::try_from_secs_f64(clamped) {
                                    match dec.format.seek(
                                        SeekMode::Accurate,
                                        SeekTo::Time {
                                            time,
                                            track_id: Some(dec.track_id),
                                        },
                                    ) {
                                        Ok(_) => {
                                            dec.decoder.reset();
                                            let target_frames =
                                                (clamped * device_sample_rate as f64).round()
                                                    as u64;
                                            shared
                                                .played_frames
                                                .store(target_frames, Ordering::Release);
                                        }
                                        Err(SymphoniaError::SeekError(
                                            SeekErrorKind::OutOfRange,
                                        )) => {
                                            if clamped > 1.5 {
                                                dec.eof_reached = true;
                                            }
                                        }
                                        Err(_) => {}
                                    }
                                }
                            }
                            let _ = evt_tx.send(AudioEvent::TrackStarted {
                                generation,
                                sample_rate: dec.src_rate,
                                channels: dec.src_channels,
                            });
                            active = Some(dec);
                            shared.has_active_decoder.store(true, Ordering::Release);
                            shared.is_playing.store(true, Ordering::Release);
                        }
                        Err(err) => {
                            let _ = evt_tx.send(AudioEvent::Error(err));
                        }
                    }
                }
                AudioCommand::Play => {
                    if active.is_some() {
                        shared.is_playing.store(true, Ordering::Release);
                    }
                }
                AudioCommand::Pause => {
                    shared.is_playing.store(false, Ordering::Release);
                }
                AudioCommand::Stop => {
                    test_tone_pending_drain = false;
                    shared.is_playing.store(false, Ordering::Release);
                    shared.has_active_decoder.store(false, Ordering::Release);
                    active = None;
                    flush_output_ringbuf(&prod, &shared);
                    shared.played_frames.store(0, Ordering::Release);
                }
                AudioCommand::Seek(target_secs) => {
                    if let Some(ref mut act) = active {
                        let clamped = target_secs.max(0.0);
                        let was_playing = shared.is_playing.load(Ordering::Acquire);
                        shared.is_playing.store(false, Ordering::Release);
                        flush_output_ringbuf(&prod, &shared);

                        if clamped <= 0.15 {
                            match open_decoder(&act.path, act.generation, &codecs) {
                                Ok(new_dec) => {
                                    *act = new_dec;
                                    shared.played_frames.store(0, Ordering::Release);
                                }
                                Err(err) => {
                                    let _ = evt_tx.send(AudioEvent::Error(err));
                                }
                            }
                            if was_playing {
                                shared.is_playing.store(true, Ordering::Release);
                            }
                            continue;
                        }

                        let Some(time) = Time::try_from_secs_f64(clamped) else {
                            if was_playing {
                                shared.is_playing.store(true, Ordering::Release);
                            }
                            continue;
                        };

                        match act.format.seek(
                            SeekMode::Accurate,
                            SeekTo::Time {
                                time,
                                track_id: Some(act.track_id),
                            },
                        ) {
                            Ok(_) => {
                                act.decoder.reset();
                                act.eof_reached = false;
                                let target_frames =
                                    (clamped * device_sample_rate as f64).round() as u64;
                                shared.played_frames.store(target_frames, Ordering::Release);
                            }
                            Err(SymphoniaError::SeekError(SeekErrorKind::OutOfRange)) => {
                                if clamped <= 1.5 {
                                    // Em Opus/OGG o primeiro frame procurável pode ser ligeiramente > 0s
                                    if let Ok(new_dec) =
                                        open_decoder(&act.path, act.generation, &codecs)
                                    {
                                        *act = new_dec;
                                        shared.played_frames.store(0, Ordering::Release);
                                    }
                                } else {
                                    // Passou do fim da faixa: termina a faixa suavemente para avançar
                                    act.eof_reached = true;
                                }
                            }
                            Err(SymphoniaError::SeekError(_)) => {
                                let _ = evt_tx.send(AudioEvent::Info(
                                    "Esta faixa não permite procurar esta posição.".to_string(),
                                ));
                            }
                            Err(err) => {
                                let _ = evt_tx.send(AudioEvent::Error(format!(
                                    "Não foi possível avançar nesta faixa: {err}"
                                )));
                            }
                        }

                        if was_playing {
                            shared.is_playing.store(true, Ordering::Release);
                        }
                    }
                }
                AudioCommand::PlayTestTone => {
                    if active.is_some() {
                        let _ = evt_tx.send(AudioEvent::Info(
                            "Pára a faixa atual (⏹) para testar o tom de áudio.".to_string(),
                        ));
                    } else {
                        shared.is_playing.store(false, Ordering::Release);
                        flush_output_ringbuf(&prod, &shared);
                        let saved_frames = shared.played_frames.load(Ordering::Relaxed);
                        let tone = generate_test_chime(device_sample_rate, device_channels);
                        shared.is_playing.store(true, Ordering::Release);
                        push_all_samples(&mut prod, &tone, &cmd_rx, &mut pending_cmd, &shared);
                        test_tone_pending_drain = true;
                        shared.played_frames.store(saved_frames, Ordering::Relaxed);
                    }
                }
            }
            continue;
        }

        if test_tone_pending_drain {
            if prod.occupied_len() == 0 {
                test_tone_pending_drain = false;
                shared.is_playing.store(false, Ordering::Release);
                shared.played_frames.store(0, Ordering::Release);
            } else {
                thread::sleep(Duration::from_millis(15));
            }
            continue;
        }

        let Some(ref mut act) = active else {
            continue;
        };

        if !shared.is_playing.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(10));
            continue;
        }

        if act.eof_reached {
            if prod.occupied_len() == 0 {
                let finished_gen = act.generation;
                shared.is_playing.store(false, Ordering::Release);
                shared.has_active_decoder.store(false, Ordering::Release);
                active = None;
                let _ = evt_tx.send(AudioEvent::TrackFinished {
                    generation: finished_gen,
                });
            } else {
                thread::sleep(Duration::from_millis(15));
            }
            continue;
        }

        match act.format.next_packet() {
            Ok(Some(packet)) => {
                if packet.track_id != act.track_id {
                    continue;
                }

                match act.decoder.decode(&packet) {
                    Ok(decoded) => {
                        let spec = decoded.spec();
                        let pkt_rate = spec.rate();
                        let pkt_channels = spec.channels().count().max(1);
                        if pkt_rate > 0 {
                            act.src_rate = pkt_rate;
                        }
                        act.src_channels = pkt_channels;

                        raw_samples.clear();
                        decoded.copy_to_vec_interleaved(&mut raw_samples);
                        let converted = adapt_and_resample(
                            &raw_samples,
                            act.src_channels,
                            device_channels,
                            act.src_rate,
                            device_sample_rate,
                        );
                        if !converted.is_empty() {
                            push_all_samples(
                                &mut prod,
                                &converted,
                                &cmd_rx,
                                &mut pending_cmd,
                                &shared,
                            );
                        }
                    }
                    Err(SymphoniaError::DecodeError(_)) => continue,
                    Err(err) => {
                        let _ = evt_tx.send(AudioEvent::Error(format!(
                            "Erro de descodificação: {err}"
                        )));
                        shared.is_playing.store(false, Ordering::Release);
                        shared.has_active_decoder.store(false, Ordering::Release);
                        active = None;
                    }
                }
            }
            Ok(None) => {
                act.eof_reached = true;
            }
            Err(SymphoniaError::ResetRequired) => {
                act.decoder.reset();
            }
            Err(SymphoniaError::IoError(err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                act.eof_reached = true;
            }
            Err(err) => {
                let _ = evt_tx.send(AudioEvent::Error(format!(
                    "Erro de leitura do ficheiro: {err}"
                )));
                shared.is_playing.store(false, Ordering::Release);
                shared.has_active_decoder.store(false, Ordering::Release);
                active = None;
            }
        }
    }
}
