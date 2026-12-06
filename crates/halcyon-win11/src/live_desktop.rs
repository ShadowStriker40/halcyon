//! Live Windows 11 desktop window enumeration, activation/minimize-all actions,
//! keyboard layout/lock indicators, and zero-allocation CPU/RAM/Disk hardware telemetry.

use serde::{Deserialize, Serialize};

use halcyon_services::TelemetrySnapshot;

use crate::workarea::PixelRect;

/// Snapshot of a visible top-level Windows 11 user application window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningWindowEntry {
    pub hwnd_id: usize,
    pub title: String,
    pub app_id: String,
    pub rect: PixelRect,
    pub is_focused: bool,
    pub is_minimized: bool,
}

/// Live keyboard layout code and Caps/Num lock status for Bar status widgets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyboardLockStatus {
    pub layout_code: String,
    pub caps_lock: bool,
    pub num_lock: bool,
}

impl Default for KeyboardLockStatus {
    fn default() -> Self {
        Self {
            layout_code: "EN".to_string(),
            caps_lock: false,
            num_lock: true,
        }
    }
}

/// Enumerates visible, non-cloaked top-level user windows on Windows 11 (excluding `ignore_hwnd`).
#[must_use]
pub fn enumerate_running_windows(ignore_hwnd: usize) -> Vec<RunningWindowEntry> {
    #[cfg(windows)]
    {
        use std::mem::{size_of, zeroed};
        use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, TRUE};
        use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GetForegroundWindow, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
            GetWindowTextW, IsIconic, IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
        };

        struct EnumCtx {
            ignore_hwnd: usize,
            foreground: usize,
            out: Vec<RunningWindowEntry>,
        }

        unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let ctx = &mut *(lparam as *mut EnumCtx);
            let hwnd_id = hwnd as usize;
            if hwnd_id == 0 || hwnd_id == ctx.ignore_hwnd {
                return TRUE;
            }
            if IsWindowVisible(hwnd) == 0 {
                return TRUE;
            }
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if (ex_style & WS_EX_TOOLWINDOW) != 0 {
                return TRUE;
            }
            let mut cloaked: u32 = 0;
            let hr = DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                (&mut cloaked as *mut u32).cast(),
                size_of::<u32>() as u32,
            );
            if hr >= 0 && cloaked != 0 {
                return TRUE;
            }
            let title_len = GetWindowTextLengthW(hwnd);
            if title_len <= 0 {
                return TRUE;
            }
            let mut buf = vec![0u16; (title_len as usize) + 1];
            let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if copied <= 0 {
                return TRUE;
            }
            let title = String::from_utf16_lossy(&buf[..copied as usize]);
            if title == "Program Manager" {
                return TRUE;
            }
            let mut r: RECT = zeroed();
            if GetWindowRect(hwnd, &mut r) == 0 {
                return TRUE;
            }
            let rect = PixelRect::new(r.left, r.top, r.right, r.bottom);
            let is_minimized = IsIconic(hwnd) != 0;
            let is_focused = hwnd_id == ctx.foreground;
            let app_id = derive_app_slug_from_title(&title);

            ctx.out.push(RunningWindowEntry {
                hwnd_id,
                title,
                app_id,
                rect,
                is_focused,
                is_minimized,
            });
            TRUE
        }

        // SAFETY: Queries current foreground HWND and synchronously populates `ctx.out` via `EnumWindows`.
        let foreground = unsafe { GetForegroundWindow() } as usize;
        let mut ctx = EnumCtx {
            ignore_hwnd,
            foreground,
            out: Vec::new(),
        };
        // SAFETY: `ctx` outlives the synchronous `EnumWindows` invocation.
        unsafe {
            EnumWindows(Some(enum_proc), (&mut ctx as *mut EnumCtx) as LPARAM);
        }
        ctx.out
    }

    #[cfg(not(windows))]
    {
        let _ = ignore_hwnd;
        Vec::new()
    }
}

/// Focuses `hwnd_id` (restoring it if minimized), or minimizes it if already focused.
pub fn activate_or_toggle_window(hwnd_id: usize) -> bool {
    if hwnd_id == 0 {
        return false;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, IsIconic, SetForegroundWindow, ShowWindow, SW_MINIMIZE, SW_RESTORE,
        };
        let hwnd = hwnd_id as HWND;
        // SAFETY: Standard Win32 window activation/restore/minimize sequence.
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd) != 0
            } else if GetForegroundWindow() == hwnd {
                ShowWindow(hwnd, SW_MINIMIZE);
                true
            } else {
                SetForegroundWindow(hwnd) != 0
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd_id;
        false
    }
}

/// Minimizes all visible user windows (powers the Bar `showDesktop` far-edge strip).
pub fn minimize_all_windows(ignore_hwnd: usize) -> usize {
    let windows = enumerate_running_windows(ignore_hwnd);
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_MINIMIZE};
        let mut count = 0usize;
        for w in windows {
            if !w.is_minimized {
                // SAFETY: Minimizes each discovered user application HWND cleanly.
                unsafe {
                    ShowWindow(w.hwnd_id as HWND, SW_MINIMIZE);
                }
                count += 1;
            }
        }
        count
    }
    #[cfg(not(windows))]
    {
        windows.len()
    }
}

/// Queries live Windows keyboard layout code (`EN`, `DE`, `FR`, `JA`, etc.) and Caps/Num lock LEDs.
#[must_use]
pub fn query_keyboard_lock_status() -> KeyboardLockStatus {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            GetKeyState, GetKeyboardLayout, VK_CAPITAL, VK_NUMLOCK,
        };
        // SAFETY: Read-only Win32 keyboard layout and toggle-key queries.
        let (hkl, caps, num) = unsafe {
            let hkl = GetKeyboardLayout(0) as usize;
            let caps = (GetKeyState(i32::from(VK_CAPITAL)) & 1) != 0;
            let num = (GetKeyState(i32::from(VK_NUMLOCK)) & 1) != 0;
            (hkl, caps, num)
        };
        let lang_id = (hkl & 0x03FF) as u16;
        let code = primary_lang_id_to_code(lang_id);
        KeyboardLockStatus {
            layout_code: code.to_string(),
            caps_lock: caps,
            num_lock: num,
        }
    }
    #[cfg(not(windows))]
    {
        KeyboardLockStatus::default()
    }
}

/// Maps a Win32 primary language identifier (`LANGID & 0x03FF`) to a concise 2-letter Bar badge.
#[must_use]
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

/// Stateful lightweight hardware telemetry sampler (`GetSystemTimes`, `GlobalMemoryStatusEx`,
/// `GetDiskFreeSpaceExW`, and `GetIfTable2` network throughput).
#[derive(Debug)]
pub struct SystemTelemetryPoller {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    prev_net_rx: u64,
    prev_net_tx: u64,
    prev_net_at: Option<std::time::Instant>,
    initialized: bool,
}

impl Default for SystemTelemetryPoller {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemTelemetryPoller {
    /// Creates a new telemetry poller.
    #[must_use]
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

    /// Samples live CPU, RAM, primary drive, and network throughput into a `TelemetrySnapshot`.
    pub fn sample(&mut self) -> TelemetrySnapshot {
        let cpu_percent = self.sample_cpu_percent();
        let (ram_used_bytes, ram_total_bytes) = sample_memory_bytes();
        let disk_used_percent = sample_system_disk_used_percent();
        let (net_rx_bytes_per_sec, net_tx_bytes_per_sec) = self.sample_network_bytes_per_sec();
        TelemetrySnapshot {
            cpu_percent,
            cpu_temp_c: None,
            gpu_percent: None,
            gpu_temp_c: None,
            ram_used_bytes,
            ram_total_bytes,
            disk_used_percent,
            net_rx_bytes_per_sec,
            net_tx_bytes_per_sec,
        }
    }

    fn sample_network_bytes_per_sec(&mut self) -> (u64, u64) {
        #[cfg(windows)]
        {
            use std::ptr::null_mut;
            use std::time::Instant;
            use windows_sys::Win32::NetworkManagement::IpHelper::{
                FreeMibTable, GetIfTable2, MIB_IF_TABLE2,
            };

            let mut table_ptr: *mut MIB_IF_TABLE2 = null_mut();
            // SAFETY: Allocates system interface table via `GetIfTable2` and frees it via `FreeMibTable`.
            let status = unsafe { GetIfTable2(&mut table_ptr) };
            if status != 0 || table_ptr.is_null() {
                return (0, 0);
            }

            let mut total_rx: u64 = 0;
            let mut total_tx: u64 = 0;
            // SAFETY: `table_ptr` is non-null from successful `GetIfTable2`; `NumEntries` rows follow `Table`.
            unsafe {
                let count = (*table_ptr).NumEntries as usize;
                let rows = std::slice::from_raw_parts((*table_ptr).Table.as_ptr(), count);
                for row in rows {
                    // Exclude software loopback (`IF_TYPE_SOFTWARE_LOOPBACK = 24`).
                    if row.Type != 24 {
                        total_rx = total_rx.saturating_add(row.InOctets);
                        total_tx = total_tx.saturating_add(row.OutOctets);
                    }
                }
                FreeMibTable(table_ptr as *const std::ffi::c_void);
            }

            let now = Instant::now();
            if let Some(prev_at) = self.prev_net_at {
                let dt = now.saturating_duration_since(prev_at).as_secs_f64();
                let rx_rate = if dt > 0.05 {
                    (total_rx.saturating_sub(self.prev_net_rx) as f64 / dt) as u64
                } else {
                    0
                };
                let tx_rate = if dt > 0.05 {
                    (total_tx.saturating_sub(self.prev_net_tx) as f64 / dt) as u64
                } else {
                    0
                };
                self.prev_net_rx = total_rx;
                self.prev_net_tx = total_tx;
                self.prev_net_at = Some(now);
                return (rx_rate, tx_rate);
            }

            self.prev_net_rx = total_rx;
            self.prev_net_tx = total_tx;
            self.prev_net_at = Some(now);
            (0, 0)
        }
        #[cfg(not(windows))]
        {
            let _ = (&self.prev_net_rx, &self.prev_net_tx, &self.prev_net_at);
            (0, 0)
        }
    }

    fn sample_cpu_percent(&mut self) -> f32 {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::FILETIME;
            use windows_sys::Win32::System::Threading::GetSystemTimes;

            let ft_to_u64 = |ft: FILETIME| -> u64 {
                (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime)
            };

            let mut idle = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            let mut kernel = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            let mut user = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            // SAFETY: Populates valid stack `FILETIME` structs via `GetSystemTimes`.
            let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
            if ok == 0 {
                return 0.0;
            }

            let cur_idle = ft_to_u64(idle);
            let cur_kernel = ft_to_u64(kernel);
            let cur_user = ft_to_u64(user);

            if !self.initialized {
                self.prev_idle = cur_idle;
                self.prev_kernel = cur_kernel;
                self.prev_user = cur_user;
                self.initialized = true;
                return 0.0;
            }

            let d_idle = cur_idle.saturating_sub(self.prev_idle);
            let d_kernel = cur_kernel.saturating_sub(self.prev_kernel);
            let d_user = cur_user.saturating_sub(self.prev_user);
            self.prev_idle = cur_idle;
            self.prev_kernel = cur_kernel;
            self.prev_user = cur_user;

            let total = d_kernel.saturating_add(d_user);
            if total == 0 {
                return 0.0;
            }
            let busy = total.saturating_sub(d_idle);
            ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
        }
        #[cfg(not(windows))]
        {
            let _ = (
                &self.prev_idle,
                &self.prev_kernel,
                &self.prev_user,
                &self.initialized,
            );
            0.0
        }
    }
}

fn sample_memory_bytes() -> (u64, u64) {
    #[cfg(windows)]
    {
        use std::mem::{size_of, zeroed};
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        // SAFETY: Zero-initialized `MEMORYSTATUSEX` with `dwLength` initialized to struct size.
        let mut mem: MEMORYSTATUSEX = unsafe { zeroed() };
        mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 {
            let total = mem.ullTotalPhys;
            let used = total.saturating_sub(mem.ullAvailPhys);
            return (used, total);
        }
        (0, 0)
    }
    #[cfg(not(windows))]
    {
        (0, 0)
    }
}

fn sample_system_disk_used_percent() -> f32 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let root: Vec<u16> = "C:\\\0".encode_utf16().collect();
        let mut free_avail: u64 = 0;
        let mut total_bytes: u64 = 0;
        let mut total_free: u64 = 0;
        // SAFETY: Valid UTF-16 drive root string and stack u64 output pointers.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                root.as_ptr(),
                &mut free_avail,
                &mut total_bytes,
                &mut total_free,
            )
        };
        if ok != 0 && total_bytes > 0 {
            let used = total_bytes.saturating_sub(total_free);
            return ((used as f64 / total_bytes as f64) * 100.0).clamp(0.0, 100.0) as f32;
        }
        0.0
    }
    #[cfg(not(windows))]
    {
        0.0
    }
}

fn derive_app_slug_from_title(title: &str) -> String {
    let tail = title.rsplit(['-', '—', '|']).next().unwrap_or(title).trim();
    tail.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}
