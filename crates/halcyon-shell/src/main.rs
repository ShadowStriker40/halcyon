//! `halcyon-shell` (`halcyon-shell.exe`) — High-priority Windows 11 DX12 DirectComposition desktop shell daemon.

#![deny(unsafe_code)]
#![cfg_attr(not(test), windows_subsystem = "windows")]

use std::collections::BTreeSet;
use std::net::SocketAddr;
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
    ConfigStore, GpuMode, HalcyonConfig, HalcyonPaths, OsdStyle, ScreenEdge,
    WallpaperSwitcherLayout, WindowLayoutMode,
};
use halcyon_gpu::{
    create_compositor_instance, enumerate_adapters_on_instance, resolve_wgpu_adapter,
    select_adapters, EffectiveRenderMode, FrameDecision, FramePacer, PowerGovernor, WorkloadState,
};
use halcyon_services::{
    lyric_window_at, AiAssistantClient, AiAssistantResponse, AiChatMessage, AiMessageRole,
    AiShellToolCall, DndHoldRegistry, GithubReleaseUpdater, LrclibClient, LyricsTrackKey,
    NewsArticleItem, NewsFeedClient, NotesStore, PendingToolConsent, QuickShareService,
    ResolvedTrackLyrics, SyncedLyricLine, TimersController, UpdateCheckReport,
    WallhavenCategoryFilter, WallhavenClient, WallhavenWallpaperEntry, WeatherClient,
    WeatherForecastSnapshot,
};
use halcyon_theme::{builtin_preset, extract_seeds_from_file, HalcyonPalette};
use halcyon_ui::{
    build_shell_frame_with_drawers, AreaPickerAction, AreaPickerMode, AreaPickerState, BarAction,
    BarState, BarTelemetryContext, DashboardAction, DashboardDataContext, DashboardState,
    DashboardTab, DashboardTerminalRow, DesktopLayerData, DesktopLayerState, DockAction, DockState,
    DockWindowSnapshot, GlyphAtlas, LauncherAction, LauncherAppItem, LauncherClipboardItem,
    LauncherDataContext, LauncherMode, LauncherShellCommand, LauncherState, LiquidHitScene,
    LockScreenAction, LockScreenDataContext, LockScreenState, OsdAction, OsdChannel, OsdState,
    OverviewAction, OverviewState, OverviewWindowItem, PowerAction, ShellCompositor,
    ShellDrawersFrame, ShimejiArenaState, SidebarAction, SidebarDataContext, SidebarState,
    SidebarTab, SpriteAtlas, TelemetryHistory, UtilitiesAction, UtilitiesDataContext,
    UtilitiesState, WallpaperCandidate, WallpaperDeckPlayer, Wave4OverlaysFrame,
    Wave5DesktopAndLockFrame,
};
use halcyon_win11::{
    activate_or_toggle_window, apply_desktop_wallpaper, apply_primary_workarea,
    apply_window_geometries_batch, attach_parent_console_if_needed, capture_monitor_rgba,
    compute_halcyon_workarea, configure_fast_boot_process, detect_foreground_workload,
    discover_installed_apps, discover_local_wallpapers, emergency_restore_windows_shell,
    engage_takeover, enumerate_detailed_windows, enumerate_monitors, execute_session_power_op,
    inspect_manageable_window, is_desktop_icons_visible, launch_shell_target,
    launch_visual_lens_with_capture, minimize_all_windows, open_windows_quick_setting_uri,
    perform_window_control, query_keyboard_lock_status, query_power_source,
    query_system_uptime_compact, query_user_idle_seconds, recognize_text_winrt_ocr,
    rgb_to_colorref, save_screenshot_and_copy, set_desktop_icons_visible,
    set_window_workspace_cloaked, spawn_halcyon_studio_app, sync_window_dwm_chrome,
    CapturedFrameRgba, ClipboardHistoryManager, ConPtyTerminalSession, DisplayBrightnessController,
    DwmThumbnailManager, DwmThumbnailSlot, GlobalHotkeyAction, GlobalInputHook, GsmtcMediaBridge,
    HelloAvailability, HelloVerifyOutcome, KeepAwakeController, MediaTransportCommand,
    NativeOsdSuppressor, NotificationAccessState, OverlayWindow, PanicWatchdog, PixelRect,
    PointerButton, RestoreJournal, ScreenRecorderController, SessionPowerOp, ShellInputEvent,
    SystemTelemetryPoller, TouchpadGesture, WasapiAudioBridge, Win32IconExtractor,
    WinRtNotificationBridge, WindowControlOp, WindowDetailedInfo, WindowsHelloVerifier,
    WmEventBridge, WmHotkeyDirection, WmOsEvent,
};
use halcyon_wm::{
    should_auto_float, DragResolution, FocusDirection, WindowId, WindowPlacement, WorkspaceManager,
};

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

    /// Start immediately inside Halcyon's 3-Column Windows Hello Lock Screen.
    #[arg(long)]
    lock: bool,
}

enum AsyncServiceEvent {
    WeatherUpdated(WeatherForecastSnapshot),
    WallhavenResults(Vec<WallhavenWallpaperEntry>),
    WallhavenDownloaded(PathBuf),
    AiCompleted(Result<AiAssistantResponse, String>),
    NewsUpdated(Vec<NewsArticleItem>),
    QuickShareSent(Result<String, String>),
    LyricsResolved(Option<ResolvedTrackLyrics>),
    OcrCompleted(Result<String, String>),
    UpdateChecked(UpdateCheckReport),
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

fn map_detailed_to_dock_windows(
    entries: &[WindowDetailedInfo],
    origin_x: i32,
    origin_y: i32,
) -> Vec<DockWindowSnapshot> {
    entries
        .iter()
        .map(|w| DockWindowSnapshot {
            hwnd_id: w.hwnd_id,
            title: w.title.clone(),
            app_id: w.process_name.clone(),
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

fn build_overview_windows(
    wm: &WorkspaceManager,
    detailed: &[WindowDetailedInfo],
) -> Vec<OverviewWindowItem> {
    let mut out = Vec::with_capacity(detailed.len());
    for info in detailed {
        let managed = wm.window(WindowId(info.hwnd_id));
        let workspace = managed
            .map(|m| m.workspace)
            .unwrap_or(wm.active_workspace());
        let (is_floating, is_torn_off) = match managed.map(|m| m.placement) {
            Some(WindowPlacement::Floating { torn_off, .. }) => (true, torn_off),
            _ => (false, false),
        };
        let is_pinned = managed.is_some_and(|m| m.is_pinned_all_workspaces);
        out.push(OverviewWindowItem {
            hwnd_id: info.hwnd_id,
            pid: info.pid,
            title: info.title.clone(),
            process_name: info.process_name.clone(),
            class_name: info.class_name.clone(),
            workspace,
            rect_px: [
                info.rect.left,
                info.rect.top,
                info.rect.right,
                info.rect.bottom,
            ],
            is_focused: info.is_focused,
            is_floating,
            is_torn_off,
            is_minimized: info.is_minimized,
            is_pinned,
        });
    }
    out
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

fn spawn_news_fetch(client: NewsFeedClient, tx: mpsc::UnboundedSender<AsyncServiceEvent>) {
    tokio::spawn(async move {
        if let Ok(articles) = client.fetch_front_page(15).await {
            let _ = tx.send(AsyncServiceEvent::NewsUpdated(articles));
        }
    });
}

fn spawn_ai_request(
    client: AiAssistantClient,
    cfg: &HalcyonConfig,
    history: Vec<AiChatMessage>,
    tx: mpsc::UnboundedSender<AsyncServiceEvent>,
) {
    let provider = cfg.ai.provider.clone();
    let endpoint = cfg.ai.endpoint_url.clone();
    let model = cfg.ai.model.clone();
    let allow_tools = cfg.ai.allow_shell_tool_calls;
    tokio::spawn(async move {
        let res = client
            .send_chat(&provider, &endpoint, &model, allow_tools, &history)
            .await
            .map_err(|e| e.to_string());
        let _ = tx.send(AsyncServiceEvent::AiCompleted(res));
    });
}

fn extract_window_icon_into_sprites(
    info: &WindowDetailedInfo,
    extractor: &mut Win32IconExtractor,
    sprites: &mut SpriteAtlas,
) {
    let hwnd_key = format!("hwnd:{}", info.hwnd_id);
    if sprites.contains_key(&hwnd_key) {
        return;
    }
    let extracted = extractor
        .extract_for_hwnd(info.hwnd_id)
        .cloned()
        .or_else(|| {
            info.exe_path
                .as_deref()
                .and_then(|p| extractor.extract_for_path(p).cloned())
        });
    if let Some(ico) = extracted {
        let _ = sprites.insert_rgba(hwnd_key, ico.width, ico.height, &ico.rgba);
        let proc_key = format!("app:{}", info.process_name.to_ascii_lowercase());
        if !sprites.contains_key(&proc_key) {
            let _ = sprites.insert_rgba(proc_key, ico.width, ico.height, &ico.rgba);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn sync_wm_os_state(
    wm: &WorkspaceManager,
    workarea: PixelRect,
    palette: &HalcyonPalette,
    cfg: &HalcyonConfig,
    halcyon_cloaked: &mut BTreeSet<usize>,
    last_bordered_hwnd: &mut Option<usize>,
    journal: &RestoreJournal,
) {
    let (visible_ids, cloaked_ids) = wm.workspace_visibility_partition();
    let mut next_cloaked = BTreeSet::new();
    for id in cloaked_ids {
        next_cloaked.insert(id.0);
        if !halcyon_cloaked.contains(&id.0) {
            let _ = set_window_workspace_cloaked(id.0, true);
        }
    }
    for id in visible_ids {
        if halcyon_cloaked.contains(&id.0) {
            let _ = set_window_workspace_cloaked(id.0, false);
        }
    }
    if *halcyon_cloaked != next_cloaked {
        *halcyon_cloaked = next_cloaked;
        let list: Vec<usize> = halcyon_cloaked.iter().copied().collect();
        let _ = journal.update_cloaked_workspace_hwnds(&list);
    }

    if wm.active_layout() != WindowLayoutMode::Floating {
        let updates: Vec<(usize, PixelRect)> = wm
            .compute_active_layout(workarea)
            .into_iter()
            .map(|u| (u.id.0, u.rect))
            .collect();
        let _ = apply_window_geometries_batch(&updates);
    }

    if cfg.appearance.sync_dwm_window_borders {
        let focused = wm.focused_window().map(|w| w.0);
        if *last_bordered_hwnd != focused {
            if let Some(prev) = *last_bordered_hwnd {
                sync_window_dwm_chrome(prev, None, false);
            }
            if let Some(cur) = focused {
                let p = palette.primary;
                let cref = rgb_to_colorref(p.r, p.g, p.b);
                sync_window_dwm_chrome(cur, Some(cref), true);
            }
            *last_bordered_hwnd = focused;
        }
    }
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
        println!(
            "  Theme Palette : {} ({})",
            palette.name,
            palette.primary.to_hex()
        );
        println!("  WM Layout     : {:?}", cfg.window_manager.default_layout);
        println!("  AI Assistant  : {} ({})", cfg.ai.provider, cfg.ai.model);
        println!(
            "  Quick Share   : {} ({})",
            cfg.utilities.quick_share_enabled, cfg.utilities.quick_share_device_name
        );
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
        .unwrap_or_else(|| PixelRect::new(0, 0, 1920, 1080));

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
    let mut active_workarea = initial_bounds;
    if let Some(primary) = &primary_monitor {
        let wa = compute_halcyon_workarea(primary, &cfg.frame, &cfg.bar, overlay.dpi_scale());
        active_workarea = wa;
        let _ = apply_primary_workarea(wa);
    }

    let mut atlas = GlyphAtlas::new();
    if let Some(fonts_dir) = discover_asset_subdir(exe_dir, "fonts") {
        atlas.load_bundled_fonts(&fonts_dir);
        info!(path = %fonts_dir.display(), "loaded Halcyon bundled fonts into GlyphAtlas");
    }

    let mut sprites = SpriteAtlas::new();
    if let Some(sprites_dir) = discover_asset_subdir(exe_dir, "sprites") {
        let loaded = sprites.load_dino_sprites(&sprites_dir.join("dino"));
        let shimeji_loaded = sprites.load_shimeji_sprites(&sprites_dir.join("shimeji"));
        info!(
            dino = loaded,
            shimeji = shimeji_loaded,
            "loaded Dino/Kurukuru and Shimeji Cat PNG sprites into SpriteAtlas"
        );
    }
    if let Some(avatar_path) = cfg.paths.avatar_image.as_deref() {
        if avatar_path.is_file() {
            let _ = sprites.load_png_file("lock:avatar", avatar_path);
        }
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

    // Wave 3 + Wave 4 OS Bridges & Async Service Providers
    let input_hook = GlobalInputHook::spawn(&cfg.shortcuts);
    let wm_events = WmEventBridge::spawn();
    let mut dwm_thumbnails = DwmThumbnailManager::new(overlay.hwnd_id());
    let mut icon_extractor = Win32IconExtractor::new();
    let notif_bridge = WinRtNotificationBridge::spawn();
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
    // Warm up native Win32 RGBA app icons for top Start Menu apps (bounded for instant boot).
    for app in launcher_apps.iter().take(48) {
        let p = Path::new(&app.target);
        if p.exists() {
            if let Some(ico) = icon_extractor.extract_for_path(p) {
                let _ = sprites.insert_rgba(
                    format!("path:{}", app.target.to_ascii_lowercase()),
                    ico.width,
                    ico.height,
                    &ico.rgba,
                );
                let _ = sprites.insert_rgba(
                    format!("app:{}", app.name.to_ascii_lowercase()),
                    ico.width,
                    ico.height,
                    &ico.rgba,
                );
            }
        }
    }

    let mut wallpaper_candidates =
        build_wallpaper_candidates(cfg.paths.wallpapers_dir.as_deref(), &palette);
    let mut notes_store = NotesStore::open_or_default(paths.state_dir.join("notes.json"));

    let weather_client = WeatherClient::new();
    let wallhaven_client = WallhavenClient::new();
    let ai_client = AiAssistantClient::new();
    let news_client = NewsFeedClient::new();
    let lrclib_client = LrclibClient::new();
    let hello_verifier = WindowsHelloVerifier::new();
    let hello_availability = WindowsHelloVerifier::query_availability();
    let (svc_tx, mut svc_rx) = mpsc::unbounded_channel::<AsyncServiceEvent>();
    let mut weather_snap =
        WeatherForecastSnapshot::offline_placeholder(&cfg.dashboard.weather_city);
    let mut wallhaven_entries = WallhavenClient::offline_curated_entries();
    let mut news_articles = NewsFeedClient::offline_curated_articles();
    let mut active_lyrics: Vec<SyncedLyricLine> = Vec::new();
    let mut last_lyrics_sig = String::new();
    let mut wallpaper_player = WallpaperDeckPlayer::new();
    if let Some(wp) = cfg
        .background
        .active_wallpaper
        .clone()
        .or_else(|| wallpaper_candidates.iter().find_map(|c| c.path.clone()))
    {
        if wallpaper_player.load_wallpaper(&wp) {
            wallpaper_player.sync_depth_mask_into_sprites(&mut sprites);
        }
    }
    let screenshots_dir = cfg.paths.screenshots_dir.clone().unwrap_or_else(|| {
        std::env::var("USERPROFILE")
            .map(|p| PathBuf::from(p).join("Pictures").join("Screenshots"))
            .unwrap_or_else(|_| paths.state_dir.join("Screenshots"))
    });
    let recordings_dir = cfg.paths.recordings_dir.clone().unwrap_or_else(|| {
        std::env::var("USERPROFILE")
            .map(|p| PathBuf::from(p).join("Videos").join("HalcyonRecordings"))
            .unwrap_or_else(|_| paths.state_dir.join("Recordings"))
    });
    spawn_weather_fetch(
        weather_client.clone(),
        cfg.dashboard.weather_city.clone(),
        svc_tx.clone(),
    );
    if cfg.sidebar.enable_news_tab {
        spawn_news_fetch(news_client.clone(), svc_tx.clone());
    }
    if cfg.general.check_github_updates {
        let tx = svc_tx.clone();
        tokio::spawn(async move {
            let updater = GithubReleaseUpdater::new();
            if let Ok(report) = updater
                .check_latest(
                    GithubReleaseUpdater::DEFAULT_REPO,
                    env!("CARGO_PKG_VERSION"),
                )
                .await
            {
                let _ = tx.send(AsyncServiceEvent::UpdateChecked(report));
            }
        });
    }
    let (cfg_watch_tx, cfg_watch_rx) = std::sync::mpsc::channel::<HalcyonConfig>();
    let _cfg_watcher = store.start_watcher(cfg_watch_tx).ok();

    let downloads_dir = std::env::var("USERPROFILE")
        .map(|p| PathBuf::from(p).join("Downloads").join("HalcyonQuickShare"))
        .unwrap_or_else(|_| paths.state_dir.join("QuickShare"));
    let quick_share = QuickShareService::spawn(
        cfg.utilities.quick_share_device_name.clone(),
        downloads_dir,
        cfg.utilities.quick_share_enabled,
    );
    let mut timers = TimersController::new();
    let mut recorder = ScreenRecorderController::new(cfg.utilities.recorder_fps);
    let mut dnd_holds = DndHoldRegistry::default();
    if cfg.notifications.user_dnd {
        dnd_holds.acquire("user");
    }

    let mut ai_messages: Vec<AiChatMessage> = vec![AiChatMessage {
        role: AiMessageRole::Assistant,
        content: format!(
            "Halcyon AI ready ({} / {}). Ask anything or request a shell adjustment.",
            cfg.ai.provider, cfg.ai.model
        ),
    }];
    let mut ai_pending_tools: Vec<PendingToolConsent> = Vec::new();
    let mut next_tool_consent_id: u64 = 1;
    let mut ai_busy = false;
    let mut conpty_session: Option<ConPtyTerminalSession> = None;

    let mut wm = WorkspaceManager::new(
        cfg.window_manager.workspace_count,
        cfg.window_manager.default_layout,
        cfg.window_manager.inner_gap_px as i32,
        cfg.window_manager.outer_gap_px as i32,
    );
    let mut halcyon_cloaked_hwnds: BTreeSet<usize> = BTreeSet::new();
    let mut last_bordered_hwnd: Option<usize> = None;
    let mut active_layout_mode = cfg.window_manager.default_layout;
    let mut desktop_icons_visible = is_desktop_icons_visible();

    let mut bar_state = BarState::new();
    let mut dock_state = DockState::new();
    let mut launcher_state = LauncherState::new();
    let mut dashboard_state = DashboardState::new();
    dashboard_state.active_tab = DashboardTab::parse(&cfg.dashboard.default_tab);
    let mut osd_state = OsdState::new();
    let mut sidebar_state = SidebarState::new();
    let mut utilities_state = UtilitiesState::new();
    let mut overview_state = OverviewState::new();
    let mut desktop_layer = DesktopLayerState::new();
    let mut shimeji_state = ShimejiArenaState::new();
    let mut area_picker = AreaPickerState::new();
    let mut frozen_capture: Option<CapturedFrameRgba> = None;
    let mut lock_screen = LockScreenState::new();
    if cfg.lock_screen.enabled && (cli.lock || cfg.lock_screen.instant_boot_lock_mode) {
        lock_screen.lock();
        input_hook.set_session_locked(true);
    }
    let mut any_window_maximized = false;
    let mut uptime_label = query_system_uptime_compact();
    let mut keep_awake = KeepAwakeController::new();
    let mut telemetry_poller = SystemTelemetryPoller::new();
    let mut telemetry_history = TelemetryHistory::new(96);
    let mut frame_pacer = FramePacer::new();

    let user_name = std::env::var("USERNAME").unwrap_or_else(|_| "Halcyon".to_string());
    let mut last_tick = Instant::now();
    let mut last_slow_poll = Instant::now() - Duration::from_secs(2);
    let mut cached_dock_windows: Vec<DockWindowSnapshot> = Vec::new();
    let mut cached_overview_windows: Vec<OverviewWindowItem> = Vec::new();
    let mut prev_audio_snap = audio_bridge.snapshot();
    let mut prev_notif_ids: BTreeSet<u32> = BTreeSet::new();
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

    info!("Halcyon Wave 5 DX12 shell running — Live/GIF/Depth Wallpapers, LRCLIB Lyrics, Shimeji, OCR/Lens/Color Picker, 3-Column Windows Hello Lock Screen, Ctrl+Shift+Alt+R Panic Restore");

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

        // 0. Drain async Weather / Wallhaven / AI / News / Quick Share updates.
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
                        if wallpaper_player.load_wallpaper(&path) {
                            wallpaper_player.sync_depth_mask_into_sprites(&mut sprites);
                        }
                        if cfg.appearance.adaptive_wallpaper_chroma {
                            if let Ok(seeds) = extract_seeds_from_file(&path) {
                                palette = HalcyonPalette::from_seeds(
                                    "Wallpaper Adaptive",
                                    seeds,
                                    cfg.appearance.dark_mode,
                                );
                            }
                        }
                        wallpaper_candidates = build_wallpaper_candidates(
                            cfg.paths.wallpapers_dir.as_deref(),
                            &palette,
                        );
                        let _ = store.save(cfg.clone());
                        frame_pacer.mark_dirty();
                    }
                }
                AsyncServiceEvent::AiCompleted(result) => {
                    ai_busy = false;
                    match result {
                        Ok(resp) => {
                            ai_messages.push(AiChatMessage {
                                role: AiMessageRole::Assistant,
                                content: resp.reply_text,
                            });
                            for call in resp.tool_calls {
                                let id = next_tool_consent_id;
                                next_tool_consent_id += 1;
                                let summary = call.summary();
                                ai_pending_tools.push(PendingToolConsent { id, call, summary });
                            }
                        }
                        Err(err) => {
                            ai_messages.push(AiChatMessage {
                                role: AiMessageRole::Assistant,
                                content: format!("Connection error: {err}"),
                            });
                        }
                    }
                    if ai_messages.len() > 24 {
                        ai_messages.drain(0..ai_messages.len() - 24);
                    }
                    frame_pacer.mark_dirty();
                }
                AsyncServiceEvent::NewsUpdated(articles) => {
                    if !articles.is_empty() {
                        news_articles = articles;
                        frame_pacer.mark_dirty();
                    }
                }
                AsyncServiceEvent::QuickShareSent(res) => {
                    let msg = match res {
                        Ok(pin) => format!("Clipboard beamed (PIN {pin})"),
                        Err(e) => format!("Transfer failed: {e}"),
                    };
                    let n = notif_bridge.push_local("Quick Share", "LAN Transfer", msg, false);
                    sidebar_state.show_toast(n, dnd_holds.is_quiet(), &cfg.notifications, now);
                    frame_pacer.mark_dirty();
                }
                AsyncServiceEvent::LyricsResolved(resolved) => {
                    active_lyrics = resolved.map(|r| r.synced_lines).unwrap_or_default();
                    frame_pacer.mark_dirty();
                }
                AsyncServiceEvent::OcrCompleted(result) => {
                    match result {
                        Ok(text) if !text.trim().is_empty() => {
                            let _ = clipboard_mgr.copy_and_record(&text);
                            let preview: String = text.chars().take(72).collect();
                            let n = notif_bridge.push_local(
                                "Windows OCR",
                                "Text copied to clipboard",
                                preview,
                                false,
                            );
                            sidebar_state.show_toast(
                                n,
                                dnd_holds.is_quiet(),
                                &cfg.notifications,
                                now,
                            );
                        }
                        Ok(_) => {
                            let n = notif_bridge.push_local(
                                "Windows OCR",
                                "No text recognized",
                                "Try selecting a sharper text region.",
                                false,
                            );
                            sidebar_state.show_toast(
                                n,
                                dnd_holds.is_quiet(),
                                &cfg.notifications,
                                now,
                            );
                        }
                        Err(err) => {
                            let n = notif_bridge.push_local("Windows OCR", "OCR failed", err, true);
                            sidebar_state.show_toast(
                                n,
                                dnd_holds.is_quiet(),
                                &cfg.notifications,
                                now,
                            );
                        }
                    }
                    frame_pacer.mark_dirty();
                }
                AsyncServiceEvent::UpdateChecked(report) => {
                    bar_ctx.update_available = report.update_available;
                    if report.update_available {
                        let n = notif_bridge.push_local(
                            "Halcyon Update",
                            format!("{} Available", report.tag_name),
                            report.release_notes_excerpt,
                            false,
                        );
                        sidebar_state.show_toast(n, dnd_holds.is_quiet(), &cfg.notifications, now);
                    }
                    frame_pacer.mark_dirty();
                }
            }
        }

        // 0.15. Live hot-reload from Halcyon Studio (`halcyon.exe`) or external config.toml edits.
        let mut latest_reloaded: Option<HalcyonConfig> = None;
        while let Ok(next_cfg) = cfg_watch_rx.try_recv() {
            latest_reloaded = Some(next_cfg);
        }
        if let Some(next_cfg) = latest_reloaded {
            if !next_cfg.general.master_enabled {
                info!("Master switch disabled in config.toml — restoring stock Windows 11 cleanly");
                running.store(false, Ordering::SeqCst);
            } else {
                let theme_changed = next_cfg.appearance.active_scheme
                    != cfg.appearance.active_scheme
                    || next_cfg.appearance.dark_mode != cfg.appearance.dark_mode
                    || next_cfg.appearance.adaptive_wallpaper_chroma
                        != cfg.appearance.adaptive_wallpaper_chroma;
                let workarea_changed = next_cfg.bar.edge != cfg.bar.edge
                    || (next_cfg.bar.thickness_px - cfg.bar.thickness_px).abs() > 0.5
                    || next_cfg.frame.enabled != cfg.frame.enabled
                    || (next_cfg.frame.thickness_px - cfg.frame.thickness_px).abs() > 0.5;
                let wm_changed = next_cfg.window_manager.default_layout
                    != cfg.window_manager.default_layout
                    || (next_cfg.window_manager.inner_gap_px - cfg.window_manager.inner_gap_px)
                        .abs()
                        > 0.5
                    || (next_cfg.window_manager.outer_gap_px - cfg.window_manager.outer_gap_px)
                        .abs()
                        > 0.5;
                let audio_changed = next_cfg.audio.visualizer_bars != cfg.audio.visualizer_bars
                    || (next_cfg.audio.visualizer_sensitivity - cfg.audio.visualizer_sensitivity)
                        .abs()
                        > 0.01
                    || (next_cfg.audio.visualizer_gravity - cfg.audio.visualizer_gravity).abs()
                        > 0.01;
                let osd_style_changed = next_cfg.osd.style != cfg.osd.style;

                if theme_changed {
                    palette = builtin_preset(
                        &next_cfg.appearance.active_scheme,
                        next_cfg.appearance.dark_mode,
                    );
                    if next_cfg.appearance.adaptive_wallpaper_chroma {
                        if let Some(wp) = next_cfg.background.active_wallpaper.as_deref() {
                            if let Ok(seeds) = extract_seeds_from_file(wp) {
                                palette = HalcyonPalette::from_seeds(
                                    "Wallpaper Adaptive",
                                    seeds,
                                    next_cfg.appearance.dark_mode,
                                );
                            }
                        }
                    }
                    wallpaper_candidates = build_wallpaper_candidates(
                        next_cfg.paths.wallpapers_dir.as_deref(),
                        &palette,
                    );
                }
                governor.set_config(next_cfg.gpu_power.clone());
                quick_share.set_enabled(next_cfg.utilities.quick_share_enabled);
                if next_cfg.notifications.user_dnd {
                    dnd_holds.acquire("user");
                } else {
                    dnd_holds.release("user");
                }
                if audio_changed {
                    audio_bridge.reconfigure_spectrum(
                        next_cfg.audio.visualizer_bars,
                        next_cfg.audio.visualizer_sensitivity,
                        next_cfg.audio.visualizer_gravity,
                    );
                }
                if workarea_changed {
                    if let Some(primary) = &primary_monitor {
                        let wa = compute_halcyon_workarea(
                            primary,
                            &next_cfg.frame,
                            &next_cfg.bar,
                            overlay.dpi_scale(),
                        );
                        active_workarea = wa;
                        let _ = apply_primary_workarea(wa);
                    }
                }
                if wm_changed {
                    active_layout_mode = next_cfg.window_manager.default_layout;
                    wm.set_active_layout(active_layout_mode);
                    wm.set_gaps(
                        next_cfg.window_manager.inner_gap_px as i32,
                        next_cfg.window_manager.outer_gap_px as i32,
                    );
                    sync_wm_os_state(
                        &wm,
                        active_workarea,
                        &palette,
                        &next_cfg,
                        &mut halcyon_cloaked_hwnds,
                        &mut last_bordered_hwnd,
                        &journal,
                    );
                }
                if osd_style_changed {
                    osd_state.trigger(
                        OsdChannel::MasterVolume,
                        0.72,
                        false,
                        "OSD Style Updated",
                        format!("{:?}", next_cfg.osd.style),
                        &next_cfg.osd,
                        now,
                    );
                }
                cfg = next_cfg;
                frame_pacer.mark_dirty();
            }
        }

        // 0.25. Poll non-blocking Windows Hello verification result while Lock Screen is active.
        if let Some(outcome) = hello_verifier.poll_outcome() {
            match outcome {
                HelloVerifyOutcome::Verified => {
                    lock_screen.unlock();
                    input_hook.set_session_locked(false);
                }
                HelloVerifyOutcome::Canceled => {
                    lock_screen.set_status_banner(Some(
                        "Windows Hello canceled — press Enter to retry".to_string(),
                    ));
                }
                HelloVerifyOutcome::NotConfigured => {
                    lock_screen.set_status_banner(Some(
                        "Windows Hello not configured — click pill to unlock".to_string(),
                    ));
                }
                HelloVerifyOutcome::RetriesExhausted => {
                    lock_screen.set_status_banner(Some(
                        "Too many attempts — retry Windows Hello".to_string(),
                    ));
                }
                HelloVerifyOutcome::Failed(msg) => {
                    lock_screen.set_status_banner(Some(msg));
                }
            }
            frame_pacer.mark_dirty();
        }

        // 0.5. Drain real-time Win32 SetWinEventHook Window Manager events.
        let mut wm_dirty = false;
        for ev in wm_events.drain_events() {
            match ev {
                WmOsEvent::WindowShown { hwnd_id } => {
                    if let Some(info) = inspect_manageable_window(
                        hwnd_id,
                        overlay.hwnd_id(),
                        halcyon_cloaked_hwnds.contains(&hwnd_id),
                    ) {
                        let auto_float = cfg.window_manager.auto_float_dialogs_and_games
                            && should_auto_float(
                                &info.class_name,
                                &info.process_name,
                                info.is_dialog_or_popup,
                                info.is_resizable,
                                &cfg.window_manager.float_process_rules,
                            );
                        wm.add_window_detailed(
                            WindowId(info.hwnd_id),
                            &info.title,
                            &info.process_name,
                            &info.class_name,
                            info.pid,
                            info.rect,
                            auto_float,
                        );
                        extract_window_icon_into_sprites(&info, &mut icon_extractor, &mut sprites);
                        wm_dirty = true;
                    }
                }
                WmOsEvent::WindowDestroyed { hwnd_id } => {
                    wm.remove_window(WindowId(hwnd_id));
                    halcyon_cloaked_hwnds.remove(&hwnd_id);
                    wm_dirty = true;
                }
                WmOsEvent::WindowForeground { hwnd_id } => {
                    wm.set_focused(WindowId(hwnd_id));
                    wm_dirty = true;
                }
                WmOsEvent::WindowMinimized { hwnd_id, minimized } => {
                    wm.set_minimized(WindowId(hwnd_id), minimized, active_workarea);
                    wm_dirty = true;
                }
                WmOsEvent::MoveSizeStart { .. } => {}
                WmOsEvent::MoveSizeEnd {
                    hwnd_id,
                    final_rect,
                    ctrl_held,
                } => {
                    let res = wm.handle_move_size_end(
                        WindowId(hwnd_id),
                        final_rect,
                        active_workarea,
                        ctrl_held,
                        cfg.window_manager.ctrl_drag_tear_off_float,
                        cfg.window_manager.snap_back_to_tile_on_edge_drop,
                    );
                    if res == DragResolution::TornOffToFloat {
                        osd_state.trigger(
                            OsdChannel::LayoutMode,
                            1.0,
                            false,
                            "Tear-Off Float",
                            "Window stays floating where dropped",
                            &cfg.osd,
                            now,
                        );
                    } else if res == DragResolution::SnappedBackToTile {
                        osd_state.trigger(
                            OsdChannel::LayoutMode,
                            1.0,
                            false,
                            "Re-Tiled",
                            "Snapped back into tile tree",
                            &cfg.osd,
                            now,
                        );
                    }
                    wm_dirty = true;
                }
            }
        }
        if wm_dirty {
            sync_wm_os_state(
                &wm,
                active_workarea,
                &palette,
                &cfg,
                &mut halcyon_cloaked_hwnds,
                &mut last_bordered_hwnd,
                &journal,
            );
            frame_pacer.mark_dirty();
        }

        // 0.75. Tick countdown/Pomodoro timers and emit notification + chime on completion.
        if let Some(done) = timers.tick(now) {
            play_ui_sfx(
                &sound_bank,
                &audio_bridge,
                cfg.audio.ui_sounds_enabled,
                cfg.audio.ui_sound_volume,
                UiSoundEffect::ChargeStart,
            );
            let n = notif_bridge.push_local(
                "Halcyon Timer",
                format!("{} Finished", done.label),
                format!(
                    "{} countdown completed.",
                    TimersController::format_mm_ss(done.duration_secs)
                ),
                true,
            );
            sidebar_state.show_toast(n, dnd_holds.is_quiet(), &cfg.notifications, now);
            frame_pacer.mark_dirty();
        }

        // 1. Poll slower OS telemetry, windows, icons, and notifications at 2Hz.
        if now.saturating_duration_since(last_slow_poll) >= Duration::from_millis(500) {
            last_slow_poll = now;
            let live_power = query_power_source();
            let live_workload = detect_foreground_workload();
            governor.set_power_source(live_power);
            governor.set_workload(live_workload);

            let kb = query_keyboard_lock_status();
            let cached_detailed_windows =
                enumerate_detailed_windows(overlay.hwnd_id(), &halcyon_cloaked_hwnds);
            let live_ids: BTreeSet<usize> =
                cached_detailed_windows.iter().map(|w| w.hwnd_id).collect();
            for info in &cached_detailed_windows {
                let auto_float = cfg.window_manager.auto_float_dialogs_and_games
                    && should_auto_float(
                        &info.class_name,
                        &info.process_name,
                        info.is_dialog_or_popup,
                        info.is_resizable,
                        &cfg.window_manager.float_process_rules,
                    );
                wm.add_window_detailed(
                    WindowId(info.hwnd_id),
                    &info.title,
                    &info.process_name,
                    &info.class_name,
                    info.pid,
                    info.rect,
                    auto_float,
                );
                extract_window_icon_into_sprites(info, &mut icon_extractor, &mut sprites);
            }
            let tracked_ids: Vec<WindowId> = wm.all_windows().iter().map(|w| w.id).collect();
            for tid in tracked_ids {
                if !live_ids.contains(&tid.0) {
                    wm.remove_window(tid);
                    halcyon_cloaked_hwnds.remove(&tid.0);
                }
            }

            cached_dock_windows =
                map_detailed_to_dock_windows(&cached_detailed_windows, bounds.left, bounds.top);
            any_window_maximized = cached_detailed_windows.iter().any(|w| w.is_maximized);
            uptime_label = query_system_uptime_compact();
            cached_overview_windows = build_overview_windows(&wm, &cached_detailed_windows);
            dock_state.sync_windows(&cfg.dock, &cached_dock_windows);

            if cfg.lock_screen.enabled
                && cfg.lock_screen.idle_lock_seconds > 0
                && !lock_screen.is_locked()
                && query_user_idle_seconds() >= cfg.lock_screen.idle_lock_seconds
            {
                launcher_state.close();
                dashboard_state.close();
                sidebar_state.close();
                utilities_state.close();
                overview_state.close();
                area_picker.close();
                lock_screen.lock();
                input_hook.set_session_locked(true);
            }

            let live_notifs = notif_bridge.notifications();
            for n in &live_notifs {
                if prev_notif_ids.insert(n.id) && prev_notif_ids.len() > 1 {
                    sidebar_state.show_toast(
                        n.clone(),
                        dnd_holds.is_quiet(),
                        &cfg.notifications,
                        now,
                    );
                }
            }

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
            if let Some(m) = bar_ctx.media.as_ref() {
                let key = LyricsTrackKey::new(
                    &m.title,
                    &m.artist,
                    &m.album,
                    m.duration_secs.round() as u32,
                );
                if key.is_valid() {
                    let sig = key.signature();
                    if sig != last_lyrics_sig {
                        last_lyrics_sig = sig;
                        active_lyrics.clear();
                        let client = lrclib_client.clone();
                        let tx = svc_tx.clone();
                        tokio::spawn(async move {
                            let res = client.fetch_lyrics(&key).await.ok().flatten();
                            let _ = tx.send(AsyncServiceEvent::LyricsResolved(res));
                        });
                    }
                }
            } else if !last_lyrics_sig.is_empty() {
                last_lyrics_sig.clear();
                active_lyrics.clear();
            }
            bar_ctx.notes_count = notes_store.note_count();
            bar_ctx.unread_notifications = notif_bridge.unread_count();
            bar_ctx.occupied_workspaces = wm.occupied_workspaces_mask();
            bar_ctx.focused_app_title = cached_dock_windows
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

        if lock_screen.is_locked() {
            governor.set_workload(WorkloadState::LockScreen);
        }
        let active_budget = governor.evaluate();
        if active_budget.effective_mode == EffectiveRenderMode::GamingSuspended {
            dnd_holds.acquire("gaming");
        } else {
            dnd_holds.release("gaming");
        }
        if sidebar_state.holds_game_dnd() || lock_screen.holds_game_dnd() {
            dnd_holds.acquire("lockGame");
        } else {
            dnd_holds.release("lockGame");
        }

        bar_ctx.effective_gpu_mode = active_budget.effective_mode;
        bar_ctx.active_workspace = wm.active_workspace();
        bar_ctx.layout_mode = active_layout_mode;
        bar_ctx.dnd_active = dnd_holds.is_quiet();

        // 2. Drain Global WH_KEYBOARD_LL Hotkeys.
        for hotkey in input_hook.drain_actions() {
            match hotkey {
                GlobalHotkeyAction::ToggleLauncher => {
                    dashboard_state.close();
                    overview_state.close();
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
                    overview_state.close();
                    launcher_state.toggle_or_dedup_open(LauncherMode::Unified, now);
                }
                GlobalHotkeyAction::OpenClipboard => {
                    dashboard_state.close();
                    overview_state.close();
                    launcher_state.toggle_or_dedup_open(LauncherMode::Clipboard, now);
                }
                GlobalHotkeyAction::OpenEmoji => {
                    dashboard_state.close();
                    overview_state.close();
                    launcher_state.toggle_or_dedup_open(LauncherMode::Emoji, now);
                }
                GlobalHotkeyAction::OpenWallpaperSwitcher => {
                    dashboard_state.close();
                    overview_state.close();
                    launcher_state.toggle_or_dedup_open(LauncherMode::Wallpapers, now);
                }
                GlobalHotkeyAction::ToggleDashboard => {
                    launcher_state.close();
                    overview_state.close();
                    dashboard_state.toggle();
                    play_ui_sfx(
                        &sound_bank,
                        &audio_bridge,
                        cfg.audio.ui_sounds_enabled,
                        cfg.audio.ui_sound_volume,
                        UiSoundEffect::DrawerToggle,
                    );
                }
                GlobalHotkeyAction::ToggleSidebar => {
                    utilities_state.close();
                    overview_state.close();
                    sidebar_state.toggle();
                }
                GlobalHotkeyAction::ToggleUtilities => {
                    sidebar_state.close();
                    overview_state.close();
                    utilities_state.toggle();
                }
                GlobalHotkeyAction::ToggleOverview => {
                    launcher_state.close();
                    dashboard_state.close();
                    sidebar_state.close();
                    utilities_state.close();
                    overview_state.toggle(wm.active_workspace());
                }
                GlobalHotkeyAction::SwitchWorkspace(ws) => {
                    if wm.switch_workspace(ws) {
                        active_layout_mode = wm.active_layout();
                        sync_wm_os_state(
                            &wm,
                            active_workarea,
                            &palette,
                            &cfg,
                            &mut halcyon_cloaked_hwnds,
                            &mut last_bordered_hwnd,
                            &journal,
                        );
                    }
                }
                GlobalHotkeyAction::MoveWindowToWorkspace(ws) => {
                    if let Some(foc) = wm.focused_window() {
                        if wm.move_window_to_workspace(foc, ws) {
                            sync_wm_os_state(
                                &wm,
                                active_workarea,
                                &palette,
                                &cfg,
                                &mut halcyon_cloaked_hwnds,
                                &mut last_bordered_hwnd,
                                &journal,
                            );
                            osd_state.trigger(
                                OsdChannel::LayoutMode,
                                1.0,
                                false,
                                "Moved Window",
                                format!("Workspace {ws}"),
                                &cfg.osd,
                                now,
                            );
                        }
                    }
                }
                GlobalHotkeyAction::ToggleFocusedFloat => {
                    if let Some(foc) = wm.focused_window() {
                        let fallback = PixelRect::new(
                            active_workarea.left + 120,
                            active_workarea.top + 80,
                            active_workarea.right - 120,
                            active_workarea.bottom - 80,
                        );
                        if let Some(pl) = wm.toggle_float(foc, fallback) {
                            sync_wm_os_state(
                                &wm,
                                active_workarea,
                                &palette,
                                &cfg,
                                &mut halcyon_cloaked_hwnds,
                                &mut last_bordered_hwnd,
                                &journal,
                            );
                            let label = match pl {
                                WindowPlacement::Floating { .. } => "Floating",
                                WindowPlacement::Tiled => "Tiled",
                                WindowPlacement::Minimized => "Minimized",
                            };
                            osd_state.trigger(
                                OsdChannel::LayoutMode,
                                1.0,
                                false,
                                "Window Placement",
                                label,
                                &cfg.osd,
                                now,
                            );
                        }
                    }
                }
                GlobalHotkeyAction::FocusWindowDirection(dir) => {
                    let mapped = match dir {
                        WmHotkeyDirection::Left => FocusDirection::Left,
                        WmHotkeyDirection::Right => FocusDirection::Right,
                        WmHotkeyDirection::Up => FocusDirection::Up,
                        WmHotkeyDirection::Down => FocusDirection::Down,
                    };
                    if let Some(target) = wm.focus_direction(mapped, active_workarea) {
                        let _ = perform_window_control(target.0, WindowControlOp::Focus);
                        sync_wm_os_state(
                            &wm,
                            active_workarea,
                            &palette,
                            &cfg,
                            &mut halcyon_cloaked_hwnds,
                            &mut last_bordered_hwnd,
                            &journal,
                        );
                    }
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
                GlobalHotkeyAction::TriggerScreenshot => {
                    open_area_picker_mode(
                        AreaPickerMode::Screenshot,
                        bounds,
                        screen_w,
                        screen_h,
                        &cached_dock_windows,
                        &mut area_picker,
                        &mut frozen_capture,
                        &mut launcher_state,
                        &mut dashboard_state,
                        &mut overview_state,
                    );
                }
                GlobalHotkeyAction::TriggerOcrCapture => {
                    open_area_picker_mode(
                        AreaPickerMode::OcrCapture,
                        bounds,
                        screen_w,
                        screen_h,
                        &cached_dock_windows,
                        &mut area_picker,
                        &mut frozen_capture,
                        &mut launcher_state,
                        &mut dashboard_state,
                        &mut overview_state,
                    );
                }
                GlobalHotkeyAction::TriggerVisualLens => {
                    open_area_picker_mode(
                        AreaPickerMode::VisualLens,
                        bounds,
                        screen_w,
                        screen_h,
                        &cached_dock_windows,
                        &mut area_picker,
                        &mut frozen_capture,
                        &mut launcher_state,
                        &mut dashboard_state,
                        &mut overview_state,
                    );
                }
                GlobalHotkeyAction::TriggerColorPicker => {
                    open_area_picker_mode(
                        AreaPickerMode::ColorPicker,
                        bounds,
                        screen_w,
                        screen_h,
                        &cached_dock_windows,
                        &mut area_picker,
                        &mut frozen_capture,
                        &mut launcher_state,
                        &mut dashboard_state,
                        &mut overview_state,
                    );
                }
                GlobalHotkeyAction::ToggleScreenRecord => {
                    let _ = recorder.toggle_recording(&recordings_dir);
                }
                GlobalHotkeyAction::LockScreen => {
                    if cfg.lock_screen.enabled {
                        launcher_state.close();
                        dashboard_state.close();
                        sidebar_state.close();
                        utilities_state.close();
                        overview_state.close();
                        area_picker.close();
                        lock_screen.lock();
                        input_hook.set_session_locked(true);
                    } else {
                        let _ = execute_session_power_op(SessionPowerOp::LockNativeWorkstation);
                    }
                }
                GlobalHotkeyAction::MediaKeyPressed => {}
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
                ShellInputEvent::SessionLockChanged { locked } => {
                    if cfg.lock_screen.enabled {
                        if locked {
                            launcher_state.close();
                            dashboard_state.close();
                            sidebar_state.close();
                            utilities_state.close();
                            overview_state.close();
                            area_picker.close();
                            lock_screen.lock();
                            input_hook.set_session_locked(true);
                        } else if lock_screen.is_locked() && !cfg.lock_screen.use_windows_hello {
                            lock_screen.unlock();
                            input_hook.set_session_locked(false);
                        }
                        frame_pacer.mark_dirty();
                    }
                }
                ShellInputEvent::SystemResumedFromSleep => {
                    if cfg.lock_screen.enabled {
                        launcher_state.close();
                        dashboard_state.close();
                        sidebar_state.close();
                        utilities_state.close();
                        overview_state.close();
                        area_picker.close();
                        lock_screen.lock();
                        input_hook.set_session_locked(true);
                        frame_pacer.mark_dirty();
                    }
                }
                ShellInputEvent::Touchpad(gesture) if cfg.touchpad.enabled => {
                    match gesture {
                        TouchpadGesture::ThreeFingerTap => {
                            dashboard_state.close();
                            overview_state.close();
                            launcher_state.toggle_or_dedup_open(LauncherMode::Unified, now);
                        }
                        TouchpadGesture::FourFingerSwipeDown => {
                            launcher_state.close();
                            overview_state.close();
                            dashboard_state.toggle();
                        }
                        TouchpadGesture::ThreeFingerSwipeHorizontal { delta } => {
                            let cur = wm.active_workspace();
                            let next = if delta > 0.0 {
                                (cur + 1).min(cfg.window_manager.workspace_count)
                            } else {
                                cur.saturating_sub(1).max(1)
                            };
                            if wm.switch_workspace(next) {
                                active_layout_mode = wm.active_layout();
                                sync_wm_os_state(
                                    &wm,
                                    active_workarea,
                                    &palette,
                                    &cfg,
                                    &mut halcyon_cloaked_hwnds,
                                    &mut last_bordered_hwnd,
                                    &journal,
                                );
                            }
                        }
                        TouchpadGesture::ThreeFingerSwipeUp => {
                            launcher_state.close();
                            dashboard_state.close();
                            sidebar_state.close();
                            utilities_state.close();
                            overview_state.toggle(wm.active_workspace());
                        }
                        TouchpadGesture::ThreeFingerSwipeDown => {
                            let _ = minimize_all_windows(overlay.hwnd_id());
                        }
                        TouchpadGesture::FourFingerTap => {
                            sidebar_state.toggle();
                        }
                    }
                    frame_pacer.mark_dirty();
                }
                ShellInputEvent::Touchpad(_) => {}
                ShellInputEvent::TextChar(ch) => {
                    if overview_state.is_open() {
                        overview_state.push_char(ch);
                        frame_pacer.mark_dirty();
                    } else if launcher_state.is_open() {
                        launcher_state.push_char(ch);
                        frame_pacer.mark_dirty();
                    } else if sidebar_state.handle_text_char(ch) {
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
                    pressed,
                    modifiers,
                    ..
                } => {
                    if lock_screen.is_locked() {
                        if let Some(act) = lock_screen.handle_key_down(
                            vk,
                            pressed,
                            cfg.lock_screen.use_windows_hello,
                            hello_availability == HelloAvailability::Available,
                        ) {
                            handle_lock_action(
                                act,
                                &mut lock_screen,
                                &hello_verifier,
                                &input_hook,
                                &media_bridge,
                            );
                        }
                        frame_pacer.mark_dirty();
                    } else if area_picker.is_open() {
                        if pressed {
                            if let Some(act) = area_picker.handle_key_down(vk, modifiers.shift) {
                                handle_area_picker_action(
                                    act,
                                    &frozen_capture,
                                    &screenshots_dir,
                                    &mut clipboard_mgr,
                                    &notif_bridge,
                                    &mut sidebar_state,
                                    &dnd_holds,
                                    &cfg.notifications,
                                    &sound_bank,
                                    &audio_bridge,
                                    &cfg.audio,
                                    &svc_tx,
                                    now,
                                );
                            }
                            frame_pacer.mark_dirty();
                        }
                    } else if sidebar_state.is_open() && sidebar_state.wants_keyboard() {
                        if let Some(act) = sidebar_state.handle_key_down(vk, pressed) {
                            handle_sidebar_action(
                                act,
                                &mut cfg,
                                &store,
                                &mut governor,
                                &mut palette,
                                &mut wm,
                                &mut active_layout_mode,
                                &mut keep_awake,
                                &mut dnd_holds,
                                &notif_bridge,
                                &ai_client,
                                &news_client,
                                &mut ai_messages,
                                &mut ai_pending_tools,
                                &mut ai_busy,
                                &svc_tx,
                                active_workarea,
                                &mut halcyon_cloaked_hwnds,
                                &mut last_bordered_hwnd,
                                &journal,
                                now,
                            );
                        }
                        frame_pacer.mark_dirty();
                    } else if !pressed {
                        // Ignore non-Dino key-up events.
                    } else if overview_state.is_open() {
                        if let Some(act) = overview_state.handle_key_down(vk) {
                            handle_overview_action(
                                act,
                                &mut wm,
                                &mut active_layout_mode,
                                active_workarea,
                                &palette,
                                &cfg,
                                &mut halcyon_cloaked_hwnds,
                                &mut last_bordered_hwnd,
                                &journal,
                            );
                        }
                        frame_pacer.mark_dirty();
                    } else if launcher_state.is_open() {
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
                                &mut wallpaper_player,
                                &mut sprites,
                                &mut area_picker,
                                &mut frozen_capture,
                                &mut lock_screen,
                                &input_hook,
                                bounds,
                                screen_w,
                                screen_h,
                                &cached_dock_windows,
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
                ShellInputEvent::PointerMove { x, y } => {
                    if area_picker.is_open() {
                        if area_picker.handle_pointer_move(x, y) {
                            if area_picker.mode == AreaPickerMode::ColorPicker {
                                if let Some(ref frame) = frozen_capture {
                                    let ux = x.max(0.0).round() as u32;
                                    let uy = y.max(0.0).round() as u32;
                                    area_picker.set_hovered_color(frame.sample_rgba(ux, uy));
                                    let loupe = frame.build_magnifier_loupe(
                                        ux,
                                        uy,
                                        6,
                                        7,
                                        [palette.primary.r, palette.primary.g, palette.primary.b],
                                    );
                                    let _ = sprites.upsert_dynamic_rgba(
                                        "picker:loupe",
                                        loupe.width,
                                        loupe.height,
                                        &loupe.rgba,
                                    );
                                }
                            }
                            frame_pacer.mark_dirty();
                        }
                    } else if cfg.background.show_shimeji_pet
                        && shimeji_state.handle_pointer_move(x, y)
                    {
                        frame_pacer.mark_dirty();
                    } else {
                        let bar_changed = bar_state.handle_pointer_move(x, y, now);
                        let dock_changed = dock_state
                            .handle_pointer_move(x, y, screen_w, screen_h, &cfg.dock, now);
                        let launcher_changed = launcher_state.handle_pointer_move(x, y);
                        let overview_changed = overview_state.handle_pointer_move(x, y);
                        let osd_changed = osd_state.handle_pointer_move(x, y);
                        if bar_changed
                            || dock_changed
                            || launcher_changed
                            || overview_changed
                            || osd_changed
                        {
                            frame_pacer.mark_dirty();
                        }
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
                    if lock_screen.is_locked() {
                        if let Some(act) = lock_screen.handle_left_click(
                            x,
                            y,
                            cfg.lock_screen.use_windows_hello,
                            hello_availability == HelloAvailability::Available,
                        ) {
                            handle_lock_action(
                                act,
                                &mut lock_screen,
                                &hello_verifier,
                                &input_hook,
                                &media_bridge,
                            );
                        }
                        frame_pacer.mark_dirty();
                    } else if area_picker.is_open() {
                        if let Some(act) = area_picker.handle_pointer_down(x, y, modifiers.shift) {
                            handle_area_picker_action(
                                act,
                                &frozen_capture,
                                &screenshots_dir,
                                &mut clipboard_mgr,
                                &notif_bridge,
                                &mut sidebar_state,
                                &dnd_holds,
                                &cfg.notifications,
                                &sound_bank,
                                &audio_bridge,
                                &cfg.audio,
                                &svc_tx,
                                now,
                            );
                        }
                        frame_pacer.mark_dirty();
                    } else if let Some(osd_act) = osd_state.handle_left_click(x, y) {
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
                    } else if overview_state.is_open() {
                        if let Some(act) = overview_state.handle_left_click(x, y) {
                            handle_overview_action(
                                act,
                                &mut wm,
                                &mut active_layout_mode,
                                active_workarea,
                                &palette,
                                &cfg,
                                &mut halcyon_cloaked_hwnds,
                                &mut last_bordered_hwnd,
                                &journal,
                            );
                        }
                        frame_pacer.mark_dirty();
                    } else if sidebar_state.is_rendered() {
                        if let Some(act) = sidebar_state.handle_left_click(x, y) {
                            handle_sidebar_action(
                                act,
                                &mut cfg,
                                &store,
                                &mut governor,
                                &mut palette,
                                &mut wm,
                                &mut active_layout_mode,
                                &mut keep_awake,
                                &mut dnd_holds,
                                &notif_bridge,
                                &ai_client,
                                &news_client,
                                &mut ai_messages,
                                &mut ai_pending_tools,
                                &mut ai_busy,
                                &svc_tx,
                                active_workarea,
                                &mut halcyon_cloaked_hwnds,
                                &mut last_bordered_hwnd,
                                &journal,
                                now,
                            );
                        }
                        frame_pacer.mark_dirty();
                    } else if utilities_state.is_open() {
                        if let Some(act) = utilities_state.handle_left_click(x, y) {
                            handle_utilities_action(
                                act,
                                &mut cfg,
                                &store,
                                &mut governor,
                                &mut palette,
                                &mut wm,
                                &mut active_layout_mode,
                                &audio_bridge,
                                &mut brightness,
                                &mut keep_awake,
                                &mut dnd_holds,
                                &mut desktop_icons_visible,
                                &mut timers,
                                &mut recorder,
                                &quick_share,
                                &clipboard_mgr,
                                &svc_tx,
                                active_workarea,
                                &mut halcyon_cloaked_hwnds,
                                &mut last_bordered_hwnd,
                                &journal,
                                now,
                            );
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
                                &mut wallpaper_player,
                                &mut sprites,
                                &mut area_picker,
                                &mut frozen_capture,
                                &mut lock_screen,
                                &input_hook,
                                bounds,
                                screen_w,
                                screen_h,
                                &cached_dock_windows,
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
                            BarAction::ToggleSidebar => {
                                utilities_state.close();
                                sidebar_state.toggle();
                            }
                            BarAction::SwitchWorkspace(ws) => {
                                if wm.switch_workspace(ws) {
                                    active_layout_mode = wm.active_layout();
                                    sync_wm_os_state(
                                        &wm,
                                        active_workarea,
                                        &palette,
                                        &cfg,
                                        &mut halcyon_cloaked_hwnds,
                                        &mut last_bordered_hwnd,
                                        &journal,
                                    );
                                }
                            }
                            BarAction::CycleWindowLayout => {
                                active_layout_mode = cycle_layout(active_layout_mode);
                                wm.set_active_layout(active_layout_mode);
                                sync_wm_os_state(
                                    &wm,
                                    active_workarea,
                                    &palette,
                                    &cfg,
                                    &mut halcyon_cloaked_hwnds,
                                    &mut last_bordered_hwnd,
                                    &journal,
                                );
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
                            BarAction::OpenPopout(name) => match name.as_str() {
                                "clock" | "media" | "weather" | "notes" | "performance" => {
                                    dashboard_state.open_tab(DashboardTab::parse(&name));
                                }
                                "statusIcons" | "audio" | "network" | "bluetooth" => {
                                    sidebar_state.close();
                                    utilities_state.toggle();
                                }
                                "notifications" => {
                                    utilities_state.close();
                                    sidebar_state.open_tab(SidebarTab::Notifications);
                                }
                                _ => {}
                            },
                            BarAction::OpenStudio => {
                                let studio_exe = exe_dir
                                    .map(|d| d.join("halcyon.exe"))
                                    .unwrap_or_else(|| PathBuf::from("halcyon.exe"));
                                let _ = spawn_halcyon_studio_app(&studio_exe, paths.portable);
                            }
                            BarAction::ConfigMutated(new_bar) => {
                                cfg.bar = new_bar;
                                let _ = store.save(cfg.clone());
                            }
                            BarAction::TriggerScreenCapture => {
                                open_area_picker_mode(
                                    AreaPickerMode::Screenshot,
                                    bounds,
                                    screen_w,
                                    screen_h,
                                    &cached_dock_windows,
                                    &mut area_picker,
                                    &mut frozen_capture,
                                    &mut launcher_state,
                                    &mut dashboard_state,
                                    &mut overview_state,
                                );
                            }
                            BarAction::RequestPowerAction(power_act) => match power_act {
                                PowerAction::Lock => {
                                    if cfg.lock_screen.enabled {
                                        launcher_state.close();
                                        dashboard_state.close();
                                        sidebar_state.close();
                                        utilities_state.close();
                                        overview_state.close();
                                        area_picker.close();
                                        lock_screen.lock();
                                        input_hook.set_session_locked(true);
                                    } else {
                                        let _ = execute_session_power_op(
                                            SessionPowerOp::LockNativeWorkstation,
                                        );
                                    }
                                }
                                PowerAction::Sleep => {
                                    let _ = execute_session_power_op(SessionPowerOp::Sleep);
                                }
                                PowerAction::Restart => {
                                    let _ = execute_session_power_op(SessionPowerOp::Restart);
                                }
                                PowerAction::Shutdown => {
                                    let _ = execute_session_power_op(SessionPowerOp::Shutdown);
                                }
                                PowerAction::PanicRestore => {
                                    running.store(false, Ordering::SeqCst);
                                }
                            },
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
                    } else if cfg.background.show_shimeji_pet
                        && shimeji_state.handle_pointer_down(x, y)
                    {
                        frame_pacer.mark_dirty();
                    }
                }
                ShellInputEvent::PointerButton {
                    x,
                    y,
                    button: PointerButton::Left,
                    pressed: false,
                    ..
                } => {
                    if area_picker.is_open() {
                        if let Some(act) = area_picker.handle_pointer_up(x, y) {
                            handle_area_picker_action(
                                act,
                                &frozen_capture,
                                &screenshots_dir,
                                &mut clipboard_mgr,
                                &notif_bridge,
                                &mut sidebar_state,
                                &dnd_holds,
                                &cfg.notifications,
                                &sound_bank,
                                &audio_bridge,
                                &cfg.audio,
                                &svc_tx,
                                now,
                            );
                        }
                        frame_pacer.mark_dirty();
                    } else if cfg.background.show_shimeji_pet && shimeji_state.handle_pointer_up() {
                        frame_pacer.mark_dirty();
                    } else if let Some(BarAction::ConfigMutated(new_bar)) =
                        bar_state.commit_drag(&cfg.bar)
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
                    } else if let Some(util_act) = utilities_state.handle_wheel(
                        x,
                        y,
                        delta_y,
                        prev_audio_snap.master_volume,
                        brightness.level(),
                    ) {
                        match util_act {
                            UtilitiesAction::SetVolume(v) => audio_bridge.set_master_volume(v),
                            UtilitiesAction::SetBrightness(b) => {
                                let _ = brightness.set_level(b);
                            }
                            _ => {}
                        }
                        frame_pacer.mark_dirty();
                    } else if sidebar_state.handle_wheel(x, y, delta_y)
                        || launcher_state.handle_wheel(x, y, delta_y)
                        || dashboard_state.handle_wheel(x, y, delta_y, &cfg.dashboard)
                    {
                        frame_pacer.mark_dirty();
                    } else if let Some(BarAction::SwitchWorkspace(ws)) =
                        bar_state.handle_wheel(x, y, delta_y, &bar_ctx)
                    {
                        if wm.switch_workspace(ws) {
                            active_layout_mode = wm.active_layout();
                            sync_wm_os_state(
                                &wm,
                                active_workarea,
                                &palette,
                                &cfg,
                                &mut halcyon_cloaked_hwnds,
                                &mut last_bordered_hwnd,
                                &journal,
                            );
                        }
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
                    wallpaper_player.mark_gpu_dirty();
                    frame_pacer.mark_dirty();
                }
                ShellInputEvent::CloseRequested => {
                    running.store(false, Ordering::SeqCst);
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
        overlay.set_keyboard_interactive(
            lock_screen.is_locked()
                || area_picker.is_open()
                || launcher_state.is_open()
                || dashboard_state.wants_keyboard()
                || sidebar_state.wants_keyboard()
                || overview_state.is_open(),
        );

        // 4. Step springs & layout, sync live DWM thumbnails, and gate FramePacer for true 0-FPS idle.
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
            &cached_dock_windows,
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
            windows: &cached_dock_windows,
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
        let right_inset = if cfg.bar.enabled && matches!(cfg.bar.edge, ScreenEdge::Right) {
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
        let sidebar_anim = sidebar_state.tick(
            dt_secs,
            now,
            screen_w,
            screen_h,
            dpi_scale,
            &cfg.sidebar,
            cfg.frame.thickness_px,
            right_inset,
        );
        let utilities_anim = utilities_state.tick(
            dt_secs,
            screen_w,
            screen_h,
            dpi_scale,
            cfg.frame.thickness_px,
            right_inset,
            bottom_inset,
        );
        let overview_anim = overview_state.tick_and_layout(
            dt_secs,
            screen_w,
            screen_h,
            dpi_scale,
            &cfg.overview,
            cfg.window_manager.workspace_count,
            &cached_overview_windows,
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

        // Sync zero-copy Win11 DWM live window thumbnails whenever `Win+Tab` Overview is active.
        let thumb_slots: Vec<DwmThumbnailSlot> = overview_state
            .active_thumbnail_slots()
            .into_iter()
            .map(|(hwnd, r, opacity)| DwmThumbnailSlot {
                source_hwnd: hwnd,
                dest_rect: PixelRect::new(r[0], r[1], r[2], r[3]),
                opacity,
            })
            .collect();
        dwm_thumbnails.sync_slots(
            !lock_screen.is_locked()
                && cfg.overview.live_dwm_thumbnails
                && overview_state.is_open(),
            &thumb_slots,
        );

        let vis_needed = (dashboard_state.shows_live_visualizer()
            || (cfg.background.show_edge_audio_visualizer
                && !lock_screen.is_locked()
                && !any_window_maximized))
            && active_budget.visualizer_fps_cap > 0;
        audio_bridge.set_visualizer_active(vis_needed);
        let spectrum_frame = audio_bridge.spectrum();
        frame_pacer.set_audio_visualizer_active(vis_needed && spectrum_frame.is_audible);

        // Wave 5 Wallpaper Deck (GIF/Static + Depth-Clock), Desktop Immersion, Shimeji, Area Picker & Lock Screen.
        let wp_paused = WallpaperDeckPlayer::should_pause_animation(
            &cfg.background,
            &cfg.gpu_power,
            &active_budget,
            bar_ctx.power_source,
            any_window_maximized || fullscreen_active,
        );
        let wp_anim = wallpaper_player.tick(dt_secs, wp_paused);
        wallpaper_player.sync_depth_mask_into_sprites(&mut sprites);
        if let Some(dirty_frame) = wallpaper_player.take_dirty_frame() {
            if let Some(comp) = compositor.as_mut() {
                comp.upload_wallpaper_backdrop(
                    dirty_frame.width,
                    dirty_frame.height,
                    &dirty_frame.rgba,
                );
            }
            frame_pacer.mark_dirty();
        }

        let media_playing = bar_ctx.media.as_ref().is_some_and(|m| m.is_playing);
        let active_lyric_idx = bar_ctx.media.as_ref().and_then(|m| {
            let pos_ms = (m.position_secs.max(0.0) * 1000.0) as u64;
            lyric_window_at(&active_lyrics, pos_ms).3
        });
        let desktop_anim = desktop_layer.tick(
            dt_secs,
            &cfg.background,
            &active_budget,
            media_playing,
            active_lyric_idx,
            spectrum_frame.is_audible,
        );
        let play_area = [
            if cfg.bar.enabled && matches!(cfg.bar.edge, ScreenEdge::Left) {
                cfg.bar.thickness_px * dpi_scale
            } else {
                cfg.frame.thickness_px * dpi_scale
            },
            top_inset,
            (screen_w - right_inset - cfg.frame.thickness_px * dpi_scale).max(160.0),
            (screen_h - top_inset - bottom_inset).max(160.0),
        ];
        let shimeji_anim = cfg.background.show_shimeji_pet
            && !lock_screen.is_locked()
            && active_budget.effective_mode != EffectiveRenderMode::GamingSuspended
            && shimeji_state.tick(dt_secs, play_area, dpi_scale);
        let picker_anim = area_picker.tick(dt_secs, screen_w, dpi_scale);
        let lock_anim = lock_screen.tick(dt_secs, &cfg.lock_screen, hello_verifier.is_verifying());

        let bad_apple_live = cfg.background.enable_bad_apple_easter_egg
            && active_budget.allow_shader_wallpapers
            && !lock_screen.is_locked();
        if let Some(comp) = compositor.as_mut() {
            if bad_apple_live {
                let (bw, bh, mask_r8) = desktop_layer.render_bad_apple_mask_frame();
                comp.update_bad_apple_mask(true, bw, bh, mask_r8, 4.0 / 3.0, false);
            } else {
                comp.update_bad_apple_mask(false, 0, 0, &[], 4.0 / 3.0, false);
            }
        }
        frame_pacer.set_shader_wallpaper_active(wp_anim || bad_apple_live);

        let active_springs = u32::from(bar_anim)
            + u32::from(dock_anim)
            + u32::from(launcher_anim)
            + u32::from(dash_anim)
            + u32::from(sidebar_anim)
            + u32::from(utilities_anim)
            + u32::from(overview_anim)
            + u32::from(osd_anim)
            + u32::from(desktop_anim)
            + u32::from(shimeji_anim)
            + u32::from(picker_anim)
            + u32::from(lock_anim)
            + u32::from(timers.is_running() && utilities_state.is_open());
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
                    lyrics: &active_lyrics,
                    weather: &weather_snap,
                    notes: notes_store.notes(),
                    active_note_index: notes_store.active_index(),
                    wallhaven_entries: &wallhaven_entries,
                    terminal_rows: &term_rows,
                    terminal_alive: term_alive,
                };

                let notifs_list = notif_bridge.notifications();
                let dnd_holders_list = dnd_holds.active_holders();
                let sidebar_ctx = SidebarDataContext {
                    notifications: &notifs_list,
                    dnd_quiet: dnd_holds.is_quiet(),
                    dnd_holders: &dnd_holders_list,
                    notification_access_allowed: notif_bridge.access_state()
                        == NotificationAccessState::Allowed,
                    ai_messages: &ai_messages,
                    ai_pending_tools: &ai_pending_tools,
                    ai_busy,
                    ai_config: &cfg.ai,
                    news: &news_articles,
                };

                let qs_peers = quick_share.peers();
                let qs_offers = quick_share.pending_offers();
                let qs_transfers = quick_share.active_transfers();
                let audio_now = audio_bridge.snapshot();
                let rec_active = recorder.is_recording();
                let utilities_ctx = UtilitiesDataContext {
                    volume: audio_now.master_volume,
                    volume_muted: audio_now.master_muted,
                    mic_muted: audio_now.mic_muted,
                    brightness: brightness.level(),
                    gaming_mode: cfg.gpu_power.gaming.manual_enabled
                        || active_budget.effective_mode == EffectiveRenderMode::GamingSuspended,
                    keep_awake: keep_awake.is_enabled(),
                    dnd_active: dnd_holds.is_quiet(),
                    dark_mode: cfg.appearance.dark_mode,
                    desktop_icons_visible,
                    layout_mode: active_layout_mode,
                    gpu_mode: active_budget.effective_mode,
                    timer_label: timers.label(),
                    timer_remaining_secs: timers.remaining_secs(now),
                    timer_running: timers.is_running(),
                    timer_progress: timers.progress(now),
                    recording_active: rec_active,
                    recording_elapsed_secs: recorder.elapsed_secs(),
                    recorder_fps: recorder.fps(),
                    quick_share_enabled: quick_share.is_enabled(),
                    quick_share_device_name: quick_share.device_name(),
                    quick_share_peers: &qs_peers,
                    quick_share_offers: &qs_offers,
                    quick_share_transfers: &qs_transfers,
                };

                let desktop_ctx = DesktopLayerData {
                    media: bar_ctx.media.as_ref(),
                    lyrics: &active_lyrics,
                    spectrum: &spectrum_frame,
                    any_window_maximized,
                    bar_edge: cfg.bar.edge,
                    bar_thickness_px: cfg.bar.thickness_px * dpi_scale,
                    dock_reserved_bottom_px: if cfg.dock.enabled && !dock_state.dodging {
                        (cfg.dock.icon_size_px + 28.0) * dpi_scale
                    } else {
                        bottom_inset
                    },
                };
                let wm_label_str = format!("Halcyon ({:?})", active_layout_mode);
                let lock_ctx = LockScreenDataContext {
                    user_name: &user_name,
                    os_label: "Windows 11 x64",
                    wm_label: &wm_label_str,
                    gpu_adapter_name: &gpu_adapter_name,
                    uptime_label: &uptime_label,
                    power_source: bar_ctx.power_source,
                    weather: &weather_snap,
                    use_celsius: cfg.dashboard.use_celsius,
                    telemetry: &bar_ctx.telemetry,
                    media: bar_ctx.media.as_ref(),
                    notifications: &notifs_list,
                    hello_available: hello_availability == HelloAvailability::Available,
                    hello_verifying: hello_verifier.is_verifying(),
                    hello_status_label: hello_availability.label(),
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
                        wave4: Some(Wave4OverlaysFrame {
                            sprites: &sprites,
                            sidebar: &mut sidebar_state,
                            sidebar_data: &sidebar_ctx,
                            utilities: &mut utilities_state,
                            utilities_data: &utilities_ctx,
                            overview: &overview_state,
                            overview_windows: &cached_overview_windows,
                            active_workspace: wm.active_workspace(),
                            active_layout: active_layout_mode,
                        }),
                        wave5: Some(Wave5DesktopAndLockFrame {
                            desktop: &desktop_layer,
                            desktop_data: &desktop_ctx,
                            shimeji: &shimeji_state,
                            area_picker: &area_picker,
                            lock_screen: &mut lock_screen,
                            lock_data: &lock_ctx,
                        }),
                    },
                    &mut atlas,
                    &bar_ctx,
                );
                if let Some(Err(err)) = compositor.as_mut().map(|comp| {
                    comp.render_frame_with_sprites(
                        &assembled,
                        &mut atlas,
                        &mut sprites,
                        &active_budget,
                    )
                }) {
                    warn!(error = %err, "frame render error — will reconfigure on next frame");
                }
                lock_screen.note_frame_presented();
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

    // Guaranteed safe teardown: unregister all DWM thumbnails, uncloak all workspace windows, stop recorder.
    dwm_thumbnails.clear_all();
    for &hwnd in &halcyon_cloaked_hwnds {
        let _ = set_window_workspace_cloaked(hwnd, false);
        sync_window_dwm_chrome(hwnd, None, false);
    }
    if let Some(prev) = last_bordered_hwnd {
        sync_window_dwm_chrome(prev, None, false);
    }
    recorder.stop_recording();
    input_hook.set_session_locked(false);
    let _ = notes_store.save_if_dirty();
    osd_suppressor.restore_all();
    overlay.set_keyboard_interactive(false);
    emergency_restore_windows_shell(&journal)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn handle_overview_action(
    action: OverviewAction,
    wm: &mut WorkspaceManager,
    active_layout_mode: &mut WindowLayoutMode,
    active_workarea: PixelRect,
    palette: &HalcyonPalette,
    cfg: &HalcyonConfig,
    halcyon_cloaked: &mut BTreeSet<usize>,
    last_bordered: &mut Option<usize>,
    journal: &RestoreJournal,
) {
    match action {
        OverviewAction::SwitchWorkspace(ws) => {
            if wm.switch_workspace(ws) {
                *active_layout_mode = wm.active_layout();
                sync_wm_os_state(
                    wm,
                    active_workarea,
                    palette,
                    cfg,
                    halcyon_cloaked,
                    last_bordered,
                    journal,
                );
            }
        }
        OverviewAction::FocusWindow(hwnd_id) => {
            if let Some(ws) = wm.window(WindowId(hwnd_id)).map(|w| w.workspace) {
                if ws != wm.active_workspace() {
                    let _ = wm.switch_workspace(ws);
                    *active_layout_mode = wm.active_layout();
                }
            }
            wm.set_focused(WindowId(hwnd_id));
            sync_wm_os_state(
                wm,
                active_workarea,
                palette,
                cfg,
                halcyon_cloaked,
                last_bordered,
                journal,
            );
            let _ = perform_window_control(hwnd_id, WindowControlOp::Focus);
        }
        OverviewAction::MoveWindowToWorkspace { hwnd_id, workspace } => {
            if wm.move_window_to_workspace(WindowId(hwnd_id), workspace) {
                sync_wm_os_state(
                    wm,
                    active_workarea,
                    palette,
                    cfg,
                    halcyon_cloaked,
                    last_bordered,
                    journal,
                );
            }
        }
        OverviewAction::ToggleWindowFloat(hwnd_id) => {
            let fallback = PixelRect::new(
                active_workarea.left + 120,
                active_workarea.top + 80,
                active_workarea.right - 120,
                active_workarea.bottom - 80,
            );
            let _ = wm.toggle_float(WindowId(hwnd_id), fallback);
            sync_wm_os_state(
                wm,
                active_workarea,
                palette,
                cfg,
                halcyon_cloaked,
                last_bordered,
                journal,
            );
        }
        OverviewAction::ToggleWindowPin(hwnd_id) => {
            let _ = wm.toggle_pin_all_workspaces(WindowId(hwnd_id));
            sync_wm_os_state(
                wm,
                active_workarea,
                palette,
                cfg,
                halcyon_cloaked,
                last_bordered,
                journal,
            );
        }
        OverviewAction::MinimizeWindow(hwnd_id) => {
            let _ = perform_window_control(hwnd_id, WindowControlOp::Minimize);
        }
        OverviewAction::MaximizeWindow(hwnd_id) => {
            let _ = perform_window_control(hwnd_id, WindowControlOp::MaximizeRestore);
        }
        OverviewAction::CloseWindow(hwnd_id) => {
            let _ = perform_window_control(hwnd_id, WindowControlOp::Close);
        }
        OverviewAction::CloseOverview => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_sidebar_action(
    action: SidebarAction,
    cfg: &mut HalcyonConfig,
    store: &ConfigStore,
    governor: &mut PowerGovernor,
    palette: &mut HalcyonPalette,
    wm: &mut WorkspaceManager,
    active_layout_mode: &mut WindowLayoutMode,
    keep_awake: &mut KeepAwakeController,
    dnd_holds: &mut DndHoldRegistry,
    notif_bridge: &WinRtNotificationBridge,
    ai_client: &AiAssistantClient,
    news_client: &NewsFeedClient,
    ai_messages: &mut Vec<AiChatMessage>,
    ai_pending_tools: &mut Vec<PendingToolConsent>,
    ai_busy: &mut bool,
    svc_tx: &mpsc::UnboundedSender<AsyncServiceEvent>,
    active_workarea: PixelRect,
    halcyon_cloaked: &mut BTreeSet<usize>,
    last_bordered: &mut Option<usize>,
    journal: &RestoreJournal,
    now: Instant,
) {
    match action {
        SidebarAction::ToggleUserDnd => {
            if dnd_holds.has_holder("user") {
                dnd_holds.release("user");
                cfg.notifications.user_dnd = false;
            } else {
                dnd_holds.acquire("user");
                cfg.notifications.user_dnd = true;
            }
            let _ = store.save(cfg.clone());
        }
        SidebarAction::DismissNotification(id) => notif_bridge.dismiss(id),
        SidebarAction::ClearAllNotifications => notif_bridge.clear_all(),
        SidebarAction::RequestNotificationAccess => notif_bridge.request_access(),
        SidebarAction::AiSendPrompt(prompt) => {
            if !prompt.trim().is_empty() && !*ai_busy {
                ai_messages.push(AiChatMessage {
                    role: AiMessageRole::User,
                    content: prompt,
                });
                *ai_busy = true;
                spawn_ai_request(ai_client.clone(), cfg, ai_messages.clone(), svc_tx.clone());
            }
        }
        SidebarAction::AiApproveTool(consent_id) => {
            if let Some(pos) = ai_pending_tools.iter().position(|t| t.id == consent_id) {
                let approved = ai_pending_tools.remove(pos);
                apply_approved_ai_tool(
                    approved.call,
                    cfg,
                    store,
                    governor,
                    palette,
                    wm,
                    active_layout_mode,
                    keep_awake,
                    dnd_holds,
                    active_workarea,
                    halcyon_cloaked,
                    last_bordered,
                    journal,
                    now,
                );
                ai_messages.push(AiChatMessage {
                    role: AiMessageRole::Assistant,
                    content: format!("Approved & applied: {}", approved.summary),
                });
            }
        }
        SidebarAction::AiDeclineTool(consent_id) => {
            ai_pending_tools.retain(|t| t.id != consent_id);
        }
        SidebarAction::AiClearHistory => {
            ai_messages.clear();
            ai_pending_tools.clear();
        }
        SidebarAction::RefreshNews => {
            spawn_news_fetch(news_client.clone(), svc_tx.clone());
        }
        SidebarAction::OpenUrl(url) => {
            let _ = launch_shell_target(&url);
        }
        SidebarAction::CloseSidebar => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_approved_ai_tool(
    call: AiShellToolCall,
    cfg: &mut HalcyonConfig,
    store: &ConfigStore,
    governor: &mut PowerGovernor,
    palette: &mut HalcyonPalette,
    wm: &mut WorkspaceManager,
    active_layout_mode: &mut WindowLayoutMode,
    keep_awake: &mut KeepAwakeController,
    dnd_holds: &mut DndHoldRegistry,
    active_workarea: PixelRect,
    halcyon_cloaked: &mut BTreeSet<usize>,
    last_bordered: &mut Option<usize>,
    journal: &RestoreJournal,
    now: Instant,
) {
    match call {
        AiShellToolCall::SetTheme { scheme } => {
            *palette = builtin_preset(&scheme, cfg.appearance.dark_mode);
            cfg.appearance.active_scheme = scheme;
            let _ = store.save(cfg.clone());
        }
        AiShellToolCall::SetGpuMode { mode } => {
            cfg.gpu_power.mode = match mode.trim().to_ascii_lowercase().as_str() {
                "dgpu" | "dedicated" => GpuMode::DedicatedGpu,
                "igpu" | "integrated" => GpuMode::IntegratedGpu,
                "split" | "hybrid" => GpuMode::SplitHybrid,
                "low-end" | "lowend" | "featherweight" => GpuMode::LowEndFeatherweight,
                _ => GpuMode::AutoHybrid,
            };
            governor.set_config(cfg.gpu_power.clone());
            let _ = store.save(cfg.clone());
        }
        AiShellToolCall::SetWindowLayout { layout } => {
            let parsed = match layout.trim().to_ascii_lowercase().as_str() {
                "dwindle" => WindowLayoutMode::Dwindle,
                "master-stack" | "masterstack" => WindowLayoutMode::MasterStack,
                "monocle" => WindowLayoutMode::Monocle,
                _ => WindowLayoutMode::Floating,
            };
            *active_layout_mode = parsed;
            wm.set_active_layout(parsed);
            cfg.window_manager.default_layout = parsed;
            let _ = store.save(cfg.clone());
            sync_wm_os_state(
                wm,
                active_workarea,
                palette,
                cfg,
                halcyon_cloaked,
                last_bordered,
                journal,
            );
        }
        AiShellToolCall::SetBarEdge { edge } => {
            cfg.bar.edge = match edge.trim().to_ascii_lowercase().as_str() {
                "right" => ScreenEdge::Right,
                "top" => ScreenEdge::Top,
                "bottom" => ScreenEdge::Bottom,
                _ => ScreenEdge::Left,
            };
            let _ = store.save(cfg.clone());
        }
        AiShellToolCall::SetOsdStyle { style } => {
            cfg.osd.style = match style.trim().to_ascii_lowercase().as_str() {
                "pill" => OsdStyle::Pill,
                "compact" => OsdStyle::Compact,
                "radial" => OsdStyle::Radial,
                "card" | "floatingcard" => OsdStyle::FloatingCard,
                "bar" | "minimalbar" => OsdStyle::MinimalBar,
                _ => OsdStyle::EdgeLiquid,
            };
            let _ = store.save(cfg.clone());
        }
        AiShellToolCall::SwitchWorkspace { workspace } => {
            if wm.switch_workspace(workspace) {
                *active_layout_mode = wm.active_layout();
                sync_wm_os_state(
                    wm,
                    active_workarea,
                    palette,
                    cfg,
                    halcyon_cloaked,
                    last_bordered,
                    journal,
                );
            }
        }
        AiShellToolCall::ToggleDarkMode { enabled } => {
            cfg.appearance.dark_mode = enabled;
            *palette = builtin_preset(&cfg.appearance.active_scheme, enabled);
            let _ = store.save(cfg.clone());
        }
        AiShellToolCall::ToggleDnd { enabled } => {
            if enabled {
                dnd_holds.acquire("user");
            } else {
                dnd_holds.release("user");
            }
            cfg.notifications.user_dnd = enabled;
            let _ = store.save(cfg.clone());
        }
        AiShellToolCall::ToggleKeepAwake { enabled } => {
            if enabled {
                keep_awake.enable(halcyon_win11::KeepAwakeDuration::Indefinite, now);
            } else {
                keep_awake.disable();
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_utilities_action(
    action: UtilitiesAction,
    cfg: &mut HalcyonConfig,
    store: &ConfigStore,
    governor: &mut PowerGovernor,
    palette: &mut HalcyonPalette,
    wm: &mut WorkspaceManager,
    active_layout_mode: &mut WindowLayoutMode,
    audio_bridge: &WasapiAudioBridge,
    brightness: &mut DisplayBrightnessController,
    keep_awake: &mut KeepAwakeController,
    dnd_holds: &mut DndHoldRegistry,
    desktop_icons_visible: &mut bool,
    timers: &mut TimersController,
    recorder: &mut ScreenRecorderController,
    quick_share: &QuickShareService,
    clipboard_mgr: &ClipboardHistoryManager,
    svc_tx: &mpsc::UnboundedSender<AsyncServiceEvent>,
    active_workarea: PixelRect,
    halcyon_cloaked: &mut BTreeSet<usize>,
    last_bordered: &mut Option<usize>,
    journal: &RestoreJournal,
    now: Instant,
) {
    match action {
        UtilitiesAction::SetVolume(v) => audio_bridge.set_master_volume(v),
        UtilitiesAction::ToggleVolumeMute => audio_bridge.toggle_master_mute(),
        UtilitiesAction::SetBrightness(b) => {
            let _ = brightness.set_level(b);
        }
        UtilitiesAction::QuickToggle(slug) => match slug.as_str() {
            "wifi" | "bluetooth" | "nightlight" | "hotspot" => {
                let _ = open_windows_quick_setting_uri(&slug);
            }
            "mic" => audio_bridge.toggle_mic_mute(),
            "gaming" => {
                cfg.gpu_power.gaming.manual_enabled = !cfg.gpu_power.gaming.manual_enabled;
                governor.set_config(cfg.gpu_power.clone());
                let _ = store.save(cfg.clone());
            }
            "keepawake" => {
                keep_awake.toggle(now);
            }
            "dnd" => {
                if dnd_holds.has_holder("user") {
                    dnd_holds.release("user");
                    cfg.notifications.user_dnd = false;
                } else {
                    dnd_holds.acquire("user");
                    cfg.notifications.user_dnd = true;
                }
                let _ = store.save(cfg.clone());
            }
            "tiling" => {
                *active_layout_mode = cycle_layout(*active_layout_mode);
                wm.set_active_layout(*active_layout_mode);
                sync_wm_os_state(
                    wm,
                    active_workarea,
                    palette,
                    cfg,
                    halcyon_cloaked,
                    last_bordered,
                    journal,
                );
            }
            "darkmode" => {
                cfg.appearance.dark_mode = !cfg.appearance.dark_mode;
                *palette = builtin_preset(&cfg.appearance.active_scheme, cfg.appearance.dark_mode);
                let _ = store.save(cfg.clone());
            }
            "desktopicons" => {
                let next = !*desktop_icons_visible;
                let _ = set_desktop_icons_visible(next);
                *desktop_icons_visible = next;
            }
            _ => {}
        },
        UtilitiesAction::TimerSelectPreset(preset) => timers.select_preset(preset),
        UtilitiesAction::TimerToggleStartPause => timers.toggle_start_pause(now),
        UtilitiesAction::TimerReset => timers.reset(),
        UtilitiesAction::TimerAdjustSecs(delta) => timers.adjust_seconds(delta, now),
        UtilitiesAction::ToggleScreenRecord => {
            let rec_dir = cfg.paths.recordings_dir.clone().unwrap_or_else(|| {
                std::env::var("USERPROFILE")
                    .map(|p| PathBuf::from(p).join("Videos").join("HalcyonCaptures"))
                    .unwrap_or_else(|_| PathBuf::from("captures"))
            });
            let _ = recorder.toggle_recording(&rec_dir);
        }
        UtilitiesAction::CycleRecorderFps => {
            let next = if recorder.fps() >= 60 { 30 } else { 60 };
            recorder.set_fps(next);
            cfg.utilities.recorder_fps = next;
            let _ = store.save(cfg.clone());
        }
        UtilitiesAction::ToggleQuickShare => {
            let next = !quick_share.is_enabled();
            quick_share.set_enabled(next);
            cfg.utilities.quick_share_enabled = next;
            let _ = store.save(cfg.clone());
        }
        UtilitiesAction::QuickShareSendClipboard(peer) => {
            let text = clipboard_mgr
                .entries()
                .first()
                .map(|c| c.text.clone())
                .unwrap_or_else(|| "Halcyon Quick Share Ping".to_string());
            if let Ok(addr) = format!("{}:{}", peer.ip, peer.tcp_port).parse::<SocketAddr>() {
                let sender = cfg.utilities.quick_share_device_name.clone();
                let tx = svc_tx.clone();
                std::thread::spawn(move || {
                    let res = QuickShareService::send_bytes_to_peer(
                        addr,
                        &sender,
                        "clipboard-beam.txt",
                        text.as_bytes(),
                    )
                    .map_err(|e| e.to_string());
                    let _ = tx.send(AsyncServiceEvent::QuickShareSent(res));
                });
            }
        }
        UtilitiesAction::QuickShareRespond { offer_id, accept } => {
            let _ = quick_share.respond_to_offer(offer_id, accept);
        }
        UtilitiesAction::CloseUtilities => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn open_area_picker_mode(
    mode: AreaPickerMode,
    bounds: PixelRect,
    screen_w: f32,
    screen_h: f32,
    windows: &[DockWindowSnapshot],
    picker: &mut AreaPickerState,
    frozen_capture: &mut Option<CapturedFrameRgba>,
    launcher: &mut LauncherState,
    dashboard: &mut DashboardState,
    overview: &mut OverviewState,
) {
    launcher.close();
    dashboard.close();
    overview.close();
    *frozen_capture = capture_monitor_rgba(bounds).ok();
    let client_rects: Vec<[f32; 4]> = windows
        .iter()
        .filter(|w| !w.is_minimized)
        .filter_map(|w| {
            let rw = (w.rect_px[2] - w.rect_px[0]) as f32;
            let rh = (w.rect_px[3] - w.rect_px[1]) as f32;
            if rw >= 40.0 && rh >= 40.0 {
                Some([w.rect_px[0] as f32, w.rect_px[1] as f32, rw, rh])
            } else {
                None
            }
        })
        .collect();
    picker.open_mode(mode, screen_w, screen_h, client_rects);
}

#[allow(clippy::too_many_arguments)]
fn handle_area_picker_action(
    action: AreaPickerAction,
    frozen_capture: &Option<CapturedFrameRgba>,
    screenshots_dir: &Path,
    clipboard_mgr: &mut ClipboardHistoryManager,
    notif_bridge: &WinRtNotificationBridge,
    sidebar_state: &mut SidebarState,
    dnd_holds: &DndHoldRegistry,
    notif_cfg: &halcyon_config::NotificationsConfig,
    sound_bank: &UiSoundBank,
    audio_bridge: &WasapiAudioBridge,
    audio_cfg: &halcyon_config::AudioConfig,
    svc_tx: &mpsc::UnboundedSender<AsyncServiceEvent>,
    now: Instant,
) {
    match action {
        AreaPickerAction::CommitRegion { mode, x, y, w, h } => {
            let Some(crop) = frozen_capture
                .as_ref()
                .and_then(|f| f.crop_region(x, y, w, h))
            else {
                return;
            };
            match mode {
                AreaPickerMode::Screenshot => {
                    play_ui_sfx(
                        sound_bank,
                        audio_bridge,
                        audio_cfg.ui_sounds_enabled,
                        audio_cfg.ui_sound_volume,
                        UiSoundEffect::CameraShutter,
                    );
                    let body = match save_screenshot_and_copy(&crop, screenshots_dir) {
                        Ok((saved, copied)) => format!(
                            "Saved {} ({})",
                            saved
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("screenshot.png"),
                            if copied {
                                "copied to clipboard"
                            } else {
                                "saved"
                            }
                        ),
                        Err(err) => format!("Save failed: {err}"),
                    };
                    let n =
                        notif_bridge.push_local("Halcyon Capture", "Screenshot Taken", body, false);
                    sidebar_state.show_toast(n, dnd_holds.is_quiet(), notif_cfg, now);
                }
                AreaPickerMode::OcrCapture => {
                    let tx = svc_tx.clone();
                    std::thread::spawn(move || {
                        let res = recognize_text_winrt_ocr(&crop).map_err(|e| e.to_string());
                        let _ = tx.send(AsyncServiceEvent::OcrCompleted(res));
                    });
                }
                AreaPickerMode::VisualLens => {
                    let body = match launch_visual_lens_with_capture(&crop, screenshots_dir) {
                        Ok(saved) => format!(
                            "Image copied & saved ({}) — press Ctrl+V in Google Lens",
                            saved
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("lens.png")
                        ),
                        Err(err) => format!("Visual Lens failed: {err}"),
                    };
                    let n = notif_bridge.push_local("Visual Lens", "Ready to Search", body, false);
                    sidebar_state.show_toast(n, dnd_holds.is_quiet(), notif_cfg, now);
                }
                AreaPickerMode::ColorPicker => {}
            }
        }
        AreaPickerAction::CommitColor {
            hex,
            oklch_text,
            copy_oklch,
            ..
        } => {
            let copied = if copy_oklch {
                oklch_text.clone()
            } else {
                hex.clone()
            };
            let _ = clipboard_mgr.copy_and_record(&copied);
            let n = notif_bridge.push_local(
                "Color Picker",
                format!("Copied {copied}"),
                format!("HEX {hex}  |  {oklch_text}"),
                false,
            );
            sidebar_state.show_toast(n, dnd_holds.is_quiet(), notif_cfg, now);
        }
        AreaPickerAction::SwitchMode(_) | AreaPickerAction::Cancel => {}
    }
}

fn handle_lock_action(
    action: LockScreenAction,
    lock_screen: &mut LockScreenState,
    hello_verifier: &WindowsHelloVerifier,
    input_hook: &GlobalInputHook,
    media_bridge: &GsmtcMediaBridge,
) {
    match action {
        LockScreenAction::RequestWindowsHello => {
            lock_screen.set_status_banner(Some(
                "Waiting for Windows Hello verification...".to_string(),
            ));
            let _ = hello_verifier.request_verification("Verify your identity to unlock Halcyon");
        }
        LockScreenAction::UnlockDirect => {
            lock_screen.unlock();
            input_hook.set_session_locked(false);
        }
        LockScreenAction::MediaPlayPause => {
            media_bridge.send_command(MediaTransportCommand::PlayPause);
        }
        LockScreenAction::MediaPrev => {
            media_bridge.send_command(MediaTransportCommand::Previous);
        }
        LockScreenAction::MediaNext => {
            media_bridge.send_command(MediaTransportCommand::Next);
        }
        LockScreenAction::SessionSleep => {
            let _ = execute_session_power_op(SessionPowerOp::Sleep);
        }
        LockScreenAction::SessionRestart => {
            let _ = execute_session_power_op(SessionPowerOp::Restart);
        }
        LockScreenAction::SessionShutdown => {
            let _ = execute_session_power_op(SessionPowerOp::Shutdown);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_launcher_action(
    action: LauncherAction,
    cfg: &mut HalcyonConfig,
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
    wallpaper_player: &mut WallpaperDeckPlayer,
    sprites: &mut SpriteAtlas,
    area_picker: &mut AreaPickerState,
    frozen_capture: &mut Option<CapturedFrameRgba>,
    lock_screen: &mut LockScreenState,
    input_hook: &GlobalInputHook,
    bounds: PixelRect,
    screen_w: f32,
    screen_h: f32,
    windows: &[DockWindowSnapshot],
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
                if wallpaper_player.load_wallpaper(&img_path) {
                    wallpaper_player.sync_depth_mask_into_sprites(sprites);
                }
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
            LauncherShellCommand::OpenStudio => {
                let studio_exe = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.join("halcyon.exe")))
                    .unwrap_or_else(|| PathBuf::from("halcyon.exe"));
                let _ = spawn_halcyon_studio_app(&studio_exe, store.paths().portable);
            }
            LauncherShellCommand::OpenDashboard => dashboard.open_tab(DashboardTab::Dash),
            LauncherShellCommand::OpenTerminalTab => dashboard.open_tab(DashboardTab::Terminal),
            LauncherShellCommand::RegionScreenshot => {
                *frozen_capture = capture_monitor_rgba(bounds).ok();
                let rects = windows
                    .iter()
                    .filter(|w| !w.is_minimized)
                    .map(|w| {
                        [
                            w.rect_px[0] as f32,
                            w.rect_px[1] as f32,
                            (w.rect_px[2] - w.rect_px[0]).max(1) as f32,
                            (w.rect_px[3] - w.rect_px[1]).max(1) as f32,
                        ]
                    })
                    .collect();
                area_picker.open_mode(AreaPickerMode::Screenshot, screen_w, screen_h, rects);
            }
            LauncherShellCommand::RegionOcr => {
                *frozen_capture = capture_monitor_rgba(bounds).ok();
                area_picker.open_mode(AreaPickerMode::OcrCapture, screen_w, screen_h, Vec::new());
            }
            LauncherShellCommand::ColorPicker => {
                *frozen_capture = capture_monitor_rgba(bounds).ok();
                area_picker.open_mode(AreaPickerMode::ColorPicker, screen_w, screen_h, Vec::new());
            }
            LauncherShellCommand::LockSession => {
                if cfg.lock_screen.enabled {
                    lock_screen.lock();
                    input_hook.set_session_locked(true);
                } else {
                    let _ = execute_session_power_op(SessionPowerOp::LockNativeWorkstation);
                }
            }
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
    cfg: &HalcyonConfig,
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
