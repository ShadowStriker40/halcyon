//! `halcyon-studio` (`halcyon.exe`) — Halcyon Control Studio & 1-Tap Master Switch.

#![deny(unsafe_code)]

use std::path::PathBuf;

use anyhow::{bail, Result};
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;

use halcyon_config::{ConfigStore, GpuMode, HalcyonPaths, ScreenEdge};
use halcyon_gpu::{enumerate_system_adapters, select_adapters, PowerGovernor};
use halcyon_theme::{builtin_preset, BUILTIN_PRESET_IDS};
use halcyon_ui::{move_widget_in_config, BarWidgetKind, BarZone};
use halcyon_win11::{
    emergency_restore_windows_shell, enumerate_monitors, query_power_source, register_boot_task,
    unregister_boot_task, RestoreJournal,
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
        /// Target zone (`left`, `center`, `right`, `overflow`, `off`).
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
            let moved = move_widget_in_config(&mut cfg.bar, &widget, parsed_zone, before.as_deref());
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
                panic_hotkey: cfg.shortcuts.panic_restore,
            };
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
    }

    Ok(())
}
