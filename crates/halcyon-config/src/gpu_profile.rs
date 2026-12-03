//! Adaptive Multi-GPU, Low-End PC, Gaming Mode, and DC Battery configuration schema.

use serde::{Deserialize, Serialize};

/// Primary GPU adapter & rendering tier selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum GpuMode {
    /// Smart hybrid: runs 120Hz UI chrome on iGPU to keep dGPU asleep (0W),
    /// escalating heavy offscreen compute on AC and auto-yielding to games/battery.
    #[default]
    AutoHybrid,
    /// Pins rendering to the highest-VRAM discrete GPU (NVIDIA/AMD) for max shader throughput.
    DedicatedGpu,
    /// Pins strictly to the integrated GPU so the dGPU stays in D3cold sleep or reserved for CUDA/games.
    IntegratedGpu,
    /// Presents UI on iGPU while dispatching optional heavy compute (depth/video) to dGPU.
    SplitHybrid,
    /// Ultra-lightweight featherweight mode for low-end laptops/VMs (`0` blur passes, `< 35 MB` RAM).
    LowEndFeatherweight,
}

/// Policy applied automatically or manually during fullscreen gaming.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GamingModePolicy {
    /// Automatically engage Gaming Mode when a fullscreen DirectX/Vulkan game takes focus.
    pub auto_detect_fullscreen_games: bool,
    /// Manual override forcing Gaming Mode active.
    pub manual_enabled: bool,
    /// Pause animated/video/shader wallpapers completely (0% background GPU).
    pub pause_wallpapers: bool,
    /// Suspend audio visualizers while gaming.
    pub pause_visualizers: bool,
    /// Hold a named `gaming` DND lock suppressing toast popups.
    pub suppress_notifications: bool,
    /// Keep bar/dock hidden while a fullscreen game owns the monitor.
    pub hide_shell_over_fullscreen: bool,
    /// Process names (lowercase, e.g., `"valorant-win64-shipping.exe"`) that always trigger Gaming Mode.
    pub explicit_game_processes: Vec<String>,
}

impl Default for GamingModePolicy {
    fn default() -> Self {
        Self {
            auto_detect_fullscreen_games: true,
            manual_enabled: false,
            pause_wallpapers: true,
            pause_visualizers: true,
            suppress_notifications: true,
            hide_shell_over_fullscreen: true,
            explicit_game_processes: Vec::new(),
        }
    }
}

/// Policy applied automatically when unplugged on DC battery power.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DcBatteryPolicy {
    /// Automatically engage battery-friendly throttling when unplugged.
    pub auto_throttle_on_dc: bool,
    /// Never wake a discrete GPU while on battery power.
    pub prevent_dgpu_wakeup: bool,
    /// Cap Dual-Kawase blur passes on battery (`0` or `1`).
    pub max_blur_passes_on_dc: u8,
    /// Cap audio visualizer refresh rate on battery (Hz).
    pub visualizer_fps_cap_on_dc: u32,
    /// Pause video/GIF wallpapers when running on battery.
    pub pause_video_wallpapers_on_dc: bool,
    /// Battery percentage threshold below which Low-End Featherweight visuals activate automatically.
    pub critical_battery_percent: u8,
}

impl Default for DcBatteryPolicy {
    fn default() -> Self {
        Self {
            auto_throttle_on_dc: true,
            prevent_dgpu_wakeup: true,
            max_blur_passes_on_dc: 1,
            visualizer_fps_cap_on_dc: 30,
            pause_video_wallpapers_on_dc: true,
            critical_battery_percent: 20,
        }
    }
}

/// Combined GPU, frame pacing, gaming, and power configuration domain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GpuPowerConfig {
    /// Active GPU adapter and quality mode.
    pub mode: GpuMode,
    /// Drop GPU presentation to 0 FPS whenever no animations, visualizers, or hovers are active.
    pub idle_zero_fps_pacing: bool,
    /// Maximum target refresh rate cap (`0` = match monitor native refresh rate).
    pub max_fps_cap: u32,
    /// Dual-Kawase blur pass count on AC power (`0..=3`).
    pub ac_blur_passes: u8,
    /// Optional explicit DXGI adapter name substring override (e.g., `"RTX 4060"` or `"Iris"`).
    pub preferred_adapter_substring: Option<String>,
    /// Gaming Mode behavior.
    pub gaming: GamingModePolicy,
    /// DC battery power saving behavior.
    pub battery: DcBatteryPolicy,
}

impl Default for GpuPowerConfig {
    fn default() -> Self {
        Self {
            mode: GpuMode::AutoHybrid,
            idle_zero_fps_pacing: true,
            max_fps_cap: 0,
            ac_blur_passes: 2,
            preferred_adapter_substring: None,
            gaming: GamingModePolicy::default(),
            battery: DcBatteryPolicy::default(),
        }
    }
}
