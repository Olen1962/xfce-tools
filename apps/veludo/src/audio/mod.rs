pub mod decoder;
pub mod dsp;
#[cfg(target_os = "freebsd")]
mod oss;

use std::collections::HashSet;
#[cfg(target_os = "freebsd")]
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SampleRate, SizedSample, StreamConfig};
use ringbuf::HeapRb;
use ringbuf::traits::{Consumer, Split};

use crate::models::{AudioCommand, AudioEvent, AudioOutputOption};

use self::decoder::decoder_thread_loop;
use self::dsp::{EQ_BAND_COUNT, EqProcessor, SPECTRUM_BARS, SpectrumAnalyzer, shape_audio_sample};

pub struct AudioSharedState {
    pub is_playing: AtomicBool,
    pub has_active_decoder: AtomicBool,
    pub muted: AtomicBool,
    pub smooth_fade: AtomicBool,
    pub shutdown: AtomicBool,
    volume_bits: AtomicU32,
    preamp_bits: AtomicU32,
    replaygain_bits: AtomicU32,
    balance_bits: AtomicU32,
    pub(crate) eq_enabled: AtomicBool,
    pub(crate) eq_preamp_bits: AtomicU32,
    pub(crate) eq_bands_bits: [AtomicU32; EQ_BAND_COUNT],
    pub(crate) eq_generation: AtomicU64,
    pub(crate) spectrum_bits: [AtomicU32; SPECTRUM_BARS],
    pub played_frames: AtomicU64,
    pub clear_buffer: AtomicBool,
    pub device_sample_rate: u32,
}

impl AudioSharedState {
    pub fn new(
        initial_vol: f32,
        initial_preamp: f32,
        initial_bal: f32,
        initial_muted: bool,
        initial_smooth_fade: bool,
        device_sample_rate: u32,
    ) -> Self {
        Self {
            is_playing: AtomicBool::new(false),
            has_active_decoder: AtomicBool::new(false),
            muted: AtomicBool::new(initial_muted),
            smooth_fade: AtomicBool::new(initial_smooth_fade),
            shutdown: AtomicBool::new(false),
            volume_bits: AtomicU32::new(initial_vol.clamp(0.0, 1.0).to_bits()),
            preamp_bits: AtomicU32::new(initial_preamp.clamp(0.5, 1.5).to_bits()),
            replaygain_bits: AtomicU32::new(1.0_f32.to_bits()),
            balance_bits: AtomicU32::new(initial_bal.clamp(-1.0, 1.0).to_bits()),
            eq_enabled: AtomicBool::new(false),
            eq_preamp_bits: AtomicU32::new(0.0_f32.to_bits()),
            eq_bands_bits: std::array::from_fn(|_| AtomicU32::new(0.0_f32.to_bits())),
            eq_generation: AtomicU64::new(1),
            spectrum_bits: std::array::from_fn(|_| AtomicU32::new(0.0_f32.to_bits())),
            played_frames: AtomicU64::new(0),
            clear_buffer: AtomicBool::new(false),
            device_sample_rate,
        }
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Relaxed))
    }

    pub fn set_volume(&self, v: f32) {
        self.volume_bits
            .store(v.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn preamp(&self) -> f32 {
        f32::from_bits(self.preamp_bits.load(Ordering::Relaxed))
    }

    pub fn set_preamp(&self, p: f32) {
        self.preamp_bits
            .store(p.clamp(0.5, 1.5).to_bits(), Ordering::Relaxed);
    }

    pub fn replaygain(&self) -> f32 {
        f32::from_bits(self.replaygain_bits.load(Ordering::Relaxed))
    }

    pub fn set_replaygain(&self, g: f32) {
        self.replaygain_bits
            .store(g.clamp(0.15, 2.0).to_bits(), Ordering::Relaxed);
    }

    pub fn balance(&self) -> f32 {
        f32::from_bits(self.balance_bits.load(Ordering::Relaxed))
    }

    pub fn set_balance(&self, b: f32) {
        self.balance_bits
            .store(b.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn set_muted(&self, m: bool) {
        self.muted.store(m, Ordering::Relaxed);
    }

    pub fn set_smooth_fade(&self, enabled: bool) {
        self.smooth_fade.store(enabled, Ordering::Relaxed);
    }

    pub fn set_eq(&self, enabled: bool, preamp_db: f32, bands: &[f32; EQ_BAND_COUNT]) {
        self.eq_enabled.store(enabled, Ordering::Relaxed);
        self.eq_preamp_bits
            .store(preamp_db.clamp(-6.0, 6.0).to_bits(), Ordering::Relaxed);
        for (idx, &db) in bands.iter().enumerate() {
            self.eq_bands_bits[idx].store(db.clamp(-12.0, 12.0).to_bits(), Ordering::Relaxed);
        }
        self.eq_generation.fetch_add(1, Ordering::Release);
    }

    pub fn read_spectrum(&self, out: &mut [f32; SPECTRUM_BARS]) {
        for (dst, src) in out.iter_mut().zip(self.spectrum_bits.iter()) {
            *dst = f32::from_bits(src.load(Ordering::Relaxed));
        }
    }

    pub fn clear_spectrum(&self) {
        for slot in &self.spectrum_bits {
            slot.store(0.0_f32.to_bits(), Ordering::Relaxed);
        }
    }

    pub fn effective_channel_gains(&self) -> (f32, f32) {
        if self.muted.load(Ordering::Relaxed) {
            return (0.0, 0.0);
        }
        let vol = self.volume() * self.preamp() * self.replaygain();
        let bal = self.balance();
        let left = if bal > 0.0 { 1.0 - bal } else { 1.0 };
        let right = if bal < 0.0 { 1.0 + bal } else { 1.0 };
        (vol * left, vol * right)
    }

    pub fn position_secs(&self) -> f64 {
        let frames = self.played_frames.load(Ordering::Relaxed);
        frames as f64 / self.device_sample_rate.max(1) as f64
    }
}

pub struct AudioEngine {
    pub cmd_tx: mpsc::Sender<AudioCommand>,
    pub evt_rx: mpsc::Receiver<AudioEvent>,
    pub shared: Arc<AudioSharedState>,
    pub backend_label: String,
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shared.is_playing.store(false, Ordering::Release);
        self.shared.shutdown.store(true, Ordering::Release);
    }
}

fn host_display_name(host_id: cpal::HostId) -> &'static str {
    let dbg = format!("{host_id:?}");
    match dbg.as_str() {
        "Alsa" => "ALSA",
        "Jack" => "JACK",
        "PulseAudio" => "PulseAudio",
        "PipeWire" => "PipeWire",
        "Wasapi" => "WASAPI",
        "Asio" => "ASIO",
        "CoreAudio" => "CoreAudio",
        "AAudio" => "AAudio",
        "OpenSLES" => "OpenSL ES",
        _ => "CPAL",
    }
}

pub fn enumerate_audio_outputs() -> Vec<AudioOutputOption> {
    let mut out = vec![AudioOutputOption {
        id: "auto".to_string(),
        label: "Automático (Recomendado)".to_string(),
    }];

    #[cfg(target_os = "freebsd")]
    let mut has_oss = false;

    #[cfg(target_os = "freebsd")]
    {
        let mut sndstat_map = std::collections::HashMap::<String, String>::new();
        if let Ok(sndstat) = std::fs::read_to_string("/dev/sndstat") {
            for line in sndstat.lines() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("pcm") {
                    if let Some((unit_str, after_colon)) = rest.split_once(':') {
                        if let Ok(unit) = unit_str.trim().parse::<usize>() {
                            let desc = if let (Some(a), Some(b)) =
                                (after_colon.find('<'), after_colon.rfind('>'))
                            {
                                if b > a {
                                    after_colon[a + 1..b].trim()
                                } else {
                                    ""
                                }
                            } else {
                                ""
                            };
                            let is_rec_only =
                                after_colon.contains("(rec)") && !after_colon.contains("play");
                            let is_default = after_colon.contains("default");
                            let mut label_extra = String::new();
                            if !desc.is_empty() {
                                label_extra.push_str(desc);
                            }
                            if is_rec_only {
                                if !label_extra.is_empty() {
                                    label_extra.push_str(" • ");
                                }
                                label_extra.push_str("apenas captura");
                            } else if is_default {
                                if !label_extra.is_empty() {
                                    label_extra.push_str(" • ");
                                }
                                label_extra.push_str("Padrão");
                            }
                            if !label_extra.is_empty() {
                                sndstat_map.insert(format!("/dev/dsp{unit}"), label_extra);
                            }
                        }
                    }
                }
            }
        }

        for candidate in [
            "/dev/dsp",
            "/dev/dsp0",
            "/dev/dsp1",
            "/dev/dsp2",
            "/dev/dsp3",
            "/dev/dsp4",
            "/dev/dsp5",
            "/dev/dsp6",
            "/dev/dsp7",
        ] {
            if Path::new(candidate).exists() {
                has_oss = true;
                let label = if candidate == "/dev/dsp" {
                    "OSS Nativo (/dev/dsp — Padrão FreeBSD)".to_string()
                } else if let Some(desc) = sndstat_map.get(candidate) {
                    format!("OSS Nativo ({candidate} — {desc})")
                } else {
                    format!("OSS Nativo ({candidate})")
                };
                out.push(AudioOutputOption {
                    id: format!("oss:{candidate}"),
                    label,
                });
            }
        }
    }

    // No FreeBSD, se existem dispositivos OSS nativos, evita sondar o plugin ALSA
    // para não gerar mensagens de erro de libasound_module_pcm_pulse/pipewire/jack.
    #[cfg(target_os = "freebsd")]
    if has_oss {
        return out;
    }

    let mut seen_ids = HashSet::new();
    for host_id in cpal::available_hosts() {
        let Ok(host) = cpal::host_from_id(host_id) else {
            continue;
        };
        let host_label = host_display_name(host_id);
        let host_tag = format!("{host_id:?}");

        if let Ok(devices) = host.output_devices() {
            for dev in devices {
                let Ok(dev_name) = dev.name() else {
                    continue;
                };
                let id = format!("cpal:{host_tag}:{dev_name}");
                if seen_ids.insert(id.clone()) {
                    out.push(AudioOutputOption {
                        id,
                        label: format!("{host_label} — {dev_name}"),
                    });
                }
            }
        }
    }

    out
}

struct SelectedCpalConfig {
    sample_format: SampleFormat,
    stream_config: StreamConfig,
}

fn collect_cpal_candidate_configs(device: &cpal::Device) -> Vec<SelectedCpalConfig> {
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();

    let mut push_cfg = |fmt: SampleFormat, mut cfg: StreamConfig| {
        if cfg.channels == 0 {
            cfg.channels = 2;
        }
        let key = (format!("{fmt:?}"), cfg.channels, cfg.sample_rate.0);
        if seen.insert(key) {
            candidates.push(SelectedCpalConfig {
                sample_format: fmt,
                stream_config: cfg,
            });
        }
    };

    if let Ok(default_cfg) = device.default_output_config() {
        let fmt = default_cfg.sample_format();
        push_cfg(fmt, default_cfg.into());
    }

    if let Ok(ranges) = device.supported_output_configs() {
        let mut list: Vec<_> = ranges.collect();
        list.sort_by_key(|r| {
            let ch_score = match r.channels() {
                2 => 0_u8,
                1 => 1,
                _ => 2,
            };
            let fmt_score = match r.sample_format() {
                SampleFormat::F32 => 0_u8,
                SampleFormat::I16 => 1,
                SampleFormat::I32 => 2,
                SampleFormat::U16 => 3,
                _ => 9,
            };
            (ch_score, fmt_score)
        });

        for range in list {
            let fmt = range.sample_format();
            for target_rate in [48_000_u32, 44_100_u32] {
                if let Some(cfg) = range.try_with_sample_rate(SampleRate(target_rate)) {
                    push_cfg(fmt, cfg.into());
                }
            }
            let max_cfg = range.with_max_sample_rate();
            push_cfg(fmt, max_cfg.into());
        }
    }

    candidates
}

fn build_cpal_stream_for_device(
    device: &cpal::Device,
    host_label: &str,
    dev_name: &str,
    initial_vol: f32,
    initial_preamp: f32,
    initial_bal: f32,
    initial_muted: bool,
    initial_smooth_fade: bool,
) -> Result<
    (
        cpal::Stream,
        ringbuf::HeapProd<f32>,
        Arc<AudioSharedState>,
        String,
        u32,
        usize,
    ),
    String,
> {
    let candidates = collect_cpal_candidate_configs(device);
    if candidates.is_empty() {
        return Err(format!(
            "O dispositivo '{dev_name}' ({host_label}) não reportou configurações de saída."
        ));
    }

    let mut last_err = String::new();

    for cand in candidates {
        let device_sample_rate = cand.stream_config.sample_rate.0.max(8_000);
        let device_channels = (cand.stream_config.channels as usize).max(1);

        let shared = Arc::new(AudioSharedState::new(
            initial_vol,
            initial_preamp,
            initial_bal,
            initial_muted,
            initial_smooth_fade,
            device_sample_rate,
        ));

        let rb_capacity = (device_sample_rate as usize) * device_channels * 2;
        let rb = HeapRb::<f32>::new(rb_capacity.max(16_384));
        let (prod, cons) = rb.split();

        let stream_res = match cand.sample_format {
            SampleFormat::F32 => build_output_stream::<f32>(
                device,
                &cand.stream_config,
                cons,
                Arc::clone(&shared),
                device_channels,
            ),
            SampleFormat::I16 => build_output_stream::<i16>(
                device,
                &cand.stream_config,
                cons,
                Arc::clone(&shared),
                device_channels,
            ),
            SampleFormat::U16 => build_output_stream::<u16>(
                device,
                &cand.stream_config,
                cons,
                Arc::clone(&shared),
                device_channels,
            ),
            SampleFormat::I32 => build_output_stream::<i32>(
                device,
                &cand.stream_config,
                cons,
                Arc::clone(&shared),
                device_channels,
            ),
            other => Err(format!("Formato não suportado: {other:?}")),
        };

        match stream_res {
            Ok(stream) => match stream.play() {
                Ok(()) => {
                    let label = format!(
                        "{host_label} — {dev_name} ({:.1} kHz, {device_channels} ch)",
                        device_sample_rate as f32 / 1000.0
                    );
                    return Ok((
                        stream,
                        prod,
                        shared,
                        label,
                        device_sample_rate,
                        device_channels,
                    ));
                }
                Err(e) => {
                    last_err = format!("stream.play() falhou em {dev_name}: {e}");
                }
            },
            Err(e) => {
                last_err = e;
            }
        }
    }

    Err(last_err)
}

impl AudioEngine {
    pub fn start(
        preferred_id: Option<&str>,
        initial_vol: f32,
        initial_preamp: f32,
        initial_bal: f32,
        initial_muted: bool,
        initial_smooth_fade: bool,
    ) -> Result<Self, String> {
        let target = preferred_id.unwrap_or("auto");
        let mut errors = Vec::new();

        // 1. Dispositivo OSS explícito no FreeBSD
        #[cfg(target_os = "freebsd")]
        if let Some(oss_path) = target.strip_prefix("oss:") {
            return Self::start_freebsd_oss(
                oss_path,
                initial_vol,
                initial_preamp,
                initial_bal,
                initial_muted,
                initial_smooth_fade,
            );
        }

        // 2. No FreeBSD em modo automático, tenta primeiro o OSS nativo (/dev/dsp)
        // porque cpal no FreeBSD depende de alsa-plugins/OSS configurado.
        #[cfg(target_os = "freebsd")]
        if target == "auto" {
            match Self::start_freebsd_oss(
                "/dev/dsp",
                initial_vol,
                initial_preamp,
                initial_bal,
                initial_muted,
                initial_smooth_fade,
            ) {
                Ok(engine) => return Ok(engine),
                Err(err) => errors.push(format!("OSS (/dev/dsp): {err}")),
            }
        }

        // 3. Dispositivo CPAL específico ("cpal:Host:DevName")
        if let Some(rest) = target.strip_prefix("cpal:") {
            if let Some((host_tag, dev_name)) = rest.split_once(':') {
                for host_id in cpal::available_hosts() {
                    if format!("{host_id:?}") == host_tag {
                        if let Ok(host) = cpal::host_from_id(host_id) {
                            if let Ok(devices) = host.output_devices() {
                                for dev in devices {
                                    if dev.name().ok().as_deref() == Some(dev_name) {
                                        let host_label = host_display_name(host_id);
                                        return Self::start_cpal_device(
                                            &dev,
                                            host_label,
                                            dev_name,
                                            initial_vol,
                                            initial_preamp,
                                            initial_bal,
                                            initial_muted,
                                            initial_smooth_fade,
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                return Err(format!("Dispositivo '{dev_name}' já não está disponível."));
            }
        }

        // 4. Modo automático CPAL (tenta host padrão e depois todos os dispositivos disponíveis)
        let default_host = cpal::default_host();
        if let Some(dev) = default_host.default_output_device() {
            let dev_name = dev.name().unwrap_or_else(|_| "Padrão".to_string());
            match Self::start_cpal_device(
                &dev,
                "CPAL",
                &dev_name,
                initial_vol,
                initial_preamp,
                initial_bal,
                initial_muted,
                initial_smooth_fade,
            ) {
                Ok(engine) => return Ok(engine),
                Err(e) => errors.push(e),
            }
        } else {
            errors.push("Sem dispositivo de saída padrão no host CPAL.".to_string());
        }

        for host_id in cpal::available_hosts() {
            let Ok(host) = cpal::host_from_id(host_id) else {
                continue;
            };
            let host_label = host_display_name(host_id);
            if let Ok(devices) = host.output_devices() {
                for dev in devices {
                    let dev_name = dev.name().unwrap_or_else(|_| "Saída".to_string());
                    if dev_name.eq_ignore_ascii_case("null") {
                        continue;
                    }
                    match Self::start_cpal_device(
                        &dev,
                        host_label,
                        &dev_name,
                        initial_vol,
                        initial_preamp,
                        initial_bal,
                        initial_muted,
                        initial_smooth_fade,
                    ) {
                        Ok(engine) => return Ok(engine),
                        Err(e) => errors.push(e),
                    }
                }
            }
        }

        Err(if errors.is_empty() {
            "Nenhum dispositivo de saída de áudio funcional encontrado.".to_string()
        } else {
            errors.into_iter().take(2).collect::<Vec<_>>().join(" | ")
        })
    }

    #[cfg(target_os = "freebsd")]
    fn start_freebsd_oss(
        oss_path: &str,
        initial_vol: f32,
        initial_preamp: f32,
        initial_bal: f32,
        initial_muted: bool,
        initial_smooth_fade: bool,
    ) -> Result<Self, String> {
        let cfg = oss::open_oss_device(oss_path)?;
        let device_sample_rate = cfg.sample_rate;
        let device_channels = cfg.channels;

        let shared = Arc::new(AudioSharedState::new(
            initial_vol,
            initial_preamp,
            initial_bal,
            initial_muted,
            initial_smooth_fade,
            device_sample_rate,
        ));

        let rb_capacity = (device_sample_rate as usize) * device_channels * 2;
        let rb = HeapRb::<f32>::new(rb_capacity.max(16_384));
        let (prod, cons) = rb.split();

        let (cmd_tx, cmd_rx) = mpsc::channel::<AudioCommand>();
        let (evt_tx, evt_rx) = mpsc::channel::<AudioEvent>();

        oss::spawn_oss_writer(cfg, cons, Arc::clone(&shared), evt_tx.clone())?;

        let decoder_shared = Arc::clone(&shared);
        thread::Builder::new()
            .name("audio-decoder".into())
            .spawn(move || {
                decoder_thread_loop(
                    cmd_rx,
                    evt_tx,
                    prod,
                    decoder_shared,
                    device_sample_rate,
                    device_channels,
                );
            })
            .map_err(|e| format!("Falha ao criar thread de descodificação: {e}"))?;

        let label = format!(
            "OSS Nativo ({oss_path} • {:.1} kHz, {device_channels} ch)",
            device_sample_rate as f32 / 1000.0
        );

        Ok(Self {
            cmd_tx,
            evt_rx,
            shared,
            backend_label: label,
        })
    }

    fn start_cpal_device(
        device: &cpal::Device,
        host_label: &str,
        dev_name: &str,
        initial_vol: f32,
        initial_preamp: f32,
        initial_bal: f32,
        initial_muted: bool,
        initial_smooth_fade: bool,
    ) -> Result<Self, String> {
        let (stream, prod, shared, backend_label, device_sample_rate, device_channels) =
            build_cpal_stream_for_device(
                device,
                host_label,
                dev_name,
                initial_vol,
                initial_preamp,
                initial_bal,
                initial_muted,
                initial_smooth_fade,
            )?;

        let (cmd_tx, cmd_rx) = mpsc::channel::<AudioCommand>();
        let (evt_tx, evt_rx) = mpsc::channel::<AudioEvent>();

        let decoder_shared = Arc::clone(&shared);
        thread::Builder::new()
            .name("audio-decoder".into())
            .spawn(move || {
                let _keep_stream_alive = stream;
                decoder_thread_loop(
                    cmd_rx,
                    evt_tx,
                    prod,
                    decoder_shared,
                    device_sample_rate,
                    device_channels,
                );
            })
            .map_err(|e| format!("Falha ao criar thread de áudio: {e}"))?;

        Ok(Self {
            cmd_tx,
            evt_rx,
            shared,
            backend_label,
        })
    }
}

fn build_output_stream<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut cons: ringbuf::HeapCons<f32>,
    shared: Arc<AudioSharedState>,
    channels: usize,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + Sample + FromSample<f32>,
{
    let mut fade_env: f32 = 0.0;
    let ramp_step = 1.0 / (shared.device_sample_rate as f32 * 0.014).max(1.0);
    let mut eq = EqProcessor::new(shared.device_sample_rate);
    let mut spectrum = SpectrumAnalyzer::new(shared.device_sample_rate);

    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                if shared.clear_buffer.swap(false, Ordering::AcqRel) {
                    while cons.try_pop().is_some() {}
                    fade_env = 0.0;
                    eq.reset();
                    spectrum.reset(&shared);
                }

                if !shared.is_playing.load(Ordering::Relaxed) {
                    fade_env = 0.0;
                    shared.clear_spectrum();
                    for sample in data.iter_mut() {
                        *sample = T::from_sample(0.0);
                    }
                    return;
                }

                eq.sync(&shared);
                let is_muted = shared.muted.load(Ordering::Relaxed);
                let (left_gain, right_gain) = shared.effective_channel_gains();
                let smooth_fade = shared.smooth_fade.load(Ordering::Relaxed);
                let mut frames_consumed: u64 = 0;

                for frame in data.chunks_mut(channels) {
                    if smooth_fade {
                        fade_env = (fade_env + ramp_step).min(1.0);
                    } else {
                        fade_env = 1.0;
                    }
                    let mut got_sample = false;
                    let mut mono_sum = 0.0_f32;
                    for (ch_idx, ch_out) in frame.iter_mut().enumerate() {
                        if let Some(s) = cons.try_pop() {
                            let eq_s = eq.process(ch_idx, s);
                            mono_sum += eq_s;
                            let gain = match ch_idx {
                                0 => left_gain * fade_env,
                                1 => right_gain * fade_env,
                                _ => (left_gain + right_gain) * 0.5 * fade_env,
                            };
                            *ch_out = T::from_sample(shape_audio_sample(eq_s, gain));
                            got_sample = true;
                        } else {
                            *ch_out = T::from_sample(0.0);
                        }
                    }
                    if got_sample {
                        frames_consumed += 1;
                        let mono = if is_muted {
                            0.0
                        } else {
                            (mono_sum / channels.max(1) as f32) * fade_env
                        };
                        spectrum.push_mono(mono, &shared);
                    }
                }

                if frames_consumed > 0 {
                    shared
                        .played_frames
                        .fetch_add(frames_consumed, Ordering::Relaxed);
                }
            },
            |err| eprintln!("Erro no stream de áudio CPAL: {err}"),
            None,
        )
        .map_err(|e| format!("Falha ao construir stream de saída: {e}"))
}
