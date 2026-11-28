mod wav_io;

use crate::core::audio_bridge::{
    load_and_resample_wav, AudioBridgeState, PCM_FRAME_BYTES, PCM_FRAME_MS, PCM_SAMPLE_RATE,
};
use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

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

    pub fn stop_bridge(&self) {
        self.state.active.store(false, Ordering::SeqCst);
    }

    /// Starts full-duplex 8 kHz 16-bit mono PCM bridge (320 bytes / 20 ms) using selected PC mic/speakers.
    pub fn start_bridge(&self, voice_port: Option<String>, baud: u32) {
        if self.state.active.swap(true, Ordering::SeqCst) {
            return;
        }
        self.state.tx_bytes.store(0, Ordering::Relaxed);
        self.state.rx_bytes.store(0, Ordering::Relaxed);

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
                let src_rate = cfg.sample_rate().0.max(8000);
                let channels = cfg.channels().max(1) as usize;
                let step = (src_rate as f32 / PCM_SAMPLE_RATE as f32).max(1.0);
                let q = mic_q.clone();
                let st = state.clone();

                let stream = match cfg.sample_format() {
                    cpal::SampleFormat::F32 => dev
                        .build_input_stream(
                            &cfg.into(),
                            move |data: &[f32], _| {
                                if !st.active.load(Ordering::Relaxed)
                                    || st.mute_mic.load(Ordering::Relaxed)
                                {
                                    return;
                                }
                                if let Ok(mut guard) = q.lock() {
                                    let frames = data.len() / channels;
                                    let mut pos = 0.0f32;
                                    while (pos as usize) < frames {
                                        let s = data[(pos as usize) * channels];
                                        let sample = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                                        if guard.len() < 16_000 {
                                            guard.push_back(sample);
                                        }
                                        pos += step;
                                    }
                                }
                            },
                            |_| {},
                            None,
                        )
                        .ok(),
                    cpal::SampleFormat::I16 => dev
                        .build_input_stream(
                            &cfg.into(),
                            move |data: &[i16], _| {
                                if !st.active.load(Ordering::Relaxed)
                                    || st.mute_mic.load(Ordering::Relaxed)
                                {
                                    return;
                                }
                                if let Ok(mut guard) = q.lock() {
                                    let frames = data.len() / channels;
                                    let mut pos = 0.0f32;
                                    while (pos as usize) < frames {
                                        let sample = data[(pos as usize) * channels];
                                        if guard.len() < 16_000 {
                                            guard.push_back(sample);
                                        }
                                        pos += step;
                                    }
                                }
                            },
                            |_| {},
                            None,
                        )
                        .ok(),
                    _ => None,
                };
                if let Some(ref s) = stream {
                    let _ = s.play();
                }
                stream
            });

            let _out_stream = find_output_device(&host, &out_name).and_then(|dev| {
                let cfg = dev.default_output_config().ok()?;
                let dst_rate = cfg.sample_rate().0.max(8000);
                let channels = cfg.channels().max(1) as usize;
                let repeat = (dst_rate / PCM_SAMPLE_RATE).max(1) as usize;
                let q = spk_q.clone();
                let st = state.clone();

                let stream = match cfg.sample_format() {
                    cpal::SampleFormat::F32 => dev
                        .build_output_stream(
                            &cfg.into(),
                            move |data: &mut [f32], _| {
                                if !st.active.load(Ordering::Relaxed)
                                    || st.mute_speaker.load(Ordering::Relaxed)
                                {
                                    for sample in data.iter_mut() {
                                        *sample = 0.0;
                                    }
                                    return;
                                }
                                if let Ok(mut guard) = q.lock() {
                                    let mut held = 0.0f32;
                                    let mut rep_left = 0usize;
                                    for frame in data.chunks_mut(channels) {
                                        if rep_left == 0 {
                                            held = guard
                                                .pop_front()
                                                .map(|v| v as f32 / i16::MAX as f32)
                                                .unwrap_or(0.0);
                                            rep_left = repeat;
                                        }
                                        rep_left -= 1;
                                        for ch in frame.iter_mut() {
                                            *ch = held;
                                        }
                                    }
                                }
                            },
                            |_| {},
                            None,
                        )
                        .ok(),
                    cpal::SampleFormat::I16 => dev
                        .build_output_stream(
                            &cfg.into(),
                            move |data: &mut [i16], _| {
                                if !st.active.load(Ordering::Relaxed)
                                    || st.mute_speaker.load(Ordering::Relaxed)
                                {
                                    for sample in data.iter_mut() {
                                        *sample = 0;
                                    }
                                    return;
                                }
                                if let Ok(mut guard) = q.lock() {
                                    let mut held = 0i16;
                                    let mut rep_left = 0usize;
                                    for frame in data.chunks_mut(channels) {
                                        if rep_left == 0 {
                                            held = guard.pop_front().unwrap_or(0);
                                            rep_left = repeat;
                                        }
                                        rep_left -= 1;
                                        for ch in frame.iter_mut() {
                                            *ch = held;
                                        }
                                    }
                                }
                            },
                            |_| {},
                            None,
                        )
                        .ok(),
                    _ => None,
                };
                if let Some(ref s) = stream {
                    let _ = s.play();
                }
                stream
            });

            let mut port_opt = voice_port.and_then(|p| {
                serialport::new(&p, baud)
                    .timeout(Duration::from_millis(15))
                    .open()
                    .ok()
            });

            let mut rx_buf = [0u8; PCM_FRAME_BYTES];
            let mut tx_frame = [0u8; PCM_FRAME_BYTES];

            while state.active.load(Ordering::Relaxed) {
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
                            if let Ok(mut sq) = spk_q.lock() {
                                for pair in rx_buf[..n].chunks_exact(2) {
                                    if sq.len() < 16_000 {
                                        sq.push_back(i16::from_le_bytes([pair[0], pair[1]]));
                                    }
                                }
                            }
                        }
                    }
                } else {
                    state.record_tx(PCM_FRAME_BYTES);
                }

                std::thread::sleep(Duration::from_millis(PCM_FRAME_MS));
            }
        });
    }
}
