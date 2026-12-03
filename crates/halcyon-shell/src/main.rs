//! `halcyon-shell` (`halcyon-shell.exe`) — High-priority Windows 11 DX12 DirectComposition desktop shell daemon.

#![deny(unsafe_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::Local;
use clap::{Parser, ValueEnum};
use tracing::{info, warn};

use halcyon_config::{ConfigStore, GpuMode, HalcyonPaths, WindowLayoutMode};
use halcyon_gpu::{
    create_compositor_instance, enumerate_adapters_on_instance, resolve_wgpu_adapter,
    select_adapters, FrameDecision, FramePacer, PowerGovernor, WorkloadState,
};
use halcyon_theme::builtin_preset;
use halcyon_ui::{
    build_shell_frame, BarAction, BarState, BarTelemetryContext, DockAction, DockState,
    DockWindowSnapshot, GlyphAtlas, LiquidHitScene, ShellCompositor,
};
use halcyon_win11::{
    activate_or_toggle_window, apply_primary_workarea, compute_halcyon_workarea,
    configure_fast_boot_process, detect_foreground_workload, emergency_restore_windows_shell,
    engage_takeover, enumerate_monitors, enumerate_running_windows, minimize_all_windows,
    query_keyboard_lock_status, query_power_source, KeepAwakeController, OverlayWindow,
    PanicWatchdog, PointerButton, RestoreJournal, RunningWindowEntry, ShellInputEvent,
    SystemTelemetryPoller,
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
    /// Engage Windows 11 shell takeover and run the DX12 DirectComposition shell with Ctrl+Shift+Alt+R Panic Watchdog.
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

fn discover_fonts_dir(exe_dir: Option<&Path>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = exe_dir {
        candidates.push(dir.join("assets").join("fonts"));
        candidates.push(dir.join("..").join("assets").join("fonts"));
        candidates.push(dir.join("..").join("..").join("assets").join("fonts"));
    }
    candidates.push(PathBuf::from("assets").join("fonts"));
    candidates.into_iter().find(|p| p.is_dir())
}

fn cycle_layout(current: WindowLayoutMode) -> WindowLayoutMode {
    match current {
        WindowLayoutMode::Floating => WindowLayoutMode::Dwindle,
        WindowLayoutMode::Dwindle => WindowLayoutMode::MasterStack,
        WindowLayoutMode::MasterStack => WindowLayoutMode::Monocle,
        WindowLayoutMode::Monocle => WindowLayoutMode::Floating,
    }
}

fn cycle_gpu_mode(current: GpuMode) -> GpuMode {
    match current {
        GpuMode::AutoHybrid => GpuMode::DedicatedGpu,
        GpuMode::DedicatedGpu => GpuMode::IntegratedGpu,
        GpuMode::IntegratedGpu => GpuMode::SplitHybrid,
        GpuMode::SplitHybrid => GpuMode::LowEndFeatherweight,
        GpuMode::LowEndFeatherweight => GpuMode::AutoHybrid,
    }
}

fn map_running_windows(
    entries: &[RunningWindowEntry],
    origin_x: i32,
    origin_y: i32,
) -> Vec<DockWindowSnapshot> {
    entries
        .iter()
        .map(|w| DockWindowSnapshot {
            hwnd_id: w.hwnd_id,
            title: w.title.clone(),
            app_id: w.app_id.clone(),
            rect_px: [
                w.rect.left - origin_x,
                w.rect.top - origin_y,
                w.rect.right - origin_x,
                w.rect.bottom - origin_y,
            ],
            is_focused: w.is_focused,
            is_minimized: w.is_minimized,
        })
        .collect()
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
        HalcyonPaths::portable_in(exe_dir.unwrap_or_else(|| Path::new(".")))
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

    let journal = RestoreJournal::new(paths.restore_journal_file);

    if cli.panic_restore || cli.disable {
        emergency_restore_windows_shell(&journal)?;
        info!("Halcyon disabled — stock Windows 11 UI restored cleanly");
        return Ok(());
    }

    configure_fast_boot_process(cfg.general.high_priority_boot)?;

    let gpu_instance = create_compositor_instance();
    let adapters = enumerate_adapters_on_instance(&gpu_instance);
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

    let primary_monitor = monitors
        .iter()
        .find(|m| m.is_primary)
        .or_else(|| monitors.first())
        .cloned();

    let initial_bounds = primary_monitor
        .as_ref()
        .map(|m| m.bounds)
        .unwrap_or_else(|| halcyon_win11::PixelRect::new(0, 0, 1920, 1080));

    let initial_hit_scene = LiquidHitScene {
        screen_w: initial_bounds.width().max(1) as f32,
        screen_h: initial_bounds.height().max(1) as f32,
        smooth_k: cfg.frame.fillet_smooth_k,
        frame_enabled: cfg.frame.enabled,
        frame_borders: [cfg.bar.thickness_px, cfg.frame.thickness_px, cfg.frame.thickness_px, cfg.frame.thickness_px],
        frame_inner_radius: cfg.frame.inner_radius_px,
        rects: Vec::new(),
    };

    let overlay = OverlayWindow::create(initial_bounds, initial_hit_scene)?;
    if let Some(primary) = &primary_monitor {
        let wa = compute_halcyon_workarea(primary, &cfg.frame, &cfg.bar, overlay.dpi_scale());
        let _ = apply_primary_workarea(wa);
    }

    let mut atlas = GlyphAtlas::new();
    if let Some(fonts_dir) = discover_fonts_dir(exe_dir) {
        atlas.load_bundled_fonts(&fonts_dir);
        info!(path = %fonts_dir.display(), "loaded Halcyon bundled fonts into GlyphAtlas");
    }

    let mut compositor = match selection
        .as_ref()
        .and_then(|sel| resolve_wgpu_adapter(&gpu_instance, sel))
    {
        Some(adapter) => match ShellCompositor::new(
            &gpu_instance,
            adapter,
            Arc::clone(&overlay),
            initial_bounds.width().max(1) as u32,
            initial_bounds.height().max(1) as u32,
        )
        .await
        {
            Ok(c) => {
                info!("initialized DX12 DirectComposition ShellCompositor");
                Some(c)
            }
            Err(err) => {
                warn!(error = %err, "ShellCompositor unavailable — continuing in headless telemetry mode");
                None
            }
        },
        None => {
            warn!("no live wgpu adapter resolved — continuing in headless telemetry mode");
            None
        }
    };

    let mut wm = WorkspaceManager::new(
        cfg.window_manager.workspace_count,
        cfg.window_manager.default_layout,
        cfg.window_manager.inner_gap_px as i32,
        cfg.window_manager.outer_gap_px as i32,
    );
    let mut active_layout_mode = cfg.window_manager.default_layout;
    let mut bar_state = BarState::new();
    let mut dock_state = DockState::new();
    let mut keep_awake = KeepAwakeController::new();
    let mut telemetry_poller = SystemTelemetryPoller::new();
    let mut frame_pacer = FramePacer::new();

    let mut last_tick = Instant::now();
    let mut last_slow_poll = Instant::now() - Duration::from_secs(2);
    let mut cached_windows: Vec<DockWindowSnapshot> = Vec::new();
    let mut bar_ctx = BarTelemetryContext {
        active_workspace: wm.active_workspace(),
        workspace_count: cfg.window_manager.workspace_count,
        layout_mode: active_layout_mode,
        ..BarTelemetryContext::default()
    };

    info!("Halcyon Wave 2 DX12 shell running — press Ctrl+Shift+Alt+R or Ctrl+C at any time for instant Windows restore");

    while running.load(Ordering::SeqCst) {
        let now = Instant::now();
        let dt_secs = now.saturating_duration_since(last_tick).as_secs_f32().clamp(0.001, 0.05);
        last_tick = now;

        let bounds = overlay.bounds();
        let screen_w = bounds.width().max(1) as f32;
        let screen_h = bounds.height().max(1) as f32;
        let dpi_scale = overlay.dpi_scale();

        // 1. Poll slower OS telemetry (power, fullscreen game, running apps, clock, CPU/RAM/Disk) at 2Hz.
        if now.saturating_duration_since(last_slow_poll) >= Duration::from_millis(500) {
            last_slow_poll = now;
            let live_power = query_power_source();
            let live_workload = detect_foreground_workload();
            governor.set_power_source(live_power);
            governor.set_workload(live_workload);

            let kb = query_keyboard_lock_status();
            let raw_windows = enumerate_running_windows(overlay.hwnd_id());
            cached_windows = map_running_windows(&raw_windows, bounds.left, bounds.top);
            dock_state.sync_windows(&cfg.dock, &cached_windows);

            let local_now = Local::now();
            bar_ctx.clock_primary = local_now.format("%H:%M").to_string();
            bar_ctx.clock_secondary = local_now.format("%a %d").to_string();
            bar_ctx.kb_layout = kb.layout_code;
            bar_ctx.caps_lock = kb.caps_lock;
            bar_ctx.num_lock = kb.num_lock;
            bar_ctx.keep_awake_active = keep_awake.is_enabled();
            bar_ctx.power_source = live_power;
            bar_ctx.telemetry = telemetry_poller.sample();
            bar_ctx.focused_app_title = cached_windows
                .iter()
                .find(|w| w.is_focused)
                .map(|w| w.title.clone())
                .unwrap_or_else(|| "Desktop".to_string());

            let _ = keep_awake.tick(now);
            frame_pacer.mark_dirty();
        }

        let active_budget = governor.evaluate();
        bar_ctx.effective_gpu_mode = active_budget.effective_mode;
        bar_ctx.active_workspace = wm.active_workspace();
        bar_ctx.layout_mode = active_layout_mode;

        // 2. Drain Win32 overlay pointer, wheel, and DPI events cleanly.
        let events = overlay.pump_events();
        for ev in events {
            match ev {
                ShellInputEvent::PointerMove { x, y } => {
                    let bar_changed = bar_state.handle_pointer_move(x, y, now);
                    let dock_changed =
                        dock_state.handle_pointer_move(x, y, screen_w, screen_h, &cfg.dock, now);
                    if bar_changed || dock_changed {
                        frame_pacer.mark_dirty();
                    }
                }
                ShellInputEvent::PointerLeave => {
                    bar_state.hovered_widget_id = None;
                    dock_state.pointer_over_dock = false;
                    dock_state.pointer_in_reach = false;
                    frame_pacer.mark_dirty();
                }
                ShellInputEvent::PointerButton {
                    x,
                    y,
                    button: PointerButton::Left,
                    pressed: true,
                    modifiers,
                } => {
                    if (bar_state.edit_mode || modifiers.alt) && bar_state.begin_drag(x, y) {
                        frame_pacer.mark_dirty();
                    } else if let Some(action) = bar_state.handle_left_click(x, y) {
                        match action {
                            BarAction::SwitchWorkspace(ws) => {
                                wm.switch_workspace(ws);
                            }
                            BarAction::CycleWindowLayout => {
                                active_layout_mode = cycle_layout(active_layout_mode);
                                wm.set_active_layout(active_layout_mode);
                            }
                            BarAction::CycleGpuMode => {
                                cfg.gpu_power.mode = cycle_gpu_mode(cfg.gpu_power.mode);
                                governor.set_config(cfg.gpu_power.clone());
                                let _ = store.save(cfg.clone());
                            }
                            BarAction::ToggleKeepAwake => {
                                keep_awake.toggle(now);
                            }
                            BarAction::MinimizeAllDesktop => {
                                let _ = minimize_all_windows(overlay.hwnd_id());
                            }
                            BarAction::ConfigMutated(new_bar) => {
                                cfg.bar = new_bar;
                                let _ = store.save(cfg.clone());
                            }
                            BarAction::RequestPowerAction(halcyon_ui::PowerAction::PanicRestore) => {
                                running.store(false, Ordering::SeqCst);
                            }
                            _ => {}
                        }
                        frame_pacer.mark_dirty();
                    } else if let Some(action) = dock_state.handle_left_click(x, y) {
                        match action {
                            DockAction::ActivateWindow(hwnd_id) => {
                                let _ = activate_or_toggle_window(hwnd_id);
                            }
                            DockAction::ToggleLauncher | DockAction::LaunchPinnedApp(_) => {}
                        }
                        frame_pacer.mark_dirty();
                    }
                }
                ShellInputEvent::PointerButton {
                    button: PointerButton::Left,
                    pressed: false,
                    ..
                } => {
                    if let Some(BarAction::ConfigMutated(new_bar)) = bar_state.commit_drag(&cfg.bar) {
                        cfg.bar = new_bar;
                        let _ = store.save(cfg.clone());
                        frame_pacer.mark_dirty();
                    }
                }
                ShellInputEvent::MouseWheel { x, y, delta_y, .. } => {
                    if let Some(BarAction::SwitchWorkspace(ws)) =
                        bar_state.handle_wheel(x, y, delta_y, &bar_ctx)
                    {
                        wm.switch_workspace(ws);
                        frame_pacer.mark_dirty();
                    } else if dock_state.handle_wheel(x, y, delta_y, &cfg.dock) {
                        frame_pacer.mark_dirty();
                    }
                }
                ShellInputEvent::DpiScaleChanged { new_bounds, .. } => {
                    if let Some(comp) = compositor.as_mut() {
                        comp.resize(
                            new_bounds.width().max(1) as u32,
                            new_bounds.height().max(1) as u32,
                        );
                    }
                    frame_pacer.mark_dirty();
                }
                ShellInputEvent::DisplayTopologyChanged | ShellInputEvent::PointerButton { .. } => {
                    frame_pacer.mark_dirty();
                }
            }
        }

        // 3. Step springs & layout, then render strictly when FramePacer authorizes a frame (0-FPS idle).
        let bar_anim = bar_state.tick(dt_secs, now, wm.active_workspace());
        bar_state.recompute_layout(
            screen_w,
            screen_h,
            &cfg.bar,
            cfg.appearance.islands_mode,
            dpi_scale,
            &bar_ctx,
        );
        let fullscreen_active = matches!(
            detect_foreground_workload(),
            WorkloadState::FullscreenApp | WorkloadState::FullscreenGame
        );
        let dock_anim = dock_state.tick(
            dt_secs,
            now,
            screen_w,
            screen_h,
            dpi_scale,
            &cfg.dock,
            &cached_windows,
            fullscreen_active,
        );

        let active_springs = u32::from(bar_anim) + u32::from(dock_anim);
        frame_pacer.set_active_springs(active_springs);

        let sleep_dur = match frame_pacer.poll(now, &active_budget) {
            FrameDecision::PresentNow => {
                let assembled = build_shell_frame(
                    screen_w,
                    screen_h,
                    dpi_scale,
                    &cfg,
                    &palette,
                    &active_budget,
                    &bar_state,
                    &dock_state,
                    &mut atlas,
                    &bar_ctx,
                );
                if let Some(Err(err)) = compositor
                    .as_mut()
                    .map(|comp| comp.render_frame(&assembled, &mut atlas, &active_budget))
                {
                    warn!(error = %err, "frame render error — will reconfigure on next frame");
                }
                overlay.update_hit_scene(assembled.hit_scene);
                frame_pacer.record_present(now);
                Duration::from_millis(4)
            }
            FrameDecision::SleepFor(d) => d.min(Duration::from_millis(16)),
            FrameDecision::IdleZeroFps => Duration::from_millis(32),
        };

        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                info!("received Ctrl+C shutdown signal");
                break;
            }
            _ = tokio::time::sleep(sleep_dur) => {}
        }
    }

    emergency_restore_windows_shell(&journal)?;
    Ok(())
}
