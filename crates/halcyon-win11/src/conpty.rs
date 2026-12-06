//! Interactive Windows 11 ConPTY (`CreatePseudoConsole`) developer terminal session
//! with a pure-Rust VT/ANSI SGR 16-color parser and scrollback line buffer.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use serde::{Deserialize, Serialize};

use crate::error::Win11Error;

/// Styled span of terminal text colored using `HalcyonPalette.terminal[0..16]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSpan {
    pub text: String,
    /// Optional 0..=15 ANSI foreground color slot (`None` = `palette.on_surface`).
    pub fg_ansi: Option<u8>,
    pub bold: bool,
}

/// Single logical row inside the terminal viewport / scrollback buffer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalLine {
    pub spans: Vec<TerminalSpan>,
}

/// Thread-safe snapshot rendered directly inside the Top Dashboard Terminal tab.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalGridSnapshot {
    pub lines: Vec<TerminalLine>,
    pub alive: bool,
    pub cols: u16,
    pub rows: u16,
}

/// Pure-Rust incremental VT100/ANSI CSI SGR parser feeding styled lines into a bounded scrollback buffer.
#[derive(Debug)]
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

impl AnsiTerminalBuffer {
    /// Creates a new ANSI terminal buffer holding up to `max_lines` rows.
    #[must_use]
    pub fn new(max_lines: usize) -> Self {
        let mut lines = VecDeque::with_capacity(max_lines.max(32));
        lines.push_back(TerminalLine::default());
        Self {
            max_lines: max_lines.max(32),
            lines,
            current_fg: None,
            current_bold: false,
            in_escape: false,
            in_csi: false,
            in_osc: false,
            csi_params: String::new(),
        }
    }

    /// Clears all lines and resets the buffer to a clean prompt line.
    pub fn clear(&mut self) {
        self.lines.clear();
        self.lines.push_back(TerminalLine::default());
    }

    /// Feeds raw UTF-8/VT bytes emitted by ConPTY into the styled line buffer.
    pub fn push_bytes(&mut self, bytes: &[u8]) {
        let text = String::from_utf8_lossy(bytes);
        for ch in text.chars() {
            if self.in_osc {
                if ch == '\x07' {
                    self.in_osc = false;
                } else if ch == '\x1b' {
                    self.in_osc = false;
                    self.in_escape = true;
                }
                continue;
            }
            if self.in_escape {
                self.in_escape = false;
                match ch {
                    '[' => {
                        self.in_csi = true;
                        self.csi_params.clear();
                    }
                    ']' => {
                        self.in_osc = true;
                    }
                    _ => {}
                }
                continue;
            }
            if self.in_csi {
                if ('@'..='~').contains(&ch) {
                    self.apply_csi(ch);
                    self.in_csi = false;
                    self.csi_params.clear();
                } else if self.csi_params.len() < 32 {
                    self.csi_params.push(ch);
                }
                continue;
            }

            match ch {
                '\x1b' => self.in_escape = true,
                '\n' => {
                    self.lines.push_back(TerminalLine::default());
                    while self.lines.len() > self.max_lines {
                        self.lines.pop_front();
                    }
                }
                '\r' => {
                    if let Some(last) = self.lines.back_mut() {
                        last.spans.clear();
                    }
                }
                '\x08' => {
                    if let Some(last) = self.lines.back_mut() {
                        if let Some(span) = last.spans.last_mut() {
                            span.text.pop();
                            if span.text.is_empty() {
                                last.spans.pop();
                            }
                        }
                    }
                }
                '\t' => self.push_visible_str("    "),
                c if !c.is_control() => self.push_visible_char(c),
                _ => {}
            }
        }
    }

    fn apply_csi(&mut self, final_byte: char) {
        match final_byte {
            'm' => {
                if self.csi_params.is_empty() {
                    self.current_fg = None;
                    self.current_bold = false;
                    return;
                }
                for part in self.csi_params.split(';') {
                    match part.parse::<u16>().unwrap_or(0) {
                        0 => {
                            self.current_fg = None;
                            self.current_bold = false;
                        }
                        1 => self.current_bold = true,
                        22 => self.current_bold = false,
                        30..=37 => {
                            let idx = (part.parse::<u8>().unwrap_or(30) - 30)
                                + if self.current_bold { 8 } else { 0 };
                            self.current_fg = Some(idx.min(15));
                        }
                        39 => self.current_fg = None,
                        90..=97 => {
                            let idx = (part.parse::<u8>().unwrap_or(90) - 90) + 8;
                            self.current_fg = Some(idx.min(15));
                        }
                        _ => {}
                    }
                }
            }
            'J' => {
                if self.csi_params == "2" || self.csi_params == "3" {
                    self.clear();
                }
            }
            'K' => {
                if let Some(last) = self.lines.back_mut() {
                    last.spans.clear();
                }
            }
            _ => {}
        }
    }

    fn push_visible_str(&mut self, s: &str) {
        for c in s.chars() {
            self.push_visible_char(c);
        }
    }

    fn push_visible_char(&mut self, ch: char) {
        let Some(line) = self.lines.back_mut() else {
            return;
        };
        if let Some(span) = line.spans.last_mut() {
            if span.fg_ansi == self.current_fg && span.bold == self.current_bold {
                span.text.push(ch);
                return;
            }
        }
        line.spans.push(TerminalSpan {
            text: ch.to_string(),
            fg_ansi: self.current_fg,
            bold: self.current_bold,
        });
    }

    /// Returns the last `max_rows` visible lines for rendering.
    #[must_use]
    pub fn tail_lines(&self, max_rows: usize) -> Vec<TerminalLine> {
        let skip = self.lines.len().saturating_sub(max_rows);
        self.lines.iter().skip(skip).cloned().collect()
    }
}

/// Live interactive Windows ConPTY developer terminal session.
pub struct ConPtyTerminalSession {
    buffer: Arc<Mutex<AnsiTerminalBuffer>>,
    alive: Arc<AtomicBool>,
    cols: u16,
    rows: u16,
    #[cfg(windows)]
    write_pipe_raw: usize,
    #[cfg(windows)]
    hpc_raw: usize,
    #[cfg(windows)]
    process_handle_raw: usize,
    #[cfg(windows)]
    reader_handle: Option<JoinHandle<()>>,
}

impl ConPtyTerminalSession {
    /// Spawns a real Windows ConPTY shell (e.g., `powershell.exe -NoLogo`) of `cols × rows`.
    pub fn spawn(shell_command: &str, cols: u16, rows: u16) -> Result<Self, Win11Error> {
        let cols = cols.clamp(40, 240);
        let rows = rows.clamp(10, 80);
        let buffer = Arc::new(Mutex::new(AnsiTerminalBuffer::new(400)));
        let alive = Arc::new(AtomicBool::new(true));

        #[cfg(windows)]
        {
            spawn_windows_conpty(shell_command, cols, rows, buffer, alive)
        }

        #[cfg(not(windows))]
        {
            if let Ok(mut b) = buffer.lock() {
                b.push_bytes(
                    format!("Halcyon ConPTY ready ({shell_command}) — Windows host required for live PTY.\n")
                        .as_bytes(),
                );
            }
            Ok(Self {
                buffer,
                alive,
                cols,
                rows,
            })
        }
    }

    /// Sends UTF-8 input bytes (typed commands, `\r`, `\x03` Ctrl+C) to the live ConPTY shell.
    pub fn send_input(&self, input: &str) -> bool {
        if input.is_empty() {
            return true;
        }
        #[cfg(windows)]
        {
            use std::ptr::null_mut;
            use windows_sys::Win32::Foundation::HANDLE;
            use windows_sys::Win32::Storage::FileSystem::WriteFile;

            if self.write_pipe_raw == 0 || !self.alive.load(Ordering::Relaxed) {
                return false;
            }
            let bytes = input.as_bytes();
            let mut written: u32 = 0;
            // SAFETY: Writes valid UTF-8 input slice to open anonymous pipe handle attached to ConPTY input.
            unsafe {
                WriteFile(
                    self.write_pipe_raw as HANDLE,
                    bytes.as_ptr().cast(),
                    bytes.len() as u32,
                    &mut written,
                    null_mut(),
                ) != 0
            }
        }
        #[cfg(not(windows))]
        {
            if let Ok(mut b) = self.buffer.lock() {
                b.push_bytes(input.as_bytes());
            }
            true
        }
    }

    /// Sends `Ctrl+C` (`0x03`) interrupt to the active foreground command inside ConPTY.
    pub fn send_ctrl_c(&self) -> bool {
        self.send_input("\x03")
    }

    /// Clears the visible terminal scrollback buffer.
    pub fn clear_buffer(&self) {
        if let Ok(mut b) = self.buffer.lock() {
            b.clear();
        }
    }

    /// Resizes the active ConPTY grid dimensions.
    pub fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.clamp(40, 240);
        let rows = rows.clamp(10, 80);
        self.cols = cols;
        self.rows = rows;
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Console::{ResizePseudoConsole, COORD, HPCON};
            if self.hpc_raw != 0 {
                let coord = COORD {
                    X: cols as i16,
                    Y: rows as i16,
                };
                // SAFETY: Resizes valid `HPCON` pseudo-console handle to clamped character grid dimensions.
                unsafe {
                    let _ = ResizePseudoConsole(self.hpc_raw as HPCON, coord);
                }
            }
        }
    }

    /// Captures the trailing visible rows for immediate DX12 rendering.
    #[must_use]
    pub fn snapshot(&self, max_rows: usize) -> TerminalGridSnapshot {
        let lines = self
            .buffer
            .lock()
            .map(|b| b.tail_lines(max_rows))
            .unwrap_or_default();
        TerminalGridSnapshot {
            lines,
            alive: self.alive.load(Ordering::Relaxed),
            cols: self.cols,
            rows: self.rows,
        }
    }
}

impl Drop for ConPtyTerminalSession {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::SeqCst);
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
            use windows_sys::Win32::System::Console::{ClosePseudoConsole, HPCON};
            use windows_sys::Win32::System::Threading::TerminateProcess;

            // SAFETY: Cleanly closes ConPTY, terminates child process, and closes owned Win32 handles.
            unsafe {
                if self.write_pipe_raw != 0 {
                    CloseHandle(self.write_pipe_raw as HANDLE);
                    self.write_pipe_raw = 0;
                }
                if self.hpc_raw != 0 {
                    ClosePseudoConsole(self.hpc_raw as HPCON);
                    self.hpc_raw = 0;
                }
                if self.process_handle_raw != 0 {
                    TerminateProcess(self.process_handle_raw as HANDLE, 0);
                    CloseHandle(self.process_handle_raw as HANDLE);
                    self.process_handle_raw = 0;
                }
            }
            if let Some(h) = self.reader_handle.take() {
                let _ = h.join();
            }
        }
    }
}

#[cfg(windows)]
fn spawn_windows_conpty(
    shell_command: &str,
    cols: u16,
    rows: u16,
    buffer: Arc<Mutex<AnsiTerminalBuffer>>,
    alive: Arc<AtomicBool>,
) -> Result<ConPtyTerminalSession, Win11Error> {
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Storage::FileSystem::ReadFile;
    use windows_sys::Win32::System::Console::{
        ClosePseudoConsole, CreatePseudoConsole, COORD, HPCON,
    };
    use windows_sys::Win32::System::Pipes::CreatePipe;
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, DeleteProcThreadAttributeList, InitializeProcThreadAttributeList,
        UpdateProcThreadAttribute, EXTENDED_STARTUPINFO_PRESENT, LPPROC_THREAD_ATTRIBUTE_LIST,
        PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, STARTUPINFOEXW,
    };

    let mut pty_in_read: HANDLE = null_mut();
    let mut pty_in_write: HANDLE = null_mut();
    let mut pty_out_read: HANDLE = null_mut();
    let mut pty_out_write: HANDLE = null_mut();

    // SAFETY: Creates two anonymous pipes for ConPTY stdin/stdout communication.
    unsafe {
        if CreatePipe(&mut pty_in_read, &mut pty_in_write, null_mut(), 0) == 0 {
            return Err(Win11Error::Win32 {
                api: "CreatePipe(conpty_in)",
                code: 1,
            });
        }
        if CreatePipe(&mut pty_out_read, &mut pty_out_write, null_mut(), 0) == 0 {
            CloseHandle(pty_in_read);
            CloseHandle(pty_in_write);
            return Err(Win11Error::Win32 {
                api: "CreatePipe(conpty_out)",
                code: 1,
            });
        }
    }

    let size = COORD {
        X: cols as i16,
        Y: rows as i16,
    };
    let mut hpc: HPCON = null_mut();

    // SAFETY: Creates Windows Pseudo Console attached to the child ends of our pipes.
    let hr = unsafe { CreatePseudoConsole(size, pty_in_read, pty_out_write, 0, &mut hpc) };
    // Child pipe ends are duplicated inside ConPTY and can be closed immediately in parent.
    // SAFETY: Closes duplicated pipe handles after `CreatePseudoConsole`.
    unsafe {
        CloseHandle(pty_in_read);
        CloseHandle(pty_out_write);
    }
    if hr != 0 || hpc.is_null() {
        // SAFETY: Closes parent pipe handles on failure.
        unsafe {
            CloseHandle(pty_in_write);
            CloseHandle(pty_out_read);
        }
        return Err(Win11Error::Win32 {
            api: "CreatePseudoConsole",
            code: hr as u32,
        });
    }

    let mut attr_size: usize = 0;
    // SAFETY: Queries required byte size for a 1-attribute process thread attribute list.
    unsafe {
        InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut attr_size);
    }
    let mut attr_storage = vec![0u8; attr_size.max(64)];
    let attr_list: LPPROC_THREAD_ATTRIBUTE_LIST = attr_storage.as_mut_ptr().cast();

    // SAFETY: Initializes attribute list, attaches `HPCON` value (per Microsoft ConPTY spec, pass `hpc as *mut c_void`
    // directly with `size_of::<HPCON>()`, NOT `&hpc`), and spawns the shell via `CreateProcessW`.
    let spawn_res = unsafe {
        if InitializeProcThreadAttributeList(attr_list, 1, 0, &mut attr_size) == 0 {
            ClosePseudoConsole(hpc);
            CloseHandle(pty_in_write);
            CloseHandle(pty_out_read);
            return Err(Win11Error::Win32 {
                api: "InitializeProcThreadAttributeList",
                code: 1,
            });
        }

        let updated = UpdateProcThreadAttribute(
            attr_list,
            0,
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
            hpc as *const c_void,
            size_of::<HPCON>(),
            null_mut(),
            null_mut(),
        );
        if updated == 0 {
            DeleteProcThreadAttributeList(attr_list);
            ClosePseudoConsole(hpc);
            CloseHandle(pty_in_write);
            CloseHandle(pty_out_read);
            return Err(Win11Error::Win32 {
                api: "UpdateProcThreadAttribute(PSEUDOCONSOLE)",
                code: 1,
            });
        }

        let mut siex: STARTUPINFOEXW = zeroed();
        siex.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        siex.lpAttributeList = attr_list;

        let mut pi: PROCESS_INFORMATION = zeroed();
        let effective_cmd = if shell_command.trim().is_empty() {
            "powershell.exe -NoLogo"
        } else {
            shell_command
        };
        let mut cmd_wide: Vec<u16> = effective_cmd
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        let ok = CreateProcessW(
            null_mut(),
            cmd_wide.as_mut_ptr(),
            null_mut(),
            null_mut(),
            0,
            EXTENDED_STARTUPINFO_PRESENT,
            null_mut(),
            null_mut(),
            &siex.StartupInfo,
            &mut pi,
        );

        DeleteProcThreadAttributeList(attr_list);
        if ok == 0 {
            ClosePseudoConsole(hpc);
            CloseHandle(pty_in_write);
            CloseHandle(pty_out_read);
            Err(Win11Error::Win32 {
                api: "CreateProcessW(ConPTY)",
                code: 1,
            })
        } else {
            CloseHandle(pi.hThread);
            Ok(pi.hProcess as usize)
        }
    };

    let process_handle_raw = spawn_res?;
    let read_pipe_raw = pty_out_read as usize;
    let buf_bg = Arc::clone(&buffer);
    let alive_bg = Arc::clone(&alive);

    let reader_handle = Some(thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        loop {
            let mut bytes_read: u32 = 0;
            // SAFETY: Reads stdout bytes from owned anonymous pipe until EOF or shutdown.
            let ok = unsafe {
                ReadFile(
                    read_pipe_raw as HANDLE,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut bytes_read,
                    null_mut(),
                )
            };
            if ok == 0 || bytes_read == 0 {
                break;
            }
            if let Ok(mut b) = buf_bg.lock() {
                b.push_bytes(&chunk[..bytes_read as usize]);
            }
        }
        alive_bg.store(false, Ordering::SeqCst);
        // SAFETY: Closes reader end of stdout pipe when child exits.
        unsafe {
            CloseHandle(read_pipe_raw as HANDLE);
        }
    }));

    Ok(ConPtyTerminalSession {
        buffer,
        alive,
        cols,
        rows,
        write_pipe_raw: pty_in_write as usize,
        hpc_raw: hpc as usize,
        process_handle_raw,
        reader_handle,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn ansi_buffer_parses_16_color_sgr_and_clears_cleanly() {
        let mut buf = AnsiTerminalBuffer::new(64);
        buf.push_bytes(b"\x1b[1;32mhalcyon\x1b[0m > cargo test\n");
        buf.push_bytes(b"\x1b[36mok\x1b[0m\n");
        let lines = buf.tail_lines(10);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].spans[0].text, "halcyon");
        assert_eq!(lines[0].spans[0].fg_ansi, Some(10)); // bold + 32 -> bright green (10)
        assert!(lines[0].spans[0].bold);
        assert_eq!(lines[1].spans[0].fg_ansi, Some(6)); // cyan

        buf.push_bytes(b"\x1b[2Jclean");
        let cleared = buf.tail_lines(10);
        assert_eq!(cleared.len(), 1);
        assert_eq!(cleared[0].spans[0].text, "clean");
    }
}
