//! `halcyon-audio` — Pure-Rust FFT audio spectrum filterbank (`Cava`-grade parity) and BeatTracker.

#![deny(unsafe_code)]

use std::f32::consts::PI;
use std::sync::Arc;

use rustfft::{num_complex::Complex, Fft, FftPlanner};
use serde::{Deserialize, Serialize};

pub mod sfx;

pub use sfx::{scale_wav_bytes, UiSoundBank, UiSoundEffect};

/// Live system volume, microphone, and display brightness telemetry snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AudioSystemSnapshot {
    /// Master render volume in `[0.0, 1.0]` (may exceed `1.0` when software boost is enabled).
    pub master_volume: f32,
    pub master_muted: bool,
    /// Default microphone capture volume in `[0.0, 1.0]`.
    pub mic_volume: f32,
    pub mic_muted: bool,
    /// Primary display brightness in `[0.0, 1.0]`.
    pub brightness: f32,
}

impl Default for AudioSystemSnapshot {
    fn default() -> Self {
        Self {
            master_volume: 0.5,
            master_muted: false,
            mic_volume: 0.8,
            mic_muted: false,
            brightness: 0.75,
        }
    }
}

/// Real-time audio visualizer frame fed to the Desktop Edge Visualizer & Media Dashboard.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpectrumFrame {
    /// Normalized bar heights in `[0.0, 1.0]`.
    pub bars: Vec<f32>,
    /// Bass energy beat pulse in `[0.0, 1.0]` for subtle ambient glow / M3 shape reactivity.
    pub beat_intensity: f32,
    /// True when audio is audible above noise floor (allows `FramePacer` 0-FPS idle when silent).
    pub is_audible: bool,
}

impl SpectrumFrame {
    /// Returns a silent zero-height frame of `bar_count` bars.
    #[must_use]
    pub fn silent(bar_count: usize) -> Self {
        Self {
            bars: vec![0.0; bar_count.clamp(8, 128)],
            beat_intensity: 0.0,
            is_audible: false,
        }
    }
}

/// Logarithmic-band FFT analyzer with Hann windowing, automatic gain smoothing, and gravity falloff.
pub struct SpectrumAnalyzer {
    fft_size: usize,
    sample_rate: f32,
    bar_count: usize,
    sensitivity: f32,
    gravity: f32,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    scratch: Vec<Complex<f32>>,
    buffer: Vec<Complex<f32>>,
    prev_bars: Vec<f32>,
    bass_avg: f32,
}

impl SpectrumAnalyzer {
    /// Creates a new analyzer (e.g., `fft_size = 2048`, `sample_rate = 48000.0`, `bar_count = 48`).
    #[must_use]
    pub fn new(
        fft_size: usize,
        sample_rate: f32,
        bar_count: usize,
        sensitivity: f32,
        gravity: f32,
    ) -> Self {
        let fft_size = fft_size.next_power_of_two().clamp(256, 8192);
        let bar_count = bar_count.clamp(8, 128);
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(fft_size);
        let scratch_len = fft.get_inplace_scratch_len();

        let window: Vec<f32> = (0..fft_size)
            .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / (fft_size - 1) as f32).cos()))
            .collect();

        Self {
            fft_size,
            sample_rate: sample_rate.max(8000.0),
            bar_count,
            sensitivity: sensitivity.clamp(0.1, 5.0),
            gravity: gravity.clamp(0.1, 0.98),
            fft,
            window,
            scratch: vec![Complex::new(0.0, 0.0); scratch_len],
            buffer: vec![Complex::new(0.0, 0.0); fft_size],
            prev_bars: vec![0.0; bar_count],
            bass_avg: 0.0,
        }
    }

    /// Processes a mono PCM slice (`[-1.0, 1.0]`) and outputs a smoothed `SpectrumFrame`.
    pub fn process_pcm(&mut self, samples: &[f32]) -> SpectrumFrame {
        let copy_len = samples.len().min(self.fft_size);
        for (i, slot) in self.buffer.iter_mut().enumerate() {
            let s = if i < copy_len { samples[i] } else { 0.0 };
            *slot = Complex::new(s * self.window[i], 0.0);
        }

        self.fft
            .process_with_scratch(&mut self.buffer, &mut self.scratch);

        let nyquist_bins = self.fft_size / 2;
        let min_hz = 40.0_f32;
        let max_hz = (self.sample_rate * 0.45).min(16_000.0);
        let log_ratio = (max_hz / min_hz).ln();
        let hz_per_bin = self.sample_rate / self.fft_size as f32;

        let mut max_bar = 0.0_f32;
        for b in 0..self.bar_count {
            let f0 = min_hz * (log_ratio * (b as f32 / self.bar_count as f32)).exp();
            let f1 = min_hz * (log_ratio * ((b + 1) as f32 / self.bar_count as f32)).exp();

            let bin0 = ((f0 / hz_per_bin).floor() as usize).clamp(1, nyquist_bins - 1);
            let bin1 = ((f1 / hz_per_bin).ceil() as usize).clamp(bin0 + 1, nyquist_bins);

            let mut peak = 0.0_f32;
            for c in &self.buffer[bin0..bin1] {
                let mag = c.norm() / (self.fft_size as f32 * 0.25);
                if mag > peak {
                    peak = mag;
                }
            }

            let target = (peak.sqrt() * self.sensitivity).clamp(0.0, 1.0);
            let prev = self.prev_bars[b];
            let smoothed = if target >= prev {
                prev + (target - prev) * 0.65
            } else {
                (prev * self.gravity).max(target)
            };
            self.prev_bars[b] = if smoothed < 0.004 { 0.0 } else { smoothed };
            if self.prev_bars[b] > max_bar {
                max_bar = self.prev_bars[b];
            }
        }

        // Sub-bass / kick energy (first ~15% of logarithmic bars).
        let bass_bars = (self.bar_count / 7).max(2);
        let bass_now: f32 =
            self.prev_bars[..bass_bars].iter().copied().sum::<f32>() / bass_bars as f32;
        self.bass_avg = self.bass_avg * 0.92 + bass_now * 0.08;
        let beat_intensity = ((bass_now - self.bass_avg * 1.15) * 3.0).clamp(0.0, 1.0);

        SpectrumFrame {
            bars: self.prev_bars.clone(),
            beat_intensity,
            is_audible: max_bar > 0.01,
        }
    }

    /// Returns the configured bar count.
    #[must_use]
    pub const fn bar_count(&self) -> usize {
        self.bar_count
    }

    /// Updates bar count, gain sensitivity, and gravity falloff live without reallocating the FFT plan.
    pub fn reconfigure(&mut self, bar_count: usize, sensitivity: f32, gravity: f32) {
        let clamped_bars = bar_count.clamp(8, 128);
        if clamped_bars != self.bar_count {
            self.bar_count = clamped_bars;
            self.prev_bars.resize(clamped_bars, 0.0);
        }
        self.sensitivity = sensitivity.clamp(0.1, 5.0);
        self.gravity = gravity.clamp(0.1, 0.98);
    }

    /// Smoothly decays bars toward zero when loopback capture is silent or paused, allowing
    /// `FramePacer` to drop cleanly back to 0-FPS idle once `is_audible` becomes `false`.
    pub fn decay_step(&mut self) -> SpectrumFrame {
        let mut max_bar = 0.0_f32;
        for bar in &mut self.prev_bars {
            let next = *bar * self.gravity;
            *bar = if next < 0.005 { 0.0 } else { next };
            if *bar > max_bar {
                max_bar = *bar;
            }
        }
        self.bass_avg *= 0.85;
        if self.bass_avg < 0.001 {
            self.bass_avg = 0.0;
        }
        SpectrumFrame {
            bars: self.prev_bars.clone(),
            beat_intensity: 0.0,
            is_audible: max_bar > 0.005,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn silence_reports_inaudible_and_sine_wave_excites_target_band() {
        let mut analyzer = SpectrumAnalyzer::new(1024, 48_000.0, 32, 1.2, 0.8);

        let silent = analyzer.process_pcm(&vec![0.0; 1024]);
        assert!(!silent.is_audible);

        // 440 Hz tone should produce clear non-zero energy in middle-low logarithmic bars.
        let tone: Vec<f32> = (0..1024)
            .map(|i| (2.0 * PI * 440.0 * i as f32 / 48_000.0).sin() * 0.8)
            .collect();
        let active = analyzer.process_pcm(&tone);
        assert!(active.is_audible);
        assert!(active.bars.iter().copied().fold(0.0_f32, f32::max) > 0.2);

        // Repeated decay steps must settle cleanly back to 0-FPS idle (`is_audible == false`).
        let mut frame = active;
        for _ in 0..48 {
            frame = analyzer.decay_step();
        }
        assert!(!frame.is_audible);
        assert!(frame.bars.iter().all(|&b| b == 0.0));
    }
}
