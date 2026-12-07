//! High-priority process elevation, Per-Monitor-V2 DPI awareness, and zero-delay LogonTrigger boot task.

use std::path::Path;

use tracing::info;

use crate::error::Win11Error;

/// Scheduled Task identifier registered for instant boot launch.
pub const BOOT_TASK_NAME: &str = "HalcyonDesktopShellBoot";

/// Elevates the current process to `HIGH_PRIORITY_CLASS` and enables Per-Monitor-V2 DPI awareness
/// so Halcyon renders razor-sharp immediately upon login with minimal boot latency.
pub fn configure_fast_boot_process(high_priority: bool) -> Result<(), Win11Error> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, SetPriorityClass, HIGH_PRIORITY_CLASS,
        };
        use windows_sys::Win32::UI::HiDpi::{
            SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };

        // SAFETY: Setting process-wide DPI awareness and process priority class on the current process handle.
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            if high_priority {
                let ok = SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS);
                if ok == 0 {
                    return Err(Win11Error::Win32 {
                        api: "SetPriorityClass(HIGH_PRIORITY_CLASS)",
                        code: 1,
                    });
                }
            }
        }
    }
    info!(
        high_priority,
        "configured Halcyon process priority and Per-Monitor-V2 DPI"
    );
    Ok(())
}

/// Generates a Windows Task Scheduler v1.2 XML definition for instant `LogonTrigger` startup
/// at `HighestAvailable` privilege level and Priority 4 (Above Normal/High) with zero battery block.
#[must_use]
pub fn generate_boot_task_xml(shell_exe: &Path, args: &str) -> String {
    let exe_escaped = escape_xml(&shell_exe.to_string_lossy());
    let args_escaped = escape_xml(args);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>ShadowStriker40</Author>
    <Description>Launches Halcyon Desktop Shell immediately at Windows 11 logon at high priority.</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe_escaped}</Command>
      <Arguments>{args_escaped}</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

/// Registers the `HalcyonDesktopShellBoot` logon task via `schtasks.exe`.
pub fn register_boot_task(shell_exe: &Path, args: &str) -> Result<(), Win11Error> {
    if !shell_exe.is_file() {
        return Err(Win11Error::MissingShellExecutable(shell_exe.to_path_buf()));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let xml = generate_boot_task_xml(shell_exe, args);
        let xml_path = std::env::temp_dir().join("halcyon-boot-task.xml");
        std::fs::write(&xml_path, xml).map_err(|source| Win11Error::JournalIo {
            path: xml_path.clone(),
            source,
        })?;
        let output = std::process::Command::new("schtasks.exe")
            .args([
                "/Create",
                "/TN",
                BOOT_TASK_NAME,
                "/XML",
                &xml_path.to_string_lossy(),
                "/F",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|err| Win11Error::CommandFailed {
                program: "schtasks.exe".to_string(),
                detail: err.to_string(),
            })?;
        let _ = std::fs::remove_file(&xml_path);
        if !output.status.success() {
            return Err(Win11Error::CommandFailed {
                program: "schtasks.exe".to_string(),
                detail: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }
    }
    let _ = args;
    Ok(())
}

/// Removes the `HalcyonDesktopShellBoot` scheduled task cleanly during uninstall/disable.
pub fn unregister_boot_task() -> Result<(), Win11Error> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("schtasks.exe")
            .args(["/Delete", "/TN", BOOT_TASK_NAME, "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    Ok(())
}

fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
