//! Lightweight live Hacker News / developer news feed client for the Halcyon Right Sidebar.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::ServiceError;

/// Single curated or live news headline displayed in the Right Sidebar News tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewsArticleItem {
    pub id: String,
    pub title: String,
    pub domain: String,
    pub url: String,
    pub points: u32,
    pub comments: u32,
}

#[derive(Debug, Deserialize)]
struct AlgoliaResponse {
    #[serde(default)]
    hits: Vec<AlgoliaHit>,
}

#[derive(Debug, Deserialize)]
struct AlgoliaHit {
    #[serde(rename = "objectID", default)]
    object_id: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    points: Option<u32>,
    #[serde(default)]
    num_comments: Option<u32>,
}

/// Async JSON feed client fetching top developer & systems news without requiring an API key.
#[derive(Debug, Clone)]
pub struct NewsFeedClient {
    http: reqwest::Client,
}

impl Default for NewsFeedClient {
    fn default() -> Self {
        Self::new()
    }
}

impl NewsFeedClient {
    /// Creates a feed client with bounded timeout.
    #[must_use]
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent("HalcyonShell/0.1")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { http }
    }

    /// Fetches top Hacker News front-page stories via Algolia's fast JSON endpoint.
    pub async fn fetch_front_page(
        &self,
        limit: usize,
    ) -> Result<Vec<NewsArticleItem>, ServiceError> {
        let count = limit.clamp(1, 25);
        let url =
            format!("https://hn.algolia.com/api/v1/search?tags=front_page&hitsPerPage={count}");
        let resp = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| ServiceError::Http(Box::new(e)))?;
        if !resp.status().is_success() {
            return Err(ServiceError::InvalidResponse(format!(
                "news feed HTTP {}",
                resp.status()
            )));
        }

        let parsed: AlgoliaResponse = resp
            .json()
            .await
            .map_err(|e| ServiceError::Http(Box::new(e)))?;
        let mut items = Vec::with_capacity(parsed.hits.len());
        for hit in parsed.hits {
            let Some(title) = hit.title.filter(|t| !t.trim().is_empty()) else {
                continue;
            };
            let item_url = hit.url.filter(|u| !u.trim().is_empty()).unwrap_or_else(|| {
                format!("https://news.ycombinator.com/item?id={}", hit.object_id)
            });
            let domain = extract_domain(&item_url);
            items.push(NewsArticleItem {
                id: hit.object_id,
                title,
                domain,
                url: item_url,
                points: hit.points.unwrap_or(0),
                comments: hit.num_comments.unwrap_or(0),
            });
        }
        Ok(items)
    }

    /// Deterministic offline fallback stories shown before the first live fetch completes.
    #[must_use]
    pub fn offline_curated_articles() -> Vec<NewsArticleItem> {
        vec![
            NewsArticleItem {
                id: "halcyon-1".into(),
                title: "Halcyon Pure-Rust DX12 Windows 11 Desktop Shell".into(),
                domain: "github.com".into(),
                url: "https://github.com/ShadowStriker40/halcyon".into(),
                points: 420,
                comments: 64,
            },
            NewsArticleItem {
                id: "halcyon-2".into(),
                title: "wgpu DirectX 12 & DirectComposition Zero-Copy Presentation".into(),
                domain: "wgpu.rs".into(),
                url: "https://wgpu.rs".into(),
                points: 312,
                comments: 48,
            },
            NewsArticleItem {
                id: "halcyon-3".into(),
                title: "OKLCH Perceptual Color Spaces for Adaptive Desktop Themes".into(),
                domain: "oklch.com".into(),
                url: "https://oklch.com".into(),
                points: 275,
                comments: 31,
            },
        ]
    }
}

fn extract_domain(url: &str) -> String {
    let stripped = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = stripped.split('/').next().unwrap_or("news.ycombinator.com");
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn extracts_clean_domains_and_offline_fallback() {
        assert_eq!(
            extract_domain("https://www.rust-lang.org/learn"),
            "rust-lang.org"
        );
        assert!(!NewsFeedClient::offline_curated_articles().is_empty());
    }
}
