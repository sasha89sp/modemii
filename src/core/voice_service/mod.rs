mod wav_io;
pub use wav_io::WavRecordSession;

use crate::core::audio_bridge::{
    apply_soft_gain, load_and_resample_wav, AudioBridgeState, PCM_FRAME_BYTES, PCM_FRAME_MS,
    PCM_SAMPLE_RATE,
};
use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Compact ~150 ms jitter buffer cap at 8 kHz (1200 samples) to prevent multi-second echo/lag.
const MAX_JITTER_SAMPLES: usize = 1200;

#[derive(Clone)]
pub struct VoiceService {
    pub state: Arc<AudioBridgeState>,
    tx_wav_queue: Arc<Mutex<VecDeque<u8>>>,
    mic_pcm_queue: Arc<Mutex<VecDeque<i16>>>,
    spk_pcm_queue: Arc<Mutex<VecDeque<i16>>>,
    selected_input: Arc<Mutex<String>>,
    selected_output: Arc<Mutex<String>>,
}

impl Default for VoiceService {
    fn default() -> Self {
        Self {
            state: Arc::new(AudioBridgeState::default()),
            tx_wav_queue: Arc::new(Mutex::new(VecDeque::new())),
            mic_pcm_queue: Arc::new(Mutex::new(VecDeque::new())),
            spk_pcm_queue: Arc::new(Mutex::new(VecDeque::new())),
            selected_input: Arc::new(Mutex::new(String::new())),
            selected_output: Arc::new(Mutex::new(String::new())),
        }
    }
}

pub(super) fn find_input_device(host: &cpal::Host, name: &str) -> Option<cpal::Device> {
    let trimmed = name.trim();
    if !trimmed.is_empty() && trimmed != "По умолчанию" {
        if let Ok(devs) = host.input_devices() {
            for d in devs {
                if d.name().ok().as_deref() == Some(trimmed) {
                    return Some(d);
                }
            }
        }
    }
    host.default_input_device()
}

pub(super) fn find_output_device(host: &cpal::Host, name: &str) -> Option<cpal::Device> {
    let trimmed = name.trim();
    if !trimmed.is_empty() && trimmed != "По умолчанию" {
        if let Ok(devs) = host.output_devices() {
            for d in devs {
                if d.name().ok().as_deref() == Some(trimmed) {
                    return Some(d);
                }
            }
        }
    }
    host.default_output_device()
}

/// Anti-aliased box-averaging decimator from arbitrary PC input rate (e.g., 44.1 / 48 kHz) to 8 kHz.
struct MicDecimator {
    ratio: f64,
    phase: f64,
    acc: f64,
    count: u32,
}

impl MicDecimator {
    fn new(src_rate: u32) -> Self {
        Self {
            ratio: (src_rate.max(PCM_SAMPLE_RATE) as f64) / (PCM_SAMPLE_RATE as f64),
            phase: 0.0,
            acc: 0.0,
            count: 0,
        }
    }

    fn push_sample(&mut self, sample: f32, out: &mut VecDeque<i16>) {
        self.acc += sample as f64;
        self.count += 1;
        self.phase += 1.0;
        if self.phase >= self.ratio {
            self.phase -= self.ratio;
            let avg = (self.acc / self.count.max(1) as f64).clamp(-1.0, 1.0);
            self.acc = 0.0;
            self.count = 0;
            if out.len() >= MAX_JITTER_SAMPLES {
                let _ = out.pop_front();
            }
            out.push_back((avg * i16::MAX as f64) as i16);
        }
    }
}

/// Fractional linear interpolator from 8 kHz modem PCM to arbitrary PC speaker rate (44.1 / 48 kHz).
struct SpeakerInterpolator {
    step: f64,
    frac: f64,
    prev: f32,
    curr: f32,
}

impl SpeakerInterpolator {
    fn new(dst_rate: u32) -> Self {
        Self {
            step: (PCM_SAMPLE_RATE as f64) / (dst_rate.max(PCM_SAMPLE_RATE) as f64),
            frac: 1.0,
            prev: 0.0,
            curr: 0.0,
        }
    }

    fn next_sample(&mut self, queue: &mut VecDeque<i16>) -> f32 {
        self.frac += self.step;
        while self.frac >= 1.0 {
            self.frac -= 1.0;
            self.prev = self.curr;
            self.curr = queue
                .pop_front()
                .map(|v| v as f32 / i16::MAX as f32)
                .unwrap_or_else(|| self.curr * 0.85);
        }
        self.prev + (self.curr - self.prev) * (self.frac as f32)
    }
}

impl VoiceService {
    /// Lists available audio input (microphones) and output (speakers) device names via `cpal`.
    pub fn list_audio_devices() -> (Vec<String>, Vec<String>) {
        let host = cpal::default_host();
        let mut inputs = vec!["По умолчанию".to_string()];
        if let Ok(devs) = host.input_devices() {
            for d in devs {
                if let Ok(n) = d.name() {
                    if !inputs.contains(&n) {
                        inputs.push(n);
                    }
                }
            }
        }
        let mut outputs = vec!["По умолчанию".to_string()];
        if let Ok(devs) = host.output_devices() {
            for d in devs {
                if let Ok(n) = d.name() {
                    if !outputs.contains(&n) {
                        outputs.push(n);
                    }
                }
            }
        }
        (inputs, outputs)
    }

    pub fn set_input_device(&self, name: &str) {
        if let Ok(mut g) = self.selected_input.lock() {
            *g = if name.trim() == "По умолчанию" {
                String::new()
            } else {
                name.trim().to_string()
            };
        }
    }

    pub fn set_output_device(&self, name: &str) {
        if let Ok(mut g) = self.selected_output.lock() {
            *g = if name.trim() == "По умолчанию" {
                String::new()
            } else {
                name.trim().to_string()
            };
        }
    }

    pub fn current_input_device(&self) -> String {
        self.selected_input
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn current_output_device(&self) -> String {
        self.selected_output
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn queue_wav_phrase(&self, sounds_dir: &Path, filename: &str) -> Result<usize> {
        let path = sounds_dir.join(filename);
        let pcm = load_and_resample_wav(&path)?;
        let len = pcm.len();
        if let Ok(mut q) = self.tx_wav_queue.lock() {
            q.extend(pcm);
        }
        Ok(len)
    }

    pub fn tx_wav_queue_len(&self) -> usize {
        self.tx_wav_queue.lock().map(|q| q.len()).unwrap_or(0)
    }

    pub fn clear_tx_wav_queue(&self) {
        if let Ok(mut q) = self.tx_wav_queue.lock() {
            q.clear();
        }
    }

    pub fn set_mute_mic(&self, muted: bool) -> bool {
        self.state.mute_mic.swap(muted, Ordering::SeqCst)
    }

    pub fn stop_bridge(&self) {
        self.state.active.store(false, Ordering::SeqCst);
        self.state.reset_vad();
    }

    /// Starts full-duplex 8 kHz 16-bit mono PCM bridge (320 bytes / 20 ms) with anti-aliased resampling,
    /// fractional linear interpolation, byte-alignment safety, and steady 20 ms deadline pacing.
    pub fn start_bridge(&self, voice_port: Option<String>, baud: u32) {
        if self.state.active.swap(true, Ordering::SeqCst) {
            return;
        }
        self.state.tx_bytes.store(0, Ordering::Relaxed);
        self.state.rx_bytes.store(0, Ordering::Relaxed);
        self.state.reset_vad();
        if let Ok(mut mq) = self.mic_pcm_queue.lock() {
            mq.clear();
        }
        if let Ok(mut sq) = self.spk_pcm_queue.lock() {
            sq.clear();
        }

        let state = self.state.clone();
        let tx_wav = self.tx_wav_queue.clone();
        let mic_q = self.mic_pcm_queue.clone();
        let spk_q = self.spk_pcm_queue.clone();
        let in_name = self.current_input_device();
        let out_name = self.current_output_device();

        std::thread::spawn(move || {
            let host = cpal::default_host();

            let _in_stream = find_input_device(&host, &in_name).and_then(|dev| {
                let cfg = dev.default_input_config().ok()?;
                let src_rate = cfg.sample_rate().0.max(PCM_SAMPLE_RATE);
                let channels = cfg.channels().max(1) as usize;
                let q = mic_q.clone();
                let st = state.clone();

                let stream = match cfg.sample_format() {
                    cpal::SampleFormat::F32 => {
                        let mut dec = MicDecimator::new(src_rate);
                        dev.build_input_stream(
                            &cfg.into(),
                            move |data: &[f32], _| {
                                if !st.active.load(Ordering::Relaxed)
                                    || st.mute_mic.load(Ordering::Relaxed)
                                {
                                    return;
                                }
                                if let Ok(mut guard) = q.lock() {
                                    let gain = st.mic_gain_pct.load(Ordering::Relaxed);
                                    for frame in data.chunks(channels) {
                                        let mono = frame.iter().copied().sum::<f32>()
                                            / (frame.len().max(1) as f32);
                                        dec.push_sample(apply_soft_gain(mono, gain), &mut guard);
                                    }
                                }
                            },
                            |_| {},
                            None,
                        )
                        .ok()
                    }
                    cpal::SampleFormat::I16 => {
                        let mut dec = MicDecimator::new(src_rate);
                        dev.build_input_stream(
                            &cfg.into(),
                            move |data: &[i16], _| {
                                if !st.active.load(Ordering::Relaxed)
                                    || st.mute_mic.load(Ordering::Relaxed)
                                {
                                    return;
                                }
                                if let Ok(mut guard) = q.lock() {
                                    let gain = st.mic_gain_pct.load(Ordering::Relaxed);
                                    for frame in data.chunks(channels) {
                                        let mono = frame
                                            .iter()
                                            .map(|&s| s as f32 / i16::MAX as f32)
                                            .sum::<f32>()
                                            / (frame.len().max(1) as f32);
                                        dec.push_sample(apply_soft_gain(mono, gain), &mut guard);
                                    }
                                }
                            },
                            |_| {},
                            None,
                        )
                        .ok()
                    }
                    _ => None,
                };
                if let Some(ref s) = stream {
                    let _ = s.play();
                }
                stream
            });

            let _out_stream = find_output_device(&host, &out_name).and_then(|dev| {
                let cfg = dev.default_output_config().ok()?;
                let dst_rate = cfg.sample_rate().0.max(PCM_SAMPLE_RATE);
                let channels = cfg.channels().max(1) as usize;
                let q = spk_q.clone();
                let st = state.clone();

                let stream = match cfg.sample_format() {
                    cpal::SampleFormat::F32 => {
                        let mut interp = SpeakerInterpolator::new(dst_rate);
                        dev.build_output_stream(
                            &cfg.into(),
                            move |data: &mut [f32], _| {
                                if !st.active.load(Ordering::Relaxed)
                                    || st.mute_speaker.load(Ordering::Relaxed)
                                {
                                    data.fill(0.0);
                                    return;
                                }
                                if let Ok(mut guard) = q.lock() {
                                    let gain = st.speaker_gain_pct.load(Ordering::Relaxed);
                                    for frame in data.chunks_mut(channels) {
                                        let s = apply_soft_gain(interp.next_sample(&mut guard), gain);
                                        frame.fill(s);
                                    }
                                }
                            },
                            |_| {},
                            None,
                        )
                        .ok()
                    }
                    cpal::SampleFormat::I16 => {
                        let mut interp = SpeakerInterpolator::new(dst_rate);
                        dev.build_output_stream(
                            &cfg.into(),
                            move |data: &mut [i16], _| {
                                if !st.active.load(Ordering::Relaxed)
                                    || st.mute_speaker.load(Ordering::Relaxed)
                                {
                                    data.fill(0);
                                    return;
                                }
                                if let Ok(mut guard) = q.lock() {
                                    let gain = st.speaker_gain_pct.load(Ordering::Relaxed);
                                    for frame in data.chunks_mut(channels) {
                                        let boosted = apply_soft_gain(interp.next_sample(&mut guard), gain);
                                        let s = (boosted.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                                        frame.fill(s);
                                    }
                                }
                            },
                            |_| {},
                            None,
                        )
                        .ok()
                    }
                    _ => None,
                };
                if let Some(ref s) = stream {
                    let _ = s.play();
                }
                stream
            });

            let mut port_opt = voice_port.and_then(|p| {
                serialport::new(&p, baud)
                    .timeout(Duration::from_millis(6))
                    .open()
                    .ok()
            });

            let mut rx_buf = [0u8; PCM_FRAME_BYTES * 2];
            let mut tx_frame = [0u8; PCM_FRAME_BYTES];
            let mut rx_pending_byte: Option<u8> = None;
            let frame_period = Duration::from_millis(PCM_FRAME_MS);
            let mut next_tick = Instant::now();

            while state.active.load(Ordering::Relaxed) {
                next_tick += frame_period;
                let mut filled = 0usize;
                if let Ok(mut wq) = tx_wav.lock() {
                    while filled < PCM_FRAME_BYTES {
                        if let Some(b) = wq.pop_front() {
                            tx_frame[filled] = b;
                            filled += 1;
                        } else {
                            break;
                        }
                    }
                }
                if filled < PCM_FRAME_BYTES {
                    if let Ok(mut mq) = mic_q.lock() {
                        while filled + 1 < PCM_FRAME_BYTES {
                            let s = mq.pop_front().unwrap_or(0);
                            let le = s.to_le_bytes();
                            tx_frame[filled] = le[0];
                            tx_frame[filled + 1] = le[1];
                            filled += 2;
                        }
                    }
                }

                if let Some(ref mut port) = port_opt {
                    if port.write_all(&tx_frame).is_ok() {
                        state.record_tx(PCM_FRAME_BYTES);
                    }
                    if let Ok(n) = port.read(&mut rx_buf) {
                        if n > 0 {
                            state.record_rx(n);
                            let thr = state.get_vad_threshold();
                            state.record_rx_rms_from_pcm_le(&rx_buf[..n], thr);
                            if let Ok(mut sq) = spk_q.lock() {
                                let mut slice = &rx_buf[..n];
                                if let Some(prev_b) = rx_pending_byte.take() {
                                    if let Some((&first, rest)) = slice.split_first() {
                                        if sq.len() >= MAX_JITTER_SAMPLES {
                                            let _ = sq.pop_front();
                                        }
                                        sq.push_back(i16::from_le_bytes([prev_b, first]));
                                        slice = rest;
                                    }
                                }
                                let mut chunks = slice.chunks_exact(2);
                                for pair in &mut chunks {
                                    if sq.len() >= MAX_JITTER_SAMPLES {
                                        let _ = sq.pop_front();
                                    }
                                    sq.push_back(i16::from_le_bytes([pair[0], pair[1]]));
                                }
                                if let Some(&rem) = chunks.remainder().first() {
                                    rx_pending_byte = Some(rem);
                                }
                            }
                        }
                    }
                } else {
                    state.record_tx(PCM_FRAME_BYTES);
                }

                let now = Instant::now();
                if next_tick > now {
                    std::thread::sleep(next_tick - now);
                } else if now.duration_since(next_tick) > Duration::from_millis(80) {
                    next_tick = now;
                }
            }
        });
    }
}
