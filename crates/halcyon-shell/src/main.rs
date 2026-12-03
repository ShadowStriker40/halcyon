//! `halcyon-shell` (`halcyon-shell.exe`) — High-priority Windows 11 desktop shell daemon.

#![deny(unsafe_code)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use clap::{Parser, ValueEnum};
use tracing::{info, warn};

use halcyon_config::{ConfigStore, GpuMode, HalcyonPaths};
use halcyon_gpu::{enumerate_system_adapters, select_adapters, PowerGovernor};
use halcyon_theme::builtin_preset;
use halcyon_win11::{
    apply_primary_workarea, compute_halcyon_workarea, configure_fast_boot_process,
    detect_foreground_workload, emergency_restore_windows_shell, engage_takeover,
    enumerate_monitors, query_power_source, PanicWatchdog, RestoreJournal,
};
use halcyon_wm::WorkspaceManager;

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliGpuMode {
    Auto,
    Dgpu,
    Igpu,
    Split,
    LowEnd,
}

impl From<CliGpuMode> for GpuMode {
    fn from(value: CliGpuMode) -> Self {
        match value {
            CliGpuMode::Auto => Self::AutoHybrid,
            CliGpuMode::Dgpu => Self::DedicatedGpu,
            CliGpuMode::Igpu => Self::IntegratedGpu,
            CliGpuMode::Split => Self::SplitHybrid,
            CliGpuMode::LowEnd => Self::LowEndFeatherweight,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "halcyon-shell",
    version,
    about = "Halcyon — Pure-Rust Windows 11 Desktop Shell Daemon"
)]
struct Cli {
    /// Engage Windows 11 shell takeover and run the daemon with Ctrl+Shift+Alt+R Panic Watchdog.
    #[arg(long)]
    enable: bool,

    /// Cleanly disable Halcyon and restore stock Windows 11 UI.
    #[arg(long)]
    disable: bool,

    /// Emergency Panic Restore: uncloak taskbars, restore workareas, and reset Winlogon\\Shell.
    #[arg(long)]
    panic_restore: bool,

    /// Print resolved config, GPU selection, monitors, and theme status without mutating Windows.
    #[arg(long)]
    status: bool,

    /// Override GPU rendering mode for this session.
    #[arg(long, value_enum)]
    gpu_mode: Option<CliGpuMode>,

    /// Force portable directory layout rooted at the current executable directory.
    #[arg(long)]
    portable: bool,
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
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("halcyon-shell.exe"));
    let exe_dir = exe_path.parent();

    let paths = if cli.portable {
        HalcyonPaths::portable_in(exe_dir.unwrap_or_else(|| std::path::Path::new(".")))
    } else {
        HalcyonPaths::discover(exe_dir)?
    };

    let (store, load_outcome) = ConfigStore::open(paths.clone())?;
    let mut cfg = store.snapshot();
    if let Some(mode) = cli.gpu_mode {
        cfg.gpu_power.mode = mode.into();
    }

    if let Some(record) = load_outcome.quarantined {
        warn!(
            quarantined = %record.quarantined_path.display(),
            reason = %record.reason,
            "recovered from malformed config.toml"
        );
    }

    let journal = RestoreJournal::new(paths.restore_journal_file.clone());

    if cli.panic_restore || cli.disable {
        emergency_restore_windows_shell(&journal)?;
        info!("Halcyon disabled — stock Windows 11 UI restored cleanly");
        return Ok(());
    }

    configure_fast_boot_process(cfg.general.high_priority_boot)?;

    let adapters = enumerate_system_adapters().await;
    let power = query_power_source();
    let workload = detect_foreground_workload();
    let mut governor = PowerGovernor::new(cfg.gpu_power.clone(), 120);
    governor.set_power_source(power);
    governor.set_workload(workload);
    let budget = governor.evaluate();

    let selection = select_adapters(&adapters, &cfg.gpu_power, budget.forbid_dgpu_wakeup).ok();
    let palette = builtin_preset(&cfg.appearance.active_scheme, cfg.appearance.dark_mode);
    let monitors = enumerate_monitors();

    if cli.status || !cli.enable {
        println!("Halcyon Shell v{}", env!("CARGO_PKG_VERSION"));
        println!("  Portable Mode : {}", paths.portable);
        println!("  Config File   : {}", paths.config_file.display());
        println!("  Takeover Mode : {:?}", cfg.general.takeover_mode);
        println!("  Theme Palette : {} ({})", palette.name, palette.primary.to_hex());
        println!("  Power Source  : {:?}", power);
        println!("  Render Budget : {:?}", budget.effective_mode);
        println!("  Blur Passes   : {}", budget.blur_passes);
        println!("  Monitors      : {}", monitors.len());
        match selection {
            Some(sel) => {
                println!(
                    "  Present GPU   : {} ({:?}, {})",
                    sel.present_adapter.name, sel.present_adapter.class, sel.rationale
                );
                if let Some(comp) = sel.compute_adapter {
                    println!("  Compute GPU   : {} ({:?})", comp.name, comp.class);
                }
            }
            None => println!("  Present GPU   : none detected"),
        }
        return Ok(());
    }

    if journal.needs_crash_recovery()? {
        warn!("detected unclean previous Halcyon session — reconciling state before takeover");
        emergency_restore_windows_shell(&journal)?;
    }

    let running = Arc::new(AtomicBool::new(true));
    let running_panic = Arc::clone(&running);
    let _watchdog = PanicWatchdog::spawn(journal.clone(), move || {
        running_panic.store(false, Ordering::SeqCst);
    });

    let report = engage_takeover(cfg.general.takeover_mode, &exe_path, &journal)?;
    info!(?report, "Windows 11 shell takeover active");

    if let Some(primary) = monitors.iter().find(|m| m.is_primary).or_else(|| monitors.first()) {
        let wa = compute_halcyon_workarea(primary, &cfg.frame, &cfg.bar, 1.0);
        let _ = apply_primary_workarea(wa);
    }

    let _wm = WorkspaceManager::new(
        cfg.window_manager.workspace_count,
        cfg.window_manager.default_layout,
        cfg.window_manager.inner_gap_px as i32,
        cfg.window_manager.outer_gap_px as i32,
    );

    info!("Halcyon daemon running — press Ctrl+Shift+Alt+R or Ctrl+C at any time for instant Windows restore");

    while running.load(Ordering::SeqCst) {
        let live_power = query_power_source();
        let live_workload = detect_foreground_workload();
        governor.set_power_source(live_power);
        governor.set_workload(live_workload);
        let _active_budget = governor.evaluate();

        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                info!("received Ctrl+C shutdown signal");
                break;
            }
            _ = tokio::time::sleep(Duration::from_millis(500)) => {}
        }
    }

    emergency_restore_windows_shell(&journal)?;
    Ok(())
}
