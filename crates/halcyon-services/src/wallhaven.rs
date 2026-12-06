//! Async Wallhaven API v1 wallpaper browser & downloader for the Top Dashboard Wallhaven tab.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tracing::debug;

use crate::error::ServiceError;

/// Category filter chips offered on the Wallhaven Dashboard tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WallhavenCategoryFilter {
    All,
    General,
    Anime,
    Minimal,
}

impl WallhavenCategoryFilter {
    /// Returns the Wallhaven API `categories` 3-bit mask (`general, anime, people`).
    #[must_use]
    pub const fn api_categories(self) -> &'static str {
        match self {
            Self::All => "110",
            Self::General | Self::Minimal => "100",
            Self::Anime => "010",
        }
    }

    /// Display label for tab chips.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::General => "General",
            Self::Anime => "Anime",
            Self::Minimal => "Minimal",
        }
    }
}

/// Single Wallhaven wallpaper entry returned by `WallhavenClient::search`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WallhavenWallpaperEntry {
    pub id: String,
    pub resolution: String,
    pub ratio: String,
    pub views: u32,
    pub favorites: u32,
    pub file_size: u64,
    pub colors: Vec<String>,
    pub thumb_url: String,
    pub full_url: String,
}

/// Async Wallhaven API v1 client.
#[derive(Debug, Clone)]
pub struct WallhavenClient {
    http: reqwest::Client,
}

impl WallhavenClient {
    /// Builds a new Wallhaven HTTP client.
    #[must_use]
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(12))
            .user_agent("HalcyonShell/0.1")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { http }
    }

    /// Searches Wallhaven for SFW high-resolution wallpapers (`purity=100`, `atleast=1920x1080`).
    pub async fn search(
        &self,
        query: &str,
        category: WallhavenCategoryFilter,
        limit: usize,
    ) -> Result<Vec<WallhavenWallpaperEntry>, ServiceError> {
        let effective_query =
            if matches!(category, WallhavenCategoryFilter::Minimal) && query.trim().is_empty() {
                "minimalist dark abstract".to_string()
            } else {
                query.trim().to_string()
            };

        let mut req = self.http.get("https://wallhaven.cc/api/v1/search").query(&[
            ("categories", category.api_categories()),
            ("purity", "100"),
            ("atleast", "1920x1080"),
            (
                "sorting",
                if effective_query.is_empty() {
                    "toplist"
                } else {
                    "relevance"
                },
            ),
        ]);
        if !effective_query.is_empty() {
            req = req.query(&[("q", effective_query.as_str())]);
        }

        let resp: WallhavenApiResponse = req.send().await?.error_for_status()?.json().await?;
        let entries: Vec<WallhavenWallpaperEntry> = resp
            .data
            .into_iter()
            .take(limit.clamp(1, 24))
            .map(|item| WallhavenWallpaperEntry {
                id: item.id,
                resolution: item.resolution,
                ratio: item.ratio,
                views: item.views,
                favorites: item.favorites,
                file_size: item.file_size,
                colors: item.colors,
                thumb_url: item.thumbs.small,
                full_url: item.path,
            })
            .collect();

        debug!(count = entries.len(), "fetched Wallhaven search results");
        Ok(entries)
    }

    /// Downloads a Wallhaven wallpaper into `dest_dir` and returns the saved file path.
    pub async fn download_wallpaper(
        &self,
        entry: &WallhavenWallpaperEntry,
        dest_dir: &Path,
    ) -> Result<PathBuf, ServiceError> {
        std::fs::create_dir_all(dest_dir).map_err(|source| ServiceError::Io {
            path: dest_dir.to_path_buf(),
            source,
        })?;

        let ext = entry
            .full_url
            .rsplit('.')
            .next()
            .filter(|e| matches!(*e, "jpg" | "jpeg" | "png" | "webp"))
            .unwrap_or("jpg");
        let target = dest_dir.join(format!("wallhaven-{}.{ext}", entry.id));

        let bytes = self
            .http
            .get(&entry.full_url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;

        std::fs::write(&target, &bytes).map_err(|source| ServiceError::Io {
            path: target.clone(),
            source,
        })?;

        Ok(target)
    }

    /// Curated offline placeholder cards displayed before the first Wallhaven query completes.
    #[must_use]
    pub fn offline_curated_entries() -> Vec<WallhavenWallpaperEntry> {
        vec![
            WallhavenWallpaperEntry {
                id: "quartz01".into(),
                resolution: "3840x2160".into(),
                ratio: "1.78".into(),
                views: 42_180,
                favorites: 1_920,
                file_size: 2_840_000,
                colors: vec![
                    "#0A0D12".into(),
                    "#1F2937".into(),
                    "#5E9CFF".into(),
                    "#E5C17B".into(),
                ],
                thumb_url: String::new(),
                full_url: String::new(),
            },
            WallhavenWallpaperEntry {
                id: "aurora02".into(),
                resolution: "3840x2160".into(),
                ratio: "1.78".into(),
                views: 31_400,
                favorites: 1_450,
                file_size: 3_120_000,
                colors: vec![
                    "#0D1117".into(),
                    "#1A2E2B".into(),
                    "#4ADE80".into(),
                    "#38BDF8".into(),
                ],
                thumb_url: String::new(),
                full_url: String::new(),
            },
            WallhavenWallpaperEntry {
                id: "sakura03".into(),
                resolution: "2560x1440".into(),
                ratio: "1.78".into(),
                views: 28_900,
                favorites: 1_190,
                file_size: 1_960_000,
                colors: vec![
                    "#17131B".into(),
                    "#3B283A".into(),
                    "#F472B6".into(),
                    "#FBBF24".into(),
                ],
                thumb_url: String::new(),
                full_url: String::new(),
            },
            WallhavenWallpaperEntry {
                id: "alpine04".into(),
                resolution: "3840x2160".into(),
                ratio: "1.78".into(),
                views: 19_750,
                favorites: 840,
                file_size: 2_410_000,
                colors: vec![
                    "#0F172A".into(),
                    "#334155".into(),
                    "#7DD3FC".into(),
                    "#CBD5E1".into(),
                ],
                thumb_url: String::new(),
                full_url: String::new(),
            },
        ]
    }
}

impl Default for WallhavenClient {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Deserialize)]
struct WallhavenApiResponse {
    data: Vec<WallhavenApiItem>,
}

#[derive(Debug, Deserialize)]
struct WallhavenApiItem {
    id: String,
    resolution: String,
    ratio: String,
    views: u32,
    favorites: u32,
    file_size: u64,
    colors: Vec<String>,
    path: String,
    thumbs: WallhavenThumbs,
}

#[derive(Debug, Deserialize)]
struct WallhavenThumbs {
    small: String,
}
