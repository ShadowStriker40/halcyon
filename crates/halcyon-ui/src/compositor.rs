//! Multi-pass DirectX 12 (`wgpu` + DirectComposition) Liquid Quartz shell compositor.
//!
//! Executes strictly in pure safe Rust (`#![deny(unsafe_code)]`):
//! 1. Dual-Kawase blur passes (`0..=3` driven by `halcyon_gpu::RenderBudget::blur_passes`)
//! 2. Premultiplied `liquid_frame.wgsl` outer bezel + circular-arc `smin` extruding drawers
//! 3. Single-draw-call instanced `ui_primitives.wgsl` batch (Bar, 30 widgets, Dock, rings, `GlyphAtlas`)

use thiserror::Error;
use wgpu::util::DeviceExt;

use halcyon_config::{HalcyonConfig, ScreenEdge, WindowLayoutMode};
use halcyon_gpu::RenderBudget;
use halcyon_theme::HalcyonPalette;

use crate::area_picker::AreaPickerState;
use crate::bar::{BarState, BarTelemetryContext};
use crate::dashboard::{DashboardDataContext, DashboardState};
use crate::desktop_layer::{DesktopLayerData, DesktopLayerState};
use crate::dock::DockState;
use crate::glyph_atlas::{GlyphAtlas, ATLAS_DIM};
use crate::hit_test::{HitRect, LiquidHitScene};
use crate::launcher::LauncherState;
use crate::lock_screen::{LockScreenDataContext, LockScreenState};
use crate::osd::OsdState;
use crate::overview::{OverviewState, OverviewWindowItem};
use crate::primitives::{UiDrawList, UiInstanceRaw, UiScreenUniforms};
use crate::shimeji::ShimejiArenaState;
use crate::sidebar::{SidebarDataContext, SidebarState};
use crate::sprite_atlas::{SpriteAtlas, SPRITE_ATLAS_DIM};
use crate::utilities::{UtilitiesDataContext, UtilitiesState};
use crate::{
    LiquidFrameUniforms, LiquidRectUniform, BADAPPLE_MASK_WGSL, KAWASE_BLUR_WGSL,
    LIQUID_FRAME_WGSL, UI_PRIMITIVES_WGSL,
};

/// Typed errors emitted by `ShellCompositor` (large `wgpu` error types boxed for lean `Result`s).
#[derive(Debug, Error)]
pub enum CompositorError {
    #[error("failed to create wgpu DirectComposition surface: {0}")]
    SurfaceCreate(#[source] Box<wgpu::CreateSurfaceError>),

    #[error("failed to acquire DX12 GPU device/queue: {0}")]
    DeviceRequest(#[source] Box<wgpu::RequestDeviceError>),

    #[error("surface reported zero supported swapchain texture formats")]
    NoSupportedFormat,

    #[error("failed to acquire next swapchain frame: {0}")]
    SurfaceAcquire(#[from] wgpu::SurfaceError),
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct KawaseUniforms {
    texel_size: [f32; 2],
    offset: f32,
    _pad: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct BadAppleUniforms {
    video_ratio: f32,
    screen_ratio: f32,
    opacity: f32,
    invert_mask: f32,
}

const BAD_APPLE_MASK_W: u32 = 160;
const BAD_APPLE_MASK_H: u32 = 120;

/// Pure-CPU assembled frame snapshot ready for GPU submission and `WM_NCHITTEST` synchronization.
#[derive(Debug, Clone)]
pub struct AssembledShellFrame {
    pub liquid_uniforms: LiquidFrameUniforms,
    pub hit_scene: LiquidHitScene,
    pub draw_list: UiDrawList,
}

/// Wave 4 surfaces (Right Sidebar + Toasts, Utilities Drawer, `Win+Tab` Overview, and RGBA `SpriteAtlas`).
pub struct Wave4OverlaysFrame<'a> {
    pub sprites: &'a SpriteAtlas,
    pub sidebar: &'a mut SidebarState,
    pub sidebar_data: &'a SidebarDataContext<'a>,
    pub utilities: &'a mut UtilitiesState,
    pub utilities_data: &'a UtilitiesDataContext<'a>,
    pub overview: &'a OverviewState,
    pub overview_windows: &'a [OverviewWindowItem],
    pub active_workspace: u8,
    pub active_layout: WindowLayoutMode,
}

/// Wave 5 surfaces (Desktop Immersion Layer, Shimeji Cat, Area Picker / OCR / Color Picker, and 3-Column Lock Screen).
pub struct Wave5DesktopAndLockFrame<'a> {
    pub desktop: &'a DesktopLayerState,
    pub desktop_data: &'a DesktopLayerData<'a>,
    pub shimeji: &'a ShimejiArenaState,
    pub area_picker: &'a AreaPickerState,
    pub lock_screen: &'a mut LockScreenState,
    pub lock_data: &'a LockScreenDataContext<'a>,
}

/// Optional Wave 3, Wave 4, and Wave 5 morphing drawer, desktop, capture, and lock surfaces.
pub struct ShellDrawersFrame<'a> {
    pub launcher: &'a LauncherState,
    pub dashboard: &'a mut DashboardState,
    pub dashboard_data: &'a DashboardDataContext<'a>,
    pub osd: &'a OsdState,
    pub wave4: Option<Wave4OverlaysFrame<'a>>,
    pub wave5: Option<Wave5DesktopAndLockFrame<'a>>,
}

/// Pure-CPU deterministic builder uniting Config, Palette, RenderBudget, Bar, and Dock into
/// GPU uniforms, `WM_NCHITTEST` SDF geometry, and batched UI primitives.
#[allow(clippy::too_many_arguments)]
pub fn build_shell_frame(
    screen_w: f32,
    screen_h: f32,
    dpi_scale: f32,
    config: &HalcyonConfig,
    palette: &HalcyonPalette,
    budget: &RenderBudget,
    bar: &BarState,
    dock: &DockState,
    atlas: &mut GlyphAtlas,
    telemetry: &BarTelemetryContext,
) -> AssembledShellFrame {
    build_shell_frame_inner(
        screen_w, screen_h, dpi_scale, config, palette, budget, bar, dock, None, atlas, telemetry,
    )
}

/// Full Wave 3 pure-CPU frame builder uniting Bar, Dock, Top Dashboard, Command Launcher,
/// and all 6 OSD styles into GPU uniforms, `WM_NCHITTEST` SDF hit regions, and instanced UI primitives.
#[allow(clippy::too_many_arguments)]
pub fn build_shell_frame_with_drawers(
    screen_w: f32,
    screen_h: f32,
    dpi_scale: f32,
    config: &HalcyonConfig,
    palette: &HalcyonPalette,
    budget: &RenderBudget,
    bar: &BarState,
    dock: &DockState,
    drawers: ShellDrawersFrame<'_>,
    atlas: &mut GlyphAtlas,
    telemetry: &BarTelemetryContext,
) -> AssembledShellFrame {
    build_shell_frame_inner(
        screen_w,
        screen_h,
        dpi_scale,
        config,
        palette,
        budget,
        bar,
        dock,
        Some(drawers),
        atlas,
        telemetry,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_shell_frame_inner(
    screen_w: f32,
    screen_h: f32,
    dpi_scale: f32,
    config: &HalcyonConfig,
    palette: &HalcyonPalette,
    budget: &RenderBudget,
    bar: &BarState,
    dock: &DockState,
    mut drawers: Option<ShellDrawersFrame<'_>>,
    atlas: &mut GlyphAtlas,
    telemetry: &BarTelemetryContext,
) -> AssembledShellFrame {
    let scale = dpi_scale.clamp(1.0, 4.0);
    let base_border = if config.frame.enabled {
        (config.frame.thickness_px * scale).round()
    } else {
        0.0
    };

    let mut bl = base_border;
    let mut br = base_border;
    let mut bt = base_border;
    let mut bb = base_border;

    if config.bar.enabled && !config.appearance.islands_mode {
        let bar_px = (config.bar.thickness_px * scale).round();
        match config.bar.edge {
            ScreenEdge::Left => bl = bl.max(bar_px),
            ScreenEdge::Right => br = br.max(bar_px),
            ScreenEdge::Top => bt = bt.max(bar_px),
            ScreenEdge::Bottom => bb = bb.max(bar_px),
        }
    }

    let lock_active = drawers
        .as_ref()
        .and_then(|d| d.wave5.as_ref())
        .is_some_and(|w5| w5.lock_screen.is_locked());

    let mut liquid_rects: Vec<HitRect> = Vec::with_capacity(14);
    let mut extra_hit_rects: Vec<HitRect> = Vec::with_capacity(4);
    if lock_active {
        if let Some(w5) = drawers.as_ref().and_then(|d| d.wave5.as_ref()) {
            w5.lock_screen
                .collect_hit_rect(screen_w, screen_h, &mut liquid_rects);
        }
    } else {
        bar.collect_liquid_rects(config.appearance.islands_mode, &mut liquid_rects);
        dock.collect_liquid_rect(&config.dock, &mut liquid_rects);
        if let Some(d) = drawers.as_ref() {
            d.dashboard
                .collect_liquid_rect(dpi_scale, &mut liquid_rects);
            d.launcher.collect_liquid_rect(dpi_scale, &mut liquid_rects);
            if let Some(w4) = d.wave4.as_ref() {
                w4.overview
                    .collect_liquid_rect(dpi_scale, &mut liquid_rects);
                w4.sidebar.collect_liquid_rect(dpi_scale, &mut liquid_rects);
                w4.utilities
                    .collect_liquid_rect(dpi_scale, &mut liquid_rects);
            }
            d.osd
                .collect_liquid_rect(&config.osd, config.bar.edge, dpi_scale, &mut liquid_rects);
            if let Some(w5) = d.wave5.as_ref() {
                w5.shimeji
                    .collect_hit_rect(config.background.show_shimeji_pet, &mut extra_hit_rects);
                w5.area_picker
                    .collect_hit_rect(screen_w, screen_h, &mut extra_hit_rects);
            }
        }
    }

    let mut gpu_rects = [LiquidRectUniform::default(); 16];
    let rect_count = liquid_rects.len().min(16);
    for (idx, r) in liquid_rects.iter().take(rect_count).enumerate() {
        gpu_rects[idx] = LiquidRectUniform {
            center_half: [r.center_x, r.center_y, r.half_w, r.half_h],
            radii: r.radii,
            motion_props: [0.0; 4],
        };
    }

    let mut surf_rgba = palette.surface.to_f32_array();
    surf_rgba[3] = if lock_active {
        if budget.blur_passes == 0 {
            0.94
        } else {
            0.62
        }
    } else if budget.blur_passes == 0 {
        config.appearance.surface_opacity.max(0.92)
    } else {
        config.appearance.surface_opacity.clamp(0.45, 0.98)
    };

    let blur_mix = if lock_active {
        if budget.blur_passes > 0 {
            0.72
        } else {
            0.0
        }
    } else if budget.blur_passes > 0 {
        0.34
    } else {
        0.0
    };
    let noise_intensity = if budget.enable_quartz_finish {
        config.appearance.optical_noise_intensity.clamp(0.0, 0.05)
    } else {
        0.0
    };
    let spec_alpha = if budget.enable_quartz_finish {
        config.appearance.specular_hairline_opacity.clamp(0.0, 0.35)
    } else {
        0.0
    };

    let liquid_uniforms = LiquidFrameUniforms {
        screen_size: [screen_w.max(1.0), screen_h.max(1.0)],
        smooth_factor: if budget.allow_blob_deform {
            config.frame.fillet_smooth_k * scale
        } else {
            (config.frame.fillet_smooth_k * 0.5) * scale
        },
        rect_count: rect_count as u32,
        surface_color: surf_rgba,
        specular_color: [1.0, 1.0, 1.0, spec_alpha],
        frame_borders: [bl, br, bt, bb],
        frame_params: [
            config.frame.inner_radius_px * scale,
            if config.frame.enabled && !lock_active {
                1.0
            } else {
                0.0
            },
            noise_intensity,
            blur_mix,
        ],
        rects: gpu_rects,
    };

    let mut hit_rects = liquid_rects;
    hit_rects.extend(extra_hit_rects);
    let hit_scene = LiquidHitScene {
        screen_w: screen_w.max(1.0),
        screen_h: screen_h.max(1.0),
        smooth_k: liquid_uniforms.smooth_factor,
        frame_enabled: config.frame.enabled && !lock_active,
        frame_borders: [bl, br, bt, bb],
        frame_inner_radius: config.frame.inner_radius_px * scale,
        rects: hit_rects,
    };

    let mut draw_list = UiDrawList::with_capacity(960);
    if lock_active {
        if let Some(d) = drawers.as_mut() {
            let sprites_ref = d.wave4.as_ref().map(|w4| w4.sprites);
            if let (Some(w5), Some(spr)) = (d.wave5.as_mut(), sprites_ref) {
                w5.lock_screen.emit_draw_primitives(
                    &mut draw_list,
                    atlas,
                    spr,
                    palette,
                    &config.lock_screen,
                    w5.lock_data,
                    screen_w,
                    screen_h,
                    dpi_scale,
                );
            }
        }
        return AssembledShellFrame {
            liquid_uniforms,
            hit_scene,
            draw_list,
        };
    }

    // Wave 5 Desktop Immersion Layer & Shimeji Cat render cleanly behind Bar/Dock/Drawers.
    if let Some(d) = drawers.as_ref() {
        if let (Some(w5), Some(w4)) = (d.wave5.as_ref(), d.wave4.as_ref()) {
            w5.desktop.emit_draw_primitives(
                &mut draw_list,
                atlas,
                w4.sprites,
                palette,
                budget,
                &config.background,
                w5.desktop_data,
                screen_w,
                screen_h,
                dpi_scale,
            );
            w5.shimeji.emit_draw_primitives(
                &mut draw_list,
                w4.sprites,
                config.background.show_shimeji_pet,
            );
        }
    }

    bar.emit_draw_primitives(&mut draw_list, atlas, palette, budget, telemetry, dpi_scale);
    let sprites_opt = drawers
        .as_ref()
        .and_then(|d| d.wave4.as_ref())
        .map(|w4| w4.sprites);
    dock.emit_draw_primitives_with_sprites(
        &mut draw_list,
        atlas,
        sprites_opt,
        palette,
        budget,
        &config.dock,
        dpi_scale,
    );
    if let Some(d) = drawers.as_mut() {
        let launcher_sprites = d.wave4.as_ref().map(|w4| w4.sprites);
        d.dashboard.emit_draw_primitives(
            &mut draw_list,
            atlas,
            palette,
            budget,
            &config.dashboard,
            d.dashboard_data,
            dpi_scale,
        );
        d.launcher.emit_draw_primitives_with_sprites(
            &mut draw_list,
            atlas,
            launcher_sprites,
            palette,
            budget,
            &config.launcher,
            dpi_scale,
        );
        if let Some(w4) = d.wave4.as_mut() {
            w4.overview.emit_draw_primitives(
                &mut draw_list,
                atlas,
                w4.sprites,
                palette,
                budget,
                &config.overview,
                w4.active_workspace,
                w4.active_layout,
                w4.overview_windows,
                dpi_scale,
            );
            w4.sidebar.emit_draw_primitives(
                &mut draw_list,
                atlas,
                w4.sprites,
                palette,
                budget,
                &config.sidebar,
                &config.notifications,
                w4.sidebar_data,
                dpi_scale,
            );
            w4.utilities.emit_draw_primitives(
                &mut draw_list,
                atlas,
                palette,
                budget,
                &config.utilities,
                w4.utilities_data,
                dpi_scale,
            );
        }
        d.osd.emit_draw_primitives(
            &mut draw_list,
            atlas,
            palette,
            budget,
            &config.osd,
            dpi_scale,
        );
        // Area Picker / OCR / Visual Lens / Color Picker sits topmost over all unlocked overlays.
        if let (Some(w5), Some(w4)) = (d.wave5.as_ref(), d.wave4.as_ref()) {
            w5.area_picker.emit_draw_primitives(
                &mut draw_list,
                atlas,
                w4.sprites,
                palette,
                screen_w,
                screen_h,
                dpi_scale,
            );
        }
    }

    AssembledShellFrame {
        liquid_uniforms,
        hit_scene,
        draw_list,
    }
}

/// Builds an opaque smoked-quartz `AssembledShellFrame` for standalone DX12 apps such as Halcyon Studio.
#[must_use]
pub fn build_studio_frame(
    screen_w: f32,
    screen_h: f32,
    dpi_scale: f32,
    palette: &HalcyonPalette,
    budget: &RenderBudget,
    draw_list: UiDrawList,
) -> AssembledShellFrame {
    let w = screen_w.max(1.0);
    let h = screen_h.max(1.0);
    let _scale = dpi_scale.clamp(1.0, 4.0);
    let mut bg = palette.background.to_f32_array();
    bg[3] = 1.0;

    let mut gpu_rects = [LiquidRectUniform::default(); 16];
    gpu_rects[0] = LiquidRectUniform {
        center_half: [w * 0.5, h * 0.5, w * 0.5 + 2.0, h * 0.5 + 2.0],
        radii: [0.0; 4],
        motion_props: [0.0; 4],
    };

    let noise_intensity = if budget.enable_quartz_finish {
        0.014
    } else {
        0.0
    };
    let blur_mix = if budget.blur_passes > 0 { 0.14 } else { 0.0 };

    let liquid_uniforms = LiquidFrameUniforms {
        screen_size: [w, h],
        smooth_factor: 1.0,
        rect_count: 1,
        surface_color: bg,
        specular_color: [1.0, 1.0, 1.0, 0.0],
        frame_borders: [0.0; 4],
        frame_params: [0.0, 0.0, noise_intensity, blur_mix],
        rects: gpu_rects,
    };

    let hit_scene = LiquidHitScene {
        screen_w: w,
        screen_h: h,
        smooth_k: 0.0,
        frame_enabled: false,
        frame_borders: [0.0; 4],
        frame_inner_radius: 0.0,
        rects: Vec::new(),
    };

    AssembledShellFrame {
        liquid_uniforms,
        hit_scene,
        draw_list,
    }
}

/// Live DirectX 12 + DirectComposition multi-pass GPU compositor for a single monitor overlay.
pub struct ShellCompositor {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,

    linear_sampler: wgpu::Sampler,

    // Dual-Kawase offscreen ping-pong blur targets
    kawase_down_pipeline: wgpu::RenderPipeline,
    kawase_up_pipeline: wgpu::RenderPipeline,
    kawase_bgl: wgpu::BindGroupLayout,
    kawase_uniform_buf: wgpu::Buffer,
    backdrop_source_tex: wgpu::Texture,
    backdrop_source_view: wgpu::TextureView,
    blur_half_tex: wgpu::Texture,
    blur_half_view: wgpu::TextureView,
    blur_quarter_tex: wgpu::Texture,
    blur_quarter_view: wgpu::TextureView,

    // Liquid Quartz outer frame & extruding drawer SDF pass
    liquid_pipeline: wgpu::RenderPipeline,
    liquid_bgl: wgpu::BindGroupLayout,
    liquid_uniform_buf: wgpu::Buffer,

    // Instanced UI primitives + GlyphAtlas + SpriteAtlas pass
    ui_pipeline: wgpu::RenderPipeline,
    ui_bind_group: wgpu::BindGroup,
    ui_screen_buf: wgpu::Buffer,
    ui_instance_buf: wgpu::Buffer,
    ui_instance_capacity: usize,
    atlas_tex: wgpu::Texture,
    sprite_tex: wgpu::Texture,

    // Wave 5 optional Bad Apple luminance material mask post-pass
    shell_offscreen_tex: wgpu::Texture,
    shell_offscreen_view: wgpu::TextureView,
    badapple_pipeline: wgpu::RenderPipeline,
    badapple_bgl: wgpu::BindGroupLayout,
    badapple_uniform_buf: wgpu::Buffer,
    badapple_mask_tex: wgpu::Texture,
    badapple_mask_view: wgpu::TextureView,
    badapple_active: bool,
    badapple_uniforms: BadAppleUniforms,
}

impl ShellCompositor {
    /// Initializes a DX12 DirectComposition swapchain and compiles all Wave 2 WGSL pipelines.
    pub async fn new(
        instance: &wgpu::Instance,
        adapter: wgpu::Adapter,
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Self, CompositorError> {
        let surface = instance
            .create_surface(target)
            .map_err(|e| CompositorError::SurfaceCreate(Box::new(e)))?;

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .map_err(|e| CompositorError::DeviceRequest(Box::new(e)))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| {
                matches!(
                    f,
                    wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
                )
            })
            .or_else(|| caps.formats.first().copied())
            .ok_or(CompositorError::NoSupportedFormat)?;

        let alpha_mode = if caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
        {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else if caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PostMultiplied)
        {
            wgpu::CompositeAlphaMode::PostMultiplied
        } else {
            caps.alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto)
        };

        let w = width.max(1);
        let h = height.max(1);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: w,
            height: h,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: vec![],
        };
        surface.configure(&device, &config);

        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("halcyon-linear-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        // 1. Dual-Kawase blur pipelines & offscreen targets
        let kawase_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("halcyon-kawase-blur"),
            source: wgpu::ShaderSource::Wgsl(KAWASE_BLUR_WGSL.into()),
        });
        let kawase_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("halcyon-kawase-bgl"),
            entries: &[
                uniform_bgl_entry(0, wgpu::ShaderStages::FRAGMENT),
                tex2d_bgl_entry(1),
                sampler_bgl_entry(2),
            ],
        });
        let kawase_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("halcyon-kawase-pl"),
            bind_group_layouts: &[&kawase_bgl],
            push_constant_ranges: &[],
        });
        let kawase_down_pipeline = create_fullscreen_pipeline(
            &device,
            &kawase_pl,
            &kawase_module,
            "vs_fullscreen",
            "fs_downsample",
            format,
            false,
        );
        let kawase_up_pipeline = create_fullscreen_pipeline(
            &device,
            &kawase_pl,
            &kawase_module,
            "vs_fullscreen",
            "fs_upsample",
            format,
            false,
        );

        let kawase_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("halcyon-kawase-uniform"),
            contents: bytemuck::bytes_of(&KawaseUniforms {
                texel_size: [1.0 / w as f32, 1.0 / h as f32],
                offset: 1.5,
                _pad: 0.0,
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let (backdrop_source_tex, backdrop_source_view) =
            create_offscreen_tex(&device, w, h, format, "halcyon-backdrop-src");
        let (blur_half_tex, blur_half_view) = create_offscreen_tex(
            &device,
            (w / 2).max(1),
            (h / 2).max(1),
            format,
            "halcyon-blur-half",
        );
        let (blur_quarter_tex, blur_quarter_view) = create_offscreen_tex(
            &device,
            (w / 4).max(1),
            (h / 4).max(1),
            format,
            "halcyon-blur-quarter",
        );

        // 2. Liquid Quartz Frame SDF pipeline
        let liquid_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("halcyon-liquid-frame"),
            source: wgpu::ShaderSource::Wgsl(LIQUID_FRAME_WGSL.into()),
        });
        let liquid_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("halcyon-liquid-bgl"),
            entries: &[
                uniform_bgl_entry(0, wgpu::ShaderStages::FRAGMENT),
                tex2d_bgl_entry(1),
                sampler_bgl_entry(2),
            ],
        });
        let liquid_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("halcyon-liquid-pl"),
            bind_group_layouts: &[&liquid_bgl],
            push_constant_ranges: &[],
        });
        let liquid_pipeline = create_fullscreen_pipeline(
            &device,
            &liquid_pl,
            &liquid_module,
            "vs_main",
            "fs_main",
            format,
            true,
        );
        let liquid_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("halcyon-liquid-uniform"),
            contents: bytemuck::bytes_of(&LiquidFrameUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        // 3. Instanced UI primitives + R8Unorm GlyphAtlas pipeline
        let ui_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("halcyon-ui-primitives"),
            source: wgpu::ShaderSource::Wgsl(UI_PRIMITIVES_WGSL.into()),
        });
        let ui_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("halcyon-ui-bgl"),
            entries: &[
                uniform_bgl_entry(0, wgpu::ShaderStages::VERTEX),
                tex2d_bgl_entry(1),
                sampler_bgl_entry(2),
                tex2d_bgl_entry(3),
            ],
        });
        let ui_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("halcyon-ui-pl"),
            bind_group_layouts: &[&ui_bgl],
            push_constant_ranges: &[],
        });
        let ui_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("halcyon-ui-pipeline"),
            layout: Some(&ui_pl),
            vertex: wgpu::VertexState {
                module: &ui_module,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[UiInstanceRaw::vertex_buffer_layout()],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &ui_module,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });

        let ui_screen_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("halcyon-ui-screen"),
            contents: bytemuck::bytes_of(&UiScreenUniforms {
                screen_size: [w as f32, h as f32],
                _pad: [0.0; 2],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let ui_instance_capacity = 1024usize;
        let ui_instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("halcyon-ui-instances"),
            size: (ui_instance_capacity * std::mem::size_of::<UiInstanceRaw>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let atlas_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("halcyon-glyph-atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_DIM,
                height: ATLAS_DIM,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let atlas_view = atlas_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let sprite_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("halcyon-sprite-atlas"),
            size: wgpu::Extent3d {
                width: SPRITE_ATLAS_DIM,
                height: SPRITE_ATLAS_DIM,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let sprite_view = sprite_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let ui_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("halcyon-ui-bg"),
            layout: &ui_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ui_screen_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&linear_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&sprite_view),
                },
            ],
        });

        // 4. Wave 5 optional Bad Apple UI material mask post-pass
        let (shell_offscreen_tex, shell_offscreen_view) =
            create_offscreen_tex(&device, w, h, format, "halcyon-shell-offscreen");
        let badapple_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("halcyon-badapple-mask"),
            source: wgpu::ShaderSource::Wgsl(BADAPPLE_MASK_WGSL.into()),
        });
        let badapple_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("halcyon-badapple-bgl"),
            entries: &[
                uniform_bgl_entry(0, wgpu::ShaderStages::FRAGMENT),
                tex2d_bgl_entry(1),
                tex2d_bgl_entry(2),
                sampler_bgl_entry(3),
            ],
        });
        let badapple_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("halcyon-badapple-pl"),
            bind_group_layouts: &[&badapple_bgl],
            push_constant_ranges: &[],
        });
        let badapple_pipeline = create_fullscreen_pipeline(
            &device,
            &badapple_pl,
            &badapple_module,
            "vs_main",
            "fs_main",
            format,
            false,
        );
        let badapple_uniforms = BadAppleUniforms {
            video_ratio: 4.0 / 3.0,
            screen_ratio: w as f32 / h as f32,
            opacity: 1.0,
            invert_mask: 0.0,
        };
        let badapple_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("halcyon-badapple-uniform"),
            contents: bytemuck::bytes_of(&badapple_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let badapple_mask_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("halcyon-badapple-mask-tex"),
            size: wgpu::Extent3d {
                width: BAD_APPLE_MASK_W,
                height: BAD_APPLE_MASK_H,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let badapple_mask_view =
            badapple_mask_tex.create_view(&wgpu::TextureViewDescriptor::default());

        Ok(Self {
            surface,
            device,
            queue,
            config,
            linear_sampler,
            kawase_down_pipeline,
            kawase_up_pipeline,
            kawase_bgl,
            kawase_uniform_buf,
            backdrop_source_tex,
            backdrop_source_view,
            blur_half_tex,
            blur_half_view,
            blur_quarter_tex,
            blur_quarter_view,
            liquid_pipeline,
            liquid_bgl,
            liquid_uniform_buf,
            ui_pipeline,
            ui_bind_group,
            ui_screen_buf,
            ui_instance_buf,
            ui_instance_capacity,
            atlas_tex,
            sprite_tex,
            shell_offscreen_tex,
            shell_offscreen_view,
            badapple_pipeline,
            badapple_bgl,
            badapple_uniform_buf,
            badapple_mask_tex,
            badapple_mask_view,
            badapple_active: false,
            badapple_uniforms,
        })
    }

    /// Reconfigures swapchain and offscreen Kawase blur textures after monitor resize or DPI change.
    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.config.width == w && self.config.height == h {
            return;
        }
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(&self.device, &self.config);

        let fmt = self.config.format;
        let (src_t, src_v) = create_offscreen_tex(&self.device, w, h, fmt, "halcyon-backdrop-src");
        let (half_t, half_v) = create_offscreen_tex(
            &self.device,
            (w / 2).max(1),
            (h / 2).max(1),
            fmt,
            "halcyon-blur-half",
        );
        let (qtr_t, qtr_v) = create_offscreen_tex(
            &self.device,
            (w / 4).max(1),
            (h / 4).max(1),
            fmt,
            "halcyon-blur-quarter",
        );
        let (off_t, off_v) =
            create_offscreen_tex(&self.device, w, h, fmt, "halcyon-shell-offscreen");
        self.backdrop_source_tex = src_t;
        self.backdrop_source_view = src_v;
        self.blur_half_tex = half_t;
        self.blur_half_view = half_v;
        self.blur_quarter_tex = qtr_t;
        self.blur_quarter_view = qtr_v;
        self.shell_offscreen_tex = off_t;
        self.shell_offscreen_view = off_v;
        self.badapple_uniforms.screen_ratio = w as f32 / h as f32;
    }

    /// Uploads a live static or animated wallpaper RGBA8 frame into `backdrop_source_tex`
    /// (aspect-fill scaled to swapchain dimensions) so Dual-Kawase smoked-quartz glass blurs real art.
    pub fn upload_wallpaper_backdrop(&mut self, width: u32, height: u32, rgba: &[u8]) {
        if width == 0 || height == 0 || rgba.len() != (width * height * 4) as usize {
            return;
        }
        let dst_w = self.config.width.max(1);
        let dst_h = self.config.height.max(1);
        let Some(src_img) = image::RgbaImage::from_raw(width, height, rgba.to_vec()) else {
            return;
        };
        let resized = if width == dst_w && height == dst_h {
            src_img
        } else {
            image::imageops::resize(
                &src_img,
                dst_w,
                dst_h,
                image::imageops::FilterType::Triangle,
            )
        };
        let is_bgra = matches!(
            self.config.format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        let mut raw = resized.into_raw();
        if is_bgra {
            for px in raw.chunks_exact_mut(4) {
                px.swap(0, 2);
            }
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.backdrop_source_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &raw,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(dst_w * 4),
                rows_per_image: Some(dst_h),
            },
            wgpu::Extent3d {
                width: dst_w,
                height: dst_h,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Enables/updates the optional Wave 5 Bad Apple luminance material mask (`badapple_mask.wgsl`).
    pub fn update_bad_apple_mask(
        &mut self,
        active: bool,
        width: u32,
        height: u32,
        mask_r8: &[u8],
        video_ratio: f32,
        invert: bool,
    ) {
        self.badapple_active = active;
        if !active
            || width != BAD_APPLE_MASK_W
            || height != BAD_APPLE_MASK_H
            || mask_r8.len() != (BAD_APPLE_MASK_W * BAD_APPLE_MASK_H) as usize
        {
            return;
        }
        self.badapple_uniforms = BadAppleUniforms {
            video_ratio: video_ratio.max(0.25),
            screen_ratio: self.config.width.max(1) as f32 / self.config.height.max(1) as f32,
            opacity: 1.0,
            invert_mask: if invert { 1.0 } else { 0.0 },
        };
        self.queue.write_buffer(
            &self.badapple_uniform_buf,
            0,
            bytemuck::bytes_of(&self.badapple_uniforms),
        );
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.badapple_mask_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            mask_r8,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(BAD_APPLE_MASK_W),
                rows_per_image: Some(BAD_APPLE_MASK_H),
            },
            wgpu::Extent3d {
                width: BAD_APPLE_MASK_W,
                height: BAD_APPLE_MASK_H,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Uploads `GlyphAtlas` texels to DX12 VRAM only when new glyphs were rasterized.
    pub fn sync_glyph_atlas(&self, atlas: &mut GlyphAtlas) {
        if !atlas.is_dirty() {
            return;
        }
        let (aw, ah) = atlas.dimensions();
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.atlas_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            atlas.pixels(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(aw),
                rows_per_image: Some(ah),
            },
            wgpu::Extent3d {
                width: aw,
                height: ah,
                depth_or_array_layers: 1,
            },
        );
        atlas.clear_dirty();
    }

    /// Uploads `SpriteAtlas` RGBA8 texels (native app icons + Dino sprites) only when dirty.
    pub fn sync_sprite_atlas(&self, sprites: &mut SpriteAtlas) {
        if !sprites.is_dirty() {
            return;
        }
        let (sw, sh) = sprites.dimensions();
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.sprite_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            sprites.pixels(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(sw * 4),
                rows_per_image: Some(sh),
            },
            wgpu::Extent3d {
                width: sw,
                height: sh,
                depth_or_array_layers: 1,
            },
        );
        sprites.clear_dirty();
    }

    /// Renders one complete DirectComposition frame syncing both `GlyphAtlas` and RGBA8 `SpriteAtlas`.
    pub fn render_frame_with_sprites(
        &mut self,
        assembled: &AssembledShellFrame,
        atlas: &mut GlyphAtlas,
        sprites: &mut SpriteAtlas,
        budget: &RenderBudget,
    ) -> Result<(), CompositorError> {
        self.sync_sprite_atlas(sprites);
        self.render_frame(assembled, atlas, budget)
    }

    /// Renders one complete DirectComposition frame governed by `budget` (Dual-Kawase + Liquid SDF + UI).
    pub fn render_frame(
        &mut self,
        assembled: &AssembledShellFrame,
        atlas: &mut GlyphAtlas,
        budget: &RenderBudget,
    ) -> Result<(), CompositorError> {
        self.sync_glyph_atlas(atlas);

        self.queue.write_buffer(
            &self.liquid_uniform_buf,
            0,
            bytemuck::bytes_of(&assembled.liquid_uniforms),
        );
        self.queue.write_buffer(
            &self.ui_screen_buf,
            0,
            bytemuck::bytes_of(&UiScreenUniforms {
                screen_size: assembled.liquid_uniforms.screen_size,
                _pad: [0.0; 2],
            }),
        );

        let instances = assembled.draw_list.as_slice();
        if instances.len() > self.ui_instance_capacity {
            let new_cap = instances.len().next_power_of_two();
            self.ui_instance_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("halcyon-ui-instances"),
                size: (new_cap * std::mem::size_of::<UiInstanceRaw>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.ui_instance_capacity = new_cap;
        }
        if !instances.is_empty() {
            self.queue
                .write_buffer(&self.ui_instance_buf, 0, bytemuck::cast_slice(instances));
        }

        let output = self.surface.get_current_texture()?;
        let swapchain_view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("halcyon-frame-encoder"),
            });

        // Pass 1: Dual-Kawase blur chain (strictly 0 passes in LowEndFeatherweight / GamingSuspended).
        let backdrop_view = if budget.blur_passes > 0 {
            let down_bg = self.make_kawase_bg(&self.backdrop_source_view);
            run_kawase_pass(
                &mut encoder,
                &self.blur_half_view,
                &self.kawase_down_pipeline,
                &down_bg,
            );

            if budget.blur_passes >= 2 {
                let down2_bg = self.make_kawase_bg(&self.blur_half_view);
                run_kawase_pass(
                    &mut encoder,
                    &self.blur_quarter_view,
                    &self.kawase_down_pipeline,
                    &down2_bg,
                );

                let up_bg = self.make_kawase_bg(&self.blur_quarter_view);
                run_kawase_pass(
                    &mut encoder,
                    &self.blur_half_view,
                    &self.kawase_up_pipeline,
                    &up_bg,
                );
            }
            &self.blur_half_view
        } else {
            &self.backdrop_source_view
        };

        let liquid_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("halcyon-liquid-bg"),
            layout: &self.liquid_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.liquid_uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(backdrop_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.linear_sampler),
                },
            ],
        });

        // Pass 2 & 3: Clear to transparent, render Liquid Quartz SDF frame, then batched UI primitives.
        let use_bad_apple = self.badapple_active && budget.allow_shader_wallpapers;
        let main_target_view = if use_bad_apple {
            &self.shell_offscreen_view
        } else {
            &swapchain_view
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("halcyon-main-composite-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: main_target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });

            pass.set_pipeline(&self.liquid_pipeline);
            pass.set_bind_group(0, &liquid_bg, &[]);
            pass.draw(0..3, 0..1);

            if !instances.is_empty() {
                pass.set_pipeline(&self.ui_pipeline);
                pass.set_bind_group(0, &self.ui_bind_group, &[]);
                pass.set_vertex_buffer(0, self.ui_instance_buf.slice(..));
                pass.draw(0..6, 0..instances.len() as u32);
            }
        }

        // Pass 4 (Optional Wave 5 Bad Apple Easter Egg): luminance-mask offscreen shell onto swapchain.
        if use_bad_apple {
            let ba_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("halcyon-badapple-bg"),
                layout: &self.badapple_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.badapple_uniform_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&self.shell_offscreen_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&self.badapple_mask_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.linear_sampler),
                    },
                ],
            });
            let mut ba_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("halcyon-badapple-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &swapchain_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            ba_pass.set_pipeline(&self.badapple_pipeline);
            ba_pass.set_bind_group(0, &ba_bg, &[]);
            ba_pass.draw(0..3, 0..1);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        output.present();
        Ok(())
    }

    fn make_kawase_bg(&self, view: &wgpu::TextureView) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("halcyon-kawase-bg"),
            layout: &self.kawase_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.kawase_uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.linear_sampler),
                },
            ],
        })
    }
}

fn run_kawase_pass(
    encoder: &mut wgpu::CommandEncoder,
    target_view: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    bind_group: &wgpu::BindGroup,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("halcyon-kawase-pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target_view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        occlusion_query_set: None,
        timestamp_writes: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bind_group, &[]);
    pass.draw(0..3, 0..1);
}

fn create_offscreen_tex(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    label: &str,
) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

fn create_fullscreen_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    vs_entry: &str,
    fs_entry: &str,
    format: wgpu::TextureFormat,
    premultiplied_blend: bool,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fs_entry),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vs_entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs_entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: premultiplied_blend
                    .then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview: None,
        cache: None,
    })
}

const fn uniform_bgl_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

const fn tex2d_bgl_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

const fn sampler_bgl_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}
