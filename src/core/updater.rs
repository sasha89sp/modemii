use anyhow::{anyhow, Result};
use reqwest::Client;
use serde::Deserialize;
use std::time::Duration;

pub const DEFAULT_GITHUB_REPO: &str = "sasha89sp/modemii";

#[derive(Debug, Clone)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_url: String,
}

#[derive(Deserialize)]
struct GitHubReleaseResp {
    tag_name: String,
    html_url: String,
}

/// Parses `v1.5.0` or `1.5.0` into `(major, minor, patch)`.
pub fn parse_semver(ver: &str) -> (u32, u32, u32) {
    let clean = ver.trim().trim_start_matches(['v', 'V']);
    let clean = clean.split('-').next().unwrap_or(clean);
    let mut parts = clean.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

/// Manual GitHub Releases API check (off by default; NEVER downloads or modifies executables).
pub async fn check_github_release(repo: &str, current_version: &str) -> Result<UpdateCheckResult> {
    let clean_repo = repo.trim().trim_matches('/');
    if clean_repo.is_empty() || !clean_repo.contains('/') {
        return Err(anyhow!("Укажите репозиторий в формате owner/repo"));
    }
    let url = format!("https://api.github.com/repos/{clean_repo}/releases/latest");
    let client = Client::builder().timeout(Duration::from_secs(10)).build()?;
    let resp = client
        .get(&url)
        .header("User-Agent", format!("HuaweiE173Studio/{current_version}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?;
    let bytes = resp.bytes().await?;
    let body: GitHubReleaseResp = serde_json::from_slice(&bytes)?;
    let latest_clean = body.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let has_update = is_newer_version(current_version, &latest_clean);
    Ok(UpdateCheckResult {
        current_version: current_version.to_string(),
        latest_version: latest_clean,
        has_update,
        release_url: body.html_url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_comparison() {
        assert!(is_newer_version("1.4.0", "v1.5.0"));
        assert!(is_newer_version("1.5.0", "1.5.1"));
        assert!(!is_newer_version("1.5.0", "v1.5.0"));
        assert!(!is_newer_version("1.5.0", "1.4.9"));
    }
}
