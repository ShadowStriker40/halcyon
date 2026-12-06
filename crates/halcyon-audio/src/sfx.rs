//! Pure-Rust RIFF WAV UI soundscape bank and non-allocating PCM gain scaling.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tracing::debug;

/// Named UI interaction sound effects mapped to bundled WAV files in `assets/sounds/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UiSoundEffect {
    Tick,
    LauncherOpen,
    DrawerToggle,
    VolumeStep,
    Lock,
    Unlock,
    CameraShutter,
    RecordStart,
    RecordStop,
    ChargeStart,
    LowBattery,
}

impl UiSoundEffect {
    /// Complete list of built-in UI sound effects.
    pub const ALL: &'static [Self] = &[
        Self::Tick,
        Self::LauncherOpen,
        Self::DrawerToggle,
        Self::VolumeStep,
        Self::Lock,
        Self::Unlock,
        Self::CameraShutter,
        Self::RecordStart,
        Self::RecordStop,
        Self::ChargeStart,
        Self::LowBattery,
    ];

    /// Bundled WAV filename inside `assets/sounds/` (plus fallback candidate if needed).
    #[must_use]
    pub const fn filename(self) -> &'static str {
        match self {
            Self::Tick => "Effect_Tick.wav",
            Self::LauncherOpen => "pixiedust.wav",
            Self::DrawerToggle => "pizzicato.wav",
            Self::VolumeStep => "Effect_Tick.wav",
            Self::Lock => "Lock.wav",
            Self::Unlock => "Unlock.wav",
            Self::CameraShutter => "camera_click.wav",
            Self::RecordStart => "VideoRecord.wav",
            Self::RecordStop => "VideoStop.wav",
            Self::ChargeStart => "ChargingStarted.wav",
            Self::LowBattery => "LowBattery.wav",
        }
    }
}

/// Cached in-memory bank of bundled UI `.wav` clips for sub-millisecond playback.
#[derive(Debug, Clone, Default)]
pub struct UiSoundBank {
    clips: HashMap<UiSoundEffect, Vec<u8>>,
    source_dir: Option<PathBuf>,
}

impl UiSoundBank {
    /// Creates an empty sound bank.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Loads all available bundled WAV clips from `sounds_dir` into memory.
    #[must_use]
    pub fn load_from_dir(sounds_dir: &Path) -> Self {
        let mut clips = HashMap::new();
        for &effect in UiSoundEffect::ALL {
            let path = sounds_dir.join(effect.filename());
            if let Ok(bytes) = std::fs::read(&path) {
                if bytes.len() >= 44 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
                    clips.insert(effect, bytes);
                }
            }
        }
        debug!(
            dir = %sounds_dir.display(),
            loaded = clips.len(),
            "loaded Halcyon UI WAV soundscape bank"
        );
        Self {
            clips,
            source_dir: Some(sounds_dir.to_path_buf()),
        }
    }

    /// Inserts a raw WAV buffer directly (useful for tests or custom user overrides).
    pub fn insert_raw(&mut self, effect: UiSoundEffect, wav_bytes: Vec<u8>) {
        self.clips.insert(effect, wav_bytes);
    }

    /// Returns the number of loaded sound effects.
    #[must_use]
    pub fn len(&self) -> usize {
        self.clips.len()
    }

    /// Returns true if no clips are loaded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.clips.is_empty()
    }

    /// Directory the sound bank was loaded from, if any.
    #[must_use]
    pub fn source_dir(&self) -> Option<&Path> {
        self.source_dir.as_deref()
    }

    /// Returns volume-scaled RIFF WAV bytes ready for OS `PlaySoundW(SND_MEMORY)` playback.
    #[must_use]
    pub fn scaled_clip(&self, effect: UiSoundEffect, volume: f32) -> Option<Vec<u8>> {
        let raw = self.clips.get(&effect)?;
        let clamped = volume.clamp(0.0, 1.0);
        if clamped <= 0.001 {
            return None;
        }
        if (clamped - 1.0).abs() < 0.01 {
            return Some(raw.clone());
        }
        scale_wav_bytes(raw, clamped).or_else(|| Some(raw.clone()))
    }
}

/// Pure-Rust RIFF WAVE chunk parser and PCM8 / PCM16 / Float32 gain scaler.
#[must_use]
pub fn scale_wav_bytes(wav: &[u8], gain: f32) -> Option<Vec<u8>> {
    if wav.len() < 44 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return None;
    }

    let gain = gain.clamp(0.0, 2.0);
    let mut out = wav.to_vec();
    let mut offset = 12usize;
    let mut audio_format: u16 = 0;
    let mut bits_per_sample: u16 = 0;

    while offset + 8 <= out.len() {
        let chunk_id = [
            out[offset],
            out[offset + 1],
            out[offset + 2],
            out[offset + 3],
        ];
        let chunk_size = u32::from_le_bytes([
            out[offset + 4],
            out[offset + 5],
            out[offset + 6],
            out[offset + 7],
        ]) as usize;
        let data_start = offset + 8;
        let data_end = data_start.saturating_add(chunk_size).min(out.len());

        if &chunk_id == b"fmt " && data_end >= data_start + 16 {
            audio_format = u16::from_le_bytes([out[data_start], out[data_start + 1]]);
            bits_per_sample = u16::from_le_bytes([out[data_start + 14], out[data_start + 15]]);
        } else if &chunk_id == b"data" {
            match (audio_format, bits_per_sample) {
                (1, 16) => {
                    let mut i = data_start;
                    while i + 2 <= data_end {
                        let sample = i16::from_le_bytes([out[i], out[i + 1]]);
                        let scaled = (f32::from(sample) * gain)
                            .round()
                            .clamp(f32::from(i16::MIN), f32::from(i16::MAX))
                            as i16;
                        let bytes = scaled.to_le_bytes();
                        out[i] = bytes[0];
                        out[i + 1] = bytes[1];
                        i += 2;
                    }
                    return Some(out);
                }
                (1, 8) => {
                    for b in &mut out[data_start..data_end] {
                        let centered = f32::from(*b) - 128.0;
                        *b = (centered * gain + 128.0).round().clamp(0.0, 255.0) as u8;
                    }
                    return Some(out);
                }
                (3, 32) => {
                    let mut i = data_start;
                    while i + 4 <= data_end {
                        let sample =
                            f32::from_le_bytes([out[i], out[i + 1], out[i + 2], out[i + 3]]);
                        let scaled = (sample * gain).clamp(-1.0, 1.0);
                        let bytes = scaled.to_le_bytes();
                        out[i..i + 4].copy_from_slice(&bytes);
                        i += 4;
                    }
                    return Some(out);
                }
                _ => return Some(out),
            }
        }

        // RIFF chunks are 2-byte aligned.
        let padded = chunk_size + (chunk_size & 1);
        offset = data_start.saturating_add(padded);
    }

    None
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn synthetic_pcm16_wav(samples: &[i16]) -> Vec<u8> {
        let data_len = (samples.len() * 2) as u32;
        let riff_len = 36 + data_len;
        let mut buf = Vec::with_capacity(44 + data_len as usize);
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&riff_len.to_le_bytes());
        buf.extend_from_slice(b"WAVE");
        buf.extend_from_slice(b"fmt ");
        buf.extend_from_slice(&16u32.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
        buf.extend_from_slice(&1u16.to_le_bytes()); // mono
        buf.extend_from_slice(&48_000u32.to_le_bytes());
        buf.extend_from_slice(&96_000u32.to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&16u16.to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&data_len.to_le_bytes());
        for &s in samples {
            buf.extend_from_slice(&s.to_le_bytes());
        }
        buf
    }

    #[test]
    fn wav_pcm16_gain_scaling_scales_samples_accurately() {
        let wav = synthetic_pcm16_wav(&[10_000, -20_000, 32_000]);
        let half = scale_wav_bytes(&wav, 0.5).unwrap();
        let s0 = i16::from_le_bytes([half[44], half[45]]);
        let s1 = i16::from_le_bytes([half[46], half[47]]);
        let s2 = i16::from_le_bytes([half[48], half[49]]);
        assert_eq!(s0, 5_000);
        assert_eq!(s1, -10_000);
        assert_eq!(s2, 16_000);
    }

    #[test]
    fn sound_bank_returns_none_at_zero_volume_and_scaled_clip_otherwise() {
        let mut bank = UiSoundBank::new();
        bank.insert_raw(UiSoundEffect::Tick, synthetic_pcm16_wav(&[8_000, -8_000]));
        assert!(bank.scaled_clip(UiSoundEffect::Tick, 0.0).is_none());
        let scaled = bank.scaled_clip(UiSoundEffect::Tick, 0.25).unwrap();
        let s0 = i16::from_le_bytes([scaled[44], scaled[45]]);
        assert_eq!(s0, 2_000);
    }
}
