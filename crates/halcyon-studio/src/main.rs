//! `halcyon-studio` (`halcyon.exe`) — Halcyon Control Studio (3-Pane DX12 GUI) & 1-Tap Master Switch.

#![deny(unsafe_code)]
#![cfg_attr(not(test), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;
use tokio::sync::mpsc;
use tracing::{info, warn};

use halcyon_config::{
    ConfigStore, GpuMode, HalcyonConfig, HalcyonPaths, OsdStyle, ScreenEdge,
    WallpaperSwitcherLayout, WindowLayoutMode,
};
use halcyon_gpu::{
    create_hwnd_instance, enumerate_adapters_on_instance, enumerate_system_adapters,
    resolve_wgpu_adapter, select_adapters, FrameDecision, FramePacer, PowerGovernor,
};
use halcyon_services::{
    evaluate_math_expression, fuzzy_score, GithubReleaseUpdater, UpdateCheckReport,
};
use halcyon_theme::{builtin_preset, extract_seeds_from_file, HalcyonPalette, BUILTIN_PRESET_IDS};
use halcyon_ui::{
    build_studio_frame, move_widget_in_config, run_design_slop_audit, BarWidgetKind, BarZone,
    GlyphAtlas, ShellCompositor, SpriteAtlas, StudioAction, StudioRuntimeContext, StudioUiState,
    UiDrawList, WallpaperDeckPlayer,
};
use halcyon_win11::{
    attach_parent_console_if_needed, configure_fast_boot_process, discover_installed_apps,
    emergency_restore_windows_shell, enumerate_monitors, focus_existing_studio_window,
    is_boot_task_registered, is_halcyon_shell_running, launch_shell_target,
    open_windows_quick_setting_uri, query_power_source, register_boot_task,
    request_halcyon_shell_stop, rgb_to_colorref, set_desktop_icons_visible,
    spawn_halcyon_shell_daemon, unregister_boot_task, write_clipboard_text, PointerButton,
    RestoreJournal, StudioWindow, StudioWindowEvent, WindowsHelloVerifier,
};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum StudioGpuMode {
    Auto,
    Dgpu,
    Igpu,
    Split,
    LowEnd,
}

impl From<StudioGpuMode> for GpuMode {
    fn from(value: StudioGpuMode) -> Self {
        match value {
            StudioGpuMode::Auto => Self::AutoHybrid,
            StudioGpuMode::Dgpu => Self::DedicatedGpu,
            StudioGpuMode::Igpu => Self::IntegratedGpu,
            StudioGpuMode::Split => Self::SplitHybrid,
            StudioGpuMode::LowEnd => Self::LowEndFeatherweight,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum StudioEdge {
    Left,
    Right,
    Top,
    Bottom,
}

impl From<StudioEdge> for ScreenEdge {
    fn from(value: StudioEdge) -> Self {
        match value {
            StudioEdge::Left => Self::Left,
            StudioEdge::Right => Self::Right,
            StudioEdge::Top => Self::Top,
            StudioEdge::Bottom => Self::Bottom,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum StudioOsdStyle {
    EdgeLiquid,
    Pill,
    Compact,
    Radial,
    FloatingCard,
    MinimalBar,
}

impl From<StudioOsdStyle> for OsdStyle {
    fn from(value: StudioOsdStyle) -> Self {
        match value {
            StudioOsdStyle::EdgeLiquid => Self::EdgeLiquid,
            StudioOsdStyle::Pill => Self::Pill,
            StudioOsdStyle::Compact => Self::Compact,
            StudioOsdStyle::Radial => Self::Radial,
            StudioOsdStyle::FloatingCard => Self::FloatingCard,
            StudioOsdStyle::MinimalBar => Self::MinimalBar,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum StudioWallpaperLayout {
    BottomStrip,
    SlantedCarousel3d,
    HexagonalHoneycomb,
}

impl From<StudioWallpaperLayout> for WallpaperSwitcherLayout {
    fn from(value: StudioWallpaperLayout) -> Self {
        match value {
            StudioWallpaperLayout::BottomStrip => Self::BottomStrip,
            StudioWallpaperLayout::SlantedCarousel3d => Self::SlantedCarousel3d,
            StudioWallpaperLayout::HexagonalHoneycomb => Self::HexagonalHoneycomb,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum StudioWindowLayout {
    Floating,
    Dwindle,
    MasterStack,
    Monocle,
}

impl From<StudioWindowLayout> for WindowLayoutMode {
    fn from(value: StudioWindowLayout) -> Self {
        match value {
            StudioWindowLayout::Floating => Self::Floating,
            StudioWindowLayout::Dwindle => Self::Dwindle,
            StudioWindowLayout::MasterStack => Self::MasterStack,
            StudioWindowLayout::Monocle => Self::Monocle,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "halcyon",
    version,
    about = "Halcyon Studio — 9-Category DX12 Control Center & 1-Tap Windows 11 Shell Transformer"
)]
struct Cli {
    /// Force portable directory layout rooted beside halcyon.exe.
    #[arg(long)]
    portable: bool,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Launch the 3-Pane DX12 Halcyon Studio GUI window (also the default when run without args).
    Studio,
    /// 1-Tap Master Enable: mark Halcyon active and launch `halcyon-shell.exe --enable`.
    Enable,
    /// 1-Tap Master Disable: cleanly stop `halcyon-shell.exe` and restore stock Windows 11 UI.
    Disable,
    /// Print full hardware, GPU adapter, theme WCAG/Anti-Slop audit, and Windows shell diagnostics as JSON.
    Diagnostics,
    /// Check GitHub Releases (`ShadowStriker40/halcyon`) for newer Windows 11 builds.
    CheckUpdates,
    /// Set active GPU & power profile (`auto`, `dgpu`, `igpu`, `split`, `low-end`).
    SetGpuMode {
        #[arg(value_enum)]
        mode: StudioGpuMode,
    },
    /// Set active color theme from the 14 built-in studio presets.
    SetTheme {
        /// Theme slug (e.g., `halcyon-quartz`, `catppuccin-mocha`, `tokyo-night`).
        scheme: String,
    },
    /// Inspect the 30-widget Bar catalog and current zone assignments.
    BarWidgets,
    /// Move any Bar widget or `statusIcon:<id>` across `left`, `center`, `right`, `overflow`, or `off`.
    MoveWidget {
        /// Widget ID (e.g., `gpuModePill`, `clock`, `statusIcon:battery`).
        widget: String,
        /// Target zone (`left`, `center`, `right`, `overflow`, or `off`).
        zone: String,
        /// Optional sibling widget ID to insert immediately before.
        #[arg(long)]
        before: Option<String>,
    },
    /// Anchor the 4-Edge Bar to `left`, `right`, `top`, or `bottom`.
    SetBarEdge {
        #[arg(value_enum)]
        edge: StudioEdge,
    },
    /// Configure Magnifying / Island / Intellihide macOS Dock options.
    ConfigureDock {
        /// Enable or disable detached floating Island Mode.
        #[arg(long)]
        island: Option<bool>,
        /// Enable or disable Intellihide window dodging.
        #[arg(long)]
        intellihide: Option<bool>,
        /// Set raised-cosine hover magnification multiplier (`1.0` to `2.0`).
        #[arg(long)]
        magnification: Option<f32>,
    },
    /// Select one of the 6 Volume/Brightness OSD visual styles.
    SetOsdStyle {
        #[arg(value_enum)]
        style: StudioOsdStyle,
    },
    /// Select one of the 3 Launcher Wallpaper Switcher layouts.
    SetWallpaperLayout {
        #[arg(value_enum)]
        layout: StudioWallpaperLayout,
    },
    /// Configure Hybrid Window Manager default layout (`floating`, `dwindle`, `master-stack`, `monocle`).
    SetWindowLayout {
        #[arg(value_enum)]
        layout: StudioWindowLayout,
        /// Enable or disable `Ctrl+Drag` Persistent Tear-Off Floating.
        #[arg(long)]
        ctrl_drag_tear_off: Option<bool>,
    },
    /// Configure Right Sidebar AI Assistant provider (`ollama`, `openai`, `claude`), endpoint, and model.
    ConfigureAi {
        #[arg(long)]
        provider: Option<String>,
        #[arg(long)]
        endpoint: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        allow_tools: Option<bool>,
    },
    /// Configure desktop immersion modules (Clock, Depth Layer, Floating Lyrics, Visualizer, M3 Shapes, Shimeji, Bad Apple).
    ConfigureBackground {
        #[arg(long)]
        desktop_clock: Option<bool>,
        #[arg(long)]
        depth_clock: Option<bool>,
        #[arg(long)]
        floating_lyrics: Option<bool>,
        #[arg(long)]
        edge_visualizer: Option<bool>,
        #[arg(long)]
        m3_shapes: Option<bool>,
        #[arg(long)]
        shimeji: Option<bool>,
        #[arg(long)]
        bad_apple: Option<bool>,
        #[arg(long)]
        video_wallpapers: Option<bool>,
    },
    /// Configure 3-Column Frosted Windows Hello Lock Screen options.
    ConfigureLock {
        #[arg(long)]
        enabled: Option<bool>,
        #[arg(long)]
        windows_hello: Option<bool>,
        #[arg(long)]
        instant_boot_lock: Option<bool>,
        #[arg(long)]
        frost_thaw: Option<bool>,
        #[arg(long)]
        idle_seconds: Option<u32>,
    },
    /// Evaluate a math expression or unit conversion using Halcyon's instant Launcher engine.
    EvalMath {
        /// Expression to evaluate (e.g., `"(2+3)*4^2"`, `"100 km to mi"`, `"0xFF + 16"`).
        expression: String,
    },
    /// Search installed Windows Start Menu apps via Halcyon's fuzzy matcher.
    ListApps {
        /// Optional fuzzy query filter.
        #[arg(default_value = "")]
        query: String,
    },
    /// Register zero-delay High-Priority Windows Logon boot task.
    InstallBootTask,
    /// Remove Windows Logon boot task and restore stock Windows 11 UI cleanly.
    PanicRestore,
}

#[derive(Debug, Serialize)]
struct DiagnosticsReport {
    version: &'static str,
    portable: bool,
    master_enabled: bool,
    shell_running: bool,
    boot_task_registered: bool,
    slop_diagnostic_score: String,
    wcag_aa_verified: bool,
    config_file: PathBuf,
    gpu_mode: GpuMode,
    effective_mode: halcyon_gpu::EffectiveRenderMode,
    blur_passes: u8,
    monitors: usize,
    adapters: Vec<halcyon_gpu::GpuAdapterDescriptor>,
    selected_gpu: Option<halcyon_gpu::AdapterSelection>,
    active_theme: String,
    available_presets: &'static [&'static str],
    bar_edge: ScreenEdge,
    builtin_bar_widgets: usize,
    dock_island_mode: bool,
    dock_intellihide: bool,
    osd_style: OsdStyle,
    suppress_native_osd: bool,
    wallpaper_layout: WallpaperSwitcherLayout,
    conpty_terminal_enabled: bool,
    indexed_apps: usize,
    window_layout: WindowLayoutMode,
    ctrl_drag_tear_off: bool,
    ai_provider: String,
    ai_model: String,
    quick_share_enabled: bool,
    lock_screen_enabled: bool,
    windows_hello_status: String,
    floating_lyrics_enabled: bool,
    shimeji_pet_enabled: bool,
    panic_hotkey: String,
}

#[derive(Debug, Serialize)]
struct BarWidgetsReport {
    edge: ScreenEdge,
    left: Vec<String>,
    center: Vec<String>,
    right: Vec<String>,
    builtin_catalog: &'static [&'static str],
}

fn discover_asset_subdir(exe_dir: Option<&Path>, sub: &str) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = exe_dir {
        candidates.push(dir.join("assets").join(sub));
        candidates.push(dir.join("..").join("assets").join(sub));
        candidates.push(dir.join("..").join("..").join("assets").join(sub));
    }
    candidates.push(PathBuf::from("assets").join(sub));
    candidates.into_iter().find(|p| p.is_dir())
}

fn resolve_shell_exe(exe_dir: Option<&Path>) -> PathBuf {
    exe_dir
        .map(|d| d.join("halcyon-shell.exe"))
        .unwrap_or_else(|| PathBuf::from("halcyon-shell.exe"))
}

fn resolve_palette(cfg: &HalcyonConfig) -> HalcyonPalette {
    let mut palette = builtin_preset(&cfg.appearance.active_scheme, cfg.appearance.dark_mode);
    if cfg.appearance.adaptive_wallpaper_chroma {
        if let Some(wp) = cfg.background.active_wallpaper.as_deref() {
            if let Ok(seeds) = extract_seeds_from_file(wp) {
                palette = HalcyonPalette::from_seeds(
                    "Wallpaper Adaptive",
                    seeds,
                    cfg.appearance.dark_mode,
                );
            }
        }
    }
    palette
}

fn build_diagnostics_report(cfg: &HalcyonConfig, paths: &HalcyonPaths) -> DiagnosticsReport {
    let adapters = enumerate_system_adapters();
    let power = query_power_source();
    let mut gov = PowerGovernor::new(cfg.gpu_power.clone(), 120);
    gov.set_power_source(power);
    let budget = gov.evaluate();
    let selected_gpu = select_adapters(&adapters, &cfg.gpu_power, budget.forbid_dgpu_wakeup).ok();
    let palette = resolve_palette(cfg);
    let audit = run_design_slop_audit(&palette, cfg);
    let indexed_apps = discover_installed_apps().len();

    DiagnosticsReport {
        version: env!("CARGO_PKG_VERSION"),
        portable: paths.portable,
        master_enabled: cfg.general.master_enabled,
        shell_running: is_halcyon_shell_running(),
        boot_task_registered: is_boot_task_registered(),
        slop_diagnostic_score: format!("{}/{}", audit.slop_score, audit.total_checks),
        wcag_aa_verified: audit.wcag_aa_verified,
        config_file: paths.config_file.clone(),
        gpu_mode: cfg.gpu_power.mode,
        effective_mode: budget.effective_mode,
        blur_passes: budget.blur_passes,
        monitors: enumerate_monitors().len(),
        adapters,
        selected_gpu,
        active_theme: palette.name,
        available_presets: BUILTIN_PRESET_IDS,
        bar_edge: cfg.bar.edge,
        builtin_bar_widgets: BarWidgetKind::BUILTIN_IDS.len(),
        dock_island_mode: cfg.dock.detached_island,
        dock_intellihide: cfg.dock.intellihide,
        osd_style: cfg.osd.style,
        suppress_native_osd: cfg.osd.suppress_native_windows_osd,
        wallpaper_layout: cfg.launcher.wallpaper_layout,
        conpty_terminal_enabled: cfg.dashboard.enable_conpty_terminal,
        indexed_apps,
        window_layout: cfg.window_manager.default_layout,
        ctrl_drag_tear_off: cfg.window_manager.ctrl_drag_tear_off_float,
        ai_provider: cfg.ai.provider.clone(),
        ai_model: cfg.ai.model.clone(),
        quick_share_enabled: cfg.utilities.quick_share_enabled,
        lock_screen_enabled: cfg.lock_screen.enabled,
        windows_hello_status: WindowsHelloVerifier::query_availability()
            .label()
            .to_string(),
        floating_lyrics_enabled: cfg.background.show_floating_lyrics,
        shimeji_pet_enabled: cfg.background.show_shimeji_pet,
        panic_hotkey: cfg.shortcuts.panic_restore.clone(),
    }
}

fn spawn_github_update_check(tx: mpsc::UnboundedSender<Result<UpdateCheckReport, String>>) {
    tokio::spawn(async move {
        let updater = GithubReleaseUpdater::new();
        let res = updater
            .check_latest(
                GithubReleaseUpdater::DEFAULT_REPO,
                env!("CARGO_PKG_VERSION"),
            )
            .await
            .map_err(|err| err.to_string());
        let _ = tx.send(res);
    });
}

async fn run_studio_gui(
    store: &ConfigStore,
    paths: &HalcyonPaths,
    journal: &RestoreJournal,
    exe_dir: Option<&Path>,
) -> Result<()> {
    configure_fast_boot_process(false)?;
    if focus_existing_studio_window() {
        info!("focused existing Halcyon Studio window");
        return Ok(());
    }

    let window = StudioWindow::create("Halcyon Studio — Liquid Quartz Control Center", 1260, 840)?;
    let (init_w, init_h) = window.client_size();
    let mut cfg = store.snapshot();
    let mut palette = resolve_palette(&cfg);

    window.sync_dwm_theme(
        palette.dark_mode,
        rgb_to_colorref(palette.surface.r, palette.surface.g, palette.surface.b),
        rgb_to_colorref(
            palette.on_surface.r,
            palette.on_surface.g,
            palette.on_surface.b,
        ),
        rgb_to_colorref(
            palette.outline_variant.r,
            palette.outline_variant.g,
            palette.outline_variant.b,
        ),
    );

    let gpu_instance = create_hwnd_instance();
    let adapters = enumerate_adapters_on_instance(&gpu_instance);
    let mut governor = PowerGovernor::new(cfg.gpu_power.clone(), 120);
    governor.set_power_source(query_power_source());
    let init_budget = governor.evaluate();
    let selection = select_adapters(&adapters, &cfg.gpu_power, init_budget.forbid_dgpu_wakeup).ok();
    let present_gpu_name = selection
        .as_ref()
        .map(|s| s.present_adapter.name.clone())
        .unwrap_or_else(|| "DX12 Adapter".to_string());

    let mut compositor = match selection
        .as_ref()
        .and_then(|sel| resolve_wgpu_adapter(&gpu_instance, sel))
    {
        Some(adapter) => match ShellCompositor::new(
            &gpu_instance,
            adapter,
            Arc::clone(&window),
            init_w.max(1),
            init_h.max(1),
        )
        .await
        {
            Ok(c) => {
                info!(gpu = %present_gpu_name, "initialized Halcyon Studio DX12 compositor");
                Some(c)
            }
            Err(err) => {
                warn!(error = %err, "failed to initialize Halcyon Studio DX12 compositor");
                None
            }
        },
        None => {
            warn!("no DX12 adapter resolved for Halcyon Studio");
            None
        }
    };

    let mut atlas = GlyphAtlas::new();
    if let Some(fonts_dir) = discover_asset_subdir(exe_dir, "fonts") {
        atlas.load_bundled_fonts(&fonts_dir);
    }

    let mut sprites = SpriteAtlas::new();
    if let Some(sprites_dir) = discover_asset_subdir(exe_dir, "sprites") {
        let _ = sprites.load_dino_sprites(&sprites_dir.join("dino"));
        let _ = sprites.load_shimeji_sprites(&sprites_dir.join("shimeji"));
    }

    if let (Some(comp), Some(wp)) = (
        compositor.as_mut(),
        cfg.background.active_wallpaper.as_deref(),
    ) {
        let mut wp_player = WallpaperDeckPlayer::new();
        if wp_player.load_wallpaper(wp) {
            if let Some(frame) = wp_player.take_dirty_frame() {
                comp.upload_wallpaper_backdrop(frame.width, frame.height, &frame.rgba);
            }
        }
    }

    let (upd_tx, mut upd_rx) = mpsc::unbounded_channel::<Result<UpdateCheckReport, String>>();
    let mut update_report: Option<UpdateCheckReport> = None;
    let mut update_checking = false;
    if cfg.general.check_github_updates {
        update_checking = true;
        spawn_github_update_check(upd_tx.clone());
    }

    let mut ui = StudioUiState::from_last_category(&cfg.studio.last_opened_category);
    let mut pacer = FramePacer::new();
    pacer.mark_dirty();

    let hello_label = WindowsHelloVerifier::query_availability()
        .label()
        .to_string();
    let config_path_display = paths.config_file.display().to_string();
    let shell_exe = resolve_shell_exe(exe_dir);

    let mut shell_running = is_halcyon_shell_running();
    let mut boot_task_registered = is_boot_task_registered();
    let mut power_source = query_power_source();
    let mut status_toast: Option<(String, Instant)> = None;
    let mut last_tick = Instant::now();
    let mut last_poll = Instant::now();
    let mut open = true;

    while open {
        let now = Instant::now();
        let dt_secs = now
            .saturating_duration_since(last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        last_tick = now;

        while let Ok(res) = upd_rx.try_recv() {
            update_checking = false;
            match res {
                Ok(report) => {
                    let msg = if report.update_available {
                        format!(
                            "Update available: {} (click Open Releases to download)",
                            report.tag_name
                        )
                    } else {
                        format!("Halcyon v{} is up to date", report.current_version)
                    };
                    update_report = Some(report);
                    status_toast = Some((msg, now + Duration::from_secs(5)));
                }
                Err(err) => {
                    status_toast = Some((
                        format!("Update check skipped: {err}"),
                        now + Duration::from_secs(4),
                    ));
                }
            }
            pacer.mark_dirty();
        }

        if let Some((_, exp)) = &status_toast {
            if now >= *exp {
                status_toast = None;
                pacer.mark_dirty();
            }
        }

        if now.saturating_duration_since(last_poll) >= Duration::from_millis(750) {
            last_poll = now;
            let next_running = is_halcyon_shell_running();
            let next_power = query_power_source();
            if next_running != shell_running || next_power != power_source {
                shell_running = next_running;
                power_source = next_power;
                governor.set_power_source(power_source);
                pacer.mark_dirty();
            }
        }

        let budget = governor.evaluate();
        let slop_audit = run_design_slop_audit(&palette, &cfg);
        let events = window.pump_events();
        let mut pending_actions: Vec<StudioAction> = Vec::new();

        for ev in events {
            match ev {
                StudioWindowEvent::CloseRequested => {
                    open = false;
                }
                StudioWindowEvent::Resized { width, height, .. } => {
                    if let Some(comp) = compositor.as_mut() {
                        comp.resize(width.max(1), height.max(1));
                    }
                    pacer.mark_dirty();
                }
                StudioWindowEvent::PointerMove { x, y } => {
                    let (dirty, act) = ui.handle_pointer_move(x, y, &cfg);
                    if let Some(a) = act {
                        pending_actions.push(a);
                    }
                    if dirty {
                        pacer.mark_dirty();
                    }
                }
                StudioWindowEvent::PointerLeave => {
                    ui.hovered_hit_index = None;
                    pacer.mark_dirty();
                }
                StudioWindowEvent::PointerButton {
                    x,
                    y,
                    button: PointerButton::Left,
                    pressed: true,
                    ..
                } => {
                    let toast_ref = status_toast.as_ref().map(|(m, _)| m.as_str());
                    let ctx = StudioRuntimeContext {
                        version: env!("CARGO_PKG_VERSION"),
                        portable: paths.portable,
                        config_path_display: &config_path_display,
                        shell_running,
                        boot_task_registered,
                        present_gpu_name: &present_gpu_name,
                        adapter_count: adapters.len(),
                        power_source,
                        budget: &budget,
                        windows_hello_label: &hello_label,
                        update_report: update_report.as_ref(),
                        update_checking,
                        status_toast: toast_ref,
                        slop_audit: &slop_audit,
                    };
                    let (dirty, act) = ui.handle_left_down(x, y, &cfg, &ctx);
                    if let Some(a) = act {
                        pending_actions.push(a);
                    }
                    if dirty {
                        pacer.mark_dirty();
                    }
                }
                StudioWindowEvent::PointerButton {
                    button: PointerButton::Left,
                    pressed: false,
                    ..
                } => {
                    if ui.handle_left_up() {
                        pacer.mark_dirty();
                    }
                }
                StudioWindowEvent::PointerButton { .. } => {}
                StudioWindowEvent::MouseWheel { x, y, delta_y } => {
                    if ui.handle_wheel(x, y, delta_y) {
                        pacer.mark_dirty();
                    }
                }
                StudioWindowEvent::KeyInput {
                    vk,
                    pressed: true,
                    modifiers,
                } => {
                    let (dirty, act) = ui.handle_key_down(
                        vk,
                        modifiers.ctrl,
                        modifiers.shift,
                        modifiers.alt,
                        modifiers.win,
                        &cfg,
                    );
                    if let Some(a) = act {
                        pending_actions.push(a);
                    }
                    if dirty {
                        pacer.mark_dirty();
                    }
                }
                StudioWindowEvent::KeyInput { pressed: false, .. } => {}
                StudioWindowEvent::TextChar(ch) => {
                    if ui.handle_text_char(ch) {
                        pacer.mark_dirty();
                    }
                }
            }
        }

        for act in pending_actions {
            match act {
                StudioAction::ToggleMasterSwitch => {
                    let currently_on = shell_running || cfg.general.master_enabled;
                    if currently_on {
                        cfg.general.master_enabled = false;
                        let _ = store.save(cfg.clone());
                        let _ = request_halcyon_shell_stop();
                        let _ = emergency_restore_windows_shell(journal);
                        shell_running = false;
                        status_toast = Some((
                            "Halcyon disabled — stock Windows 11 taskbar & workarea restored"
                                .to_string(),
                            now + Duration::from_secs(5),
                        ));
                    } else {
                        cfg.general.master_enabled = true;
                        let _ = store.save(cfg.clone());
                        match spawn_halcyon_shell_daemon(&shell_exe, paths.portable, false) {
                            Ok(pid) => {
                                shell_running = true;
                                status_toast = Some((
                                    format!(
                                        "Halcyon Desktop Shell enabled (PID {pid}) — Press Ctrl+Shift+Alt+R anytime to restore"
                                    ),
                                    now + Duration::from_secs(6),
                                ));
                            }
                            Err(err) => {
                                status_toast = Some((
                                    format!("Could not launch halcyon-shell.exe: {err}"),
                                    now + Duration::from_secs(5),
                                ));
                            }
                        }
                    }
                    pacer.mark_dirty();
                }
                StudioAction::TriggerPanicRestore => {
                    cfg.general.master_enabled = false;
                    let _ = store.save(cfg.clone());
                    let _ = request_halcyon_shell_stop();
                    let _ = unregister_boot_task();
                    boot_task_registered = false;
                    let _ = emergency_restore_windows_shell(journal);
                    shell_running = false;
                    status_toast = Some((
                        "Emergency Panic Restore completed — Windows 11 restored cleanly"
                            .to_string(),
                        now + Duration::from_secs(6),
                    ));
                    pacer.mark_dirty();
                }
                StudioAction::ConfigChanged(next_cfg) => {
                    cfg = *next_cfg;
                    governor.set_config(cfg.gpu_power.clone());
                    palette = resolve_palette(&cfg);
                    window.sync_dwm_theme(
                        palette.dark_mode,
                        rgb_to_colorref(palette.surface.r, palette.surface.g, palette.surface.b),
                        rgb_to_colorref(
                            palette.on_surface.r,
                            palette.on_surface.g,
                            palette.on_surface.b,
                        ),
                        rgb_to_colorref(
                            palette.outline_variant.r,
                            palette.outline_variant.g,
                            palette.outline_variant.b,
                        ),
                    );
                    if let Err(err) = store.save(cfg.clone()) {
                        status_toast =
                            Some((format!("Save failed: {err}"), now + Duration::from_secs(4)));
                    }
                    pacer.mark_dirty();
                }
                StudioAction::ToggleBootTask(enable) => {
                    let res = if enable {
                        register_boot_task(&shell_exe, "--enable")
                    } else {
                        unregister_boot_task()
                    };
                    match res {
                        Ok(()) => {
                            boot_task_registered = enable;
                            cfg.general.start_on_windows_login = enable;
                            let _ = store.save(cfg.clone());
                            status_toast = Some((
                                if enable {
                                    "Registered HalcyonDesktopShellBoot Windows Logon task"
                                        .to_string()
                                } else {
                                    "Removed Windows Logon boot task".to_string()
                                },
                                now + Duration::from_secs(4),
                            ));
                        }
                        Err(err) => {
                            status_toast = Some((
                                format!("Boot task update failed: {err}"),
                                now + Duration::from_secs(5),
                            ));
                        }
                    }
                    pacer.mark_dirty();
                }
                StudioAction::ToggleDesktopIcons(visible) => {
                    let _ = set_desktop_icons_visible(visible);
                    cfg.background.show_desktop_icons = visible;
                    let _ = store.save(cfg.clone());
                    pacer.mark_dirty();
                }
                StudioAction::CheckForUpdates => {
                    if !update_checking {
                        update_checking = true;
                        spawn_github_update_check(upd_tx.clone());
                        status_toast = Some((
                            "Querying GitHub Releases (ShadowStriker40/halcyon)...".to_string(),
                            now + Duration::from_secs(4),
                        ));
                        pacer.mark_dirty();
                    }
                }
                StudioAction::OpenReleaseUrl(url) => {
                    let _ = launch_shell_target(&url);
                    status_toast = Some((
                        "Opened Halcyon Releases page in default browser".to_string(),
                        now + Duration::from_secs(4),
                    ));
                    pacer.mark_dirty();
                }
                StudioAction::OpenConfigFolder => {
                    let _ = launch_shell_target(&paths.config_dir.to_string_lossy());
                }
                StudioAction::OpenSystemUri(uri) => {
                    let _ = open_windows_quick_setting_uri(&uri);
                    let _ = launch_shell_target(&uri);
                }
                StudioAction::TestLockScreenNow => {
                    if shell_running {
                        status_toast = Some((
                            "Press Win+L to trigger Halcyon Lock Screen while shell is active"
                                .to_string(),
                            now + Duration::from_secs(4),
                        ));
                    } else {
                        match spawn_halcyon_shell_daemon(&shell_exe, paths.portable, true) {
                            Ok(_) => {
                                shell_running = true;
                                status_toast = Some((
                                    "Launched Halcyon 3-Column Windows Hello Lock Screen"
                                        .to_string(),
                                    now + Duration::from_secs(4),
                                ));
                            }
                            Err(err) => {
                                status_toast = Some((
                                    format!("Lock launch failed: {err}"),
                                    now + Duration::from_secs(4),
                                ));
                            }
                        }
                    }
                    pacer.mark_dirty();
                }
                StudioAction::CopyDiagnosticsJson => {
                    let report = build_diagnostics_report(&cfg, paths);
                    if let Ok(json) = serde_json::to_string_pretty(&report) {
                        let ok = write_clipboard_text(&json);
                        status_toast = Some((
                            if ok {
                                "Copied full Diagnostics + 0/10 Slop Audit JSON to clipboard"
                                    .to_string()
                            } else {
                                "Could not access Windows clipboard".to_string()
                            },
                            now + Duration::from_secs(4),
                        ));
                    }
                    pacer.mark_dirty();
                }
                StudioAction::ResetFactoryDefaults => {
                    let keep_master = cfg.general.master_enabled;
                    cfg = HalcyonConfig::default();
                    cfg.general.master_enabled = keep_master;
                    governor.set_config(cfg.gpu_power.clone());
                    palette = resolve_palette(&cfg);
                    let _ = store.save(cfg.clone());
                    status_toast = Some((
                        "Restored factory Liquid Quartz defaults across all 24 domains".to_string(),
                        now + Duration::from_secs(4),
                    ));
                    pacer.mark_dirty();
                }
            }
        }

        let ui_anim = ui.tick(dt_secs, &cfg);
        pacer.set_active_springs(u32::from(ui_anim));

        let active_budget = governor.evaluate();
        let sleep_dur = match pacer.poll(now, &active_budget) {
            FrameDecision::PresentNow => {
                let (cw, ch) = window.client_size();
                let dpi = window.dpi_scale();
                let audit_now = run_design_slop_audit(&palette, &cfg);
                let toast_ref = status_toast.as_ref().map(|(m, _)| m.as_str());
                let ctx = StudioRuntimeContext {
                    version: env!("CARGO_PKG_VERSION"),
                    portable: paths.portable,
                    config_path_display: &config_path_display,
                    shell_running,
                    boot_task_registered,
                    present_gpu_name: &present_gpu_name,
                    adapter_count: adapters.len(),
                    power_source,
                    budget: &active_budget,
                    windows_hello_label: &hello_label,
                    update_report: update_report.as_ref(),
                    update_checking,
                    status_toast: toast_ref,
                    slop_audit: &audit_now,
                };
                let mut draw_list = UiDrawList::with_capacity(1024);
                ui.emit_draw_primitives(
                    &mut draw_list,
                    &mut atlas,
                    &sprites,
                    &palette,
                    &cfg,
                    &ctx,
                    cw.max(1) as f32,
                    ch.max(1) as f32,
                    dpi,
                );
                let assembled = build_studio_frame(
                    cw.max(1) as f32,
                    ch.max(1) as f32,
                    dpi,
                    &palette,
                    &active_budget,
                    draw_list,
                );
                if let Some(comp) = compositor.as_mut() {
                    if let Err(err) = comp.render_frame_with_sprites(
                        &assembled,
                        &mut atlas,
                        &mut sprites,
                        &active_budget,
                    ) {
                        warn!(error = %err, "Studio frame render skipped");
                    }
                }
                pacer.record_present(now);
                Duration::from_millis(2)
            }
            FrameDecision::SleepFor(d) => d.min(Duration::from_millis(16)),
            FrameDecision::IdleZeroFps => Duration::from_millis(16),
        };

        tokio::time::sleep(sleep_dur).await;
    }

    // Persist last opened Studio category cleanly on exit
    if cfg.studio.last_opened_category != ui.active_category.slug() {
        cfg.studio.last_opened_category = ui.active_category.slug().to_string();
        let _ = store.save(cfg);
    }

    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    attach_parent_console_if_needed();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("halcyon.exe"));
    let exe_dir = exe_path.parent();

    let paths = if cli.portable {
        HalcyonPaths::portable_in(exe_dir.unwrap_or_else(|| Path::new(".")))
    } else {
        HalcyonPaths::discover(exe_dir)?
    };

    let (store, _) = ConfigStore::open(paths.clone())?;
    let journal = RestoreJournal::new(paths.restore_journal_file.clone());

    match cli.command {
        None | Some(Command::Studio) => {
            run_studio_gui(&store, &paths, &journal, exe_dir).await?;
        }
        Some(Command::Enable) => {
            let mut cfg = store.snapshot();
            cfg.general.master_enabled = true;
            store.save(cfg)?;
            if is_halcyon_shell_running() {
                println!("Halcyon Desktop Shell is already active.");
            } else {
                let shell_exe = resolve_shell_exe(exe_dir);
                let pid = spawn_halcyon_shell_daemon(&shell_exe, paths.portable, false)?;
                println!(
                    "Halcyon Desktop Shell enabled (PID {pid}) — Press Ctrl+Shift+Alt+R anytime to restore stock Windows 11."
                );
            }
        }
        Some(Command::Disable) => {
            let mut cfg = store.snapshot();
            cfg.general.master_enabled = false;
            store.save(cfg)?;
            let _ = request_halcyon_shell_stop();
            emergency_restore_windows_shell(&journal)?;
            println!("Halcyon disabled — stock Windows 11 UI restored cleanly.");
        }
        Some(Command::PanicRestore) => {
            let mut cfg = store.snapshot();
            cfg.general.master_enabled = false;
            let _ = store.save(cfg);
            let _ = request_halcyon_shell_stop();
            unregister_boot_task()?;
            emergency_restore_windows_shell(&journal)?;
            println!("Halcyon emergency restore completed — Windows 11 restored cleanly.");
        }
        Some(Command::CheckUpdates) => {
            let updater = GithubReleaseUpdater::new();
            let report = updater
                .check_latest(
                    GithubReleaseUpdater::DEFAULT_REPO,
                    env!("CARGO_PKG_VERSION"),
                )
                .await?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Some(Command::SetGpuMode { mode }) => {
            let mut cfg = store.snapshot();
            let applied_mode: GpuMode = mode.into();
            cfg.gpu_power.mode = applied_mode;
            store.save(cfg)?;
            println!("Updated Halcyon GPU profile to {applied_mode:?}");
        }
        Some(Command::SetTheme { scheme }) => {
            let mut cfg = store.snapshot();
            let resolved = builtin_preset(&scheme, cfg.appearance.dark_mode);
            cfg.appearance.active_scheme = scheme;
            cfg.appearance.adaptive_wallpaper_chroma = false;
            store.save(cfg)?;
            println!(
                "Updated Halcyon theme to {} (primary {})",
                resolved.name,
                resolved.primary.to_hex()
            );
        }
        Some(Command::BarWidgets) => {
            let cfg = store.snapshot();
            let report = BarWidgetsReport {
                edge: cfg.bar.edge,
                left: cfg.bar.left_widgets,
                center: cfg.bar.center_widgets,
                right: cfg.bar.right_widgets,
                builtin_catalog: BarWidgetKind::BUILTIN_IDS,
            };
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Some(Command::MoveWidget {
            widget,
            zone,
            before,
        }) => {
            let Some(parsed_zone) = BarZone::parse(&zone) else {
                bail!("unknown zone `{zone}` (expected left, center, right, overflow, or off)");
            };
            let mut cfg = store.snapshot();
            let moved =
                move_widget_in_config(&mut cfg.bar, &widget, parsed_zone, before.as_deref());
            store.save(cfg)?;
            println!("Widget `{widget}` placed in {parsed_zone:?} (changed={moved})");
        }
        Some(Command::SetBarEdge { edge }) => {
            let mut cfg = store.snapshot();
            let applied: ScreenEdge = edge.into();
            cfg.bar.edge = applied;
            store.save(cfg)?;
            println!("Updated Halcyon 4-Edge Bar anchor to {applied:?}");
        }
        Some(Command::ConfigureDock {
            island,
            intellihide,
            magnification,
        }) => {
            let mut cfg = store.snapshot();
            if let Some(v) = island {
                cfg.dock.detached_island = v;
            }
            if let Some(v) = intellihide {
                cfg.dock.intellihide = v;
            }
            if let Some(m) = magnification {
                cfg.dock.magnification_scale = m.clamp(1.0, 2.0);
            }
            let summary = (
                cfg.dock.detached_island,
                cfg.dock.intellihide,
                cfg.dock.magnification_scale,
            );
            store.save(cfg)?;
            println!(
                "Updated Halcyon Dock (island={}, intellihide={}, magnification={:.2}x)",
                summary.0, summary.1, summary.2
            );
        }
        Some(Command::SetOsdStyle { style }) => {
            let mut cfg = store.snapshot();
            let applied: OsdStyle = style.into();
            cfg.osd.style = applied;
            store.save(cfg)?;
            println!("Updated Halcyon OSD style to {applied:?}");
        }
        Some(Command::SetWallpaperLayout { layout }) => {
            let mut cfg = store.snapshot();
            let applied: WallpaperSwitcherLayout = layout.into();
            cfg.launcher.wallpaper_layout = applied;
            store.save(cfg)?;
            println!("Updated Halcyon Wallpaper Switcher layout to {applied:?}");
        }
        Some(Command::SetWindowLayout {
            layout,
            ctrl_drag_tear_off,
        }) => {
            let mut cfg = store.snapshot();
            let applied: WindowLayoutMode = layout.into();
            cfg.window_manager.default_layout = applied;
            if let Some(v) = ctrl_drag_tear_off {
                cfg.window_manager.ctrl_drag_tear_off_float = v;
            }
            let tear = cfg.window_manager.ctrl_drag_tear_off_float;
            store.save(cfg)?;
            println!("Updated Halcyon Hybrid WM layout to {applied:?} (ctrl_drag_tear_off={tear})");
        }
        Some(Command::ConfigureAi {
            provider,
            endpoint,
            model,
            allow_tools,
        }) => {
            let mut cfg = store.snapshot();
            if let Some(p) = provider {
                cfg.ai.provider = p;
            }
            if let Some(ep) = endpoint {
                cfg.ai.endpoint_url = ep;
            }
            if let Some(m) = model {
                cfg.ai.model = m;
            }
            if let Some(t) = allow_tools {
                cfg.ai.allow_shell_tool_calls = t;
            }
            let summary = (
                cfg.ai.provider.clone(),
                cfg.ai.model.clone(),
                cfg.ai.allow_shell_tool_calls,
            );
            store.save(cfg)?;
            println!(
                "Updated Halcyon AI Assistant (provider={}, model={}, tools={})",
                summary.0, summary.1, summary.2
            );
        }
        Some(Command::ConfigureBackground {
            desktop_clock,
            depth_clock,
            floating_lyrics,
            edge_visualizer,
            m3_shapes,
            shimeji,
            bad_apple,
            video_wallpapers,
        }) => {
            let mut cfg = store.snapshot();
            if let Some(v) = desktop_clock {
                cfg.background.show_desktop_clock = v;
            }
            if let Some(v) = depth_clock {
                cfg.background.enable_depth_clock_layer = v;
            }
            if let Some(v) = floating_lyrics {
                cfg.background.show_floating_lyrics = v;
            }
            if let Some(v) = edge_visualizer {
                cfg.background.show_edge_audio_visualizer = v;
            }
            if let Some(v) = m3_shapes {
                cfg.background.show_m3_desktop_shapes = v;
            }
            if let Some(v) = shimeji {
                cfg.background.show_shimeji_pet = v;
            }
            if let Some(v) = bad_apple {
                cfg.background.enable_bad_apple_easter_egg = v;
            }
            if let Some(v) = video_wallpapers {
                cfg.background.enable_video_wallpapers = v;
            }
            let bg_snap = cfg.background.clone();
            store.save(cfg)?;
            println!(
                "Updated Halcyon Desktop Layer (clock={}, depth={}, lyrics={}, edge_vis={}, m3={}, shimeji={}, bad_apple={})",
                bg_snap.show_desktop_clock,
                bg_snap.enable_depth_clock_layer,
                bg_snap.show_floating_lyrics,
                bg_snap.show_edge_audio_visualizer,
                bg_snap.show_m3_desktop_shapes,
                bg_snap.show_shimeji_pet,
                bg_snap.enable_bad_apple_easter_egg
            );
        }
        Some(Command::ConfigureLock {
            enabled,
            windows_hello,
            instant_boot_lock,
            frost_thaw,
            idle_seconds,
        }) => {
            let mut cfg = store.snapshot();
            if let Some(v) = enabled {
                cfg.lock_screen.enabled = v;
            }
            if let Some(v) = windows_hello {
                cfg.lock_screen.use_windows_hello = v;
            }
            if let Some(v) = instant_boot_lock {
                cfg.lock_screen.instant_boot_lock_mode = v;
            }
            if let Some(v) = frost_thaw {
                cfg.lock_screen.enable_frost_thaw_reveal = v;
            }
            if let Some(secs) = idle_seconds {
                cfg.lock_screen.idle_lock_seconds = secs;
            }
            let lock_snap = cfg.lock_screen.clone();
            store.save(cfg)?;
            println!(
                "Updated Halcyon Lock Screen (enabled={}, windows_hello={}, instant_boot={}, frost_thaw={}, idle_secs={})",
                lock_snap.enabled,
                lock_snap.use_windows_hello,
                lock_snap.instant_boot_lock_mode,
                lock_snap.enable_frost_thaw_reveal,
                lock_snap.idle_lock_seconds
            );
        }
        Some(Command::EvalMath { expression }) => {
            if let Some(res) = evaluate_math_expression(&expression) {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                bail!("could not evaluate math expression `{expression}`");
            }
        }
        Some(Command::ListApps { query }) => {
            let apps = discover_installed_apps();
            let mut filtered: Vec<_> = apps
                .into_iter()
                .filter_map(|app| {
                    if query.trim().is_empty() {
                        Some((0, app))
                    } else {
                        fuzzy_score(&query, &app.name).map(|s| (s, app))
                    }
                })
                .collect();
            filtered.sort_by_key(|a| std::cmp::Reverse(a.0));
            let top: Vec<_> = filtered.into_iter().take(25).map(|(_, a)| a).collect();
            println!("{}", serde_json::to_string_pretty(&top)?);
        }
        Some(Command::InstallBootTask) => {
            let shell_exe = resolve_shell_exe(exe_dir);
            register_boot_task(&shell_exe, "--enable")?;
            println!(
                "Registered high-priority Windows logon task for {}",
                shell_exe.display()
            );
        }
        Some(Command::Diagnostics) => {
            let cfg = store.snapshot();
            let report = build_diagnostics_report(&cfg, &paths);
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
    }

    Ok(())
}
