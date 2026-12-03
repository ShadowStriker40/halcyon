---
title: "halcyon-win11 API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-win11
files: 8
loc: 1211
---

# `halcyon-win11` — Public API & Symbol Card

> Safe Rust Win32/WinRT OS integration: Deep Cloak, Pure Shell, SHAppBarMessage workareas, HIGH_PRIORITY_CLASS boot, RestoreJournal, and Ctrl+Shift+Alt+R Panic Watchdog
> **Internal Dependencies:** [[halcyon-config]], [[halcyon-gpu]]
> **External Dependencies:** `chrono`, `serde`, `serde_json`, `tempfile`, `thiserror`, `tracing`, `windows-sys`
> **Size:** 8 files, 1211 LOC | Back to [[CODE_GRAPH]] & [[index]]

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

### `crates/halcyon-win11/src/lib.rs` (124 LOC)
```rust
// L7
pub mod error;
// L8
pub mod panic_hotkey;
// L9
pub mod power_game;
// L10
pub mod priority_boot;
// L11
pub mod restore_journal;
// L12
pub mod shell_cloak;
// L13
pub mod workarea;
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

### `crates/halcyon-win11/src/shell_cloak.rs` (341 LOC)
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
// L104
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
