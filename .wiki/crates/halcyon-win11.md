---
title: "halcyon-win11 API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-win11
files: 11
loc: 2284
---

# `halcyon-win11` — Public API & Symbol Card

> Safe Rust Win32/WinRT OS integration: Deep Cloak, Pure Shell, SHAppBarMessage workareas, HIGH_PRIORITY_CLASS boot, RestoreJournal, and Ctrl+Shift+Alt+R Panic Watchdog
> **Internal Dependencies:** [[halcyon-config]], [[halcyon-gpu]], [[halcyon-services]], [[halcyon-ui]]
> **External Dependencies:** `chrono`, `serde`, `serde_json`, `tempfile`, `thiserror`, `tracing`, `wgpu`, `windows-sys`
> **Size:** 11 files, 2284 LOC | Back to [[CODE_GRAPH]] & [[index]]

## File & Public Symbol Inventory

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

### `crates/halcyon-win11/src/keepawake.rs` (133 LOC)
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
// L66
pub fn disable(&mut self)
// L76
pub fn toggle(&mut self, now: Instant) -> bool
// L86
pub fn tick(&mut self, now: Instant) -> bool
// L96
pub fn remaining(&self, now: Instant) -> Option<Duration>
```

### `crates/halcyon-win11/src/lib.rs` (161 LOC)
```rust
// L7
pub mod error;
// L8
pub mod keepawake;
// L9
pub mod live_desktop;
// L10
pub mod overlay_window;
// L11
pub mod panic_hotkey;
// L12
pub mod power_game;
// L13
pub mod priority_boot;
// L14
pub mod restore_journal;
// L15
pub mod shell_cloak;
// L16
pub mod workarea;
```

### `crates/halcyon-win11/src/live_desktop.rs` (409 LOC)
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
// L248
pub struct SystemTelemetryPoller {
  prev_idle: u64,
  prev_kernel: u64,
  prev_user: u64,
  initialized: bool,
}
// L258
pub const fn new() -> Self {
  Self {
  prev_idle: 0,
  prev_kernel: 0,
  prev_user: 0,
  initialized: false,
  }
}
// L268
pub fn sample(&mut self) -> TelemetrySnapshot
```

### `crates/halcyon-win11/src/overlay_window.rs` (496 LOC)
```rust
// L22
pub enum PointerButton {
  Left,
  Right,
  Middle,
}
// L30
pub struct ModifiersState {
  pub ctrl: bool,
  pub shift: bool,
  pub alt: bool,
  pub win: bool,
}
// L39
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
  DpiScaleChanged {
  scale: f32,
  new_bounds: PixelRect,
  },
  DisplayTopologyChanged,
}
// L77
pub struct OverlayWindow {
  hwnd_raw: usize,
  hinstance_raw: usize,
  bounds: Arc<RwLock<PixelRect>>,
  dpi_scale: Arc<RwLock<f32>>,
  hit_scene: Arc<RwLock<LiquidHitScene>>,
  events: Arc<Mutex<VecDeque<ShellInputEvent>>>,
  ctx_ptr: usize,
}
// L97
pub fn create( bounds: PixelRect, initial_scene: LiquidHitScene, ) -> Result<Arc<Self>, Win11Error>
// L125
pub fn update_hit_scene(&self, scene: LiquidHitScene)
// L133
pub fn test_local_hit(&self, x: f32, y: f32) -> bool
// L141
pub fn pump_events(&self) -> Vec<ShellInputEvent>
// L167
pub fn bounds(&self) -> PixelRect
// L173
pub fn dpi_scale(&self) -> f32
// L179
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

### `crates/halcyon-win11/src/priority_boot.rs` (144 LOC)
```rust
// L10
pub const BOOT_TASK_NAME: &str = "HalcyonDesktopShellBoot";
// L14
pub fn configure_fast_boot_process(high_priority: bool) -> Result<(), Win11Error>
// L45
pub fn generate_boot_task_xml(shell_exe: &Path, args: &str) -> String
// L87
pub fn register_boot_task(shell_exe: &Path, args: &str) -> Result<(), Win11Error>
// L126
pub fn unregister_boot_task() -> Result<(), Win11Error>
```

### `crates/halcyon-win11/src/restore_journal.rs` (138 LOC)
```rust
// L20
pub struct SavedMonitorWorkArea {
  pub device_name: String,
  pub original_work_area: PixelRect,
}
// L27
pub struct RestoreJournalState {
  pub active_session: bool,
  pub takeover_mode: ShellTakeoverMode,
  pub started_at: DateTime<Utc>,
  pub primary_taskbar_was_visible: bool,
  pub secondary_taskbars_cloaked: usize,
  pub original_winlogon_shell: Option<String>,
  pub modified_winlogon_shell: bool,
  pub saved_workareas: Vec<SavedMonitorWorkArea>,
}
// L63
pub struct RestoreJournal {
  path: PathBuf,
}
// L70
pub fn new(path: PathBuf) -> Self
// L76
pub fn path(&self) -> &Path
// L81
pub fn load(&self) -> Result<Option<RestoreJournalState>, Win11Error>
// L94
pub fn record(&self, state: &RestoreJournalState) -> Result<(), Win11Error>
// L122
pub fn needs_crash_recovery(&self) -> Result<bool, Win11Error>
// L127
pub fn mark_restored(&self) -> Result<(), Win11Error>
```

### `crates/halcyon-win11/src/shell_cloak.rs` (339 LOC)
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
// L102
pub fn launch_file_explorer_window() -> Result<(), Win11Error>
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
