---
title: "halcyon-gpu API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-gpu
files: 4
loc: 745
---

# `halcyon-gpu` — Public API & Symbol Card

> 6-mode Adaptive Multi-GPU & Power Governor (AutoHybrid, dGPU, iGPU, SplitHybrid, LowEndFeatherweight, Gaming, DC Battery) and 0-FPS idle pacer
> **Internal Dependencies:** [[halcyon-config]]
> **External Dependencies:** `serde`, `thiserror`, `tracing`, `wgpu`
> **Size:** 4 files, 745 LOC | Back to [[CODE_GRAPH]] & [[index]]

## File & Public Symbol Inventory

### `crates/halcyon-gpu/src/adapter.rs` (217 LOC)
```rust
// L10
pub enum GpuVendor {
  Nvidia,
  Amd,
  Intel,
  Qualcomm,
  MicrosoftWarp,
  Other(u32),
}
// L22
pub const fn from_pci_id(vendor_id: u32) -> Self {
  match vendor_id {
  0x10DE => Self::Nvidia,
  0x1002 | 0x1022 => Self::Amd,
  0x8086 => Self::Intel,
  0x5143 | 0x4D4F => Self::Qualcomm,
  0x1414 => Self::MicrosoftWarp,
  other => Self::Other(other),
  }
}
// L36
pub enum AdapterClass {
  DiscreteGpu,
  IntegratedGpu,
  VirtualGpu,
  SoftwareCpu,
  Other,
}
// L46
pub struct GpuAdapterDescriptor {
  pub index: usize,
  pub name: String,
  pub vendor: GpuVendor,
  pub class: AdapterClass,
  pub backend: String,
}
// L56
pub struct AdapterSelection {
  pub present_adapter: GpuAdapterDescriptor,
  pub compute_adapter: Option<GpuAdapterDescriptor>,
  pub rationale: String,
}
// L64
pub enum GpuError {
  NoCompatibleAdapter { mode: GpuMode },
}
// L70
pub async fn enumerate_system_adapters() -> Vec<GpuAdapterDescriptor>
// L103
pub fn select_adapters( catalog: &[GpuAdapterDescriptor], config: &GpuPowerConfig, forbid_dgpu_wakeup: bool, ) -> Result<AdapterSelection, GpuError>
```

### `crates/halcyon-gpu/src/frame_pacer.rs` (128 LOC)
```rust
// L10
pub enum FrameDecision {
  PresentNow,
  SleepFor(Duration),
  IdleZeroFps,
}
// L21
pub struct FramePacer {
  dirty_once: bool,
  active_springs: u32,
  audio_visualizer_active: bool,
  shader_wallpaper_active: bool,
  last_present: Option<Instant>,
}
// L38
pub fn new() -> Self
// L49
pub fn mark_dirty(&mut self)
// L54
pub fn set_active_springs(&mut self, count: u32)
// L59
pub fn set_audio_visualizer_active(&mut self, active: bool)
// L64
pub fn set_shader_wallpaper_active(&mut self, active: bool)
// L70
pub fn poll(&self, now: Instant, budget: &RenderBudget) -> FrameDecision
// L108
pub fn record_present(&mut self, now: Instant)
```

### `crates/halcyon-gpu/src/governor.rs` (265 LOC)
```rust
// L9
pub enum PowerSource {
  Ac,
  DcBattery {
  percent: u8,
  windows_battery_saver: bool,
  },
}
// L27
pub enum WorkloadState {
  Desktop,
  FullscreenApp,
  FullscreenGame,
  LockScreen,
}
// L37
pub enum ShadowQuality {
  Off,
  FastAnalytic,
  FullQuartz,
}
// L45
pub struct RenderBudget {
  pub effective_mode: EffectiveRenderMode,
  pub blur_passes: u8,
  pub active_fps_cap: u32,
  pub visualizer_fps_cap: u32,
  pub idle_zero_fps: bool,
  pub allow_shader_wallpapers: bool,
  pub allow_blob_deform: bool,
  pub enable_quartz_finish: bool,
  pub forbid_dgpu_wakeup: bool,
  pub shadow_quality: ShadowQuality,
  pub hold_gaming_dnd: bool,
}
// L73
pub enum EffectiveRenderMode {
  AutoHybrid,
  DedicatedGpu,
  IntegratedGpu,
  SplitHybrid,
  LowEndFeatherweight,
  GamingSuspended,
  DcBatterySaver,
}
// L85
pub struct PowerGovernor {
  config: GpuPowerConfig,
  monitor_refresh_hz: u32,
  power: PowerSource,
  workload: WorkloadState,
}
// L95
pub fn new(config: GpuPowerConfig, monitor_refresh_hz: u32) -> Self
// L105
pub fn set_config(&mut self, config: GpuPowerConfig)
// L110
pub fn set_power_source(&mut self, power: PowerSource)
// L115
pub fn set_workload(&mut self, workload: WorkloadState)
// L121
pub fn evaluate(&self) -> RenderBudget
```

### `crates/halcyon-gpu/src/lib.rs` (135 LOC)
```rust
// L5
pub mod adapter;
// L6
pub mod frame_pacer;
// L7
pub mod governor;
```
