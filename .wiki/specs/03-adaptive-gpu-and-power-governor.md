---
title: "03 — 6-Mode Adaptive Multi-GPU & Power Governor"
created: 2026-12-03
updated: 2026-12-03
type: concept
tags: [gpu, power, architecture, rust]
---

# 03 — 6-Mode Adaptive Multi-GPU & Power Governor

Related: [[01-liquid-frame-and-shaders]], [[04-win11-deep-integration]], [[halcyon-gpu]]

## Design Philosophy
Halcyon is **100% GPU-accelerated on DirectX 12 (`wgpu` + DirectComposition)** — never CPU software rasterized — while giving full hardware governance for hybrid laptops (Intel/AMD iGPU + NVIDIA/AMD dGPU), high-refresh desktops, and low-end hardware.

## Six Rendering & Power Modes (`halcyon-gpu`)
1. **`AutoHybrid` *(Default)*:** Selects integrated DX12 adapter (`LowPower`) on hybrid laptops so 120Hz SDF UI runs at `< 1%` iGPU load without waking the dGPU (`0W` dGPU draw). Automatically escalates heavy compute tasks when on AC power and yields immediately on `GamingMode` or `DcBattery`.
2. **`DedicatedGpu`:** Explicitly selects the highest-VRAM discrete NVIDIA/AMD `IDXGIAdapter` (`HighPerformance`) for maximum 4K/240Hz 3-pass Dual-Kawase blur, depth-layer parallax, and shader effects.
3. **`IntegratedGpu`:** Pins strictly to the integrated adapter (never touches discrete GPU), guaranteeing `D3cold` sleep and 100% free dGPU VRAM for AI/CUDA/3D apps.
4. **`SplitHybrid`:** Creates a lightweight presentation device on the **iGPU** for desktop chrome while routing optional offscreen compute (depth-map estimation, video wallpaper decode) to the **dGPU**.
5. **`LowEndFeatherweight`:** Disables multi-pass realtime desktop blur (`blur_passes = 0`, clean tinted Smoked-Quartz glass), disables idle blob wave deformation, caps redraws strictly to dirty events, targeting `< 35 MB` RAM and `< 0.2%` CPU on older hardware or VMs (including DX12 WARP fallback).
6. **`GamingMode` & `DcBatterySaver` Overlays (Auto + Manual):**
   - **Gaming Mode:** Triggered automatically when a fullscreen exclusive/borderless DirectX/Vulkan game takes focus (or via manual Quick Toggle). Sets `enable_shader_wallpapers = false`, `visualizer_fps = 0`, `blur_passes = 0`, `idle_zero_fps = true`, and activates a named `gaming` DND notification hold -> **0.0% background GPU usage**.
   - **DC Battery Saver:** Triggered automatically when `GetSystemPowerStatus` reports `ACLineStatus == 0` (battery). Caps blur passes to `1`, caps visualizer to `30/60 FPS`, pauses video wallpapers, and refuses dGPU selection.

## Zero-FPS Idle Frame Pacer (`FramePacer`)
When no spring animation is active, no audio visualizer is audible, and no pointer hover/drag is occurring, `FramePacer` pauses `wgpu` swapchain presentation completely (**0 FPS, 0.0% GPU**), waking on the exact millisecond a Win32 message, config change, notification, or key press arrives.
