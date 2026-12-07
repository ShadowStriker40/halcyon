//! Async GitHub Releases version checker & semantic version comparator for Halcyon (`v1.0.0+`).

use std::cmp::Ordering;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::error::ServiceError;

/// Parsed semantic version (`major.minor.patch` with optional `-prerelease` suffix).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    pub pre: Option<String>,
}

impl SemVer {
    /// Parses a version string or GitHub release tag (e.g. `"v1.2.3"`, `"1.0.0-rc.1"`, `"1.0.0+build"`).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        let without_v = trimmed
            .strip_prefix('v')
            .or_else(|| trimmed.strip_prefix('V'))
            .unwrap_or(trimmed);
        let without_build = without_v.split('+').next().unwrap_or(without_v);
        let (core, pre) = match without_build.split_once('-') {
            Some((c, p)) if !p.trim().is_empty() => (c, Some(p.trim().to_string())),
            Some((c, _)) => (c, None),
            None => (without_build, None),
        };

        let mut parts = core.split('.');
        let major = parts.next()?.parse::<u32>().ok()?;
        let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
        let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => a.cmp(b),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Returns `true` strictly when `candidate_tag` represents a newer semantic version than `current`.
#[must_use]
pub fn is_newer_version(current: &str, candidate_tag: &str) -> bool {
    match (SemVer::parse(current), SemVer::parse(candidate_tag)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

/// Downloadable binary asset published on a GitHub Release (`Halcyon-Setup-x64.exe` / `Halcyon-Portable-x64.zip`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseAssetInfo {
    pub name: String,
    pub download_url: String,
    pub size_bytes: u64,
}

/// Structured result returned by `GithubReleaseUpdater::check_latest`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateCheckReport {
    pub current_version: String,
    pub latest_version: String,
    pub tag_name: String,
    pub release_title: String,
    pub release_notes_excerpt: String,
    pub html_url: String,
    pub published_at: String,
    pub update_available: bool,
    pub setup_installer: Option<ReleaseAssetInfo>,
    pub portable_archive: Option<ReleaseAssetInfo>,
}

impl UpdateCheckReport {
    /// Returns a clean up-to-date report used before first network check or when no release tag exists yet.
    #[must_use]
    pub fn offline_up_to_date(current_version: &str) -> Self {
        let clean = current_version.trim().trim_start_matches(['v', 'V']);
        Self {
            current_version: clean.to_string(),
            latest_version: clean.to_string(),
            tag_name: format!("v{clean}"),
            release_title: format!("Halcyon v{clean}"),
            release_notes_excerpt: "Running the latest Halcyon release channel.".to_string(),
            html_url: GithubReleaseUpdater::RELEASES_PAGE_URL.to_string(),
            published_at: String::new(),
            update_available: false,
            setup_installer: None,
            portable_archive: None,
        }
    }
}

#[derive(Debug, Deserialize)]
struct GithubAssetPayload {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GithubReleasePayload {
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    assets: Vec<GithubAssetPayload>,
}

fn summarize_release_body(body: &str) -> String {
    for raw_line in body.lines() {
        let cleaned = raw_line
            .trim()
            .trim_start_matches('#')
            .trim_start_matches('-')
            .trim_start_matches('*')
            .trim();
        if cleaned.len() >= 8 {
            let excerpt: String = cleaned.chars().take(160).collect();
            return excerpt;
        }
    }
    "Verified Windows 11 DX12 release build with NSIS installer & Portable ZIP.".to_string()
}

fn parse_github_release_json(
    json_str: &str,
    repo: &str,
    current_version: &str,
) -> Result<UpdateCheckReport, ServiceError> {
    let payload: GithubReleasePayload = serde_json::from_str(json_str)?;
    let latest_clean = payload
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let current_clean = current_version
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();

    let mut setup_installer = None;
    let mut portable_archive = None;
    for asset in payload.assets {
        let lower = asset.name.to_ascii_lowercase();
        let info = ReleaseAssetInfo {
            name: asset.name,
            download_url: asset.browser_download_url,
            size_bytes: asset.size,
        };
        if lower.contains("setup") && lower.ends_with(".exe") {
            setup_installer = Some(info);
        } else if lower.contains("portable") && lower.ends_with(".zip") {
            portable_archive = Some(info);
        }
    }

    let html_url = if payload.html_url.trim().is_empty() {
        format!("https://github.com/{repo}/releases")
    } else {
        payload.html_url
    };
    let release_title = if payload.name.trim().is_empty() {
        format!("Halcyon {}", payload.tag_name)
    } else {
        payload.name
    };

    Ok(UpdateCheckReport {
        update_available: is_newer_version(&current_clean, &payload.tag_name),
        current_version: current_clean,
        latest_version: latest_clean,
        tag_name: payload.tag_name,
        release_title,
        release_notes_excerpt: summarize_release_body(&payload.body),
        html_url,
        published_at: payload.published_at,
        setup_installer,
        portable_archive,
    })
}

/// Async GitHub Releases client targeting `ShadowStriker40/halcyon`.
#[derive(Clone)]
pub struct GithubReleaseUpdater {
    http: reqwest::Client,
}

impl Default for GithubReleaseUpdater {
    fn default() -> Self {
        Self::new()
    }
}

impl GithubReleaseUpdater {
    /// Default upstream Halcyon repository slug.
    pub const DEFAULT_REPO: &'static str = "ShadowStriker40/halcyon";

    /// Default GitHub Releases web page URL.
    pub const RELEASES_PAGE_URL: &'static str =
        "https://github.com/ShadowStriker40/halcyon/releases";

    /// Creates a new GitHub Releases update checker with an 8-second timeout.
    #[must_use]
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .user_agent("Halcyon-Desktop-Shell/1.0.0 (+https://github.com/ShadowStriker40/halcyon)")
            .timeout(Duration::from_secs(8))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { http }
    }

    /// Queries `/repos/{repo}/releases/latest` and compares against `current_version`.
    pub async fn check_latest(
        &self,
        repo: &str,
        current_version: &str,
    ) -> Result<UpdateCheckReport, ServiceError> {
        let trimmed_repo = repo.trim();
        let slug = if trimmed_repo.is_empty() {
            Self::DEFAULT_REPO
        } else {
            trimmed_repo
        };
        let url = format!("https://api.github.com/repos/{slug}/releases/latest");
        let response = self
            .http
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .map_err(|err| ServiceError::Http(Box::new(err)))?;

        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(UpdateCheckReport::offline_up_to_date(current_version));
        }
        if !response.status().is_success() {
            let code = response.status();
            warn!(status = %code, repo = slug, "GitHub release check returned non-success status");
            return Err(ServiceError::InvalidResponse(format!(
                "GitHub API returned HTTP {code}"
            )));
        }

        let body_text = response
            .text()
            .await
            .map_err(|err| ServiceError::Http(Box::new(err)))?;
        parse_github_release_json(&body_text, slug, current_version)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn semver_parse_and_ordering() {
        let v100 = SemVer::parse("v1.0.0").unwrap();
        let v101 = SemVer::parse("1.0.1").unwrap();
        let v110 = SemVer::parse("V1.1.0").unwrap();
        let v200 = SemVer::parse("2.0.0+win11").unwrap();

        assert_eq!(v100.major, 1);
        assert_eq!(v100.minor, 0);
        assert_eq!(v100.patch, 0);
        assert!(v100 < v101);
        assert!(v101 < v110);
        assert!(v110 < v200);
        assert!(SemVer::parse("not-a-version").is_none());
    }

    #[test]
    fn prerelease_vs_stable_comparison() {
        let rc = SemVer::parse("v1.0.0-rc.1").unwrap();
        let stable = SemVer::parse("v1.0.0").unwrap();
        assert!(stable > rc);
        assert!(is_newer_version("1.0.0-rc.1", "v1.0.0"));
        assert!(!is_newer_version("1.0.0", "v1.0.0"));
        assert!(!is_newer_version("1.0.0", "v1.0.0-rc.2"));
        assert!(is_newer_version("1.0.0", "v1.0.1"));
    }

    #[test]
    fn github_release_json_parsing() {
        let sample = r###"{
            "tag_name": "v1.1.0",
            "name": "Halcyon v1.1.0 — Liquid Quartz Polish",
            "body": "## Highlights\n- Added multi-monitor independent bar docks and faster DX12 startup.",
            "html_url": "https://github.com/ShadowStriker40/halcyon/releases/tag/v1.1.0",
            "published_at": "2026-12-10T12:00:00Z",
            "assets": [
                {
                    "name": "Halcyon-Setup-x64.exe",
                    "browser_download_url": "https://example.invalid/Halcyon-Setup-x64.exe",
                    "size": 19500000
                },
                {
                    "name": "Halcyon-Portable-x64.zip",
                    "browser_download_url": "https://example.invalid/Halcyon-Portable-x64.zip",
                    "size": 20100000
                }
            ]
        }"###;
        let report = parse_github_release_json(sample, "ShadowStriker40/halcyon", "1.0.0").unwrap();
        assert!(report.update_available);
        assert_eq!(report.latest_version, "1.1.0");
        assert_eq!(report.tag_name, "v1.1.0");
        assert!(report.setup_installer.is_some());
        assert!(report.portable_archive.is_some());
        assert!(report.release_notes_excerpt.contains("Highlights"));
    }
}
