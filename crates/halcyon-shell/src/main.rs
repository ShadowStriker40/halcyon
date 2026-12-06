//! `halcyon-shell` (`halcyon-shell.exe`) — High-priority Windows 11 DX12 DirectComposition desktop shell daemon.

#![deny(unsafe_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::Local;
use clap::{Parser, ValueEnum};
use tokio::sync::mpsc;
use tracing::{info, warn};

use halcyon_audio::{UiSoundBank, UiSoundEffect};
use halcyon_config::{
    ConfigStore, GpuMode, HalcyonPaths, OsdStyle, ScreenEdge, WallpaperSwitcherLayout,
    WindowLayoutMode,
};
use halcyon_gpu::{
    create_compositor_instance, enumerate_adapters_on_instance, resolve_wgpu_adapter,
    select_adapters, FrameDecision, FramePacer, PowerGovernor, WorkloadState,
};
use halcyon_services::{
    NotesStore, WallhavenCategoryFilter, WallhavenClient, WallhavenWallpaperEntry, WeatherClient,
    WeatherForecastSnapshot,
};
use halcyon_theme::{builtin_preset, extract_seeds_from_file, HalcyonPalette};
use halcyon_ui::{
    build_shell_frame_with_drawers, BarAction, BarState, BarTelemetryContext, DashboardAction,
    DashboardDataContext, DashboardState, DashboardTab, DashboardTerminalRow, DockAction,
    DockState, DockWindowSnapshot, GlyphAtlas, LauncherAction, LauncherAppItem,
    LauncherClipboardItem, LauncherDataContext, LauncherMode, LauncherShellCommand, LauncherState,
    LiquidHitScene, OsdAction, OsdChannel, OsdState, ShellCompositor, ShellDrawersFrame,
    TelemetryHistory, WallpaperCandidate,
};
use halcyon_win11::{
    activate_or_toggle_window, apply_desktop_wallpaper, apply_primary_workarea,
    compute_halcyon_workarea, configure_fast_boot_process, detect_foreground_workload,
    discover_installed_apps, discover_local_wallpapers, emergency_restore_windows_shell,
    engage_takeover, enumerate_monitors, enumerate_running_windows, launch_shell_target,
    minimize_all_windows, query_keyboard_lock_status, query_power_source, ClipboardHistoryManager,
    ConPtyTerminalSession, DisplayBrightnessController, GlobalHotkeyAction, GlobalInputHook,
    GsmtcMediaBridge, KeepAwakeController, MediaTransportCommand, NativeOsdSuppressor,
    OverlayWindow, PanicWatchdog, PointerButton, RestoreJournal, RunningWindowEntry,
    ShellInputEvent, SystemTelemetryPoller, TouchpadGesture, WasapiAudioBridge,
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

enum AsyncServiceEvent {
    WeatherUpdated(WeatherForecastSnapshot),
    WallhavenResults(Vec<WallhavenWallpaperEntry>),
    WallhavenDownloaded(PathBuf),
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

fn cycle_osd_style(current: OsdStyle) -> OsdStyle {
    match current {
        OsdStyle::EdgeLiquid => OsdStyle::Pill,
        OsdStyle::Pill => OsdStyle::Compact,
        OsdStyle::Compact => OsdStyle::Radial,
        OsdStyle::Radial => OsdStyle::FloatingCard,
        OsdStyle::FloatingCard => OsdStyle::MinimalBar,
        OsdStyle::MinimalBar => OsdStyle::EdgeLiquid,
    }
}

fn cycle_wallpaper_layout(current: WallpaperSwitcherLayout) -> WallpaperSwitcherLayout {
    match current {
        WallpaperSwitcherLayout::BottomStrip => WallpaperSwitcherLayout::SlantedCarousel3d,
        WallpaperSwitcherLayout::SlantedCarousel3d => WallpaperSwitcherLayout::HexagonalHoneycomb,
        WallpaperSwitcherLayout::HexagonalHoneycomb => WallpaperSwitcherLayout::BottomStrip,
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

fn build_launcher_apps(pinned_apps: &[String]) -> Vec<LauncherAppItem> {
    discover_installed_apps()
        .into_iter()
        .map(|app| {
            let is_pinned = pinned_apps
                .iter()
                .any(|p| p.eq_ignore_ascii_case(&app.id) || p.eq_ignore_ascii_case(&app.name));
            LauncherAppItem {
                id: app.id,
                name: app.name,
                category: app.category,
                target: app.target.to_string_lossy().into_owned(),
                pinned: is_pinned,
            }
        })
        .collect()
}

fn build_wallpaper_candidates(
    custom_dir: Option<&Path>,
    fallback_palette: &HalcyonPalette,
) -> Vec<WallpaperCandidate> {
    discover_local_wallpapers(custom_dir)
        .into_iter()
        .map(|wp| WallpaperCandidate {
            name: wp.name,
            category: wp.category,
            path: Some(wp.path),
            scheme_slug: None,
            is_animated: wp.is_animated,
            swatches: [
                fallback_palette.primary.to_f32_array(),
                fallback_palette.secondary.to_f32_array(),
                fallback_palette.tertiary.to_f32_array(),
            ],
        })
        .collect()
}

fn play_ui_sfx(
    bank: &UiSoundBank,
    bridge: &WasapiAudioBridge,
    enabled: bool,
    volume: f32,
    effect: UiSoundEffect,
) {
    if !enabled {
        return;
    }
    if let Some(wav) = bank.scaled_clip(effect, volume) {
        bridge.play_wav_async(wav);
    }
}

fn spawn_weather_fetch(
    client: WeatherClient,
    city: String,
    tx: mpsc::UnboundedSender<AsyncServiceEvent>,
) {
    tokio::spawn(async move {
        if let Ok(forecast) = client.fetch_city_forecast(&city).await {
            let _ = tx.send(AsyncServiceEvent::WeatherUpdated(forecast));
        }
    });
}

fn spawn_wallhaven_search(
    client: WallhavenClient,
    query: String,
    category: WallhavenCategoryFilter,
    tx: mpsc::UnboundedSender<AsyncServiceEvent>,
) {
    tokio::spawn(async move {
        if let Ok(entries) = client.search(&query, category, 8).await {
            let _ = tx.send(AsyncServiceEvent::WallhavenResults(entries));
        }
    });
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

    let journal = RestoreJournal::new(paths.restore_journal_file.clone());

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
    let mut palette = builtin_preset(&cfg.appearance.active_scheme, cfg.appearance.dark_mode);
    let monitors = enumerate_monitors();

    if cli.status || !cli.enable {
        println!("Halcyon Shell v{}", env!("CARGO_PKG_VERSION"));
        println!("  Portable Mode : {}", paths.portable);
        println!("  Config File   : {}", paths.config_file.display());
        println!("  Takeover Mode : {:?}", cfg.general.takeover_mode);
        println!("  Theme Palette : {} ({})", palette.name, palette.primary.to_hex());
        println!("  OSD Style     : {:?}", cfg.osd.style);
        println!("  WP Layout     : {:?}", cfg.launcher.wallpaper_layout);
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
        frame_borders: [
            cfg.bar.thickness_px,
            cfg.frame.thickness_px,
            cfg.frame.thickness_px,
            cfg.frame.thickness_px,
        ],
        frame_inner_radius: cfg.frame.inner_radius_px,
        rects: Vec::new(),
    };

    let overlay = OverlayWindow::create(initial_bounds, initial_hit_scene)?;
    if let Some(primary) = &primary_monitor {
        let wa = compute_halcyon_workarea(primary, &cfg.frame, &cfg.bar, overlay.dpi_scale());
        let _ = apply_primary_workarea(wa);
    }

    let mut atlas = GlyphAtlas::new();
    if let Some(fonts_dir) = discover_asset_subdir(exe_dir, "fonts") {
        atlas.load_bundled_fonts(&fonts_dir);
        info!(path = %fonts_dir.display(), "loaded Halcyon bundled fonts into GlyphAtlas");
    }

    let sound_bank = discover_asset_subdir(exe_dir, "sounds")
        .map(|d| UiSoundBank::load_from_dir(&d))
        .unwrap_or_default();

    let gpu_adapter_name = selection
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

    // Wave 3 OS Bridges & Async Service Providers
    let input_hook = GlobalInputHook::spawn(&cfg.shortcuts);
    let mut osd_suppressor = NativeOsdSuppressor::new();
    let mut brightness = DisplayBrightnessController::new();
    let audio_bridge = WasapiAudioBridge::spawn(
        cfg.audio.visualizer_bars,
        cfg.audio.visualizer_sensitivity,
        cfg.audio.visualizer_gravity,
    );
    let media_bridge = GsmtcMediaBridge::spawn();
    let mut clipboard_mgr = ClipboardHistoryManager::new(cfg.launcher.max_clipboard_entries);
    let _ = clipboard_mgr.capture_from_os();

    let launcher_apps = build_launcher_apps(&cfg.dock.pinned_apps);
    let mut wallpaper_candidates =
        build_wallpaper_candidates(cfg.paths.wallpapers_dir.as_deref(), &palette);
    let mut notes_store = NotesStore::open_or_default(paths.state_dir.join("notes.json"));

    let weather_client = WeatherClient::new();
    let wallhaven_client = WallhavenClient::new();
    let (svc_tx, mut svc_rx) = mpsc::unbounded_channel::<AsyncServiceEvent>();
    let mut weather_snap = WeatherForecastSnapshot::offline_placeholder(&cfg.dashboard.weather_city);
    let mut wallhaven_entries = WallhavenClient::offline_curated_entries();
    spawn_weather_fetch(
        weather_client.clone(),
        cfg.dashboard.weather_city.clone(),
        svc_tx.clone(),
    );

    let mut conpty_session: Option<ConPtyTerminalSession> = None;

    let mut wm = WorkspaceManager::new(
        cfg.window_manager.workspace_count,
        cfg.window_manager.default_layout,
        cfg.window_manager.inner_gap_px as i32,
        cfg.window_manager.outer_gap_px as i32,
    );
    let mut active_layout_mode = cfg.window_manager.default_layout;
    let mut bar_state = BarState::new();
    let mut dock_state = DockState::new();
    let mut launcher_state = LauncherState::new();
    let mut dashboard_state = DashboardState::new();
    dashboard_state.active_tab = DashboardTab::parse(&cfg.dashboard.default_tab);
    let mut osd_state = OsdState::new();
    let mut keep_awake = KeepAwakeController::new();
    let mut telemetry_poller = SystemTelemetryPoller::new();
    let mut telemetry_history = TelemetryHistory::new(96);
    let mut frame_pacer = FramePacer::new();

    let user_name = std::env::var("USERNAME").unwrap_or_else(|_| "Halcyon".to_string());
    let mut last_tick = Instant::now();
    let mut last_slow_poll = Instant::now() - Duration::from_secs(2);
    let mut cached_windows: Vec<DockWindowSnapshot> = Vec::new();
    let mut prev_audio_snap = audio_bridge.snapshot();
    let mut bar_ctx = BarTelemetryContext {
        active_workspace: wm.active_workspace(),
        workspace_count: cfg.window_manager.workspace_count,
        layout_mode: active_layout_mode,
        user_greeting: format!("Hi, {user_name}"),
        weather_temp_label: WeatherForecastSnapshot::format_temp(
            weather_snap.temp_c,
            cfg.dashboard.use_celsius,
        ),
        notes_count: notes_store.note_count(),
        ..BarTelemetryContext::default()
    };

    info!("Halcyon Wave 3 DX12 shell running — Win/3-finger tap for Launcher, Win+D for Dashboard, Ctrl+Shift+Alt+R for instant Windows restore");

    while running.load(Ordering::SeqCst) {
        let now = Instant::now();
        let dt_secs = now
            .saturating_duration_since(last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        last_tick = now;

        let bounds = overlay.bounds();
        let screen_w = bounds.width().max(1) as f32;
        let screen_h = bounds.height().max(1) as f32;
        let dpi_scale = overlay.dpi_scale();

        // 0. Drain async Weather / Wallhaven updates without blocking DX12 loop.
        while let Ok(svc_ev) = svc_rx.try_recv() {
            match svc_ev {
                AsyncServiceEvent::WeatherUpdated(forecast) => {
                    bar_ctx.weather_temp_label = WeatherForecastSnapshot::format_temp(
                        forecast.temp_c,
                        cfg.dashboard.use_celsius,
                    );
                    weather_snap = forecast;
                    frame_pacer.mark_dirty();
                }
                AsyncServiceEvent::WallhavenResults(entries) => {
                    if !entries.is_empty() {
                        wallhaven_entries = entries;
                        frame_pacer.mark_dirty();
                    }
                }
                AsyncServiceEvent::WallhavenDownloaded(path) => {
                    if apply_desktop_wallpaper(&path) {
                        cfg.background.active_wallpaper = Some(path.clone());
                        if cfg.appearance.adaptive_wallpaper_chroma {
                            if let Ok(seeds) = extract_seeds_from_file(&path) {
                                palette = HalcyonPalette::from_seeds(
                                    "Wallpaper Adaptive",
                                    seeds,
                                    cfg.appearance.dark_mode,
                                );
                            }
                        }
                        wallpaper_candidates =
                            build_wallpaper_candidates(cfg.paths.wallpapers_dir.as_deref(), &palette);
                        let _ = store.save(cfg.clone());
                        frame_pacer.mark_dirty();
                    }
                }
            }
        }

        // 1. Poll slower OS telemetry (power, fullscreen game, running apps, GSMTC, CPU/RAM/Disk/Net) at 2Hz.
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
            telemetry_history.push(&bar_ctx.telemetry);
            bar_ctx.media = media_bridge.snapshot();
            bar_ctx.notes_count = notes_store.note_count();
            bar_ctx.focused_app_title = cached_windows
                .iter()
                .find(|w| w.is_focused)
                .map(|w| w.title.clone())
                .unwrap_or_else(|| "Desktop".to_string());

            let cur_audio = audio_bridge.snapshot();
            if (cur_audio.master_volume - prev_audio_snap.master_volume).abs() > 0.005
                || cur_audio.master_muted != prev_audio_snap.master_muted
            {
                if cfg.osd.suppress_native_windows_osd {
                    let _ = osd_suppressor.suppress_once();
                }
                osd_state.trigger(
                    OsdChannel::MasterVolume,
                    cur_audio.master_volume,
                    cur_audio.master_muted,
                    "Master Volume",
                    "WASAPI Audio",
                    &cfg.osd,
                    now,
                );
                prev_audio_snap = cur_audio;
            }

            let _ = notes_store.save_if_dirty();
            let _ = keep_awake.tick(now);
            frame_pacer.mark_dirty();
        }

        let active_budget = governor.evaluate();
        bar_ctx.effective_gpu_mode = active_budget.effective_mode;
        bar_ctx.active_workspace = wm.active_workspace();
        bar_ctx.layout_mode = active_layout_mode;

        // 2. Drain Global WH_KEYBOARD_LL Hotkeys (Win, Win+S, Win+D, Win+V, Win+Shift+V, Win+X, Volume, Caps).
        for hotkey in input_hook.drain_actions() {
            match hotkey {
                GlobalHotkeyAction::ToggleLauncher => {
                    dashboard_state.close();
                    launcher_state.toggle_or_dedup_open(LauncherMode::Unified, now);
                    play_ui_sfx(
                        &sound_bank,
                        &audio_bridge,
                        cfg.audio.ui_sounds_enabled,
                        cfg.audio.ui_sound_volume,
                        UiSoundEffect::LauncherOpen,
                    );
                }
                GlobalHotkeyAction::OpenSearch => {
                    dashboard_state.close();
                    launcher_state.toggle_or_dedup_open(LauncherMode::Unified, now);
                }
                GlobalHotkeyAction::OpenClipboard => {
                    dashboard_state.close();
                    launcher_state.toggle_or_dedup_open(LauncherMode::Clipboard, now);
                }
                GlobalHotkeyAction::OpenEmoji => {
                    dashboard_state.close();
                    launcher_state.toggle_or_dedup_open(LauncherMode::Emoji, now);
                }
                GlobalHotkeyAction::OpenWallpaperSwitcher => {
                    dashboard_state.close();
                    launcher_state.toggle_or_dedup_open(LauncherMode::Wallpapers, now);
                }
                GlobalHotkeyAction::ToggleDashboard => {
                    launcher_state.close();
                    dashboard_state.toggle();
                    play_ui_sfx(
                        &sound_bank,
                        &audio_bridge,
                        cfg.audio.ui_sounds_enabled,
                        cfg.audio.ui_sound_volume,
                        UiSoundEffect::DrawerToggle,
                    );
                }
                GlobalHotkeyAction::SwitchWorkspace(ws) => {
                    wm.switch_workspace(ws);
                }
                GlobalHotkeyAction::VolumeChanged => {
                    if cfg.osd.suppress_native_windows_osd {
                        let _ = osd_suppressor.suppress_once();
                    }
                    let snap = audio_bridge.snapshot();
                    osd_state.trigger(
                        OsdChannel::MasterVolume,
                        snap.master_volume,
                        snap.master_muted,
                        "Master Volume",
                        "WASAPI Audio",
                        &cfg.osd,
                        now,
                    );
                    prev_audio_snap = snap;
                }
                GlobalHotkeyAction::CapsLockToggled => {
                    let kb = query_keyboard_lock_status();
                    osd_state.trigger(
                        OsdChannel::CapsLock,
                        if kb.caps_lock { 1.0 } else { 0.0 },
                        false,
                        "Caps Lock",
                        if kb.caps_lock { "ENABLED" } else { "OFF" },
                        &cfg.osd,
                        now,
                    );
                }
                GlobalHotkeyAction::MediaKeyPressed
                | GlobalHotkeyAction::ToggleSidebar
                | GlobalHotkeyAction::ToggleUtilities
                | GlobalHotkeyAction::ToggleOverview => {}
            }
            frame_pacer.mark_dirty();
        }

        // 3. Drain Win32 overlay pointer, keyboard, text, wheel, clipboard, touchpad, and DPI events.
        let events = overlay.pump_events();
        for ev in events {
            match ev {
                ShellInputEvent::ClipboardUpdated => {
                    if clipboard_mgr.capture_from_os() {
                        frame_pacer.mark_dirty();
                    }
                }
                ShellInputEvent::Touchpad(gesture) if cfg.touchpad.enabled => {
                    match gesture {
                        TouchpadGesture::ThreeFingerTap => {
                            dashboard_state.close();
                            launcher_state.toggle_or_dedup_open(LauncherMode::Unified, now);
                        }
                        TouchpadGesture::FourFingerSwipeDown => {
                            launcher_state.close();
                            dashboard_state.toggle();
                        }
                        TouchpadGesture::ThreeFingerSwipeHorizontal { delta } => {
                            let cur = wm.active_workspace();
                            let next = if delta > 0.0 {
                                (cur + 1).min(cfg.window_manager.workspace_count)
                            } else {
                                cur.saturating_sub(1).max(1)
                            };
                            wm.switch_workspace(next);
                        }
                        TouchpadGesture::ThreeFingerSwipeDown => {
                            let _ = minimize_all_windows(overlay.hwnd_id());
                        }
                        TouchpadGesture::ThreeFingerSwipeUp | TouchpadGesture::FourFingerTap => {}
                    }
                    frame_pacer.mark_dirty();
                }
                ShellInputEvent::Touchpad(_) => {}
                ShellInputEvent::TextChar(ch) => {
                    if launcher_state.is_open() {
                        launcher_state.push_char(ch);
                        frame_pacer.mark_dirty();
                    } else if let Some(act) = dashboard_state.handle_text_char(ch) {
                        if let DashboardAction::NoteTypeChar(c) = act {
                            notes_store.push_char(c);
                            frame_pacer.mark_dirty();
                        }
                    } else if dashboard_state.wants_keyboard() {
                        frame_pacer.mark_dirty();
                    }
                }
                ShellInputEvent::KeyInput {
                    vk,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    if launcher_state.is_open() {
                        let top_clip = clipboard_mgr.entries().first().map(|c| c.text.as_str());
                        if let Some(action) =
                            launcher_state.handle_key_down(vk, modifiers.ctrl, top_clip)
                        {
                            handle_launcher_action(
                                action,
                                &mut cfg,
                                &store,
                                &mut governor,
                                &mut palette,
                                &mut wm,
                                &mut active_layout_mode,
                                &mut keep_awake,
                                &mut clipboard_mgr,
                                &mut dashboard_state,
                                &mut osd_state,
                                &mut wallpaper_candidates,
                                &running,
                                now,
                            );
                        }
                        frame_pacer.mark_dirty();
                    } else if dashboard_state.is_open() {
                        if let Some(action) = dashboard_state.handle_key_down(vk, modifiers.ctrl) {
                            handle_dashboard_action(
                                action,
                                &cfg,
                                &media_bridge,
                                &mut notes_store,
                                &weather_client,
                                &wallhaven_client,
                                &wallhaven_entries,
                                &svc_tx,
                                &mut conpty_session,
                            );
                        }
                        frame_pacer.mark_dirty();
                    }
                }
                ShellInputEvent::KeyInput { pressed: false, .. } => {}
                ShellInputEvent::PointerMove { x, y } => {
                    let bar_changed = bar_state.handle_pointer_move(x, y, now);
                    let dock_changed =
                        dock_state.handle_pointer_move(x, y, screen_w, screen_h, &cfg.dock, now);
                    let launcher_changed = launcher_state.handle_pointer_move(x, y);
                    let osd_changed = osd_state.handle_pointer_move(x, y);
                    if bar_changed || dock_changed || launcher_changed || osd_changed {
                        frame_pacer.mark_dirty();
                    }
                }
                ShellInputEvent::PointerLeave => {
                    bar_state.hovered_widget_id = None;
                    dock_state.pointer_over_dock = false;
                    dock_state.pointer_in_reach = false;
                    osd_state.hovered = false;
                    frame_pacer.mark_dirty();
                }
                ShellInputEvent::PointerButton {
                    x,
                    y,
                    button: PointerButton::Left,
                    pressed: true,
                    modifiers,
                } => {
                    if let Some(osd_act) = osd_state.handle_left_click(x, y) {
                        match osd_act {
                            OsdAction::ToggleVolumeMute => audio_bridge.toggle_master_mute(),
                            OsdAction::ToggleMicMute => audio_bridge.toggle_mic_mute(),
                            OsdAction::AdjustVolume(d) => audio_bridge.step_master_volume(d),
                            OsdAction::AdjustBrightness(d) => {
                                let b = brightness.step(d);
                                osd_state.trigger(
                                    OsdChannel::Brightness,
                                    b,
                                    false,
                                    "Display Brightness",
                                    "Primary Monitor",
                                    &cfg.osd,
                                    now,
                                );
                            }
                        }
                        frame_pacer.mark_dirty();
                    } else if launcher_state.is_open() {
                        if let Some(action) = launcher_state.handle_left_click(x, y, now) {
                            handle_launcher_action(
                                action,
                                &mut cfg,
                                &store,
                                &mut governor,
                                &mut palette,
                                &mut wm,
                                &mut active_layout_mode,
                                &mut keep_awake,
                                &mut clipboard_mgr,
                                &mut dashboard_state,
                                &mut osd_state,
                                &mut wallpaper_candidates,
                                &running,
                                now,
                            );
                        }
                        frame_pacer.mark_dirty();
                    } else if dashboard_state.is_open() {
                        if let Some(action) = dashboard_state.handle_left_click(x, y) {
                            handle_dashboard_action(
                                action,
                                &cfg,
                                &media_bridge,
                                &mut notes_store,
                                &weather_client,
                                &wallhaven_client,
                                &wallhaven_entries,
                                &svc_tx,
                                &mut conpty_session,
                            );
                        }
                        frame_pacer.mark_dirty();
                    } else if (bar_state.edit_mode || modifiers.alt) && bar_state.begin_drag(x, y) {
                        frame_pacer.mark_dirty();
                    } else if let Some(action) = bar_state.handle_left_click(x, y) {
                        match action {
                            BarAction::ToggleLauncher => {
                                launcher_state.toggle_or_dedup_open(LauncherMode::Unified, now);
                            }
                            BarAction::SwitchWorkspace(ws) => {
                                let _ = wm.switch_workspace(ws);
                            }
                            BarAction::CycleWindowLayout => {
                                active_layout_mode = cycle_layout(active_layout_mode);
                                wm.set_active_layout(active_layout_mode);
                                osd_state.trigger(
                                    OsdChannel::LayoutMode,
                                    1.0,
                                    false,
                                    "Window Layout",
                                    format!("{active_layout_mode:?}"),
                                    &cfg.osd,
                                    now,
                                );
                            }
                            BarAction::CycleGpuMode => {
                                cfg.gpu_power.mode = cycle_gpu_mode(cfg.gpu_power.mode);
                                governor.set_config(cfg.gpu_power.clone());
                                let _ = store.save(cfg.clone());
                                osd_state.trigger(
                                    OsdChannel::GpuMode,
                                    1.0,
                                    false,
                                    "GPU Profile",
                                    format!("{:?}", cfg.gpu_power.mode),
                                    &cfg.osd,
                                    now,
                                );
                            }
                            BarAction::ToggleKeepAwake => {
                                keep_awake.toggle(now);
                            }
                            BarAction::MinimizeAllDesktop => {
                                let _ = minimize_all_windows(overlay.hwnd_id());
                            }
                            BarAction::OpenPopout(name)
                                if matches!(
                                    name.as_str(),
                                    "clock" | "media" | "weather" | "notes" | "performance"
                                ) =>
                            {
                                dashboard_state.open_tab(DashboardTab::parse(&name));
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
                            DockAction::ToggleLauncher => {
                                launcher_state.toggle_or_dedup_open(LauncherMode::Unified, now);
                            }
                            DockAction::LaunchPinnedApp(target) => {
                                let _ = launch_shell_target(&target);
                            }
                        }
                        frame_pacer.mark_dirty();
                    }
                }
                ShellInputEvent::PointerButton {
                    button: PointerButton::Left,
                    pressed: false,
                    ..
                } => {
                    if let Some(BarAction::ConfigMutated(new_bar)) = bar_state.commit_drag(&cfg.bar)
                    {
                        cfg.bar = new_bar;
                        let _ = store.save(cfg.clone());
                        frame_pacer.mark_dirty();
                    }
                }
                ShellInputEvent::MouseWheel { x, y, delta_y, .. } => {
                    if let Some(osd_act) = osd_state.handle_wheel(x, y, delta_y) {
                        match osd_act {
                            OsdAction::AdjustVolume(d) => audio_bridge.step_master_volume(d),
                            OsdAction::AdjustBrightness(d) => {
                                let b = brightness.step(d);
                                osd_state.trigger(
                                    OsdChannel::Brightness,
                                    b,
                                    false,
                                    "Display Brightness",
                                    "Primary Monitor",
                                    &cfg.osd,
                                    now,
                                );
                            }
                            _ => {}
                        }
                        frame_pacer.mark_dirty();
                    } else if launcher_state.handle_wheel(x, y, delta_y) {
                        frame_pacer.mark_dirty();
                    } else if dashboard_state.handle_wheel(x, y, delta_y, &cfg.dashboard) {
                        frame_pacer.mark_dirty();
                    } else if let Some(BarAction::SwitchWorkspace(ws)) =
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

        // Lazy-spawn interactive ConPTY developer terminal only when user opens Terminal tab.
        if dashboard_state.is_open()
            && dashboard_state.active_tab == DashboardTab::Terminal
            && cfg.dashboard.enable_conpty_terminal
            && conpty_session.is_none()
        {
            match ConPtyTerminalSession::spawn(&cfg.general.default_terminal, 96, 22) {
                Ok(sess) => {
                    info!("spawned lazy Windows ConPTY terminal session for Top Dashboard");
                    conpty_session = Some(sess);
                }
                Err(err) => warn!(error = %err, "failed to spawn ConPTY session"),
            }
        }

        // Sync overlay keyboard interactivity (`WS_EX_NOACTIVATE` toggle + FocusReturn).
        overlay.set_keyboard_interactive(launcher_state.is_open() || dashboard_state.wants_keyboard());

        // 4. Step springs & layout, then gate WASAPI loopback & FramePacer for true 0-FPS idle.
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

        let clipboard_items: Vec<LauncherClipboardItem> = clipboard_mgr
            .entries()
            .iter()
            .map(|c| LauncherClipboardItem {
                id: c.id,
                preview: c.preview.clone(),
                full_text: c.text.clone(),
                char_count: c.char_count,
                pinned: c.pinned,
            })
            .collect();
        let launcher_data = LauncherDataContext {
            apps: &launcher_apps,
            clipboard: &clipboard_items,
            wallpapers: &wallpaper_candidates,
            windows: &cached_windows,
        };
        let bottom_inset = if cfg.bar.enabled && matches!(cfg.bar.edge, ScreenEdge::Bottom) {
            cfg.bar.thickness_px * dpi_scale
        } else {
            cfg.frame.thickness_px * dpi_scale
        };
        let top_inset = if cfg.bar.enabled && matches!(cfg.bar.edge, ScreenEdge::Top) {
            cfg.bar.thickness_px * dpi_scale
        } else {
            cfg.frame.thickness_px * dpi_scale
        };

        let launcher_anim = launcher_state.tick_and_layout(
            dt_secs,
            screen_w,
            screen_h,
            dpi_scale,
            &cfg.launcher,
            cfg.frame.thickness_px,
            bottom_inset,
            &launcher_data,
        );
        let dash_anim = dashboard_state.tick(
            dt_secs,
            screen_w,
            screen_h,
            dpi_scale,
            &cfg.dashboard,
            cfg.frame.thickness_px,
            top_inset,
        );
        let osd_anim = osd_state.tick(
            dt_secs,
            now,
            screen_w,
            screen_h,
            dpi_scale,
            &cfg.osd,
            cfg.bar.edge,
            cfg.frame.thickness_px,
        );

        let vis_needed =
            dashboard_state.shows_live_visualizer() && active_budget.visualizer_fps_cap > 0;
        audio_bridge.set_visualizer_active(vis_needed);
        let spectrum_frame = audio_bridge.spectrum();
        frame_pacer.set_audio_visualizer_active(vis_needed && spectrum_frame.is_audible);

        let active_springs = u32::from(bar_anim)
            + u32::from(dock_anim)
            + u32::from(launcher_anim)
            + u32::from(dash_anim)
            + u32::from(osd_anim);
        frame_pacer.set_active_springs(active_springs);

        let sleep_dur = match frame_pacer.poll(now, &active_budget) {
            FrameDecision::PresentNow => {
                let term_snap = conpty_session.as_ref().map(|s| s.snapshot(24));
                let term_rows: Vec<DashboardTerminalRow> = term_snap
                    .as_ref()
                    .map(|snap| {
                        snap.lines
                            .iter()
                            .map(|l| DashboardTerminalRow {
                                spans: l
                                    .spans
                                    .iter()
                                    .map(|sp| (sp.text.clone(), sp.fg_ansi))
                                    .collect(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let term_alive = term_snap.as_ref().map(|s| s.alive).unwrap_or(false);

                let dash_ctx = DashboardDataContext {
                    user_name: &user_name,
                    clock_primary: &bar_ctx.clock_primary,
                    clock_date: &bar_ctx.clock_secondary,
                    telemetry: &bar_ctx.telemetry,
                    history: &telemetry_history,
                    power_source: bar_ctx.power_source,
                    gpu_mode: bar_ctx.effective_gpu_mode,
                    gpu_adapter_name: &gpu_adapter_name,
                    media: bar_ctx.media.as_ref(),
                    spectrum: &spectrum_frame,
                    lyrics: &[],
                    weather: &weather_snap,
                    notes: notes_store.notes(),
                    active_note_index: notes_store.active_index(),
                    wallhaven_entries: &wallhaven_entries,
                    terminal_rows: &term_rows,
                    terminal_alive: term_alive,
                };

                let assembled = build_shell_frame_with_drawers(
                    screen_w,
                    screen_h,
                    dpi_scale,
                    &cfg,
                    &palette,
                    &active_budget,
                    &bar_state,
                    &dock_state,
                    ShellDrawersFrame {
                        launcher: &launcher_state,
                        dashboard: &mut dashboard_state,
                        dashboard_data: &dash_ctx,
                        osd: &osd_state,
                    },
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

    let _ = notes_store.save_if_dirty();
    osd_suppressor.restore_all();
    overlay.set_keyboard_interactive(false);
    emergency_restore_windows_shell(&journal)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn handle_launcher_action(
    action: LauncherAction,
    cfg: &mut halcyon_config::HalcyonConfig,
    store: &ConfigStore,
    governor: &mut PowerGovernor,
    palette: &mut HalcyonPalette,
    wm: &mut WorkspaceManager,
    active_layout_mode: &mut WindowLayoutMode,
    keep_awake: &mut KeepAwakeController,
    clipboard_mgr: &mut ClipboardHistoryManager,
    dashboard: &mut DashboardState,
    osd: &mut OsdState,
    wallpaper_candidates: &mut Vec<WallpaperCandidate>,
    running: &Arc<AtomicBool>,
    now: Instant,
) {
    match action {
        LauncherAction::LaunchAppTarget(target) => {
            let _ = launch_shell_target(&target);
        }
        LauncherAction::ActivateWindow(hwnd_id) => {
            let _ = activate_or_toggle_window(hwnd_id);
        }
        LauncherAction::CopyToClipboard(text) => {
            let _ = clipboard_mgr.copy_and_record(&text);
        }
        LauncherAction::ApplyWallpaper { path, scheme_slug } => {
            if let Some(img_path) = path {
                let _ = apply_desktop_wallpaper(&img_path);
                cfg.background.active_wallpaper = Some(img_path.clone());
                if cfg.appearance.adaptive_wallpaper_chroma {
                    if let Ok(seeds) = extract_seeds_from_file(&img_path) {
                        *palette = HalcyonPalette::from_seeds(
                            "Wallpaper Adaptive",
                            seeds,
                            cfg.appearance.dark_mode,
                        );
                    }
                }
                let _ = store.save(cfg.clone());
            } else if let Some(slug) = scheme_slug {
                *palette = builtin_preset(&slug, cfg.appearance.dark_mode);
                cfg.appearance.active_scheme = slug;
                let _ = store.save(cfg.clone());
            }
        }
        LauncherAction::SetWallpaperLayout(layout) => {
            cfg.launcher.wallpaper_layout = layout;
            let _ = store.save(cfg.clone());
        }
        LauncherAction::SetOsdStyle(style) => {
            cfg.osd.style = style;
            let _ = store.save(cfg.clone());
        }
        LauncherAction::RunShellCommand(cmd) => match cmd {
            LauncherShellCommand::OpenDashboard => dashboard.open_tab(DashboardTab::Dash),
            LauncherShellCommand::OpenTerminalTab => dashboard.open_tab(DashboardTab::Terminal),
            LauncherShellCommand::CycleGpuMode => {
                cfg.gpu_power.mode = cycle_gpu_mode(cfg.gpu_power.mode);
                governor.set_config(cfg.gpu_power.clone());
                let _ = store.save(cfg.clone());
                osd.trigger(
                    OsdChannel::GpuMode,
                    1.0,
                    false,
                    "GPU Profile",
                    format!("{:?}", cfg.gpu_power.mode),
                    &cfg.osd,
                    now,
                );
            }
            LauncherShellCommand::CycleWindowLayout => {
                *active_layout_mode = cycle_layout(*active_layout_mode);
                wm.set_active_layout(*active_layout_mode);
                osd.trigger(
                    OsdChannel::LayoutMode,
                    1.0,
                    false,
                    "Window Layout",
                    format!("{active_layout_mode:?}"),
                    &cfg.osd,
                    now,
                );
            }
            LauncherShellCommand::ToggleKeepAwake => {
                keep_awake.toggle(now);
            }
            LauncherShellCommand::ToggleDarkMode => {
                cfg.appearance.dark_mode = !cfg.appearance.dark_mode;
                *palette = builtin_preset(&cfg.appearance.active_scheme, cfg.appearance.dark_mode);
                let _ = store.save(cfg.clone());
            }
            LauncherShellCommand::CycleOsdStyle => {
                cfg.osd.style = cycle_osd_style(cfg.osd.style);
                let _ = store.save(cfg.clone());
                osd.trigger(
                    OsdChannel::MasterVolume,
                    0.75,
                    false,
                    "OSD Style Preview",
                    format!("{:?}", cfg.osd.style),
                    &cfg.osd,
                    now,
                );
            }
            LauncherShellCommand::CycleWallpaperLayout => {
                cfg.launcher.wallpaper_layout =
                    cycle_wallpaper_layout(cfg.launcher.wallpaper_layout);
                let _ = store.save(cfg.clone());
            }
            LauncherShellCommand::ReloadConfig => {
                if let Ok(reloaded) = store.reload_from_disk() {
                    *cfg = reloaded;
                    governor.set_config(cfg.gpu_power.clone());
                    *palette =
                        builtin_preset(&cfg.appearance.active_scheme, cfg.appearance.dark_mode);
                    *wallpaper_candidates =
                        build_wallpaper_candidates(cfg.paths.wallpapers_dir.as_deref(), palette);
                }
            }
            LauncherShellCommand::PanicRestore => {
                running.store(false, Ordering::SeqCst);
            }
        },
        LauncherAction::Close => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_dashboard_action(
    action: DashboardAction,
    cfg: &halcyon_config::HalcyonConfig,
    media_bridge: &GsmtcMediaBridge,
    notes_store: &mut NotesStore,
    weather_client: &WeatherClient,
    wallhaven_client: &WallhavenClient,
    wallhaven_entries: &[WallhavenWallpaperEntry],
    svc_tx: &mpsc::UnboundedSender<AsyncServiceEvent>,
    conpty_session: &mut Option<ConPtyTerminalSession>,
) {
    match action {
        DashboardAction::MediaPlayPause => {
            media_bridge.send_command(MediaTransportCommand::PlayPause);
        }
        DashboardAction::MediaNext => {
            media_bridge.send_command(MediaTransportCommand::Next);
        }
        DashboardAction::MediaPrevious => {
            media_bridge.send_command(MediaTransportCommand::Previous);
        }
        DashboardAction::RefreshWeather => {
            spawn_weather_fetch(
                weather_client.clone(),
                cfg.dashboard.weather_city.clone(),
                svc_tx.clone(),
            );
        }
        DashboardAction::NoteSelect(idx) => notes_store.select(idx),
        DashboardAction::NoteCreate => notes_store.create_note("New Note"),
        DashboardAction::NoteDeleteActive => notes_store.delete_active(),
        DashboardAction::NoteTypeChar(ch) => notes_store.push_char(ch),
        DashboardAction::NoteNewline => notes_store.push_newline(),
        DashboardAction::NoteBackspace => notes_store.backspace(),
        DashboardAction::WallhavenSearch { query, category } => {
            spawn_wallhaven_search(wallhaven_client.clone(), query, category, svc_tx.clone());
        }
        DashboardAction::WallhavenDownloadApply(idx) => {
            if let Some(entry) = wallhaven_entries.get(idx).cloned() {
                if !entry.full_url.is_empty() {
                    let client = wallhaven_client.clone();
                    let tx = svc_tx.clone();
                    let dest = cfg.paths.wallpapers_dir.clone().unwrap_or_else(|| {
                        std::env::var("USERPROFILE")
                            .map(|p| PathBuf::from(p).join("Pictures").join("Wallpapers"))
                            .unwrap_or_else(|_| PathBuf::from("wallpapers"))
                    });
                    tokio::spawn(async move {
                        if let Ok(saved) = client.download_wallpaper(&entry, &dest).await {
                            let _ = tx.send(AsyncServiceEvent::WallhavenDownloaded(saved));
                        }
                    });
                }
            }
        }
        DashboardAction::TerminalSendInput(cmd) => {
            if let Some(sess) = conpty_session.as_ref() {
                let _ = sess.send_input(&cmd);
            }
        }
        DashboardAction::TerminalSendCtrlC => {
            if let Some(sess) = conpty_session.as_ref() {
                let _ = sess.send_ctrl_c();
            }
        }
        DashboardAction::TerminalClear => {
            if let Some(sess) = conpty_session.as_ref() {
                sess.clear_buffer();
            }
        }
        DashboardAction::TerminalRestart => {
            *conpty_session =
                ConPtyTerminalSession::spawn(&cfg.general.default_terminal, 96, 22).ok();
        }
        DashboardAction::Close => {}
    }
}
