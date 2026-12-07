//! `halcyon-gpu` — 6-mode Adaptive Multi-GPU & Power Governor + dirty-rect 0-FPS idle pacer.

#![deny(unsafe_code)]

pub mod adapter;
pub mod frame_pacer;
pub mod governor;

pub use adapter::{
    create_compositor_instance, create_hwnd_instance, enumerate_adapters_on_instance,
    enumerate_system_adapters, preferred_backends, resolve_wgpu_adapter, select_adapters,
    AdapterClass, AdapterSelection, GpuAdapterDescriptor, GpuError, GpuVendor,
};
pub use frame_pacer::{FrameDecision, FramePacer};
pub use governor::{
    EffectiveRenderMode, PowerGovernor, PowerSource, RenderBudget, ShadowQuality, WorkloadState,
};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use halcyon_config::{GpuMode, GpuPowerConfig};
    use std::time::{Duration, Instant};

    fn hybrid_laptop_catalog() -> Vec<GpuAdapterDescriptor> {
        vec![
            GpuAdapterDescriptor {
                index: 0,
                name: "Intel(R) UHD Graphics".to_string(),
                vendor: GpuVendor::Intel,
                class: AdapterClass::IntegratedGpu,
                backend: "Dx12".to_string(),
            },
            GpuAdapterDescriptor {
                index: 1,
                name: "NVIDIA GeForce RTX 4060 Laptop GPU".to_string(),
                vendor: GpuVendor::Nvidia,
                class: AdapterClass::DiscreteGpu,
                backend: "Dx12".to_string(),
            },
            GpuAdapterDescriptor {
                index: 2,
                name: "Microsoft Basic Render Driver".to_string(),
                vendor: GpuVendor::MicrosoftWarp,
                class: AdapterClass::SoftwareCpu,
                backend: "Dx12".to_string(),
            },
        ]
    }

    #[test]
    fn hybrid_laptop_selects_expected_adapters_across_modes() {
        let catalog = hybrid_laptop_catalog();

        let mut cfg = GpuPowerConfig::default();
        let auto = select_adapters(&catalog, &cfg, false).unwrap();
        assert_eq!(auto.present_adapter.class, AdapterClass::IntegratedGpu);

        cfg.mode = GpuMode::DedicatedGpu;
        let dgpu = select_adapters(&catalog, &cfg, false).unwrap();
        assert_eq!(dgpu.present_adapter.class, AdapterClass::DiscreteGpu);

        // On DC battery where dGPU wakeup is forbidden, even DedicatedGpu yields to iGPU.
        let dc_guard = select_adapters(&catalog, &cfg, true).unwrap();
        assert_eq!(dc_guard.present_adapter.class, AdapterClass::IntegratedGpu);

        cfg.mode = GpuMode::SplitHybrid;
        let split = select_adapters(&catalog, &cfg, false).unwrap();
        assert_eq!(split.present_adapter.class, AdapterClass::IntegratedGpu);
        assert_eq!(
            split
                .compute_adapter
                .expect("split mode exposes dGPU compute")
                .class,
            AdapterClass::DiscreteGpu
        );
    }

    #[test]
    fn power_governor_suspends_gpu_during_gaming_and_throttles_on_dc() {
        let mut gov = PowerGovernor::new(GpuPowerConfig::default(), 144);

        let ac_budget = gov.evaluate();
        assert_eq!(ac_budget.effective_mode, EffectiveRenderMode::AutoHybrid);
        assert_eq!(ac_budget.blur_passes, 2);
        assert_eq!(ac_budget.active_fps_cap, 144);

        gov.set_power_source(PowerSource::DcBattery {
            percent: 65,
            windows_battery_saver: false,
        });
        let dc_budget = gov.evaluate();
        assert_eq!(
            dc_budget.effective_mode,
            EffectiveRenderMode::DcBatterySaver
        );
        assert_eq!(dc_budget.blur_passes, 1);
        assert!(!dc_budget.allow_shader_wallpapers);
        assert!(dc_budget.forbid_dgpu_wakeup);

        gov.set_workload(WorkloadState::FullscreenGame);
        let game_budget = gov.evaluate();
        assert_eq!(
            game_budget.effective_mode,
            EffectiveRenderMode::GamingSuspended
        );
        assert_eq!(game_budget.active_fps_cap, 0);
        assert_eq!(game_budget.blur_passes, 0);
        assert!(game_budget.hold_gaming_dnd);
    }

    #[test]
    fn frame_pacer_drops_to_zero_fps_when_idle_and_wakes_on_spring() {
        let gov = PowerGovernor::new(GpuPowerConfig::default(), 120);
        let budget = gov.evaluate();
        let mut pacer = FramePacer::new();
        let t0 = Instant::now();

        // First boot frame renders immediately.
        assert_eq!(pacer.poll(t0, &budget), FrameDecision::PresentNow);
        pacer.record_present(t0);

        // Static scene drops straight to 0 FPS.
        assert_eq!(
            pacer.poll(t0 + Duration::from_millis(5), &budget),
            FrameDecision::IdleZeroFps
        );

        // Active spring paces cleanly to 120Hz (~8.33ms interval).
        pacer.set_active_springs(1);
        assert!(matches!(
            pacer.poll(t0 + Duration::from_millis(2), &budget),
            FrameDecision::SleepFor(_)
        ));
        assert_eq!(
            pacer.poll(t0 + Duration::from_millis(10), &budget),
            FrameDecision::PresentNow
        );
    }
}
