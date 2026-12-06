---
title: "halcyon-audio API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-audio
files: 2
loc: 506
---

# `halcyon-audio` — Public API & Symbol Card

> Logarithmic FFT Cava-grade audio spectrum analyzer, BeatTracker, CoreAudio mixer contracts, and UI soundscape engine
> **Internal Dependencies:** None (leaf crate)
> **External Dependencies:** `rustfft`, `serde`, `thiserror`, `tracing`
> **Size:** 2 files, 506 LOC | Back to [[CODE_GRAPH]] & [[index]]

## File & Public Symbol Inventory

### `crates/halcyon-audio/src/lib.rs` (241 LOC)
```rust
// L11
pub mod sfx;
// L17
pub struct AudioSystemSnapshot {
  pub master_volume: f32,
  pub master_muted: bool,
  pub mic_volume: f32,
  pub mic_muted: bool,
  pub brightness: f32,
}
// L42
pub struct SpectrumFrame {
  pub bars: Vec<f32>,
  pub beat_intensity: f32,
  pub is_audible: bool,
}
// L54
pub fn silent(bar_count: usize) -> Self
// L64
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
// L81
pub fn new( fft_size: usize, sample_rate: f32, bar_count: usize, sensitivity: f32, gravity: f32, ) -> Self
// L114
pub fn process_pcm(&mut self, samples: &[f32]) -> SpectrumFrame
// L174
pub const fn bar_count(&self) -> usize {
  self.bar_count
}
// L179
pub fn reconfigure(&mut self, bar_count: usize, sensitivity: f32, gravity: f32)
// L191
pub fn decay_step(&mut self) -> SpectrumFrame
```

### `crates/halcyon-audio/src/sfx.rs` (265 LOC)
```rust
// L11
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
// L27
pub const ALL: &'static [Self] = &[
// L43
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
// L62
pub struct UiSoundBank {
  clips: HashMap<UiSoundEffect, Vec<u8>>,
  source_dir: Option<PathBuf>,
}
// L70
pub fn new() -> Self
// L76
pub fn load_from_dir(sounds_dir: &Path) -> Self
// L98
pub fn insert_raw(&mut self, effect: UiSoundEffect, wav_bytes: Vec<u8>)
// L104
pub fn len(&self) -> usize
// L110
pub fn is_empty(&self) -> bool
// L116
pub fn source_dir(&self) -> Option<&Path>
// L122
pub fn scaled_clip(&self, effect: UiSoundEffect, volume: f32) -> Option<Vec<u8>>
// L137
pub fn scale_wav_bytes(wav: &[u8], gain: f32) -> Option<Vec<u8>>
```
