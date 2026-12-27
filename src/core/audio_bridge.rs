use anyhow::{bail, Result};
use hound::SampleFormat;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Huawei E173 voice audio frame specification: 8 kHz, 16-bit signed LE, mono = 320 bytes / 20 ms.
pub const PCM_SAMPLE_RATE: u32 = 8000;
pub const PCM_FRAME_BYTES: usize = 320;
pub const PCM_FRAME_MS: u64 = 20;
/// Default RMS speech threshold on signed 16-bit PCM (`0..=32767`) for remote IVR voice detection.
pub const DEFAULT_VAD_RMS_THRESHOLD: u32 = 380;

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub struct AudioBridgeState {
    pub active: AtomicBool,
    pub mute_mic: AtomicBool,
    pub mute_speaker: AtomicBool,
    pub speaker_gain_pct: AtomicU32,
    pub mic_gain_pct: AtomicU32,
    pub vad_rms_threshold: AtomicU32,
    pub tx_bytes: AtomicU64,
    pub rx_bytes: AtomicU64,
    /// Instantaneous RMS level of incoming modem PCM frame (0..=32767).
    pub rx_rms: AtomicU32,
    /// Peak RMS level observed since the last `reset_vad()`.
    pub rx_peak_rms: AtomicU32,
    /// Becomes true once remote voice exceeded `vad_rms_threshold` during the current call/arming.
    pub rx_speech_active: AtomicBool,
    /// Unix epoch ms of the last incoming frame exceeding the speech threshold (0 = none yet).
    pub last_rx_voice_ms: AtomicU64,
}

impl Default for AudioBridgeState {
    fn default() -> Self {
        Self {
            active: AtomicBool::new(false),
            mute_mic: AtomicBool::new(false),
            mute_speaker: AtomicBool::new(false),
            speaker_gain_pct: AtomicU32::new(160),
            mic_gain_pct: AtomicU32::new(120),
            vad_rms_threshold: AtomicU32::new(DEFAULT_VAD_RMS_THRESHOLD),
            tx_bytes: AtomicU64::new(0),
            rx_bytes: AtomicU64::new(0),
            rx_rms: AtomicU32::new(0),
            rx_peak_rms: AtomicU32::new(0),
            rx_speech_active: AtomicBool::new(false),
            last_rx_voice_ms: AtomicU64::new(0),
        }
    }
}

/// Applies percentage gain (25..=300%) with a soft-knee limiter above 0.80 so boosted voices stay clean.
pub fn apply_soft_gain(sample: f32, gain_pct: u32) -> f32 {
    let gain = (gain_pct.clamp(25, 300) as f32) / 100.0;
    let x = sample * gain;
    let abs = x.abs();
    if abs <= 0.80 {
        x
    } else {
        let sign = x.signum();
        let excess = (abs - 0.80) / 0.20;
        sign * (0.80 + 0.19 * excess.tanh())
    }
}

impl AudioBridgeState {
    pub fn record_tx(&self, bytes: usize) {
        if !self.mute_mic.load(Ordering::Relaxed) {
            self.tx_bytes.fetch_add(bytes as u64, Ordering::Relaxed);
        }
    }

    pub fn record_rx(&self, bytes: usize) {
        if !self.mute_speaker.load(Ordering::Relaxed) {
            self.rx_bytes.fetch_add(bytes as u64, Ordering::Relaxed);
        }
    }

    pub fn set_vad_threshold(&self, threshold: u32) {
        self.vad_rms_threshold
            .store(threshold.clamp(80, 5000), Ordering::Relaxed);
    }

    pub fn get_vad_threshold(&self) -> u32 {
        self.vad_rms_threshold.load(Ordering::Relaxed).clamp(80, 5000)
    }

    pub fn reset_vad(&self) {
        self.rx_rms.store(0, Ordering::Relaxed);
        self.rx_peak_rms.store(0, Ordering::Relaxed);
        self.rx_speech_active.store(false, Ordering::Relaxed);
        self.last_rx_voice_ms.store(0, Ordering::Relaxed);
    }

    /// Updates RX RMS energy directly from an 8 kHz signed 16-bit LE PCM slice.
    pub fn record_rx_rms_from_pcm_le(&self, pcm_bytes: &[u8], threshold: u32) {
        let mut sum_sq: u64 = 0;
        let mut count: u64 = 0;
        for pair in pcm_bytes.chunks_exact(2) {
            let s = i16::from_le_bytes([pair[0], pair[1]]) as i64;
            sum_sq = sum_sq.saturating_add((s * s) as u64);
            count += 1;
        }
        if count == 0 {
            return;
        }
        let rms = ((sum_sq as f64 / count as f64).sqrt()).clamp(0.0, i16::MAX as f64) as u32;
        self.rx_rms.store(rms, Ordering::Relaxed);
        self.rx_peak_rms.fetch_max(rms, Ordering::Relaxed);
        if rms >= threshold {
            self.rx_speech_active.store(true, Ordering::Relaxed);
            self.last_rx_voice_ms.store(now_unix_ms(), Ordering::Relaxed);
        }
    }

    pub fn has_rx_speech_started(&self) -> bool {
        self.rx_speech_active.load(Ordering::Relaxed)
    }

    pub fn rx_peak_rms(&self) -> u32 {
        self.rx_peak_rms.load(Ordering::Relaxed)
    }

    pub fn ms_since_last_rx_voice(&self) -> Option<u64> {
        let last = self.last_rx_voice_ms.load(Ordering::Relaxed);
        if last == 0 {
            None
        } else {
            Some(now_unix_ms().saturating_sub(last))
        }
    }
}

/// Resamples any supported PCM (8/16/24/32-bit int) or 32-bit float WAV file into
/// Huawei-compatible 8 kHz, 16-bit mono PCM bytes. Returns an error on unsupported/empty files.
pub fn load_and_resample_wav(path: &Path) -> Result<Vec<u8>> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    if spec.sample_rate == 0 {
        bail!("WAV {} имеет нулевую частоту дискретизации", path.display());
    }
    let channels = spec.channels.max(1) as usize;

    let raw_samples: Vec<i16> = match (spec.sample_format, spec.bits_per_sample) {
        (SampleFormat::Int, 8) => reader
            .samples::<i32>()
            .filter_map(Result::ok)
            .map(|s| ((s << 8).clamp(i16::MIN as i32, i16::MAX as i32)) as i16)
            .collect(),
        (SampleFormat::Int, 16) => reader.samples::<i16>().filter_map(Result::ok).collect(),
        (SampleFormat::Int, 24) => reader
            .samples::<i32>()
            .filter_map(Result::ok)
            .map(|s| (s >> 8).clamp(i16::MIN as i32, i16::MAX as i32) as i16)
            .collect(),
        (SampleFormat::Int, 32) => reader
            .samples::<i32>()
            .filter_map(Result::ok)
            .map(|s| (s >> 16).clamp(i16::MIN as i32, i16::MAX as i32) as i16)
            .collect(),
        (SampleFormat::Float, 32) => reader
            .samples::<f32>()
            .filter_map(Result::ok)
            .map(|s| (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)
            .collect(),
        (fmt, bits) => bail!(
            "Неподдерживаемый формат WAV ({fmt:?} {bits}-bit). Сохраните как PCM 16-bit WAV"
        ),
    };

    if raw_samples.is_empty() {
        bail!(
            "WAV {} пустой (0 сэмплов, формат {:?} {}-bit). Пересохраните в PCM 16-bit WAV",
            path.display(),
            spec.sample_format,
            spec.bits_per_sample
        );
    }

    let mono: Vec<i16> = raw_samples
        .chunks(channels)
        .map(|ch| {
            let sum: i32 = ch.iter().map(|&s| s as i32).sum();
            (sum / channels as i32) as i16
        })
        .collect();

    if spec.sample_rate == PCM_SAMPLE_RATE {
        let mut bytes = Vec::with_capacity(mono.len() * 2);
        for s in mono {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        return Ok(bytes);
    }

    let ratio = spec.sample_rate as f64 / PCM_SAMPLE_RATE as f64;
    let out_len = ((mono.len() as f64) / ratio).max(1.0) as usize;
    let mut bytes = Vec::with_capacity(out_len * 2);
    for i in 0..out_len {
        let src_idx = ((i as f64) * ratio) as usize;
        let sample = mono.get(src_idx).copied().unwrap_or(0);
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    Ok(bytes)
}
