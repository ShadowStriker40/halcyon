//! Live Windows 11 Toast Notification bridge via WinRT `UserNotificationListener`.
//!
//! Gracefully degrades when Windows Notification Access permission has not yet been granted,
//! and merges Halcyon shell notifications (Timers, Quick Share offers, AI events) seamlessly.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use halcyon_services::ShellNotification;

/// Current Windows Notification Listener permission state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationAccessState {
    Unknown,
    Allowed,
    Denied,
    Unsupported,
}

enum NotificationCmd {
    Dismiss(u32),
    ClearAll,
    RequestAccess,
}

/// Thread-safe bridge combining live Windows 11 toast notifications with local Halcyon shell alerts.
pub struct WinRtNotificationBridge {
    os_items: Arc<RwLock<Vec<ShellNotification>>>,
    local_items: Arc<RwLock<Vec<ShellNotification>>>,
    access: Arc<RwLock<NotificationAccessState>>,
    commands: Arc<Mutex<VecDeque<NotificationCmd>>>,
    next_local_id: AtomicU32,
    running: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl WinRtNotificationBridge {
    /// Spawns the background COM MTA WinRT notification polling thread.
    #[must_use]
    pub fn spawn() -> Self {
        let os_items = Arc::new(RwLock::new(Vec::new()));
        let local_items = Arc::new(RwLock::new(Vec::new()));
        let access = Arc::new(RwLock::new(NotificationAccessState::Unknown));
        let commands = Arc::new(Mutex::new(VecDeque::new()));
        let running = Arc::new(AtomicBool::new(true));

        let oi = Arc::clone(&os_items);
        let acc = Arc::clone(&access);
        let cmds = Arc::clone(&commands);
        let run = Arc::clone(&running);

        let handle = Some(thread::spawn(move || {
            run_winrt_notifications_worker(oi, acc, cmds, run);
        }));

        Self {
            os_items,
            local_items,
            access,
            commands,
            next_local_id: AtomicU32::new(900_000),
            running,
            handle,
        }
    }

    /// Returns current Windows `UserNotificationListener` permission status.
    #[must_use]
    pub fn access_state(&self) -> NotificationAccessState {
        self.access
            .read()
            .map(|g| *g)
            .unwrap_or(NotificationAccessState::Unknown)
    }

    /// Returns combined list of active OS + Halcyon shell notifications (newest first).
    #[must_use]
    pub fn notifications(&self) -> Vec<ShellNotification> {
        let mut combined = Vec::new();
        if let Ok(local) = self.local_items.read() {
            combined.extend(local.iter().cloned());
        }
        if let Ok(os) = self.os_items.read() {
            combined.extend(os.iter().cloned());
        }
        combined.sort_by_key(|n| std::cmp::Reverse(n.received_at));
        combined
    }

    /// Returns total unread notification count.
    #[must_use]
    pub fn unread_count(&self) -> u32 {
        let local = self.local_items.read().map(|g| g.len()).unwrap_or(0);
        let os = self.os_items.read().map(|g| g.len()).unwrap_or(0);
        (local + os) as u32
    }

    /// Pushes a local Halcyon shell notification (e.g. Timer done, Quick Share offer, AI action).
    pub fn push_local(
        &self,
        app_name: impl Into<String>,
        title: impl Into<String>,
        body: impl Into<String>,
        urgent: bool,
    ) -> ShellNotification {
        let notif = ShellNotification {
            id: self.next_local_id.fetch_add(1, Ordering::SeqCst),
            app_name: app_name.into(),
            title: title.into(),
            body: body.into(),
            received_at: Utc::now(),
            urgent,
        };
        if let Ok(mut guard) = self.local_items.write() {
            guard.insert(0, notif.clone());
            if guard.len() > 40 {
                guard.truncate(40);
            }
        }
        notif
    }

    /// Dismisses a single notification by `id` (local or OS).
    pub fn dismiss(&self, id: u32) {
        if let Ok(mut local) = self.local_items.write() {
            let before = local.len();
            local.retain(|n| n.id != id);
            if local.len() != before {
                return;
            }
        }
        if let Ok(mut os) = self.os_items.write() {
            os.retain(|n| n.id != id);
        }
        if let Ok(mut q) = self.commands.lock() {
            q.push_back(NotificationCmd::Dismiss(id));
        }
    }

    /// Clears all local and OS notifications.
    pub fn clear_all(&self) {
        if let Ok(mut local) = self.local_items.write() {
            local.clear();
        }
        if let Ok(mut os) = self.os_items.write() {
            os.clear();
        }
        if let Ok(mut q) = self.commands.lock() {
            q.push_back(NotificationCmd::ClearAll);
        }
    }

    /// Requests Windows Notification Access permission via WinRT.
    pub fn request_access(&self) {
        if let Ok(mut q) = self.commands.lock() {
            q.push_back(NotificationCmd::RequestAccess);
        }
    }
}

impl Drop for WinRtNotificationBridge {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn run_winrt_notifications_worker(
    os_items: Arc<RwLock<Vec<ShellNotification>>>,
    access: Arc<RwLock<NotificationAccessState>>,
    commands: Arc<Mutex<VecDeque<NotificationCmd>>>,
    running: Arc<AtomicBool>,
) {
    #[cfg(windows)]
    {
        use windows::UI::Notifications::Management::{
            UserNotificationListener, UserNotificationListenerAccessStatus,
        };
        use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds};
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

        // SAFETY: Initializes COM MTA for WinRT `UserNotificationListener` on this dedicated worker thread.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let should_uninit = hr.is_ok();

        let listener = UserNotificationListener::Current().ok();
        if listener.is_none() {
            if let Ok(mut g) = access.write() {
                *g = NotificationAccessState::Unsupported;
            }
        } else if let Some(ref l) = listener {
            let _ = l.RequestAccessAsync().and_then(|op| op.get());
        }

        while running.load(Ordering::SeqCst) {
            let pending: Vec<NotificationCmd> = commands
                .lock()
                .map(|mut q| q.drain(..).collect())
                .unwrap_or_default();

            if let Some(ref l) = listener {
                for cmd in pending {
                    match cmd {
                        NotificationCmd::Dismiss(id) => {
                            let _ = l.RemoveNotification(id);
                        }
                        NotificationCmd::ClearAll => {
                            let _ = l.ClearNotifications();
                        }
                        NotificationCmd::RequestAccess => {
                            let _ = l.RequestAccessAsync().and_then(|op| op.get());
                        }
                    }
                }

                let status = l.GetAccessStatus().ok();
                let mapped = match status {
                    Some(UserNotificationListenerAccessStatus::Allowed) => {
                        NotificationAccessState::Allowed
                    }
                    Some(UserNotificationListenerAccessStatus::Denied) => {
                        NotificationAccessState::Denied
                    }
                    _ => NotificationAccessState::Unknown,
                };
                if let Ok(mut g) = access.write() {
                    *g = mapped;
                }

                if mapped == NotificationAccessState::Allowed {
                    if let Ok(op) = l.GetNotificationsAsync(NotificationKinds::Toast) {
                        if let Ok(vec_view) = op.get() {
                            let toast_template = KnownNotificationBindings::ToastGeneric().ok();
                            let count = vec_view.Size().unwrap_or(0);
                            let mut parsed = Vec::with_capacity(count as usize);
                            for idx in 0..count {
                                let Ok(item) = vec_view.GetAt(idx) else {
                                    continue;
                                };
                                let id = item.Id().unwrap_or(0);
                                let app_name = item
                                    .AppInfo()
                                    .and_then(|ai| ai.DisplayInfo())
                                    .and_then(|di| di.DisplayName())
                                    .map(|h| h.to_string())
                                    .unwrap_or_else(|_| "Windows".to_string());

                                let mut lines: Vec<String> = Vec::new();
                                if let (Ok(notif), Some(ref tmpl)) =
                                    (item.Notification(), &toast_template)
                                {
                                    if let Ok(visual) = notif.Visual() {
                                        if let Ok(binding) = visual.GetBinding(tmpl) {
                                            if let Ok(texts) = binding.GetTextElements() {
                                                let tcount = texts.Size().unwrap_or(0);
                                                for ti in 0..tcount {
                                                    if let Ok(el) = texts.GetAt(ti) {
                                                        if let Ok(txt) = el.Text() {
                                                            let s = txt.to_string();
                                                            if !s.trim().is_empty() {
                                                                lines.push(s);
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }

                                let title = lines
                                    .first()
                                    .cloned()
                                    .unwrap_or_else(|| app_name.clone());
                                let body = if lines.len() > 1 {
                                    lines[1..].join(" — ")
                                } else {
                                    String::new()
                                };

                                parsed.push(ShellNotification {
                                    id,
                                    app_name,
                                    title,
                                    body,
                                    received_at: Utc::now(),
                                    urgent: false,
                                });
                            }
                            if let Ok(mut guard) = os_items.write() {
                                *guard = parsed;
                            }
                        }
                    }
                }
            }

            thread::sleep(Duration::from_millis(1200));
        }

        if should_uninit {
            // SAFETY: Balances `CoInitializeEx` on this worker thread.
            unsafe {
                CoUninitialize();
            }
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (os_items, commands);
        if let Ok(mut g) = access.write() {
            *g = NotificationAccessState::Unsupported;
        }
        while running.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(500));
        }
    }
}
