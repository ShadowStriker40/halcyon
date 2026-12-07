---
title: "halcyon-win11 API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-win11
files: 27
loc: 9238
---

# `halcyon-win11` — Public API & Symbol Card

> Safe Rust Win32/WinRT OS integration: Deep Cloak, Pure Shell, SHAppBarMessage workareas, HIGH_PRIORITY_CLASS boot, RestoreJournal, and Ctrl+Shift+Alt+R Panic Watchdog
> **Internal Dependencies:** [[halcyon-audio]], [[halcyon-config]], [[halcyon-gpu]], [[halcyon-services]], [[halcyon-theme]], [[halcyon-ui]]
> **External Dependencies:** `chrono`, `image`, `serde`, `serde_json`, `tempfile`, `thiserror`, `tracing`, `wgpu`, `windows`, `windows-sys`
> **Size:** 27 files, 9238 LOC | Back to [[CODE_GRAPH]] & [[index]]

## File & Public Symbol Inventory

### `crates/halcyon-win11/src/app_indexer.rs` (316 LOC)
```rust
// L11
pub struct InstalledAppEntry {
  pub id: String,
  pub name: String,
  pub category: String,
  pub target: PathBuf,
  pub is_builtin_uri: bool,
}
// L21
pub struct LocalWallpaperEntry {
  pub name: String,
  pub path: PathBuf,
  pub category: String,
  pub is_animated: bool,
}
// L30
pub fn discover_installed_apps() -> Vec<InstalledAppEntry>
// L170
pub fn launch_app_entry(entry: &InstalledAppEntry) -> bool
// L175
pub fn launch_shell_target(target: &str) -> bool
// L206
pub fn discover_local_wallpapers(custom_dir: Option<&Path>) -> Vec<LocalWallpaperEntry>
// L272
pub fn apply_desktop_wallpaper(image_path: &Path) -> bool
```

### `crates/halcyon-win11/src/audio_bridge.rs` (543 LOC)
```rust
// L28
pub struct WasapiAudioBridge {
  snapshot: Arc<RwLock<AudioSystemSnapshot>>,
  spectrum: Arc<RwLock<SpectrumFrame>>,
  commands: Arc<Mutex<VecDeque<AudioCommand>>>,
  visualizer_active: Arc<AtomicBool>,
  running: Arc<AtomicBool>,
  handle: Option<JoinHandle<()>>,
}
// L42
pub fn spawn(bar_count: usize, sensitivity: f32, gravity: f32) -> Self
// L79
pub fn set_visualizer_active(&self, active: bool)
// L85
pub fn snapshot(&self) -> AudioSystemSnapshot
// L91
pub fn spectrum(&self) -> SpectrumFrame
// L99
pub fn set_master_volume(&self, scalar: f32)
// L104
pub fn step_master_volume(&self, delta: f32)
// L109
pub fn toggle_master_mute(&self)
// L114
pub fn toggle_mic_mute(&self)
// L119
pub fn reconfigure_spectrum(&self, bars: usize, sensitivity: f32, gravity: f32)
// L128
pub fn play_wav_async(&self, wav_bytes: Vec<u8>)
```

### `crates/halcyon-win11/src/clipboard.rs` (236 LOC)
```rust
// L8
pub struct ClipboardEntry {
  pub id: u64,
  pub text: String,
  pub preview: String,
  pub char_count: usize,
  pub copied_at: DateTime<Utc>,
  pub pinned: bool,
}
// L19
pub struct ClipboardHistoryManager {
  max_entries: usize,
  next_id: u64,
  entries: Vec<ClipboardEntry>,
}
// L28
pub fn new(max_entries: usize) -> Self
// L37
pub fn capture_from_os(&mut self) -> bool
// L45
pub fn record_text(&mut self, text: String) -> bool
// L92
pub fn entries(&self) -> &[ClipboardEntry]
// L97
pub fn toggle_pin(&mut self, id: u64) -> bool
// L106
pub fn copy_and_record(&mut self, text: &str) -> bool
// L115
pub fn read_clipboard_text() -> Option<String>
// L160
pub fn write_clipboard_text(text: &str) -> bool
```

### `crates/halcyon-win11/src/conpty.rs` (606 LOC)
```rust
// L15
pub struct TerminalSpan {
  pub text: String,
  pub fg_ansi: Option<u8>,
  pub bold: bool,
}
// L24
pub struct TerminalLine {
  pub spans: Vec<TerminalSpan>,
}
// L30
pub struct TerminalGridSnapshot {
  pub lines: Vec<TerminalLine>,
  pub alive: bool,
  pub cols: u16,
  pub rows: u16,
}
// L39
pub struct AnsiTerminalBuffer {
  max_lines: usize,
  lines: VecDeque<TerminalLine>,
  current_fg: Option<u8>,
  current_bold: bool,
  in_escape: bool,
  in_csi: bool,
  in_osc: bool,
  csi_params: String,
}
// L53
pub fn new(max_lines: usize) -> Self
// L69
pub fn clear(&mut self)
// L75
pub fn push_bytes(&mut self, bytes: &[u8])
// L211
pub fn tail_lines(&self, max_rows: usize) -> Vec<TerminalLine>
// L218
pub struct ConPtyTerminalSession {
  buffer: Arc<Mutex<AnsiTerminalBuffer>>,
  alive: Arc<AtomicBool>,
  cols: u16,
  rows: u16,
  write_pipe_raw: usize,
  hpc_raw: isize,
  process_handle_raw: usize,
  reader_handle: Option<JoinHandle<()>>,
}
// L235
pub fn spawn(shell_command: &str, cols: u16, rows: u16) -> Result<Self, Win11Error>
// L264
pub fn send_input(&self, input: &str) -> bool
// L300
pub fn send_ctrl_c(&self) -> bool
// L305
pub fn clear_buffer(&self)
// L312
pub fn resize(&mut self, cols: u16, rows: u16)
// L335
pub fn snapshot(&self, max_rows: usize) -> TerminalGridSnapshot
```

### `crates/halcyon-win11/src/dwm_thumbnails.rs` (204 LOC)
```rust
// L9
pub struct DwmThumbnailSlot {
  pub source_hwnd: usize,
  pub dest_rect: PixelRect,
  pub opacity: u8,
}
// L17
pub struct DwmThumbnailManager {
  dest_hwnd: usize,
  registered: BTreeMap<usize, isize>,
}
// L26
pub const fn new(dest_hwnd: usize) -> Self {
  Self {
  dest_hwnd,
  registered: BTreeMap::new(),
  }
}
// L35
pub fn active_count(&self) -> usize
// L41
pub fn sync_slots(&mut self, active: bool, slots: &[DwmThumbnailSlot])
// L77
pub fn clear_all(&mut self)
// L94
pub fn fit_thumbnail_rect(dest: PixelRect, src_w: i32, src_h: i32) -> PixelRect
```

### `crates/halcyon-win11/src/error.rs` (33 LOC)
```rust
// L8
pub enum Win11Error {
  JournalIo {
  path: PathBuf,
  source: std::io::Error,
  },
  JournalJson(#[from] serde_json::Error),
  MissingShellExecutable(PathBuf),
  Win32 { api: &'static str, code: u32 },
  CommandFailed { program: String, detail: String },
}
```

### `crates/halcyon-win11/src/icon_cache.rs` (288 LOC)
```rust
// L12
pub struct ExtractedRgbaIcon {
  pub width: u32,
  pub height: u32,
  pub rgba: Vec<u8>,
}
// L20
pub struct Win32IconExtractor {
  cache: HashMap<String, Option<ExtractedRgbaIcon>>,
}
// L27
pub fn new() -> Self
// L34
pub fn extract_for_path(&mut self, path: &Path) -> Option<&ExtractedRgbaIcon>
// L44
pub fn extract_for_hwnd(&mut self, hwnd_id: usize) -> Option<&ExtractedRgbaIcon>
// L58
pub fn cached_count(&self) -> usize
// L66
pub fn bgra_to_rgba_with_legacy_alpha_fix(bgra: &[u8]) -> Vec<u8>
```

### `crates/halcyon-win11/src/input_hooks.rs` (527 LOC)
```rust
// L16
pub enum WmHotkeyDirection {
  Left,
  Right,
  Up,
  Down,
}
// L25
pub enum GlobalHotkeyAction {
  ToggleLauncher,
  OpenSearch,
  ToggleDashboard,
  OpenClipboard,
  OpenEmoji,
  OpenWallpaperSwitcher,
  ToggleSidebar,
  ToggleUtilities,
  ToggleOverview,
  SwitchWorkspace(u8),
  MoveWindowToWorkspace(u8),
  ToggleFocusedFloat,
  FocusWindowDirection(WmHotkeyDirection),
  TriggerScreenshot,
  TriggerOcrCapture,
  TriggerVisualLens,
  TriggerColorPicker,
  ToggleScreenRecord,
  LockScreen,
  VolumeChanged,
  MediaKeyPressed,
  CapsLockToggled,
}
// L52
pub struct KeyChord {
  pub win: bool,
  pub ctrl: bool,
  pub shift: bool,
  pub alt: bool,
  pub vk: u16,
}
// L63
pub fn parse(spec: &str) -> Option<Self>
// L118
pub const fn matches(self, vk: u16, win: bool, ctrl: bool, shift: bool, alt: bool) -> bool {
  self.vk == vk
  && self.win == win
  && self.ctrl == ctrl
  && self.shift == shift
  && self.alt == alt
}
// L239
pub struct GlobalInputHook {
  queue: Arc<Mutex<VecDeque<GlobalHotkeyAction>>>,
  session_locked: Arc<AtomicBool>,
  thread_id: Arc<AtomicU32>,
  handle: Option<JoinHandle<()>>,
}
// L249
pub fn spawn(shortcuts: &ShortcutsConfig) -> Self
// L281
pub fn set_session_locked(&self, locked: bool)
// L286
pub fn drain_actions(&self) -> Vec<GlobalHotkeyAction>
```

### `crates/halcyon-win11/src/keepawake.rs` (135 LOC)
```rust
// L10
pub enum KeepAwakeDuration {
  Indefinite,
  Minutes(u32),
}
// L18
pub struct KeepAwakeController {
  enabled: bool,
  duration: KeepAwakeDuration,
  expires_at: Option<Instant>,
}
// L33
pub const fn new() -> Self {
  Self {
  enabled: false,
  duration: KeepAwakeDuration::Indefinite,
  expires_at: None,
  }
}
// L43
pub const fn is_enabled(&self) -> bool {
  self.enabled
}
// L49
pub const fn duration(&self) -> KeepAwakeDuration {
  self.duration
}
// L54
pub fn enable(&mut self, duration: KeepAwakeDuration, now: Instant)
// L68
pub fn disable(&mut self)
// L78
pub fn toggle(&mut self, now: Instant) -> bool
// L88
pub fn tick(&mut self, now: Instant) -> bool
// L98
pub fn remaining(&self, now: Instant) -> Option<Duration>
```

### `crates/halcyon-win11/src/lib.rs` (227 LOC)
```rust
// L7
pub mod app_indexer;
// L8
pub mod audio_bridge;
// L9
pub mod clipboard;
// L10
pub mod conpty;
// L11
pub mod dwm_thumbnails;
// L12
pub mod error;
// L13
pub mod icon_cache;
// L14
pub mod input_hooks;
// L15
pub mod keepawake;
// L16
pub mod live_desktop;
// L17
pub mod media_gsmtc;
// L18
pub mod notifications_winrt;
// L19
pub mod osd_suppress;
// L20
pub mod overlay_window;
// L21
pub mod panic_hotkey;
// L22
pub mod power_game;
// L23
pub mod priority_boot;
// L24
pub mod restore_journal;
// L25
pub mod screen_capture;
// L26
pub mod shell_cloak;
// L27
pub mod studio_window;
// L28
pub mod system_toggles;
// L29
pub mod touchpad;
// L30
pub mod windows_hello;
// L31
pub mod wm_hooks;
// L32
pub mod workarea;
```

### `crates/halcyon-win11/src/live_desktop.rs` (493 LOC)
```rust
// L12
pub struct RunningWindowEntry {
  pub hwnd_id: usize,
  pub title: String,
  pub app_id: String,
  pub rect: PixelRect,
  pub is_focused: bool,
  pub is_minimized: bool,
}
// L23
pub struct KeyboardLockStatus {
  pub layout_code: String,
  pub caps_lock: bool,
  pub num_lock: bool,
}
// L41
pub fn enumerate_running_windows(ignore_hwnd: usize) -> Vec<RunningWindowEntry>
// L136
pub fn activate_or_toggle_window(hwnd_id: usize) -> bool
// L168
pub fn minimize_all_windows(ignore_hwnd: usize) -> usize
// L194
pub fn query_keyboard_lock_status() -> KeyboardLockStatus
// L223
pub const fn primary_lang_id_to_code(primary_lang_id: u16) -> &'static str {
  match primary_lang_id {
  0x09 => "EN",
  0x07 => "DE",
  0x0C => "FR",
  0x0A => "ES",
  0x10 => "IT",
  0x16 => "PT",
  0x19 => "RU",
  0x11 => "JA",
  0x12 => "KO",
  0x04 => "ZH",
  0x45 => "BN",
  0x39 => "HI",
  0x01 => "AR",
  0x1F => "TR",
  0x15 => "PL",
  0x13 => "NL",
  0x1D => "SV",
  _ => "KB",
  }
}
// L249
pub struct SystemTelemetryPoller {
  prev_idle: u64,
  prev_kernel: u64,
  prev_user: u64,
  prev_net_rx: u64,
  prev_net_tx: u64,
  prev_net_at: Option<std::time::Instant>,
  initialized: bool,
}
// L268
pub const fn new() -> Self {
  Self {
  prev_idle: 0,
  prev_kernel: 0,
  prev_user: 0,
  prev_net_rx: 0,
  prev_net_tx: 0,
  prev_net_at: None,
  initialized: false,
  }
}
// L281
pub fn sample(&mut self) -> TelemetrySnapshot
```

### `crates/halcyon-win11/src/media_gsmtc.rs` (196 LOC)
```rust
// L14
pub enum MediaTransportCommand {
  PlayPause,
  Next,
  Previous,
}
// L21
pub struct GsmtcMediaBridge {
  latest: Arc<RwLock<Option<MediaSessionSnapshot>>>,
  commands: Arc<Mutex<VecDeque<MediaTransportCommand>>>,
  running: Arc<AtomicBool>,
  handle: Option<JoinHandle<()>>,
}
// L31
pub fn spawn() -> Self
// L54
pub fn snapshot(&self) -> Option<MediaSessionSnapshot>
// L59
pub fn send_command(&self, cmd: MediaTransportCommand)
```

### `crates/halcyon-win11/src/notifications_winrt.rs` (326 LOC)
```rust
// L19
pub enum NotificationAccessState {
  Unknown,
  Allowed,
  Denied,
  Unsupported,
}
// L33
pub struct WinRtNotificationBridge {
  os_items: Arc<RwLock<Vec<ShellNotification>>>,
  local_items: Arc<RwLock<Vec<ShellNotification>>>,
  access: Arc<RwLock<NotificationAccessState>>,
  commands: Arc<Mutex<VecDeque<NotificationCmd>>>,
  next_local_id: AtomicU32,
  running: Arc<AtomicBool>,
  handle: Option<JoinHandle<()>>,
}
// L46
pub fn spawn() -> Self
// L75
pub fn access_state(&self) -> NotificationAccessState
// L84
pub fn notifications(&self) -> Vec<ShellNotification>
// L98
pub fn unread_count(&self) -> u32
// L105
pub fn push_local( &self, app_name: impl Into<String>, title: impl Into<String>, body: impl Into<String>, urgent: bool, ) -> ShellNotification
// L130
pub fn dismiss(&self, id: u32)
// L147
pub fn clear_all(&self)
// L160
pub fn request_access(&self)
```

### `crates/halcyon-win11/src/osd_suppress.rs` (351 LOC)
```rust
// L11
pub struct NativeOsdSuppressor {
  cloaked_hwnds: BTreeSet<usize>,
  hidden_legacy_hwnds: BTreeSet<usize>,
}
// L19
pub fn new() -> Self
// L24
pub fn suppress_once(&mut self) -> usize
// L36
pub fn restore_all(&mut self)
// L47
pub fn suppressed_count(&self) -> usize
// L61
pub const fn is_compact_win11_osd_rect(
// L202
pub struct DisplayBrightnessController {
  cached_level: f32,
}
// L215
pub fn new() -> Self
// L223
pub const fn level(&self) -> f32 {
  self.cached_level
}
// L228
pub fn refresh(&mut self) -> f32
// L237
pub fn set_level(&mut self, level: f32) -> f32
// L248
pub fn step(&mut self, delta: f32) -> f32
```

### `crates/halcyon-win11/src/overlay_window.rs` (668 LOC)
```rust
// L26
pub enum PointerButton {
  Left,
  Right,
  Middle,
}
// L34
pub struct ModifiersState {
  pub ctrl: bool,
  pub shift: bool,
  pub alt: bool,
  pub win: bool,
}
// L43
pub enum ShellInputEvent {
  PointerMove {
  x: f32,
  y: f32,
  },
  PointerLeave,
  PointerButton {
  x: f32,
  y: f32,
  button: PointerButton,
  pressed: bool,
  modifiers: ModifiersState,
  },
  MouseWheel {
  x: f32,
  y: f32,
  delta_x: f32,
  delta_y: f32,
  },
  KeyInput {
  vk: u16,
  scan_code: u16,
  pressed: bool,
  modifiers: ModifiersState,
  },
  // ... }
// L96
pub struct OverlayWindow {
  hwnd_raw: usize,
  hinstance_raw: usize,
  bounds: Arc<RwLock<PixelRect>>,
  dpi_scale: Arc<RwLock<f32>>,
  hit_scene: Arc<RwLock<LiquidHitScene>>,
  events: Arc<Mutex<VecDeque<ShellInputEvent>>>,
  keyboard_interactive: AtomicBool,
  saved_foreground_hwnd: AtomicUsize,
  ctx_ptr: usize,
}
// L118
pub fn create( bounds: PixelRect, initial_scene: LiquidHitScene, ) -> Result<Arc<Self>, Win11Error>
// L150
pub fn set_keyboard_interactive(&self, interactive: bool)
// L197
pub fn update_hit_scene(&self, scene: LiquidHitScene)
// L205
pub fn test_local_hit(&self, x: f32, y: f32) -> bool
// L213
pub fn pump_events(&self) -> Vec<ShellInputEvent>
// L239
pub fn bounds(&self) -> PixelRect
// L245
pub fn dpi_scale(&self) -> f32
// L251
pub const fn hwnd_id(&self) -> usize {
  self.hwnd_raw
}
```

### `crates/halcyon-win11/src/panic_hotkey.rs` (150 LOC)
```rust
// L17
pub const PANIC_HOTKEY_ID: i32 = 0x4841;
// L20
pub struct PanicWatchdog {
  triggered: Arc<AtomicBool>,
  thread_id: Arc<AtomicU32>,
  _thread_id: Arc<AtomicU32>,
  handle: Option<JoinHandle<()>>,
}
// L32
pub fn spawn<F>(journal: RestoreJournal, on_panic: F) -> Self where F: Fn() + Send + 'static,
// L61
pub fn was_triggered(&self) -> bool
// L66
pub fn trigger_now(&self, journal: &RestoreJournal)
```

### `crates/halcyon-win11/src/power_game.rs` (86 LOC)
```rust
// L9
pub fn query_power_source() -> PowerSource
// L41
pub fn detect_foreground_workload() -> WorkloadState
// L71
pub fn classify_rect_against_monitors( win_rect: PixelRect, monitors: &[crate::workarea::MonitorInfo], ) -> WorkloadState
```

### `crates/halcyon-win11/src/priority_boot.rs` (153 LOC)
```rust
// L10
pub const BOOT_TASK_NAME: &str = "HalcyonDesktopShellBoot";
// L14
pub fn configure_fast_boot_process(high_priority: bool) -> Result<(), Win11Error>
// L48
pub fn generate_boot_task_xml(shell_exe: &Path, args: &str) -> String
// L90
pub fn register_boot_task(shell_exe: &Path, args: &str) -> Result<(), Win11Error>
// L132
pub fn unregister_boot_task() -> Result<(), Win11Error>
```

### `crates/halcyon-win11/src/restore_journal.rs` (162 LOC)
```rust
// L20
pub struct SavedMonitorWorkArea {
  pub device_name: String,
  pub original_work_area: PixelRect,
}
// L31
pub struct RestoreJournalState {
  pub active_session: bool,
  pub takeover_mode: ShellTakeoverMode,
  pub started_at: DateTime<Utc>,
  pub primary_taskbar_was_visible: bool,
  pub secondary_taskbars_cloaked: usize,
  pub original_winlogon_shell: Option<String>,
  pub modified_winlogon_shell: bool,
  pub saved_workareas: Vec<SavedMonitorWorkArea>,
  pub cloaked_workspace_hwnds: Vec<usize>,
  pub desktop_icons_were_visible: bool,
}
// L75
pub struct RestoreJournal {
  path: PathBuf,
}
// L82
pub fn new(path: PathBuf) -> Self
// L88
pub fn path(&self) -> &Path
// L93
pub fn load(&self) -> Result<Option<RestoreJournalState>, Win11Error>
// L106
pub fn record(&self, state: &RestoreJournalState) -> Result<(), Win11Error>
// L134
pub fn needs_crash_recovery(&self) -> Result<bool, Win11Error>
// L140
pub fn update_cloaked_workspace_hwnds(&self, hwnds: &[usize]) -> Result<(), Win11Error>
// L150
pub fn mark_restored(&self) -> Result<(), Win11Error>
```

### `crates/halcyon-win11/src/screen_capture.rs` (558 LOC)
```rust
// L17
pub struct CapturedFrameRgba {
  pub width: u32,
  pub height: u32,
  pub origin_x: i32,
  pub origin_y: i32,
  pub rgba: Vec<u8>,
}
// L28
pub fn sample_rgba(&self, x: u32, y: u32) -> Rgba8
// L48
pub fn crop_region(&self, x: u32, y: u32, w: u32, h: u32) -> Option<Self>
// L84
pub fn build_magnifier_loupe( &self, cx: u32, cy: u32, half_radius: u32, pixel_zoom: u32, crosshair_rgb: [u8; 3],
// L147
pub fn save_png(&self, path: &Path) -> Result<(), Win11Error>
// L169
pub fn capture_monitor_rgba(bounds: PixelRect) -> Result<CapturedFrameRgba, Win11Error>
// L307
pub fn pack_cf_dib_bytes(frame: &CapturedFrameRgba) -> Vec<u8>
// L343
pub fn copy_rgba_to_clipboard(frame: &CapturedFrameRgba) -> bool
// L401
pub fn recognize_text_winrt_ocr(frame: &CapturedFrameRgba) -> Result<String, Win11Error>
// L497
pub fn save_screenshot_and_copy( frame: &CapturedFrameRgba, screenshots_dir: &Path, ) -> Result<(PathBuf, bool), Win11Error>
// L509
pub fn launch_visual_lens_with_capture( frame: &CapturedFrameRgba, screenshots_dir: &Path, ) -> Result<PathBuf, Win11Error>
```

### `crates/halcyon-win11/src/shell_cloak.rs` (343 LOC)
```rust
// L14
pub struct ShellTakeoverReport {
  pub mode: ShellTakeoverMode,
  pub primary_taskbar_cloaked: bool,
  pub secondary_taskbars_cloaked: usize,
  pub winlogon_shell_updated: bool,
}
// L22
pub fn validate_pure_shell_binary(exe_path: &Path) -> Result<(), Win11Error>
// L30
pub fn engage_takeover( mode: ShellTakeoverMode, shell_exe_path: &Path, journal: &RestoreJournal, ) -> Result<ShellTakeoverReport, Win11Error>
// L80
pub fn emergency_restore_windows_shell(journal: &RestoreJournal) -> Result<(), Win11Error>
// L112
pub fn launch_file_explorer_window() -> Result<(), Win11Error>
```

### `crates/halcyon-win11/src/studio_window.rs` (775 LOC)
```rust
// L20
pub const STUDIO_WINDOW_CLASS: &str = "HalcyonStudioWnd";
// L24
pub enum StudioWindowEvent {
  PointerMove {
  x: f32,
  y: f32,
  },
  PointerLeave,
  PointerButton {
  x: f32,
  y: f32,
  button: PointerButton,
  pressed: bool,
  modifiers: ModifiersState,
  },
  MouseWheel {
  x: f32,
  y: f32,
  delta_y: f32,
  },
  KeyInput {
  vk: u16,
  pressed: bool,
  modifiers: ModifiersState,
  },
  TextChar(char),
  Resized {
  // ... }
// L67
pub struct StudioWindow {
  hwnd_raw: usize,
  hinstance_raw: usize,
  client_size: Arc<RwLock<(u32, u32)>>,
  dpi_scale: Arc<RwLock<f32>>,
  events: Arc<Mutex<VecDeque<StudioWindowEvent>>>,
  ctx_ptr: usize,
}
// L85
pub fn create( title: &str, logical_width: u32, logical_height: u32, ) -> Result<Arc<Self>, Win11Error>
// L124
pub fn sync_dwm_theme( &self, dark_mode: bool, caption_colorref: u32, text_colorref: u32, border_colorref: u32, )
// L189
pub fn pump_events(&self) -> Vec<StudioWindowEvent>
// L215
pub fn client_size(&self) -> (u32, u32)
// L221
pub fn dpi_scale(&self) -> f32
// L227
pub const fn hwnd_id(&self) -> usize {
  self.hwnd_raw
}
// L281
pub fn attach_parent_console_if_needed()
// L304
pub fn focus_existing_studio_window() -> bool
// L335
pub fn is_halcyon_shell_running() -> bool
// L354
pub fn request_halcyon_shell_stop() -> bool
// L378
pub fn spawn_halcyon_shell_daemon( shell_exe: &Path, portable: bool, lock_immediately: bool, ) -> Result<u32, Win11Error>
// L409
pub fn spawn_halcyon_studio_app(studio_exe: &Path, portable: bool) -> Result<u32, Win11Error>
// L432
pub fn is_boot_task_registered() -> bool
```

### `crates/halcyon-win11/src/system_toggles.rs` (251 LOC)
```rust
// L13
pub fn is_desktop_icons_visible() -> bool
// L31
pub fn set_desktop_icons_visible(visible: bool) -> bool
// L53
pub fn open_windows_quick_setting_uri(slug: &str) -> bool
// L108
pub struct ScreenRecorderController {
  child: Option<Child>,
  started_at: Option<Instant>,
  active_output: Option<PathBuf>,
  last_saved_path: Option<PathBuf>,
  fps: u32,
}
// L125
pub fn new(fps: u32) -> Self
// L136
pub fn set_fps(&mut self, fps: u32)
// L142
pub const fn fps(&self) -> u32 {
  self.fps
}
// L148
pub fn is_recording(&mut self) -> bool
// L164
pub fn elapsed_secs(&self) -> u32
// L172
pub fn last_saved_path(&self) -> Option<&Path>
// L178
pub fn toggle_recording(&mut self, recordings_dir: &Path) -> bool
// L227
pub fn stop_recording(&mut self)
```

### `crates/halcyon-win11/src/touchpad.rs` (345 LOC)
```rust
// L9
pub enum TouchpadGesture {
  ThreeFingerTap,
  FourFingerTap,
  ThreeFingerSwipeHorizontal { delta: f32 },
  ThreeFingerSwipeUp,
  ThreeFingerSwipeDown,
  FourFingerSwipeDown,
}
// L20
pub struct TouchpadContactFrame {
  pub contact_count: u8,
  pub centroid_x: f32,
  pub centroid_y: f32,
}
// L31
pub struct TouchpadGestureRecognizer {
  active_since: Option<Instant>,
  max_contacts: u8,
  start_x: f32,
  start_y: f32,
  last_x: f32,
  last_y: f32,
  has_anchor: bool,
  emitted_swipe: bool,
}
// L51
pub const fn new() -> Self {
  Self {
  active_since: None,
  max_contacts: 0,
  start_x: 0.0,
  start_y: 0.0,
  last_x: 0.0,
  last_y: 0.0,
  has_anchor: false,
  emitted_swipe: false,
  }
}
// L65
pub fn push_frame( &mut self, frame: TouchpadContactFrame, now: Instant, ) -> Option<TouchpadGesture>
// L149
pub(crate) fn register_touchpad_raw_input(hwnd: windows_sys::Win32::Foundation::HWND) -> bool
// L166
pub(crate) fn process_wm_input( lparam: windows_sys::Win32::Foundation::LPARAM, recognizer: &mut TouchpadGestureRecognizer, ) -> Option<TouchpadGesture>
// L234
pub fn parse_ptp_hid_report_heuristic(report: &[u8]) -> Option<TouchpadContactFrame>
```

### `crates/halcyon-win11/src/windows_hello.rs` (324 LOC)
```rust
// L13
pub enum HelloAvailability {
  Available,
  DeviceNotPresent,
  NotConfiguredForUser,
  DisabledByPolicy,
  DeviceBusy,
  Unsupported,
}
// L25
pub const fn label(self) -> &'static str {
  match self {
  Self::Available => "Windows Hello Ready (PIN / Biometrics)",
  Self::DeviceNotPresent => "Windows Hello Hardware Not Present",
  Self::NotConfiguredForUser => "Windows Hello Not Configured",
  Self::DisabledByPolicy => "Windows Hello Disabled by Policy",
  Self::DeviceBusy => "Windows Hello Device Busy",
  Self::Unsupported => "Windows Hello Unavailable",
  }
}
// L39
pub enum HelloVerifyOutcome {
  Verified,
  Canceled,
  NotConfigured,
  RetriesExhausted,
  Failed(String),
}
// L49
pub enum SessionPowerOp {
  Sleep,
  Restart,
  Shutdown,
  LockNativeWorkstation,
}
// L57
pub struct WindowsHelloVerifier {
  verifying: Arc<AtomicBool>,
  outcome: Arc<Mutex<Option<HelloVerifyOutcome>>>,
}
// L71
pub fn new() -> Self
// L80
pub fn query_availability() -> HelloAvailability
// L127
pub fn is_verifying(&self) -> bool
// L133
pub fn request_verification(&self, prompt: &str) -> bool
// L159
pub fn poll_outcome(&self) -> Option<HelloVerifyOutcome>
// L210
pub fn query_user_idle_seconds() -> u32
// L239
pub fn query_system_uptime_compact() -> String
// L256
pub fn format_uptime_secs(total_secs: u64) -> String
// L270
pub fn execute_session_power_op(op: SessionPowerOp) -> bool
```

### `crates/halcyon-win11/src/wm_hooks.rs` (747 LOC)
```rust
// L17
pub enum WmOsEvent {
  WindowShown {
  hwnd_id: usize,
  },
  WindowDestroyed {
  hwnd_id: usize,
  },
  WindowForeground {
  hwnd_id: usize,
  },
  WindowMinimized {
  hwnd_id: usize,
  minimized: bool,
  },
  MoveSizeStart {
  hwnd_id: usize,
  ctrl_held: bool,
  },
  MoveSizeEnd {
  hwnd_id: usize,
  final_rect: PixelRect,
  ctrl_held: bool,
  },
}
// L44
pub struct WindowDetailedInfo {
  pub hwnd_id: usize,
  pub pid: u32,
  pub title: String,
  pub class_name: String,
  pub process_name: String,
  pub exe_path: Option<PathBuf>,
  pub rect: PixelRect,
  pub is_focused: bool,
  pub is_minimized: bool,
  pub is_maximized: bool,
  pub is_resizable: bool,
  pub is_dialog_or_popup: bool,
}
// L61
pub enum WindowControlOp {
  Focus,
  Minimize,
  MaximizeRestore,
  Close,
}
// L70
pub const fn rgb_to_colorref(r: u8, g: u8, b: u8) -> u32 {
  (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}
// L85
pub struct WmEventBridge {
  queue: Arc<Mutex<VecDeque<WmOsEvent>>>,
  thread_id: Arc<AtomicU32>,
  handle: Option<JoinHandle<()>>,
}
// L94
pub fn spawn() -> Self
// L118
pub fn drain_events(&self) -> Vec<WmOsEvent>
// L305
pub fn enumerate_detailed_windows( ignore_hwnd: usize, halcyon_cloaked_hwnds: &BTreeSet<usize>, ) -> Vec<WindowDetailedInfo>
// L360
pub fn inspect_manageable_window( hwnd_id: usize, ignore_hwnd: usize, allow_halcyon_cloaked: bool, ) -> Option<WindowDetailedInfo>
// L528
pub fn apply_window_geometries_batch(updates: &[(usize, PixelRect)]) -> usize
// L609
pub fn set_window_workspace_cloaked(hwnd_id: usize, cloaked: bool) -> bool
// L646
pub fn sync_window_dwm_chrome(hwnd_id: usize, border_colorref: Option<u32>, round_corners: bool)
// L692
pub fn perform_window_control(hwnd_id: usize, op: WindowControlOp) -> bool
```

### `crates/halcyon-win11/src/workarea.rs` (195 LOC)
```rust
// L9
pub struct PixelRect {
  pub left: i32,
  pub top: i32,
  pub right: i32,
  pub bottom: i32,
}
// L19
pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
  Self {
  left,
  top,
  right,
  bottom,
  }
}
// L30
pub const fn width(self) -> i32 {
  self.right - self.left
}
// L36
pub const fn height(self) -> i32 {
  self.bottom - self.top
}
// L42
pub fn inset(self, left: i32, top: i32, right: i32, bottom: i32) -> Self
// L58
pub struct MonitorInfo {
  pub device_name: String,
  pub bounds: PixelRect,
  pub work_area: PixelRect,
  pub is_primary: bool,
}
// L68
pub fn compute_halcyon_workarea( monitor: &MonitorInfo, frame: &FrameConfig, bar: &BarConfig, dpi_scale: f32, ) -> PixelRect
// L102
pub fn enumerate_monitors() -> Vec<MonitorInfo>
// L165
pub fn apply_primary_workarea(rect: PixelRect) -> bool
```
