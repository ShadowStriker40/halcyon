//! DX12 / `wgpu` adapter classification and deterministic multi-GPU selection engine.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use halcyon_config::{GpuMode, GpuPowerConfig};

/// Hardware GPU vendor identified via PCI vendor ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Qualcomm,
    MicrosoftWarp,
    Other(u32),
}

impl GpuVendor {
    /// Classifies a PCI vendor ID (`0x10DE` NVIDIA, `0x1002` AMD, `0x8086` Intel, `0x1414` Microsoft).
    #[must_use]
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
}

/// Physical adapter tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdapterClass {
    DiscreteGpu,
    IntegratedGpu,
    VirtualGpu,
    SoftwareCpu,
    Other,
}

/// Pure-data snapshot of a discovered DX12/Vulkan GPU adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuAdapterDescriptor {
    pub index: usize,
    pub name: String,
    pub vendor: GpuVendor,
    pub class: AdapterClass,
    pub backend: String,
}

/// Selected primary presentation adapter + optional secondary compute adapter (`SplitHybrid`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterSelection {
    pub present_adapter: GpuAdapterDescriptor,
    pub compute_adapter: Option<GpuAdapterDescriptor>,
    pub rationale: String,
}

/// Errors emitted during GPU adapter selection.
#[derive(Debug, Error)]
pub enum GpuError {
    #[error("no compatible GPU adapter found for mode {mode:?}")]
    NoCompatibleAdapter { mode: GpuMode },
}

/// Returns the preferred `wgpu::Backends` mask for this platform (DirectX 12 on Windows 11).
#[must_use]
pub const fn preferred_backends() -> wgpu::Backends {
    if cfg!(windows) {
        wgpu::Backends::DX12
    } else {
        wgpu::Backends::PRIMARY
    }
}

/// Creates a `wgpu::Instance` configured for DirectComposition visual swapchains
/// (`Dx12SwapchainKind::DxgiFromVisual`) so Windows 11 transparent shell overlays support
/// true per-pixel `CompositeAlphaMode::PreMultiplied` without a GDI redirection bitmap.
#[must_use]
pub fn create_compositor_instance() -> wgpu::Instance {
    let backends = preferred_backends();
    let dx12 = wgpu::Dx12BackendOptions {
        presentation_system: wgpu::wgt::Dx12SwapchainKind::DxgiFromVisual,
        ..Default::default()
    };
    let desc = wgpu::InstanceDescriptor {
        backends,
        backend_options: wgpu::BackendOptions {
            dx12,
            ..Default::default()
        },
        ..Default::default()
    };
    wgpu::Instance::new(&desc)
}

/// Creates a `wgpu::Instance` configured for standard Windows 11 overlapped HWND swapchains
/// (`Dx12SwapchainKind::DxgiFromHwnd`), used by resizable desktop apps such as Halcyon Studio (`halcyon.exe`).
#[must_use]
pub fn create_hwnd_instance() -> wgpu::Instance {
    let backends = preferred_backends();
    let desc = wgpu::InstanceDescriptor {
        backends,
        backend_options: wgpu::BackendOptions {
            dx12: wgpu::Dx12BackendOptions::default(),
            ..Default::default()
        },
        ..Default::default()
    };
    wgpu::Instance::new(&desc)
}

/// Enumerates all DX12/compatible `wgpu` adapters on the host machine.
#[must_use]
pub fn enumerate_system_adapters() -> Vec<GpuAdapterDescriptor> {
    let instance = create_compositor_instance();
    enumerate_adapters_on_instance(&instance)
}

/// Enumerates adapters from an existing `wgpu::Instance`.
#[must_use]
pub fn enumerate_adapters_on_instance(instance: &wgpu::Instance) -> Vec<GpuAdapterDescriptor> {
    let adapters = instance.enumerate_adapters(preferred_backends());
    adapters
        .into_iter()
        .enumerate()
        .map(|(index, adapter)| {
            let info = adapter.get_info();
            let class = match info.device_type {
                wgpu::DeviceType::DiscreteGpu => AdapterClass::DiscreteGpu,
                wgpu::DeviceType::IntegratedGpu => AdapterClass::IntegratedGpu,
                wgpu::DeviceType::VirtualGpu => AdapterClass::VirtualGpu,
                wgpu::DeviceType::Cpu => AdapterClass::SoftwareCpu,
                wgpu::DeviceType::Other => AdapterClass::Other,
            };
            GpuAdapterDescriptor {
                index,
                name: info.name,
                vendor: GpuVendor::from_pci_id(info.vendor),
                class,
                backend: format!("{:?}", info.backend),
            }
        })
        .collect()
}

/// Resolves the live `wgpu::Adapter` corresponding to a deterministic `AdapterSelection`.
#[must_use]
pub fn resolve_wgpu_adapter(
    instance: &wgpu::Instance,
    selection: &AdapterSelection,
) -> Option<wgpu::Adapter> {
    let mut adapters = instance.enumerate_adapters(preferred_backends());
    if selection.present_adapter.index < adapters.len() {
        let candidate = &adapters[selection.present_adapter.index];
        if candidate.get_info().name == selection.present_adapter.name {
            return Some(adapters.swap_remove(selection.present_adapter.index));
        }
    }
    if let Some(pos) = adapters
        .iter()
        .position(|a| a.get_info().name == selection.present_adapter.name)
    {
        return Some(adapters.swap_remove(pos));
    }
    adapters.into_iter().next()
}

/// Deterministically selects presentation (and optional split compute) adapters for `config`.
pub fn select_adapters(
    catalog: &[GpuAdapterDescriptor],
    config: &GpuPowerConfig,
    forbid_dgpu_wakeup: bool,
) -> Result<AdapterSelection, GpuError> {
    if catalog.is_empty() {
        return Err(GpuError::NoCompatibleAdapter { mode: config.mode });
    }

    // Respect explicit user adapter substring override when present and allowed.
    if let Some(sub) = &config.preferred_adapter_substring {
        let needle = sub.trim().to_ascii_lowercase();
        if let Some(matched) = (!needle.is_empty())
            .then(|| {
                catalog
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().contains(&needle))
            })
            .flatten()
            .filter(|m| !(forbid_dgpu_wakeup && m.class == AdapterClass::DiscreteGpu))
        {
            return Ok(AdapterSelection {
                present_adapter: matched.clone(),
                compute_adapter: None,
                rationale: format!("matched preferred adapter substring `{sub}`"),
            });
        }
    }

    let first_igpu = catalog
        .iter()
        .find(|a| a.class == AdapterClass::IntegratedGpu)
        .cloned();
    let first_dgpu = catalog
        .iter()
        .find(|a| a.class == AdapterClass::DiscreteGpu)
        .cloned();
    let first_hw = catalog
        .iter()
        .find(|a| {
            matches!(
                a.class,
                AdapterClass::IntegratedGpu | AdapterClass::DiscreteGpu | AdapterClass::VirtualGpu
            )
        })
        .cloned();
    let fallback = catalog[0].clone();

    // Hard DC battery / Gaming override: prefer iGPU so dGPU stays asleep.
    if forbid_dgpu_wakeup {
        let chosen = first_igpu.or(first_hw).unwrap_or(fallback);
        return Ok(AdapterSelection {
            present_adapter: chosen,
            compute_adapter: None,
            rationale:
                "dGPU wakeup forbidden by active power/gaming policy; pinned to iGPU/fallback"
                    .to_string(),
        });
    }

    match config.mode {
        GpuMode::AutoHybrid => {
            // On hybrid laptops prefer iGPU for zero-wattage 120Hz chrome; on dGPU-only desktops use dGPU.
            let chosen = first_igpu.or(first_dgpu).or(first_hw).unwrap_or(fallback);
            Ok(AdapterSelection {
                present_adapter: chosen,
                compute_adapter: None,
                rationale: "AutoHybrid: iGPU-first for 0W dGPU sleep, dGPU on single-GPU desktops"
                    .to_string(),
            })
        }
        GpuMode::DedicatedGpu => {
            let chosen = first_dgpu.or(first_igpu).or(first_hw).unwrap_or(fallback);
            Ok(AdapterSelection {
                present_adapter: chosen,
                compute_adapter: None,
                rationale: "DedicatedGpu: pinned to discrete GPU for maximum shader throughput"
                    .to_string(),
            })
        }
        GpuMode::IntegratedGpu => {
            let chosen = first_igpu.or(first_hw).unwrap_or(fallback);
            Ok(AdapterSelection {
                present_adapter: chosen,
                compute_adapter: None,
                rationale: "IntegratedGpu: pinned to integrated GPU to keep dGPU in D3cold"
                    .to_string(),
            })
        }
        GpuMode::SplitHybrid => {
            let present = first_igpu
                .or_else(|| first_dgpu.clone())
                .or(first_hw)
                .unwrap_or(fallback);
            let compute = first_dgpu.filter(|d| d.index != present.index);
            Ok(AdapterSelection {
                present_adapter: present,
                compute_adapter: compute,
                rationale: "SplitHybrid: iGPU handles DirectComposition presentation, dGPU handles heavy compute"
                    .to_string(),
            })
        }
        GpuMode::LowEndFeatherweight => {
            let chosen = first_igpu.or(first_hw).unwrap_or(fallback);
            Ok(AdapterSelection {
                present_adapter: chosen,
                compute_adapter: None,
                rationale:
                    "LowEndFeatherweight: lowest-power DX12/WARP adapter with zero blur passes"
                        .to_string(),
            })
        }
    }
}
