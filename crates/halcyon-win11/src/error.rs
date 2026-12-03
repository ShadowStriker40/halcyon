//! Typed Windows 11 platform errors for `halcyon-win11`.

use std::path::PathBuf;
use thiserror::Error;

/// Errors raised during Windows shell cloaking, registry updates, workarea reservation, or restoration.
#[derive(Debug, Error)]
pub enum Win11Error {
    /// Failed to read or write the crash-safe restoration journal.
    #[error("restore journal I/O error at {path}: {source}")]
    JournalIo {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// Failed to serialize or deserialize `restore-journal.json`.
    #[error("restore journal JSON error: {0}")]
    JournalJson(#[from] serde_json::Error),

    /// Safety guard refused to write `Winlogon\Shell` because the target executable is missing.
    #[error("refused Pure Shell registration: executable does not exist at {0}")]
    MissingShellExecutable(PathBuf),

    /// A Win32 API returned a failure status code.
    #[error("Win32 API `{api}` failed with error code {code}")]
    Win32 { api: &'static str, code: u32 },

    /// Failed to spawn or manage a helper process (e.g., `schtasks.exe` or `explorer.exe`).
    #[error("helper command `{program}` failed: {detail}")]
    CommandFailed { program: String, detail: String },
}
