//! Async LRCLIB synced lyrics client (`https://lrclib.net/api/get` + `/api/search` fallback)
//! and 3-line sliding lyric window helper for Floating Desktop Lyrics and Top Dashboard Media tab.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::ServiceError;
use crate::{parse_lrc, SyncedLyricLine};

/// Identifying metadata for an active GSMTC media track used to fetch synced lyrics.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LyricsTrackKey {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_secs: u32,
}

impl LyricsTrackKey {
    /// Creates a normalized track key trimming whitespace.
    #[must_use]
    pub fn new(
        title: impl Into<String>,
        artist: impl Into<String>,
        album: impl Into<String>,
        duration_secs: u32,
    ) -> Self {
        Self {
            title: title.into().trim().to_string(),
            artist: artist.into().trim().to_string(),
            album: album.into().trim().to_string(),
            duration_secs,
        }
    }

    /// Returns `true` when the track carries real media metadata worth querying.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let t = self.title.trim();
        !t.is_empty()
            && !t.eq_ignore_ascii_case("Nothing playing")
            && !t.eq_ignore_ascii_case("Unknown track")
    }

    /// Stable cache/change-detection signature (`title|artist`).
    #[must_use]
    pub fn signature(&self) -> String {
        format!(
            "{}|{}|{}",
            self.title.to_ascii_lowercase(),
            self.artist.to_ascii_lowercase(),
            self.duration_secs
        )
    }
}

/// Resolved synced + plain lyrics payload returned by `LrclibClient`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedTrackLyrics {
    pub key: LyricsTrackKey,
    pub synced_lines: Vec<SyncedLyricLine>,
    pub plain_lines: Vec<String>,
    pub instrumental: bool,
    pub source: String,
}

impl ResolvedTrackLyrics {
    /// Returns `true` when timed `[mm:ss.xx]` lines are available.
    #[must_use]
    pub fn has_synced(&self) -> bool {
        !self.synced_lines.is_empty()
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrclibRecord {
    #[serde(default)]
    track_name: Option<String>,
    #[serde(default)]
    artist_name: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    #[serde(default)]
    synced_lyrics: Option<String>,
    #[serde(default)]
    plain_lyrics: Option<String>,
}

/// Pure-Rust async HTTP client for LRCLIB (`https://lrclib.net`).
#[derive(Debug, Clone)]
pub struct LrclibClient {
    http: reqwest::Client,
}

impl Default for LrclibClient {
    fn default() -> Self {
        Self::new()
    }
}

impl LrclibClient {
    /// Creates an LRCLIB client with conservative timeouts and Halcyon user-agent.
    #[must_use]
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(6))
            .user_agent("Halcyon-Shell/0.1 (https://github.com/ShadowStriker40/halcyon)")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { http }
    }

    /// Queries LRCLIB `/api/get` first, falling back to `/api/search` duration-matched lookup.
    pub async fn fetch_lyrics(
        &self,
        key: &LyricsTrackKey,
    ) -> Result<Option<ResolvedTrackLyrics>, ServiceError> {
        if !key.is_valid() {
            return Ok(None);
        }

        let mut get_url = format!(
            "https://lrclib.net/api/get?track_name={}&artist_name={}",
            percent_encode_query(&key.title),
            percent_encode_query(&key.artist)
        );
        if !key.album.is_empty() {
            get_url.push_str("&album_name=");
            get_url.push_str(&percent_encode_query(&key.album));
        }
        if key.duration_secs > 0 {
            get_url.push_str(&format!("&duration={}", key.duration_secs));
        }

        let resp = self
            .http
            .get(&get_url)
            .send()
            .await
            .map_err(|e| ServiceError::Http(Box::new(e)))?;

        if resp.status().is_success() {
            let body = resp
                .text()
                .await
                .map_err(|e| ServiceError::Http(Box::new(e)))?;
            if let Ok(rec) = serde_json::from_str::<LrclibRecord>(&body) {
                if let Some(resolved) = parse_lrclib_record(key, &rec, "lrclib:get") {
                    if resolved.has_synced() || resolved.instrumental {
                        return Ok(Some(resolved));
                    }
                }
            }
        }

        // Fallback to `/api/search` for slightly mismatched album/duration metadata.
        let search_url = if key.artist.is_empty() {
            format!(
                "https://lrclib.net/api/search?q={}",
                percent_encode_query(&key.title)
            )
        } else {
            format!(
                "https://lrclib.net/api/search?track_name={}&artist_name={}",
                percent_encode_query(&key.title),
                percent_encode_query(&key.artist)
            )
        };

        let search_resp = self
            .http
            .get(&search_url)
            .send()
            .await
            .map_err(|e| ServiceError::Http(Box::new(e)))?;
        if !search_resp.status().is_success() {
            return Ok(None);
        }

        let search_body = search_resp
            .text()
            .await
            .map_err(|e| ServiceError::Http(Box::new(e)))?;
        let candidates: Vec<LrclibRecord> = serde_json::from_str(&search_body).unwrap_or_default();
        Ok(select_best_lrclib_candidate(key, &candidates))
    }
}

/// Computes `(prev_line, active_line, next_line, active_index)` for smooth 3-line lyric display.
#[must_use]
pub fn lyric_window_at(
    lines: &[SyncedLyricLine],
    position_ms: u64,
) -> (Option<&str>, Option<&str>, Option<&str>, Option<usize>) {
    if lines.is_empty() {
        return (None, None, None, None);
    }

    let mut active_idx: Option<usize> = None;
    for (idx, line) in lines.iter().enumerate() {
        if line.timestamp_ms <= position_ms {
            active_idx = Some(idx);
        } else {
            break;
        }
    }

    match active_idx {
        Some(idx) => {
            let prev = idx.checked_sub(1).map(|p| lines[p].text.as_str());
            let cur = Some(lines[idx].text.as_str());
            let next = lines.get(idx + 1).map(|n| n.text.as_str());
            (prev, cur, next, Some(idx))
        }
        None => (None, None, Some(lines[0].text.as_str()), None),
    }
}

/// Pure-Rust RFC 3986 percent-encoder for URL query parameters.
#[must_use]
pub fn percent_encode_query(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 16);
    for &b in raw.as_bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(char::from(b));
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push('%');
            out.push(hex_nibble(b >> 4));
            out.push(hex_nibble(b & 0x0F));
        }
    }
    out
}

const fn hex_nibble(n: u8) -> char {
    match n {
        0..=9 => (b'0' + n) as char,
        10..=15 => (b'A' + (n - 10)) as char,
        _ => '0',
    }
}

fn normalize_lyric_text(raw: &str) -> String {
    raw.replace('\u{00A0}', " ").trim().to_string()
}

fn parse_lrclib_record(
    key: &LyricsTrackKey,
    rec: &LrclibRecord,
    source: &str,
) -> Option<ResolvedTrackLyrics> {
    let synced_lines: Vec<SyncedLyricLine> = rec
        .synced_lyrics
        .as_deref()
        .map(parse_lrc)
        .unwrap_or_default()
        .into_iter()
        .map(|mut l| {
            l.text = normalize_lyric_text(&l.text);
            l
        })
        .filter(|l| !l.text.is_empty())
        .collect();

    let plain_lines: Vec<String> = rec
        .plain_lyrics
        .as_deref()
        .map(|p| {
            p.lines()
                .map(normalize_lyric_text)
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default();

    if synced_lines.is_empty() && plain_lines.is_empty() && !rec.instrumental {
        return None;
    }

    Some(ResolvedTrackLyrics {
        key: key.clone(),
        synced_lines,
        plain_lines,
        instrumental: rec.instrumental,
        source: source.to_string(),
    })
}

fn select_best_lrclib_candidate(
    key: &LyricsTrackKey,
    candidates: &[LrclibRecord],
) -> Option<ResolvedTrackLyrics> {
    let mut best: Option<(i64, ResolvedTrackLyrics)> = None;
    for rec in candidates {
        let Some(parsed) = parse_lrclib_record(key, rec, "lrclib:search") else {
            continue;
        };
        let mut score: i64 = 0;
        if parsed.has_synced() {
            score += 500;
        }
        if let (Some(dur), true) = (rec.duration, key.duration_secs > 0) {
            let diff = (dur.round() as i64 - i64::from(key.duration_secs)).abs();
            if diff <= 3 {
                score += 180;
            } else if diff <= 10 {
                score += 80;
            } else {
                score -= diff.min(200);
            }
        }
        if let Some(t) = rec.track_name.as_deref() {
            if t.eq_ignore_ascii_case(&key.title) {
                score += 120;
            }
        }
        if let Some(a) = rec.artist_name.as_deref() {
            if a.eq_ignore_ascii_case(&key.artist) {
                score += 90;
            }
        }

        let replace = best
            .as_ref()
            .is_none_or(|(best_score, _)| score > *best_score);
        if replace {
            best = Some((score, parsed));
        }
    }
    best.map(|(_, resolved)| resolved)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn percent_encodes_spaces_and_unicode_cleanly() {
        assert_eq!(
            percent_encode_query("Night Dancer & Co."),
            "Night%20Dancer%20%26%20Co."
        );
        assert_eq!(percent_encode_query("a+b/c"), "a%2Bb%2Fc");
    }

    #[test]
    fn parses_lrclib_search_candidates_preferring_synced_duration_match() {
        let json = r#"[
            {
                "trackName": "Starlight",
                "artistName": "Muse",
                "duration": 240.0,
                "instrumental": false,
                "plainLyrics": "Hold you in my arms"
            },
            {
                "trackName": "Starlight",
                "artistName": "Muse",
                "duration": 239.0,
                "instrumental": false,
                "syncedLyrics": "[00:05.00] Far away\n[00:12.50] This ship is taking me\u00A0far away\n[00:19.00] Far away from the memories"
            }
        ]"#;
        let recs: Vec<LrclibRecord> = serde_json::from_str(json).unwrap();
        let key = LyricsTrackKey::new("Starlight", "Muse", "Black Holes", 240);
        let best = select_best_lrclib_candidate(&key, &recs).unwrap();
        assert!(best.has_synced());
        assert_eq!(best.synced_lines.len(), 3);
        assert_eq!(best.synced_lines[1].text, "This ship is taking me far away");

        let (prev, cur, next, idx) = lyric_window_at(&best.synced_lines, 13_000);
        assert_eq!(prev, Some("Far away"));
        assert_eq!(cur, Some("This ship is taking me far away"));
        assert_eq!(next, Some("Far away from the memories"));
        assert_eq!(idx, Some(1));

        let (p0, c0, n0, i0) = lyric_window_at(&best.synced_lines, 1_000);
        assert_eq!((p0, c0, n0, i0), (None, None, Some("Far away"), None));
    }
}
