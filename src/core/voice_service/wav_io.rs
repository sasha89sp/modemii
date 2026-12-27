use super::{find_input_device, find_output_device, VoiceService};
use crate::core::audio_bridge::{load_and_resample_wav, PCM_SAMPLE_RATE};
use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, StreamTrait};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Active microphone recording session whose `cpal::Stream` lives strictly on a worker thread.
pub struct WavRecordSession {
    stop: Arc<std::sync::atomic::AtomicBool>,
    handle: std::thread::JoinHandle<Result<PathBuf>>,
    started_at: Instant,
    file_name: String,
}

impl WavRecordSession {
    pub fn elapsed_sec(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }

    pub fn file_name(&self) -> &str {
        &self.file_name
    }

    pub fn stop_and_save(self) -> Result<PathBuf> {
        use std::sync::atomic::Ordering;
        self.stop.store(true, Ordering::SeqCst);
        self.handle
            .join()
            .map_err(|_| anyhow!("Поток записи WAV завершился аварийно"))?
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

    /// Starts free-length recording from the selected PC microphone until `stop_and_save` is called
    /// (with a 300 s safety cap). The `cpal::Stream` stays inside a dedicated worker thread.
    pub fn start_mic_recording(
        sounds_dir: &Path,
        file_stem: &str,
        input_device: &str,
    ) -> Result<WavRecordSession> {
        use std::sync::atomic::{AtomicBool, Ordering};
        let _ = std::fs::create_dir_all(sounds_dir);
        let clean_stem: String = file_stem
            .trim()
            .trim_end_matches(".wav")
            .trim_end_matches(".WAV")
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        let file_name = if clean_stem.is_empty() {
            format!("phrase_{}.wav", chrono::Local::now().format("%H%M%S"))
        } else {
            format!("{clean_stem}.wav")
        };
        let target = sounds_dir.join(&file_name);
        let in_dev = input_device.to_string();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = stop.clone();
        let (init_tx, init_rx) = std::sync::mpsc::sync_channel::<Result<()>>(1);
        let target_t = target.clone();

        let handle = std::thread::spawn(move || -> Result<PathBuf> {
            let host = cpal::default_host();
            let dev = match find_input_device(&host, &in_dev) {
                Some(d) => d,
                None => {
                    let err = anyhow!("Микрофон ПК не найден");
                    let _ = init_tx.send(Err(anyhow!("Микрофон ПК не найден")));
                    return Err(err);
                }
            };
            let cfg = match dev.default_input_config() {
                Ok(c) => c,
                Err(e) => {
                    let _ = init_tx.send(Err(anyhow!("Ошибка конфигурации микрофона: {e}")));
                    return Err(anyhow!("Ошибка конфигурации микрофона: {e}"));
                }
            };
            let src_rate = cfg.sample_rate().0.max(8000);
            let channels = cfg.channels().max(1) as usize;
            let step = (src_rate as f32 / PCM_SAMPLE_RATE as f32).max(1.0);
            let recorded: Arc<Mutex<Vec<i16>>> = Arc::new(Mutex::new(Vec::new()));
            let rec_clone = recorded.clone();

            let stream_res = match cfg.sample_format() {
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
                ),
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
                ),
                _ => {
                    let _ = init_tx.send(Err(anyhow!("Неподдерживаемый формат аудиопотока микрофона")));
                    return Err(anyhow!("Неподдерживаемый формат аудиопотока микрофона"));
                }
            };
            let stream = match stream_res {
                Ok(s) => s,
                Err(e) => {
                    let _ = init_tx.send(Err(anyhow!("Не удалось открыть микрофон: {e}")));
                    return Err(anyhow!("Не удалось открыть микрофон: {e}"));
                }
            };
            if let Err(e) = stream.play() {
                let _ = init_tx.send(Err(anyhow!("Не удалось запустить запись: {e}")));
                return Err(anyhow!("Не удалось запустить запись: {e}"));
            }
            let _ = init_tx.send(Ok(()));

            let started = std::time::Instant::now();
            while !stop_t.load(Ordering::SeqCst) && started.elapsed() < Duration::from_secs(300) {
                std::thread::sleep(Duration::from_millis(50));
            }
            drop(stream);

            let samples = recorded
                .lock()
                .map(|v| v.clone())
                .unwrap_or_default();
            if samples.len() < 160 {
                return Err(anyhow!("Запись слишком короткая или пустая"));
            }
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: PCM_SAMPLE_RATE,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            };
            let mut writer = hound::WavWriter::create(&target_t, spec)?;
            for s in samples {
                writer.write_sample(s)?;
            }
            writer.finalize()?;
            Ok(target_t)
        });

        match init_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(WavRecordSession {
                stop,
                handle,
                started_at: std::time::Instant::now(),
                file_name,
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => {
                stop.store(true, Ordering::SeqCst);
                Err(anyhow!("Таймаут запуска записи с микрофона"))
            }
        }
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
                                            .map(|v| {
                                                (v as f32 * gain)
                                                    .clamp(i16::MIN as f32, i16::MAX as f32)
                                                    as i16
                                            })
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
