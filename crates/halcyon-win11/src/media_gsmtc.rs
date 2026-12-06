//! Live Windows 11 Global System Media Transport Controls (GSMTC) metadata & transport bridge.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use halcyon_services::MediaSessionSnapshot;
use serde::{Deserialize, Serialize};

/// Transport action dispatched to the active Windows 11 GSMTC media player (Spotify, Browser, VLC, etc.).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaTransportCommand {
    PlayPause,
    Next,
    Previous,
}

/// Thread-safe handle polling Windows 11 GSMTC sessions without blocking the DX12 UI loop.
pub struct GsmtcMediaBridge {
    latest: Arc<RwLock<Option<MediaSessionSnapshot>>>,
    commands: Arc<Mutex<VecDeque<MediaTransportCommand>>>,
    running: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl GsmtcMediaBridge {
    /// Spawns the background WinRT GSMTC polling and command thread.
    #[must_use]
    pub fn spawn() -> Self {
        let latest = Arc::new(RwLock::new(None));
        let commands = Arc::new(Mutex::new(VecDeque::new()));
        let running = Arc::new(AtomicBool::new(true));

        let l = Arc::clone(&latest);
        let c = Arc::clone(&commands);
        let r = Arc::clone(&running);

        let handle = Some(thread::spawn(move || {
            run_gsmtc_worker(l, c, r);
        }));

        Self {
            latest,
            commands,
            running,
            handle,
        }
    }

    /// Returns the latest active media session snapshot, if any player is active.
    #[must_use]
    pub fn snapshot(&self) -> Option<MediaSessionSnapshot> {
        self.latest.read().ok().and_then(|g| g.clone())
    }

    /// Queues a Play/Pause, Next, or Previous transport command for the active Windows media session.
    pub fn send_command(&self, cmd: MediaTransportCommand) {
        if let Ok(mut q) = self.commands.lock() {
            q.push_back(cmd);
        }
    }
}

impl Drop for GsmtcMediaBridge {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn run_gsmtc_worker(
    latest: Arc<RwLock<Option<MediaSessionSnapshot>>>,
    commands: Arc<Mutex<VecDeque<MediaTransportCommand>>>,
    running: Arc<AtomicBool>,
) {
    #[cfg(windows)]
    {
        use windows::Media::Control::{
            GlobalSystemMediaTransportControlsSessionManager,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus,
        };
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

        // SAFETY: Initializes COM MTA for WinRT GSMTC APIs on this dedicated worker thread.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let should_uninit = hr.is_ok();

        let mut manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .ok()
            .and_then(|op| op.get().ok());

        while running.load(Ordering::SeqCst) {
            if manager.is_none() {
                manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                    .ok()
                    .and_then(|op| op.get().ok());
            }

            let pending: Vec<MediaTransportCommand> = commands
                .lock()
                .map(|mut q| q.drain(..).collect())
                .unwrap_or_default();

            if let Some(mgr) = &manager {
                if let Ok(session) = mgr.GetCurrentSession() {
                    for cmd in pending {
                        let _ = match cmd {
                            MediaTransportCommand::PlayPause => {
                                session.TryTogglePlayPauseAsync().and_then(|op| op.get())
                            }
                            MediaTransportCommand::Next => {
                                session.TrySkipNextAsync().and_then(|op| op.get())
                            }
                            MediaTransportCommand::Previous => {
                                session.TrySkipPreviousAsync().and_then(|op| op.get())
                            }
                        };
                    }

                    let app_id = session
                        .SourceAppUserModelId()
                        .map(|h| h.to_string())
                        .unwrap_or_default();
                    let props = session
                        .TryGetMediaPropertiesAsync()
                        .ok()
                        .and_then(|op| op.get().ok());
                    let is_playing = session
                        .GetPlaybackInfo()
                        .and_then(|info| info.PlaybackStatus())
                        .map(|st| {
                            st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
                        })
                        .unwrap_or(false);
                    let (position_secs, duration_secs) = session
                        .GetTimelineProperties()
                        .ok()
                        .map(|tl| {
                            let pos = tl
                                .Position()
                                .map(|ts| (ts.Duration as f64 / 10_000_000.0).max(0.0))
                                .unwrap_or(0.0);
                            let dur = tl
                                .EndTime()
                                .map(|ts| (ts.Duration as f64 / 10_000_000.0).max(0.0))
                                .unwrap_or(0.0);
                            (pos, dur)
                        })
                        .unwrap_or((0.0, 0.0));

                    let snap = props.map(|p| MediaSessionSnapshot {
                        app_id,
                        title: p.Title().map(|s| s.to_string()).unwrap_or_default(),
                        artist: p.Artist().map(|s| s.to_string()).unwrap_or_default(),
                        album: p.AlbumTitle().map(|s| s.to_string()).unwrap_or_default(),
                        is_playing,
                        position_secs,
                        duration_secs,
                    });

                    if let Ok(mut guard) = latest.write() {
                        *guard = snap.filter(|s| !s.title.is_empty());
                    }
                } else if let Ok(mut guard) = latest.write() {
                    *guard = None;
                }
            }

            thread::sleep(Duration::from_millis(450));
        }

        drop(manager);
        if should_uninit {
            // SAFETY: Balances `CoInitializeEx` after dropping WinRT objects.
            unsafe {
                CoUninitialize();
            }
        }
    }

    #[cfg(not(windows))]
    {
        while running.load(Ordering::SeqCst) {
            if let Ok(mut q) = commands.lock() {
                q.clear();
            }
            let _ = &latest;
            thread::sleep(Duration::from_millis(250));
        }
    }
}
