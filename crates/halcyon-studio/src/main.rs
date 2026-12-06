//! `halcyon-studio` (`halcyon.exe`) — Halcyon Control Studio & 1-Tap Master Switch.

#![deny(unsafe_code)]

use std::path::PathBuf;

use anyhow::{bail, Result};
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;

use halcyon_config::{
    ConfigStore, GpuMode, HalcyonPaths, OsdStyle, ScreenEdge, WallpaperSwitcherLayout,
    WindowLayoutMode,
};
use halcyon_gpu::{enumerate_system_adapters, select_adapters, PowerGovernor};
use halcyon_services::{evaluate_math_expression, fuzzy_score};
use halcyon_theme::{builtin_preset, BUILTIN_PRESET_IDS};
use halcyon_ui::{move_widget_in_config, BarWidgetKind, BarZone};
use halcyon_win11::{
    discover_installed_apps, emergency_restore_windows_shell, enumerate_monitors,
    query_power_source, register_boot_task, unregister_boot_task, RestoreJournal,
    WindowsHelloVerifier,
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
    about = "Halcyon Studio — Control Center & 1-Tap Windows 11 Shell Transformer"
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
    /// Print full hardware, GPU adapter, theme, and Windows shell diagnostics as JSON.
    Diagnostics,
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
    /// Configure Wave 5 desktop immersion modules (Clock, Depth Layer, Floating Lyrics, Visualizer, M3 Shapes, Shimeji, Bad Apple).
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
    /// Configure Wave 5 3-Column Frosted Windows Hello Lock Screen options.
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

#[tokio::main]
async fn main() -> Result<()> {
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
        HalcyonPaths::portable_in(exe_dir.unwrap_or_else(|| std::path::Path::new(".")))
    } else {
        HalcyonPaths::discover(exe_dir)?
    };

    let (store, _) = ConfigStore::open(paths.clone())?;
    let journal = RestoreJournal::new(paths.restore_journal_file);

    match cli.command {
        Some(Command::PanicRestore) => {
            unregister_boot_task()?;
            emergency_restore_windows_shell(&journal)?;
            println!("Halcyon emergency restore completed — Windows 11 restored cleanly.");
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
            let shell_exe = exe_dir
                .map(|d| d.join("halcyon-shell.exe"))
                .unwrap_or_else(|| PathBuf::from("halcyon-shell.exe"));
            register_boot_task(&shell_exe, "--enable")?;
            println!(
                "Registered high-priority Windows logon task for {}",
                shell_exe.display()
            );
        }
        Some(Command::Diagnostics) | None => {
            let cfg = store.snapshot();
            let adapters = enumerate_system_adapters();
            let power = query_power_source();
            let mut gov = PowerGovernor::new(cfg.gpu_power.clone(), 120);
            gov.set_power_source(power);
            let budget = gov.evaluate();
            let selected_gpu =
                select_adapters(&adapters, &cfg.gpu_power, budget.forbid_dgpu_wakeup).ok();
            let palette = builtin_preset(&cfg.appearance.active_scheme, cfg.appearance.dark_mode);
            let indexed_apps = discover_installed_apps().len();

            let report = DiagnosticsReport {
                version: env!("CARGO_PKG_VERSION"),
                portable: paths.portable,
                config_file: paths.config_file,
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
                ai_provider: cfg.ai.provider,
                ai_model: cfg.ai.model,
                quick_share_enabled: cfg.utilities.quick_share_enabled,
                lock_screen_enabled: cfg.lock_screen.enabled,
                windows_hello_status: WindowsHelloVerifier::query_availability()
                    .label()
                    .to_string(),
                floating_lyrics_enabled: cfg.background.show_floating_lyrics,
                shimeji_pet_enabled: cfg.background.show_shimeji_pet,
                panic_hotkey: cfg.shortcuts.panic_restore,
            };
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
    }

    Ok(())
}
