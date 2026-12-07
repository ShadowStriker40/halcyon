//! `halcyon-services` — Domain contracts and pure-Rust parsers for Halcyon desktop services
//! (Synced LRC Lyrics, Notifications + Named DND Holds, Media, Weather, AI Tool Calls, Telemetry).

#![deny(unsafe_code)]

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub mod ai_client;
pub mod calculator;
pub mod emoji_catalog;
pub mod error;
pub mod fuzzy;
pub mod lyrics;
pub mod news;
pub mod notes;
pub mod quick_share;
pub mod timers;
pub mod updater;
pub mod wallhaven;
pub mod weather;

pub use ai_client::{
    extract_reply_and_tool_calls, AiAssistantClient, AiAssistantResponse, AiChatMessage,
    AiMessageRole, AiProviderKind, AiShellToolCall, PendingToolConsent,
};
pub use calculator::{evaluate_math_expression, MathEvalResult};
pub use emoji_catalog::{search_emoji_catalog, EmojiSymbolEntry, EMOJI_SYMBOL_CATALOG};
pub use error::ServiceError;
pub use fuzzy::fuzzy_score;
pub use lyrics::{
    lyric_window_at, percent_encode_query, LrclibClient, LyricsTrackKey, ResolvedTrackLyrics,
};
pub use news::{NewsArticleItem, NewsFeedClient};
pub use notes::{NoteDocument, NotesStore};
pub use quick_share::{
    IncomingShareOffer, QuickSharePeer, QuickShareService, QuickShareTransferStatus,
    QUICK_SHARE_UDP_PORT,
};
pub use timers::{TimerCompletedEvent, TimerPresetKind, TimersController};
pub use updater::{
    is_newer_version, GithubReleaseUpdater, ReleaseAssetInfo, SemVer, UpdateCheckReport,
};
pub use wallhaven::{WallhavenCategoryFilter, WallhavenClient, WallhavenWallpaperEntry};
pub use weather::{
    map_wmo_code, DailyForecastSlot, HourlyForecastSlot, WeatherClient, WeatherConditionKind,
    WeatherForecastSnapshot,
};

/// Named Do-Not-Disturb hold manager (prevents Dino game / Gaming Mode from clobbering user DND).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DndHoldRegistry {
    holds: BTreeSet<String>,
}

impl DndHoldRegistry {
    /// Acquires a named DND hold (e.g., `"user"`, `"gaming"`, `"lockGame"`, `"focus"`).
    pub fn acquire(&mut self, holder: impl Into<String>) {
        self.holds.insert(holder.into());
    }

    /// Releases a named DND hold without disturbing any other active holders.
    pub fn release(&mut self, holder: &str) {
        self.holds.remove(holder);
    }

    /// Returns `true` if any DND hold is currently active.
    #[must_use]
    pub fn is_quiet(&self) -> bool {
        !self.holds.is_empty()
    }

    /// Returns `true` if a specific named hold is currently held.
    #[must_use]
    pub fn has_holder(&self, holder: &str) -> bool {
        self.holds.contains(holder)
    }

    /// Returns sorted list of currently active hold names (e.g. `["gaming", "user"]`).
    #[must_use]
    pub fn active_holders(&self) -> Vec<String> {
        self.holds.iter().cloned().collect()
    }
}

/// Live Windows notification bridged from WinRT `UserNotificationListener`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellNotification {
    pub id: u32,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub received_at: DateTime<Utc>,
    pub urgent: bool,
}

/// Live media playback state bridged from WinRT `GlobalSystemMediaTransportControls`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaSessionSnapshot {
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub is_playing: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
}

/// Live hardware telemetry snapshot rendered on the Monitor Dashboard and Lock Screen.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct TelemetrySnapshot {
    pub cpu_percent: f32,
    pub cpu_temp_c: Option<f32>,
    pub gpu_percent: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub ram_used_bytes: u64,
    pub ram_total_bytes: u64,
    pub disk_used_percent: f32,
    pub net_rx_bytes_per_sec: u64,
    pub net_tx_bytes_per_sec: u64,
}

/// A single timestamped synced lyric line parsed from `.lrc` / LRCLIB payloads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncedLyricLine {
    pub timestamp_ms: u64,
    pub text: String,
}

/// Parses standard `[mm:ss.xx]` or `[mm:ss.xxx]` LRC lyric text into sorted `SyncedLyricLine`s.
#[must_use]
pub fn parse_lrc(input: &str) -> Vec<SyncedLyricLine> {
    let mut lines = Vec::new();
    for raw in input.lines() {
        let trimmed = raw.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        let Some(close_idx) = trimmed.find(']') else {
            continue;
        };
        let tag = &trimmed[1..close_idx];
        let text = trimmed[close_idx + 1..].trim();
        if let Some(ms) = parse_lrc_timestamp(tag) {
            lines.push(SyncedLyricLine {
                timestamp_ms: ms,
                text: text.to_string(),
            });
        }
    }
    lines.sort_by_key(|l| l.timestamp_ms);
    lines
}

/// Returns the active lyric line for `position_ms` via binary search.
#[must_use]
pub fn active_lyric_at(lines: &[SyncedLyricLine], position_ms: u64) -> Option<&SyncedLyricLine> {
    if lines.is_empty() {
        return None;
    }
    let idx = lines.partition_point(|l| l.timestamp_ms <= position_ms);
    if idx == 0 {
        None
    } else {
        lines.get(idx - 1)
    }
}

fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    let (min_str, rest) = tag.split_once(':')?;
    let mins: u64 = min_str.parse().ok()?;
    let (sec_str, frac_str) = match rest.split_once('.') {
        Some((s, f)) => (s, f),
        None => (rest, "0"),
    };
    let secs: u64 = sec_str.parse().ok()?;
    let ms: u64 = match frac_str.len() {
        0 => 0,
        1 => frac_str.parse::<u64>().ok()? * 100,
        2 => frac_str.parse::<u64>().ok()? * 10,
        _ => frac_str[..3].parse::<u64>().ok()?,
    };
    Some(mins * 60_000 + secs * 1_000 + ms)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn named_dnd_holds_are_independent() {
        let mut dnd = DndHoldRegistry::default();
        assert!(!dnd.is_quiet());
        dnd.acquire("user");
        dnd.acquire("lockGame");
        dnd.release("lockGame");
        assert!(dnd.is_quiet(), "releasing lockGame must not clear user DND");
        dnd.release("user");
        assert!(!dnd.is_quiet());
    }

    #[test]
    fn lrc_parser_sorts_and_resolves_active_line() {
        let sample = "[00:12.50] First line\n[00:05.00] Intro\n[01:02.250] Chorus";
        let parsed = parse_lrc(sample);
        assert_eq!(parsed.len(), 3);
        assert_eq!(active_lyric_at(&parsed, 4_000), None);
        assert_eq!(active_lyric_at(&parsed, 6_000).unwrap().text, "Intro");
        assert_eq!(active_lyric_at(&parsed, 15_000).unwrap().text, "First line");
        assert_eq!(active_lyric_at(&parsed, 63_000).unwrap().text, "Chorus");
    }
}
