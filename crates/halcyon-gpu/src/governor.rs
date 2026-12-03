//! Real-time power, workload, and quality budget governor across all 6 GPU/power modes.

use serde::{Deserialize, Serialize};

use halcyon_config::{GpuMode, GpuPowerConfig};

/// Live electrical power state reported by Windows (`GetSystemPowerStatus`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerSource {
    /// Wall / AC adapter connected.
    Ac,
    /// Unplugged on laptop battery.
    DcBattery {
        percent: u8,
        windows_battery_saver: bool,
    },
}

impl Default for PowerSource {
    fn default() -> Self {
        Self::Ac
    }
}

/// Active desktop foreground workload detected by `halcyon-win11`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WorkloadState {
    #[default]
    Desktop,
    FullscreenApp,
    FullscreenGame,
    LockScreen,
}

/// Shadow & glass materiality fidelity tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShadowQuality {
    Off,
    FastAnalytic,
    FullQuartz,
}

/// Computed per-frame rendering & GPU budget enforced by `halcyon-ui` and `halcyon-shell`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderBudget {
    /// Human-readable active profile badge shown in the Bar `gpuModePill` widget.
    pub effective_mode: EffectiveRenderMode,
    /// Number of Dual-Kawase blur passes (`0` = tinted solid/acrylic quartz, `1..=3` = GPU Kawase).
    pub blur_passes: u8,
    /// Target presentation FPS when actively animating (`0` = suspended in background).
    pub active_fps_cap: u32,
    /// Audio visualizer update cap (`0` = paused).
    pub visualizer_fps_cap: u32,
    /// Drop GPU presentation to 0 FPS when scene is static.
    pub idle_zero_fps: bool,
    /// Whether animated video/GIF/shader wallpapers are permitted to tick.
    pub allow_shader_wallpapers: bool,
    /// Whether liquid blob wave deformation and M3 desktop shapes animate.
    pub allow_blob_deform: bool,
    /// Whether optical grain + specular inner hairline passes run.
    pub enable_quartz_finish: bool,
    /// Whether discrete GPU wakeup is strictly prohibited.
    pub forbid_dgpu_wakeup: bool,
    /// Shadow fidelity tier.
    pub shadow_quality: ShadowQuality,
    /// Whether `gaming` DND notification hold should be engaged.
    pub hold_gaming_dnd: bool,
}

/// Resolved effective mode after combining user `GpuMode` with live `PowerSource` and `WorkloadState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EffectiveRenderMode {
    AutoHybrid,
    DedicatedGpu,
    IntegratedGpu,
    SplitHybrid,
    LowEndFeatherweight,
    GamingSuspended,
    DcBatterySaver,
}

/// Stateful governor that computes deterministic `RenderBudget` updates from live OS telemetry.
#[derive(Debug, Clone)]
pub struct PowerGovernor {
    config: GpuPowerConfig,
    monitor_refresh_hz: u32,
    power: PowerSource,
    workload: WorkloadState,
}

impl PowerGovernor {
    /// Creates a new governor for a monitor running at `monitor_refresh_hz` (e.g., 60, 144, 240).
    #[must_use]
    pub fn new(config: GpuPowerConfig, monitor_refresh_hz: u32) -> Self {
        Self {
            config,
            monitor_refresh_hz: monitor_refresh_hz.clamp(30, 540),
            power: PowerSource::Ac,
            workload: WorkloadState::Desktop,
        }
    }

    /// Updates configuration live (e.g., from Halcyon Studio GPU mode switch).
    pub fn set_config(&mut self, config: GpuPowerConfig) {
        self.config = config;
    }

    /// Updates AC/DC battery state.
    pub fn set_power_source(&mut self, power: PowerSource) {
        self.power = power;
    }

    /// Updates active foreground workload (Desktop, FullscreenGame, LockScreen).
    pub fn set_workload(&mut self, workload: WorkloadState) {
        self.workload = workload;
    }

    /// Evaluates the exact real-time `RenderBudget`.
    #[must_use]
    pub fn evaluate(&self) -> RenderBudget {
        let native_cap = if self.config.max_fps_cap > 0 {
            self.config.max_fps_cap.min(self.monitor_refresh_hz)
        } else {
            self.monitor_refresh_hz
        };

        // 1. Gaming Mode takes highest priority so games never lose a single frame.
        let gaming_active = self.config.gaming.manual_enabled
            || (self.config.gaming.auto_detect_fullscreen_games
                && self.workload == WorkloadState::FullscreenGame);
        if gaming_active {
            return RenderBudget {
                effective_mode: EffectiveRenderMode::GamingSuspended,
                blur_passes: 0,
                active_fps_cap: 0,
                visualizer_fps_cap: if self.config.gaming.pause_visualizers {
                    0
                } else {
                    30
                },
                idle_zero_fps: true,
                allow_shader_wallpapers: !self.config.gaming.pause_wallpapers,
                allow_blob_deform: false,
                enable_quartz_finish: false,
                forbid_dgpu_wakeup: true,
                shadow_quality: ShadowQuality::Off,
                hold_gaming_dnd: self.config.gaming.suppress_notifications,
            };
        }

        // 2. Low-End PC Featherweight mode (explicit or critical battery).
        let critical_battery = matches!(
            self.power,
            PowerSource::DcBattery { percent, windows_battery_saver }
                if windows_battery_saver || percent <= self.config.battery.critical_battery_percent
        );
        if self.config.mode == GpuMode::LowEndFeatherweight || critical_battery {
            return RenderBudget {
                effective_mode: EffectiveRenderMode::LowEndFeatherweight,
                blur_passes: 0,
                active_fps_cap: native_cap.min(60),
                visualizer_fps_cap: 30,
                idle_zero_fps: true,
                allow_shader_wallpapers: false,
                allow_blob_deform: false,
                enable_quartz_finish: true,
                forbid_dgpu_wakeup: true,
                shadow_quality: ShadowQuality::FastAnalytic,
                hold_gaming_dnd: false,
            };
        }

        // 3. DC Battery Saver throttling while unplugged.
        if self.config.battery.auto_throttle_on_dc
            && matches!(self.power, PowerSource::DcBattery { .. })
        {
            return RenderBudget {
                effective_mode: EffectiveRenderMode::DcBatterySaver,
                blur_passes: self.config.battery.max_blur_passes_on_dc.min(1),
                active_fps_cap: native_cap.min(60),
                visualizer_fps_cap: self.config.battery.visualizer_fps_cap_on_dc,
                idle_zero_fps: true,
                allow_shader_wallpapers: !self.config.battery.pause_video_wallpapers_on_dc,
                allow_blob_deform: false,
                enable_quartz_finish: true,
                forbid_dgpu_wakeup: self.config.battery.prevent_dgpu_wakeup,
                shadow_quality: ShadowQuality::FastAnalytic,
                hold_gaming_dnd: false,
            };
        }

        // 4. AC Power full fidelity modes.
        let ac_blur = self.config.ac_blur_passes.min(3);
        let pause_video_behind_fs = self.workload == WorkloadState::FullscreenApp;
        match self.config.mode {
            GpuMode::AutoHybrid => RenderBudget {
                effective_mode: EffectiveRenderMode::AutoHybrid,
                blur_passes: ac_blur.min(2),
                active_fps_cap: native_cap,
                visualizer_fps_cap: native_cap.min(120),
                idle_zero_fps: self.config.idle_zero_fps_pacing,
                allow_shader_wallpapers: !pause_video_behind_fs,
                allow_blob_deform: true,
                enable_quartz_finish: true,
                forbid_dgpu_wakeup: true,
                shadow_quality: ShadowQuality::FullQuartz,
                hold_gaming_dnd: false,
            },
            GpuMode::DedicatedGpu => RenderBudget {
                effective_mode: EffectiveRenderMode::DedicatedGpu,
                blur_passes: ac_blur.max(2).min(3),
                active_fps_cap: native_cap,
                visualizer_fps_cap: native_cap.min(240),
                idle_zero_fps: self.config.idle_zero_fps_pacing,
                allow_shader_wallpapers: !pause_video_behind_fs,
                allow_blob_deform: true,
                enable_quartz_finish: true,
                forbid_dgpu_wakeup: false,
                shadow_quality: ShadowQuality::FullQuartz,
                hold_gaming_dnd: false,
            },
            GpuMode::IntegratedGpu => RenderBudget {
                effective_mode: EffectiveRenderMode::IntegratedGpu,
                blur_passes: ac_blur.min(2),
                active_fps_cap: native_cap,
                visualizer_fps_cap: native_cap.min(60),
                idle_zero_fps: true,
                allow_shader_wallpapers: !pause_video_behind_fs,
                allow_blob_deform: true,
                enable_quartz_finish: true,
                forbid_dgpu_wakeup: true,
                shadow_quality: ShadowQuality::FullQuartz,
                hold_gaming_dnd: false,
            },
            GpuMode::SplitHybrid => RenderBudget {
                effective_mode: EffectiveRenderMode::SplitHybrid,
                blur_passes: ac_blur.max(2).min(3),
                active_fps_cap: native_cap,
                visualizer_fps_cap: native_cap.min(120),
                idle_zero_fps: self.config.idle_zero_fps_pacing,
                allow_shader_wallpapers: !pause_video_behind_fs,
                allow_blob_deform: true,
                enable_quartz_finish: true,
                forbid_dgpu_wakeup: false,
                shadow_quality: ShadowQuality::FullQuartz,
                hold_gaming_dnd: false,
            },
            GpuMode::LowEndFeatherweight => RenderBudget {
                effective_mode: EffectiveRenderMode::LowEndFeatherweight,
                blur_passes: 0,
                active_fps_cap: native_cap.min(60),
                visualizer_fps_cap: 30,
                idle_zero_fps: true,
                allow_shader_wallpapers: false,
                allow_blob_deform: false,
                enable_quartz_finish: true,
                forbid_dgpu_wakeup: true,
                shadow_quality: ShadowQuality::FastAnalytic,
                hold_gaming_dnd: false,
            },
        }
    }
}
