use anyhow::Result;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Huawei E173 voice audio frame specification: 8 kHz, 16-bit signed LE, mono = 320 bytes / 20 ms.
pub const PCM_SAMPLE_RATE: u32 = 8000;
pub const PCM_FRAME_BYTES: usize = 320;
pub const PCM_FRAME_MS: u64 = 20;

pub struct AudioBridgeState {
    pub active: AtomicBool,
    pub mute_mic: AtomicBool,
    pub mute_speaker: AtomicBool,
    pub tx_bytes: AtomicU64,
    pub rx_bytes: AtomicU64,
}

impl Default for AudioBridgeState {
    fn default() -> Self {
        Self {
            active: AtomicBool::new(false),
            mute_mic: AtomicBool::new(false),
            mute_speaker: AtomicBool::new(false),
            tx_bytes: AtomicU64::new(0),
            rx_bytes: AtomicU64::new(0),
        }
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
}

/// Resamples any PCM WAV file into Huawei-compatible 8 kHz, 16-bit mono PCM bytes.
pub fn load_and_resample_wav(path: &Path) -> Result<Vec<u8>> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    let channels = spec.channels.max(1) as usize;

    let raw_samples: Vec<i16> = reader.samples::<i16>().filter_map(Result::ok).collect();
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
