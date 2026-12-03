---
title: "halcyon-audio API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-audio
files: 1
loc: 153
---

# `halcyon-audio` — Public API & Symbol Card

> Logarithmic FFT Cava-grade audio spectrum analyzer, BeatTracker, CoreAudio mixer contracts, and UI soundscape engine
> **Internal Dependencies:** None (leaf crate)
> **External Dependencies:** `rustfft`, `serde`
> **Size:** 1 files, 153 LOC | Back to [[CODE_GRAPH]] & [[index]]

## File & Public Symbol Inventory

### `crates/halcyon-audio/src/lib.rs` (153 LOC)
```rust
// L13
pub struct SpectrumFrame {
  pub bars: Vec<f32>,
  pub beat_intensity: f32,
  pub is_audible: bool,
}
// L23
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
// L40
pub fn new( fft_size: usize, sample_rate: f32, bar_count: usize, sensitivity: f32, gravity: f32, ) -> Self
// L73
pub fn process_pcm(&mut self, samples: &[f32]) -> SpectrumFrame
```
