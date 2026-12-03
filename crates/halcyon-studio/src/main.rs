//! `halcyon-studio` (`halcyon.exe`) — Halcyon Control Studio & 1-Tap Master Switch.

#![deny(unsafe_code)]

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;

use halcyon_config::{ConfigStore, GpuMode, HalcyonPaths};
use halcyon_gpu::{enumerate_system_adapters, select_adapters, PowerGovernor};
use halcyon_theme::{builtin_preset, BUILTIN_PRESET_IDS};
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
    panic_hotkey: String,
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
        Some(Command::InstallBootTask) => {
            let shell_exe = exe_dir
                .map(|d| d.join("halcyon-shell.exe"))
                .unwrap_or_else(|| PathBuf::from("halcyon-shell.exe"));
            register_boot_task(&shell_exe, "--enable")?;
            println!("Registered high-priority Windows logon task for {}", shell_exe.display());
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
                panic_hotkey: cfg.shortcuts.panic_restore,
            };
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
    }

    Ok(())
}
