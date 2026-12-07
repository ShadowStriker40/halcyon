//! `halcyon-ui` — DirectX 12 (`wgpu` + DirectComposition) Liquid Quartz compositor,
//! Dual-Kawase blur, `ab_glyph` font & 32-icon geometric vector atlas, 4-Edge Bar (30 widgets + DnD),
//! Magnifying/Island/Intellihide macOS Dock, spring physics, and exact CPU SDF `WM_NCHITTEST` mirror.

#![deny(unsafe_code)]

pub mod area_picker;
pub mod bar;
pub mod compositor;
pub mod dashboard;
pub mod desktop_layer;
pub mod dino_game;
pub mod dock;
pub mod glyph_atlas;
pub mod hit_test;
pub mod launcher;
pub mod lock_screen;
pub mod osd;
pub mod overview;
pub mod primitives;
pub mod shimeji;
pub mod sidebar;
pub mod spring;
pub mod sprite_atlas;
pub mod studio_view;
pub mod utilities;

use bytemuck::{Pod, Zeroable};

pub use area_picker::{AreaPickerAction, AreaPickerMode, AreaPickerState};
pub use bar::{
    move_widget_in_config, BarAction, BarDragSession, BarLayoutGeometry, BarPopoutState, BarState,
    BarTelemetryContext, BarWidgetKind, BarZone, LaidOutWidget, PowerAction, StatusIconKind,
};
pub use compositor::{
    build_shell_frame, build_shell_frame_with_drawers, build_studio_frame, AssembledShellFrame,
    CompositorError, ShellCompositor, ShellDrawersFrame, Wave4OverlaysFrame,
    Wave5DesktopAndLockFrame,
};
pub use dashboard::{
    DashboardAction, DashboardDataContext, DashboardState, DashboardTab, DashboardTerminalRow,
    TelemetryHistory,
};
pub use desktop_layer::{
    DecodedWallpaperFrame, DesktopLayerData, DesktopLayerState, WallpaperDeckPlayer,
};
pub use dino_game::{DinoGameState, DinoObstacle, DinoObstacleKind, DinoSkin};
pub use dock::{
    compute_raised_cosine_magnification, DockAction, DockItemState, DockState, DockWindowSnapshot,
};
pub use glyph_atlas::{CachedGlyph, FontFace, GlyphAtlas, VectorIcon, ATLAS_DIM};
pub use hit_test::{evaluate_scene_sdf, hit_test_point, smin_circular, HitRect, LiquidHitScene};
pub use launcher::{
    LauncherAction, LauncherAppItem, LauncherClipboardItem, LauncherDataContext, LauncherMode,
    LauncherShellCommand, LauncherState, WallpaperCandidate,
};
pub use lock_screen::{LockScreenAction, LockScreenDataContext, LockScreenState};
pub use osd::{OsdAction, OsdChannel, OsdState};
pub use overview::{OverviewAction, OverviewState, OverviewWindowItem};
pub use primitives::{UiDrawList, UiInstanceRaw, UiScreenUniforms};
pub use shimeji::{ShimejiArenaState, ShimejiBehavior};
pub use sidebar::{SidebarAction, SidebarDataContext, SidebarState, SidebarTab};
pub use spring::Spring1D;
pub use sprite_atlas::{SpriteAtlas, SPRITE_ATLAS_DIM};
pub use studio_view::{
    run_design_slop_audit, SlopAuditCheck, SlopAuditReport, StudioAction, StudioCategory,
    StudioPreviewSurface, StudioRuntimeContext, StudioUiState,
};
pub use utilities::{UtilitiesAction, UtilitiesDataContext, UtilitiesState};

/// Embedded WGSL source for the Liquid Quartz screen frame & extruding drawer SDF shader.
pub const LIQUID_FRAME_WGSL: &str = include_str!("shaders/liquid_frame.wgsl");

/// Embedded WGSL source for the 2-pass Dual-Kawase smoked-quartz backdrop blur shader.
pub const KAWASE_BLUR_WGSL: &str = include_str!("shaders/kawase_blur.wgsl");

/// Embedded WGSL source for the optional Bad Apple luminance UI material mask shader.
pub const BADAPPLE_MASK_WGSL: &str = include_str!("shaders/badapple_mask.wgsl");

/// Embedded WGSL source for the instanced SDF UI primitives, rings, and glyph/icon atlas shader.
pub const UI_PRIMITIVES_WGSL: &str = include_str!("shaders/ui_primitives.wgsl");

/// Embedded WGSL source for the Material 3 polar morphing expressive shapes shader.
pub const M3_SHAPES_WGSL: &str = include_str!("shaders/m3_shapes.wgsl");

/// Per-rect GPU uniform matching `LiquidRectUniform` in `liquid_frame.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
pub struct LiquidRectUniform {
    pub center_half: [f32; 4],
    pub radii: [f32; 4],
    pub motion_props: [f32; 4],
}

/// Complete scene GPU uniform matching `LiquidFrameUniforms` in `liquid_frame.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct LiquidFrameUniforms {
    pub screen_size: [f32; 2],
    pub smooth_factor: f32,
    pub rect_count: u32,
    pub surface_color: [f32; 4],
    pub specular_color: [f32; 4],
    pub frame_borders: [f32; 4],
    pub frame_params: [f32; 4],
    pub rects: [LiquidRectUniform; 16],
}

impl Default for LiquidFrameUniforms {
    fn default() -> Self {
        Self {
            screen_size: [1920.0, 1080.0],
            smooth_factor: 24.0,
            rect_count: 0,
            surface_color: [0.043, 0.055, 0.078, 0.72],
            specular_color: [1.0, 1.0, 1.0, 0.08],
            frame_borders: [44.0, 8.0, 8.0, 8.0],
            frame_params: [22.0, 1.0, 0.015, 0.34],
            rects: [LiquidRectUniform::default(); 16],
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use halcyon_config::{BarConfig, DockConfig, HalcyonConfig, ScreenEdge};
    use halcyon_gpu::PowerGovernor;
    use halcyon_theme::builtin_preset;
    use std::path::Path;
    use std::time::{Duration, Instant};

    #[test]
    fn gpu_uniforms_and_instances_respect_wgsl_16_byte_alignment() {
        assert_eq!(std::mem::size_of::<LiquidRectUniform>() % 16, 0);
        assert_eq!(std::mem::size_of::<LiquidFrameUniforms>() % 16, 0);
        assert_eq!(std::mem::size_of::<UiInstanceRaw>() % 16, 0);
        assert_eq!(std::mem::size_of::<UiScreenUniforms>() % 16, 0);
    }

    #[test]
    fn spring_converges_and_reverses_smoothly_midflight() {
        let mut s = Spring1D::new(0.0, 380.0, 32.0);
        s.set_target(1.0);
        for _ in 0..10 {
            s.step(1.0 / 120.0);
        }
        assert!(s.value > 0.1 && s.velocity > 0.0);

        s.set_target(0.0);
        for _ in 0..120 {
            if !s.step(1.0 / 120.0) {
                break;
            }
        }
        assert!(s.is_settled());
        assert_eq!(s.value, 0.0);
    }

    #[test]
    fn hit_test_catches_frame_and_drawer_while_passing_center_clicks_through() {
        let scene = LiquidHitScene {
            screen_w: 1920.0,
            screen_h: 1080.0,
            smooth_k: 24.0,
            frame_enabled: true,
            frame_borders: [44.0, 8.0, 8.0, 8.0],
            frame_inner_radius: 22.0,
            rects: vec![HitRect {
                center_x: 960.0,
                center_y: 120.0,
                half_w: 240.0,
                half_h: 110.0,
                radii: [20.0; 4],
            }],
        };

        assert!(hit_test_point(&scene, 20.0, 540.0));
        assert!(hit_test_point(&scene, 960.0, 120.0));
        assert!(!hit_test_point(&scene, 960.0, 600.0));
    }

    #[test]
    fn embedded_wgsl_shaders_are_non_empty() {
        assert!(LIQUID_FRAME_WGSL.contains("fn smin_circular"));
        assert!(LIQUID_FRAME_WGSL.contains("backdrop_tex"));
        assert!(KAWASE_BLUR_WGSL.contains("fn fs_upsample"));
        assert!(BADAPPLE_MASK_WGSL.contains("fn fs_main"));
        assert!(UI_PRIMITIVES_WGSL.contains("fn sd_rounded_rect"));
        assert!(UI_PRIMITIVES_WGSL.contains("fn eval_m3_polar_radius"));
        assert!(M3_SHAPES_WGSL.contains("fn eval_m3_polar_radius"));
    }

    #[test]
    fn glyph_atlas_bakes_all_70_vector_icons_and_enforces_tabular_mono_digits() {
        let mut atlas = GlyphAtlas::new();
        assert_eq!(VectorIcon::ALL.len(), 70);
        for &icon in VectorIcon::ALL {
            let uv = atlas.icon_uv(icon);
            assert!(
                uv[2] > uv[0] && uv[3] > uv[1],
                "icon {icon:?} missing from atlas"
            );
        }
        assert!(atlas.pixels().iter().any(|&p| p > 200));

        // Load bundled fonts relative to workspace crate directory when present.
        let fonts_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        if fonts_dir.is_dir() {
            atlas.load_bundled_fonts(&fonts_dir);
            assert!(atlas.has_font(FontFace::DisplaySans));
            assert!(atlas.has_font(FontFace::MonoTabular));
        }

        // Strict tabular numeral invariance: "11:11" and "88:88" must have identical horizontal width.
        let (w_ones, _) = atlas.measure_text(FontFace::MonoTabular, "11:11", 14.0);
        let (w_eights, _) = atlas.measure_text(FontFace::MonoTabular, "88:88", 14.0);
        assert!(
            (w_ones - w_eights).abs() < 0.01,
            "tabular digits drifted: {w_ones} vs {w_eights}"
        );
    }

    #[test]
    fn bar_supports_all_30_builtin_widgets_collision_free_zones_and_dnd() {
        assert_eq!(BarWidgetKind::BUILTIN_IDS.len(), 30);
        for &id in BarWidgetKind::BUILTIN_IDS {
            let parsed = BarWidgetKind::from_id(id);
            assert!(
                !matches!(parsed, BarWidgetKind::PluginWidget(_)),
                "built-in widget `{id}` parsed as plugin"
            );
        }

        let mut cfg = BarConfig {
            edge: ScreenEdge::Top,
            thickness_px: 44.0,
            ..BarConfig::default()
        };
        let mut bar = BarState::new();
        let ctx = BarTelemetryContext::default();
        bar.recompute_layout(1920.0, 1080.0, &cfg, false, 1.0, &ctx);

        // Verify left, center, and right zones never overlap horizontally.
        let left_max_x = bar
            .layout
            .widgets
            .iter()
            .filter(|w| w.zone == BarZone::Left)
            .map(|w| w.x + w.w)
            .fold(0.0_f32, f32::max);
        let center_min_x = bar
            .layout
            .widgets
            .iter()
            .filter(|w| w.zone == BarZone::Center)
            .map(|w| w.x)
            .fold(f32::MAX, f32::min);
        let right_min_x = bar
            .layout
            .widgets
            .iter()
            .filter(|w| w.zone == BarZone::Right && !matches!(w.kind, BarWidgetKind::ShowDesktop))
            .map(|w| w.x)
            .fold(f32::MAX, f32::min);
        assert!(left_max_x < center_min_x);
        assert!(center_min_x < right_min_x);

        // Test live placement mutation across zones.
        assert!(move_widget_in_config(
            &mut cfg,
            "gpuModePill",
            BarZone::Left,
            Some("workspaces")
        ));
        assert_eq!(cfg.left_widgets[1], "gpuModePill");
        assert!(!cfg.right_widgets.iter().any(|w| w == "gpuModePill"));
    }

    #[test]
    fn dock_raised_cosine_magnification_and_intellihide_dodge_work_cleanly() {
        let peak = compute_raised_cosine_magnification(120.0, 100.0, 148.0, 48.0, 8.0, 1.5);
        assert!((peak - 1.5).abs() < 0.001);
        let far = compute_raised_cosine_magnification(500.0, 100.0, 148.0, 48.0, 8.0, 1.5);
        assert!((far - 1.0).abs() < 0.001);
        let mid = compute_raised_cosine_magnification(175.0, 100.0, 148.0, 48.0, 8.0, 1.5);
        assert!(mid > 1.05 && mid < 1.48);

        let dock_cfg = DockConfig {
            enabled: true,
            edge: ScreenEdge::Bottom,
            intellihide: true,
            ..DockConfig::default()
        };
        let mut dock = DockState::new();
        let overlapping_window = vec![DockWindowSnapshot {
            hwnd_id: 101,
            title: "Visual Studio Code".to_string(),
            app_id: "code".to_string(),
            rect_px: [0, 0, 1920, 1080],
            is_focused: true,
            is_minimized: false,
        }];
        dock.sync_windows(&dock_cfg, &overlapping_window);
        let t0 = Instant::now();
        for i in 0..40 {
            dock.tick(
                1.0 / 60.0,
                t0 + Duration::from_millis(i * 16),
                1920.0,
                1080.0,
                1.0,
                &dock_cfg,
                &overlapping_window,
                false,
            );
        }
        assert!(dock.dodging);
        assert!(dock.reveal_spring.value < 0.25);

        // Moving pointer to the bottom edge hot-strip reveals the dock cleanly.
        dock.handle_pointer_move(
            960.0,
            1079.0,
            1920.0,
            1080.0,
            &dock_cfg,
            t0 + Duration::from_secs(2),
        );
        for i in 0..40 {
            dock.tick(
                1.0 / 60.0,
                t0 + Duration::from_secs(3) + Duration::from_millis(i * 16),
                1920.0,
                1080.0,
                1.0,
                &dock_cfg,
                &overlapping_window,
                false,
            );
        }
        assert!(dock.reveal_spring.value > 0.75);
    }

    #[test]
    fn build_shell_frame_assembles_primitives_and_passthrough_hit_scene() {
        let cfg = HalcyonConfig::default();
        let palette = builtin_preset(&cfg.appearance.active_scheme, cfg.appearance.dark_mode);
        let budget = PowerGovernor::new(cfg.gpu_power.clone(), 120).evaluate();
        let mut atlas = GlyphAtlas::new();
        let mut bar = BarState::new();
        let mut dock = DockState::new();
        let ctx = BarTelemetryContext::default();
        let now = Instant::now();

        bar.recompute_layout(
            1920.0,
            1080.0,
            &cfg.bar,
            cfg.appearance.islands_mode,
            1.0,
            &ctx,
        );
        dock.sync_windows(&cfg.dock, &[]);
        dock.tick(1.0 / 60.0, now, 1920.0, 1080.0, 1.0, &cfg.dock, &[], false);

        let frame = build_shell_frame(
            1920.0, 1080.0, 1.0, &cfg, &palette, &budget, &bar, &dock, &mut atlas, &ctx,
        );

        assert!(!frame.draw_list.is_empty());
        // Left Bar catches clicks; center desktop passes clicks straight through.
        assert!(hit_test_point(&frame.hit_scene, 20.0, 540.0));
        assert!(!hit_test_point(&frame.hit_scene, 960.0, 540.0));
    }

    #[test]
    fn wave4_drawers_and_sprite_atlas_composite_cleanly() {
        let cfg = HalcyonConfig::default();
        let palette = builtin_preset(&cfg.appearance.active_scheme, cfg.appearance.dark_mode);
        let budget = PowerGovernor::new(cfg.gpu_power.clone(), 120).evaluate();
        let mut atlas = GlyphAtlas::new();
        let mut sprites = SpriteAtlas::new();
        let dino_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sprites/dino");
        if dino_dir.is_dir() {
            assert!(sprites.load_dino_sprites(&dino_dir) >= 10);
        }

        let bar = BarState::new();
        let dock = DockState::new();
        let launcher = LauncherState::new();
        let mut dashboard = DashboardState::new();
        let osd = OsdState::new();
        let mut sidebar = SidebarState::new();
        let mut utilities = UtilitiesState::new();
        let mut overview = OverviewState::new();
        let now = Instant::now();

        sidebar.open_tab(SidebarTab::Dino);
        utilities.toggle();
        overview.toggle(1);
        for _ in 0..35 {
            sidebar.tick(0.016, now, 1920.0, 1080.0, 1.0, &cfg.sidebar, 10.0, 10.0);
            utilities.tick(0.016, 1920.0, 1080.0, 1.0, 10.0, 10.0, 10.0);
            overview.tick_and_layout(0.016, 1920.0, 1080.0, 1.0, &cfg.overview, 9, &[]);
        }

        let bar_ctx = BarTelemetryContext::default();
        let history = TelemetryHistory::new(16);
        let weather = halcyon_services::WeatherForecastSnapshot::offline_placeholder("London");
        let spectrum = halcyon_audio::SpectrumFrame::silent(24);
        let dash_data = DashboardDataContext {
            user_name: "Halcyon",
            clock_primary: "12:00",
            clock_date: "Mon 01",
            telemetry: &bar_ctx.telemetry,
            history: &history,
            power_source: bar_ctx.power_source,
            gpu_mode: bar_ctx.effective_gpu_mode,
            gpu_adapter_name: "Test GPU",
            media: None,
            spectrum: &spectrum,
            lyrics: &[],
            weather: &weather,
            notes: &[],
            active_note_index: 0,
            wallhaven_entries: &[],
            terminal_rows: &[],
            terminal_alive: false,
        };
        let sidebar_data = SidebarDataContext {
            notifications: &[],
            dnd_quiet: false,
            dnd_holders: &[],
            notification_access_allowed: true,
            ai_messages: &[],
            ai_pending_tools: &[],
            ai_busy: false,
            ai_config: &cfg.ai,
            news: &[],
        };
        let utilities_data = UtilitiesDataContext {
            volume: 0.5,
            volume_muted: false,
            mic_muted: false,
            brightness: 0.8,
            gaming_mode: false,
            keep_awake: false,
            dnd_active: false,
            dark_mode: true,
            desktop_icons_visible: true,
            layout_mode: halcyon_config::WindowLayoutMode::Dwindle,
            gpu_mode: budget.effective_mode,
            timer_label: "Focus",
            timer_remaining_secs: 1500,
            timer_running: false,
            timer_progress: 0.0,
            recording_active: false,
            recording_elapsed_secs: 0,
            recorder_fps: 60,
            quick_share_enabled: true,
            quick_share_device_name: "Halcyon-PC",
            quick_share_peers: &[],
            quick_share_offers: &[],
            quick_share_transfers: &[],
        };

        let frame = build_shell_frame_with_drawers(
            1920.0,
            1080.0,
            1.0,
            &cfg,
            &palette,
            &budget,
            &bar,
            &dock,
            ShellDrawersFrame {
                launcher: &launcher,
                dashboard: &mut dashboard,
                dashboard_data: &dash_data,
                osd: &osd,
                wave4: Some(Wave4OverlaysFrame {
                    sprites: &sprites,
                    sidebar: &mut sidebar,
                    sidebar_data: &sidebar_data,
                    utilities: &mut utilities,
                    utilities_data: &utilities_data,
                    overview: &overview,
                    overview_windows: &[],
                    active_workspace: 1,
                    active_layout: halcyon_config::WindowLayoutMode::Dwindle,
                }),
                wave5: None,
            },
            &mut atlas,
            &bar_ctx,
        );
        assert!(frame.draw_list.len() > 20);
        assert!(frame.liquid_uniforms.rect_count >= 3);
    }
}
