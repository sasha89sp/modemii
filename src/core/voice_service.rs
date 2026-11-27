use crate::core::audio_bridge::{
    load_and_resample_wav, AudioBridgeState, PCM_FRAME_BYTES, PCM_FRAME_MS, PCM_SAMPLE_RATE,
};
use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
pub struct VoiceService {
    pub state: Arc<AudioBridgeState>,
    tx_wav_queue: Arc<Mutex<VecDeque<u8>>>,
    mic_pcm_queue: Arc<Mutex<VecDeque<i16>>>,
    spk_pcm_queue: Arc<Mutex<VecDeque<i16>>>,
}

impl Default for VoiceService {
    fn default() -> Self {
        Self {
            state: Arc::new(AudioBridgeState::default()),
            tx_wav_queue: Arc::new(Mutex::new(VecDeque::new())),
            mic_pcm_queue: Arc::new(Mutex::new(VecDeque::new())),
            spk_pcm_queue: Arc::new(Mutex::new(VecDeque::new())),
        }
    }
}

impl VoiceService {
    pub fn list_wav_files(sounds_dir: &Path) -> Vec<String> {
        let mut files = Vec::new();
        if let Ok(rd) = std::fs::read_dir(sounds_dir) {
            for entry in rd.flatten() {
                let path = entry.path();
                if path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("wav"))
                    .unwrap_or(false)
                {
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        files.push(name.to_string());
                    }
                }
            }
        }
        files.sort();
        files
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

    /// Starts full-duplex 8 kHz 16-bit mono PCM bridge (320 bytes / 20 ms) between PC mic/speakers and voice COM port.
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

        std::thread::spawn(move || {
            let host = cpal::default_host();

            // Capture default microphone into mic_q resampled to 8 kHz i16.
            let _in_stream = host.default_input_device().and_then(|dev| {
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
                                if !st.active.load(Ordering::Relaxed) || st.mute_mic.load(Ordering::Relaxed) {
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
                    _ => None,
                };
                if let Some(ref s) = stream {
                    let _ = s.play();
                }
                stream
            });

            // Playback spk_q to default speaker upsampled from 8 kHz.
            let _out_stream = host.default_output_device().and_then(|dev| {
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
                                if !st.active.load(Ordering::Relaxed) || st.mute_speaker.load(Ordering::Relaxed) {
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
                // Build 320-byte TX frame (WAV phrase priority, then PC microphone).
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
                    // Offline local preview mode: track WAV/mic TX frames cleanly.
                    state.record_tx(PCM_FRAME_BYTES);
                }

                std::thread::sleep(Duration::from_millis(PCM_FRAME_MS));
            }
        });
    }

    /// Records a voice phrase directly from the PC microphone into `UserData/Sounds/<stem>.wav` (8 kHz 16-bit mono).
    pub fn record_mic_wav(sounds_dir: &Path, file_stem: &str, duration_sec: u64) -> Result<PathBuf> {
        let host = cpal::default_host();
        let dev = host
            .default_input_device()
            .ok_or_else(|| anyhow!("Микрофон ПК не найден"))?;
        let cfg = dev.default_input_config()?;
        let src_rate = cfg.sample_rate().0.max(8000);
        let channels = cfg.channels().max(1) as usize;
        let step = (src_rate as f32 / PCM_SAMPLE_RATE as f32).max(1.0);

        let recorded: Arc<Mutex<Vec<i16>>> = Arc::new(Mutex::new(Vec::new()));
        let rec_clone = recorded.clone();

        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_input_stream(
                &cfg.into(),
                move |data: &[f32], _| {
                    if let Ok(mut v) = rec_clone.lock() {
                        let frames = data.len() / channels;
                        let mut pos = 0.0f32;
                        while (pos as usize) < frames {
                            let s = data[(pos as usize) * channels];
                            v.push((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16);
                            pos += step;
                        }
                    }
                },
                |_| {},
                None,
            )?,
            cpal::SampleFormat::I16 => dev.build_input_stream(
                &cfg.into(),
                move |data: &[i16], _| {
                    if let Ok(mut v) = rec_clone.lock() {
                        let frames = data.len() / channels;
                        let mut pos = 0.0f32;
                        while (pos as usize) < frames {
                            v.push(data[(pos as usize) * channels]);
                            pos += step;
                        }
                    }
                },
                |_| {},
                None,
            )?,
            _ => return Err(anyhow!("Неподдерживаемый формат аудиопотока микрофона")),
        };

        stream.play()?;
        std::thread::sleep(Duration::from_secs(duration_sec.max(1)));
        drop(stream);

        let clean_stem: String = file_stem
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        let name = if clean_stem.is_empty() {
            format!("phrase_{}.wav", chrono::Local::now().format("%H%M%S"))
        } else {
            format!("{clean_stem}.wav")
        };
        let target = sounds_dir.join(name);

        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: PCM_SAMPLE_RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&target, spec)?;
        if let Ok(samples) = recorded.lock() {
            for &s in samples.iter() {
                writer.write_sample(s)?;
            }
        }
        writer.finalize()?;
        Ok(target)
    }

    /// Plays a WAV file locally on the PC default speaker for previewing before sending to a call.
    pub fn preview_wav_locally(sounds_dir: &Path, filename: &str) -> Result<()> {
        let path = sounds_dir.join(filename);
        let pcm = load_and_resample_wav(&path)?;
        let samples: Vec<i16> = pcm
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        if samples.is_empty() {
            return Err(anyhow!("Файл WAV пуст"));
        }

        std::thread::spawn(move || {
            let host = cpal::default_host();
            let Some(dev) = host.default_output_device() else { return };
            let Ok(cfg) = dev.default_output_config() else { return };
            let dst_rate = cfg.sample_rate().0.max(8000);
            let channels = cfg.channels().max(1) as usize;
            let repeat = (dst_rate / PCM_SAMPLE_RATE).max(1) as usize;
            let total_ms = ((samples.len() as u64) * 1000 / PCM_SAMPLE_RATE as u64).max(300) + 150;

            let queue = Arc::new(Mutex::new(VecDeque::from(samples)));
            let q_clone = queue.clone();
            let stream = match cfg.sample_format() {
                cpal::SampleFormat::F32 => dev
                    .build_output_stream(
                        &cfg.into(),
                        move |data: &mut [f32], _| {
                            if let Ok(mut guard) = q_clone.lock() {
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
                _ => None,
            };
            if let Some(s) = stream {
                let _ = s.play();
                std::thread::sleep(Duration::from_millis(total_ms.min(15_000)));
            }
        });
        Ok(())
    }

    pub fn delete_wav_file(sounds_dir: &Path, filename: &str) -> Result<()> {
        let path = sounds_dir.join(filename);
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        Ok(())
    }
}
