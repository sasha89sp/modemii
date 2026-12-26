pub mod apply;
pub mod network;
pub mod parser;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

pub const DEFAULT_GITHUB_REPO: &str = huawei_e173_studio::core::updater::DEFAULT_GITHUB_REPO;
pub const UPDATE_PROGRESS_EVENT: &str = "asrx://update-progress";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateCheckResult {
    pub current_version: String,
    pub current_build: u64,
    pub latest_version: String,
    pub latest_build: u64,
    pub latest_tag: String,
    pub is_prerelease: bool,
    pub update_available: bool,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    pub checksums_url: Option<String>,
    pub release_url: String,
    pub release_notes: String,
    pub channel: String,
    pub source: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressEvent {
    pub stage: String,
    pub progress_pct: u8,
    pub downloaded_mb: f64,
    pub total_mb: f64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenLicenseItem {
    pub name: String,
    pub license: String,
    pub purpose: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AboutBundlePayload {
    pub app_name: String,
    pub version: String,
    pub build_number: u64,
    pub platform: String,
    pub arch: String,
    pub repo: String,
    pub updates_dir: String,
    pub changelog_md: String,
    pub licenses: Vec<OpenLicenseItem>,
}

pub fn current_build_number() -> u64 {
    option_env!("BUILD_NUMBER")
        .and_then(|raw| raw.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

pub fn emit_progress(
    app: Option<&AppHandle>,
    stage: &str,
    progress_pct: u8,
    downloaded_mb: f64,
    total_mb: f64,
    message: impl Into<String>,
) {
    let Some(handle) = app else {
        return;
    };
    let payload = UpdateProgressEvent {
        stage: stage.to_string(),
        progress_pct: progress_pct.min(100),
        downloaded_mb: (downloaded_mb * 100.0).round() / 100.0,
        total_mb: (total_mb * 100.0).round() / 100.0,
        message: message.into(),
    };
    let _ = handle.emit(UPDATE_PROGRESS_EVENT, payload);
}

/// Parses `v1.5.3`, `1.5.3-rc.1`, `1.6.4-tauri.123` into `(major, minor, patch)`.
pub fn parse_semver(raw: &str) -> (u32, u32, u32) {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean
        .split(['-', '+'])
        .next()
        .unwrap_or(clean)
        .trim();
    let mut parts = core.split('.').map(|p| {
        let digits: String = p.chars().take_while(|c| c.is_ascii_digit()).collect();
        digits.parse::<u32>().unwrap_or(0)
    });
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

pub fn clean_version_label(tag: &str) -> String {
    let trimmed = tag.trim().trim_start_matches(['v', 'V']);
    if trimmed.is_empty() {
        "0.0.0".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Extracts numeric build counter from tags/titles such as:
/// `v1.7.3.65` (CI 4-part tag), `v1.6.4-tauri.123`, `v1.5.3+45`, `v1.5.3-rc.88`,
/// `Huawei E173 Studio v1.7.3 (Build 65)`, `Release #142`.
pub fn extract_build_number(tag: &str, title: &str) -> u64 {
    for src in [tag, title] {
        // 1. 4-part CI tag like `v1.7.3.65`
        let stripped = src.trim().trim_start_matches(['v', 'V']);
        let core = stripped.split(['-', '+', ' ']).next().unwrap_or(stripped);
        let segs: Vec<&str> = core.split('.').collect();
        if segs.len() >= 4 && segs.iter().take(4).all(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())) {
            if let Ok(n) = segs[3].parse::<u64>() {
                if n > 0 {
                    return n;
                }
            }
        }
        // 2. `(Build 65)` / `Build 65` in title
        let lower = src.to_ascii_lowercase();
        if let Some(pos) = lower.find("build") {
            let tail = src[pos + 5..].trim_start_matches([' ', ':', '-', '=', '#']);
            let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u64>() {
                if n > 0 {
                    return n;
                }
            }
        }
        // 3. `+45`
        if let Some((_, plus_part)) = src.split_once('+') {
            let digits: String = plus_part.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u64>() {
                if n > 0 {
                    return n;
                }
            }
        }
        // 4. `-tauri.123` / `-rc.88`
        if let Some((_, suffix)) = src.split_once('-') {
            let mut last_num = 0u64;
            for tok in suffix.split(['.', '-', '_', ' ']) {
                let digits: String = tok.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !digits.is_empty() && digits.len() == tok.len() {
                    if let Ok(n) = digits.parse::<u64>() {
                        last_num = n;
                    }
                }
            }
            if last_num > 0 {
                return last_num;
            }
        }
        // 5. `#142`
        if let Some((_, hash_part)) = src.split_once('#') {
            let digits: String = hash_part.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u64>() {
                if n > 0 {
                    return n;
                }
            }
        }
    }
    0
}

pub fn is_tag_prerelease(tag: &str, api_prerelease: bool) -> bool {
    if api_prerelease {
        return true;
    }
    let lower = tag.to_ascii_lowercase();
    if lower.contains("-rc")
        || lower.contains("-alpha")
        || lower.contains("-beta")
        || lower.contains("-preview")
        || lower.contains("-dev")
        || lower.contains("-tauri.")
    {
        return true;
    }
    // 4-part CI push tags like `v1.7.3.65` are always pre-releases (stable tags are `v1.7.3`).
    let stripped = tag.trim().trim_start_matches(['v', 'V']);
    let segs: Vec<&str> = stripped.split('.').collect();
    segs.len() >= 4 && segs.iter().take(4).all(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
}

pub fn is_newer_release(
    current_version: &str,
    current_build: u64,
    latest_tag: &str,
    latest_build: u64,
) -> bool {
    let cur_sv = parse_semver(current_version);
    let lat_sv = parse_semver(latest_tag);
    if lat_sv != cur_sv {
        return lat_sv > cur_sv;
    }
    latest_build > 0 && latest_build > current_build
}

pub fn open_source_licenses() -> Vec<OpenLicenseItem> {
    vec![
        OpenLicenseItem {
            name: "Huawei E173 Studio".into(),
            license: "MIT".into(),
            purpose: "Основное приложение (Rust + Tauri v2 + React)".into(),
            url: format!("https://github.com/{DEFAULT_GITHUB_REPO}"),
        },
        OpenLicenseItem {
            name: "Tauri v2".into(),
            license: "Apache-2.0 / MIT".into(),
            purpose: "Кроссплатформенный runtime (Windows / Android)".into(),
            url: "https://tauri.app".into(),
        },
        OpenLicenseItem {
            name: "React & TypeScript".into(),
            license: "MIT / Apache-2.0".into(),
            purpose: "Реактивный интерфейс и строгая типизация".into(),
            url: "https://react.dev".into(),
        },
        OpenLicenseItem {
            name: "SQLite / rusqlite".into(),
            license: "Public Domain / MIT".into(),
            purpose: "Локальное WAL-хранилище SMS, звонков и отчётов".into(),
            url: "https://sqlite.org".into(),
        },
        OpenLicenseItem {
            name: "reqwest + rustls".into(),
            license: "Apache-2.0 / MIT".into(),
            purpose: "HTTPS/SOCKS5h-клиент для обновлений и WebDAV".into(),
            url: "https://docs.rs/reqwest".into(),
        },
        OpenLicenseItem {
            name: "sha2 + zip + rust_xlsxwriter".into(),
            license: "MIT / Apache-2.0".into(),
            purpose: "SHA-256 верификация, ZIP-бэкапы и отчёты Excel".into(),
            url: "https://crates.io".into(),
        },
    ]
}
