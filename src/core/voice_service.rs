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

fn find_input_device(host: &cpal::Host, name: &str) -> Option<cpal::Device> {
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

fn find_output_device(host: &cpal::Host, name: &str) -> Option<cpal::Device> {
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

    /// Imports an external `.wav` file from disk, resampling to 8 kHz 16-bit mono PCM into `UserData/Sounds/`.
    pub fn import_wav_file(src_path: &Path, sounds_dir: &Path) -> Result<PathBuf> {
        let pcm = load_and_resample_wav(src_path)?;
        if pcm.is_empty() {
            return Err(anyhow!("Выбранный WAV-файл пуст"));
        }
        let stem = src_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("imported");
        let clean_stem: String = stem
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == ' ')
            .collect::<String>()
            .trim()
            .replace(' ', "_");
        let file_name = if clean_stem.is_empty() {
            format!("import_{}.wav", chrono::Local::now().format("%H%M%S"))
        } else {
            format!("{clean_stem}.wav")
        };
        let target = sounds_dir.join(file_name);

        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: PCM_SAMPLE_RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&target, spec)?;
        for chunk in pcm.chunks_exact(2) {
            writer.write_sample(i16::from_le_bytes([chunk[0], chunk[1]]))?;
        }
        writer.finalize()?;
        Ok(target)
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

    /// Records a voice phrase directly from the selected PC microphone into `UserData/Sounds/<stem>.wav`.
    pub fn record_mic_wav(
        sounds_dir: &Path,
        file_stem: &str,
        duration_sec: u64,
        input_device: &str,
    ) -> Result<PathBuf> {
        let host = cpal::default_host();
        let dev = find_input_device(&host, input_device)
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

    /// Plays a WAV file locally on the selected PC speaker with volume scaling (`0..=100`).
    pub fn play_wav_on_speaker(
        sounds_dir: &Path,
        filename: &str,
        volume_pct: u8,
        output_device: &str,
    ) -> Result<()> {
        let path = sounds_dir.join(filename);
        let pcm = load_and_resample_wav(&path)?;
        let samples: Vec<i16> = pcm
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        if samples.is_empty() {
            return Err(anyhow!("Файл WAV пуст"));
        }
        let gain = (volume_pct.min(100) as f32) / 100.0;
        let out_name = output_device.to_string();

        std::thread::spawn(move || {
            let host = cpal::default_host();
            let Some(dev) = find_output_device(&host, &out_name) else {
                return;
            };
            let Ok(cfg) = dev.default_output_config() else {
                return;
            };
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
                                            .map(|v| (v as f32 / i16::MAX as f32) * gain)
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
                            if let Ok(mut guard) = q_clone.lock() {
                                let mut held = 0i16;
                                let mut rep_left = 0usize;
                                for frame in data.chunks_mut(channels) {
                                    if rep_left == 0 {
                                        held = guard
                                            .pop_front()
                                            .map(|v| (v as f32 * gain).clamp(i16::MIN as f32, i16::MAX as f32) as i16)
                                            .unwrap_or(0);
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
