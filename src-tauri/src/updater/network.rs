use crate::updater::parser::{
    parse_atom_releases, parse_checksum_for_asset, parse_expanded_assets_html, pick_best_assets,
    GhAsset, GhRelease, NormalizedRelease,
};
use crate::updater::{
    clean_version_label, emit_progress, extract_build_number, is_newer_release,
    is_tag_prerelease, parse_semver, AppUpdateCheckResult,
};
use reqwest::{Client, Proxy, StatusCode};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::AppHandle;
use tokio::net::TcpStream;

const MIN_UPDATE_BYTES: u64 = 250 * 1024;
const SOCKS_PORTS: [u16; 2] = [10808, 10809];

async fn detect_local_socks5_port() -> Option<u16> {
    for port in SOCKS_PORTS {
        let addr = format!("127.0.0.1:{port}");
        let res = tokio::time::timeout(Duration::from_millis(150), TcpStream::connect(&addr)).await;
        if let Ok(Ok(_)) = res {
            return Some(port);
        }
    }
    None
}

fn build_client(
    current_version: &str,
    socks_port: Option<u16>,
    timeout_secs: u64,
) -> Result<Client, String> {
    let mut builder = Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(format!("HuaweiE173Studio/{current_version}"));
    if let Some(port) = socks_port {
        let proxy = Proxy::all(format!("socks5h://127.0.0.1:{port}"))
            .map_err(|e| format!("Ошибка конфигурации SOCKS5h-прокси: {e}"))?;
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|e| format!("Не удалось создать HTTP-клиент: {e}"))
}

fn should_retry_via_proxy(status: StatusCode) -> bool {
    status == StatusCode::FORBIDDEN
        || status == StatusCode::TOO_MANY_REQUESTS
        || status.is_server_error()
}

async fn send_get_with_fallback(
    url: &str,
    accept: &str,
    current_version: &str,
    timeout_secs: u64,
) -> Result<(reqwest::Response, bool), String> {
    let direct = build_client(current_version, None, timeout_secs)?;
    let fallback_err = match direct.get(url).header("Accept", accept).send().await {
        Ok(resp) if resp.status().is_success() => return Ok((resp, false)),
        Ok(resp) if !should_retry_via_proxy(resp.status()) => {
            return Err(format!("HTTP {} ({url})", resp.status().as_u16()));
        }
        Ok(resp) => format!("HTTP {} ({url})", resp.status().as_u16()),
        Err(e) => format!("Сетевая ошибка ({url}): {e}"),
    };

    if let Some(port) = detect_local_socks5_port().await {
        let proxied = build_client(current_version, Some(port), timeout_secs)?;
        if let Ok(resp) = proxied.get(url).header("Accept", accept).send().await {
            if resp.status().is_success() {
                return Ok((resp, true));
            }
            return Err(format!(
                "HTTP {} через SOCKS5h:{port} ({url})",
                resp.status().as_u16()
            ));
        }
    }

    Err(fallback_err)
}

async fn fetch_expanded_assets(repo: &str, tag: &str, current_version: &str) -> Vec<GhAsset> {
    let url = format!("https://github.com/{repo}/releases/expanded_assets/{tag}");
    let Ok((resp, _)) = send_get_with_fallback(&url, "text/html", current_version, 10).await else {
        return Vec::new();
    };
    let Ok(html) = resp.text().await else {
        return Vec::new();
    };
    parse_expanded_assets_html(repo, &html)
}

pub async fn check_github_updates(
    repo: &str,
    current_version: &str,
    current_build: u64,
    include_prereleases: bool,
) -> Result<AppUpdateCheckResult, String> {
    let clean_repo = repo.trim().trim_matches('/');
    if clean_repo.is_empty() || !clean_repo.contains('/') {
        return Err("Укажите репозиторий в формате owner/repo".into());
    }

    let api_url = format!("https://api.github.com/repos/{clean_repo}/releases?per_page=100");
    let (mut releases, mut source_label) = match send_get_with_fallback(
        &api_url,
        "application/vnd.github+json",
        current_version,
        15,
    )
    .await
    {
        Ok((resp, via_proxy)) => {
            let parsed: Vec<GhRelease> = resp
                .json()
                .await
                .map_err(|e| format!("Ошибка разбора ответа GitHub API: {e}"))?;
            let normalized = parsed
                .into_iter()
                .filter(|r| !r.draft)
                .map(|r| NormalizedRelease {
                    prerelease: is_tag_prerelease(&r.tag_name, r.prerelease),
                    title: r.name.unwrap_or_else(|| r.tag_name.clone()),
                    tag: r.tag_name,
                    html_url: r.html_url,
                    notes: r.body.unwrap_or_default(),
                    assets: r.assets,
                })
                .collect::<Vec<_>>();
            let src = if via_proxy {
                "GitHub API (SOCKS5h)"
            } else {
                "GitHub API"
            };
            (normalized, src)
        }
        Err(_) => {
            let atom_url = format!("https://github.com/{clean_repo}/releases.atom");
            let (resp, via_proxy) = send_get_with_fallback(
                &atom_url,
                "application/atom+xml,application/xml",
                current_version,
                15,
            )
            .await?;
            let xml = resp
                .text()
                .await
                .map_err(|e| format!("Ошибка чтения releases.atom: {e}"))?;
            let parsed = parse_atom_releases(&xml);
            let src = if via_proxy {
                "Atom Feed (SOCKS5h)"
            } else {
                "Atom Feed"
            };
            (parsed, src)
        }
    };

    if !include_prereleases {
        releases.retain(|r| !r.prerelease);
    }

    let channel = if include_prereleases { "rc" } else { "stable" }.to_string();
    let best = releases.into_iter().max_by_key(|r| {
        let sv = parse_semver(&r.tag);
        let bn = extract_build_number(&r.tag, &r.title);
        (sv, bn)
    });

    let Some(mut chosen) = best else {
        let ch_name = if include_prereleases { "RC" } else { "Стабильный" };
        return Ok(AppUpdateCheckResult {
            current_version: current_version.to_string(),
            current_build,
            latest_version: current_version.to_string(),
            latest_build: current_build,
            latest_tag: format!("v{current_version}"),
            is_prerelease: false,
            update_available: false,
            asset_name: None,
            asset_url: None,
            asset_size: None,
            checksums_url: None,
            release_url: format!("https://github.com/{clean_repo}/releases"),
            release_notes: String::new(),
            channel,
            source: source_label.to_string(),
            message: format!("Подходящие релизы в канале «{ch_name}» не найдены ({source_label})"),
        });
    };

    if chosen.assets.is_empty() {
        chosen.assets = fetch_expanded_assets(clean_repo, &chosen.tag, current_version).await;
        if source_label.starts_with("Atom") && !chosen.assets.is_empty() {
            source_label = if source_label.contains("SOCKS5h") {
                "Atom + Assets (SOCKS5h)"
            } else {
                "Atom + Assets"
            };
        }
    }

    let latest_build = extract_build_number(&chosen.tag, &chosen.title);
    let latest_version = clean_version_label(&chosen.tag);
    let update_available =
        is_newer_release(current_version, current_build, &chosen.tag, latest_build);
    let (best_asset, checksums_url) = pick_best_assets(&chosen.assets);

    let msg = if update_available {
        format!(
            "Доступно обновление v{latest_version}{} ({source_label})",
            if latest_build > 0 {
                format!(" · сборка #{latest_build}")
            } else {
                String::new()
            }
        )
    } else {
        format!("Установлена актуальная версия v{current_version} ({source_label})")
    };

    Ok(AppUpdateCheckResult {
        current_version: current_version.to_string(),
        current_build,
        latest_version,
        latest_build,
        latest_tag: chosen.tag,
        is_prerelease: chosen.prerelease,
        update_available,
        asset_name: best_asset.map(|a| a.name.clone()),
        asset_url: best_asset.map(|a| a.browser_download_url.clone()),
        asset_size: best_asset.and_then(|a| if a.size > 0 { Some(a.size) } else { None }),
        checksums_url,
        release_url: chosen.html_url,
        release_notes: chosen.notes,
        channel,
        source: source_label.to_string(),
        message: msg,
    })
}

pub async fn download_and_verify_asset(
    app: Option<&AppHandle>,
    updates_dir: &Path,
    asset_url: &str,
    asset_name: &str,
    checksums_url: Option<&str>,
    current_version: &str,
) -> Result<PathBuf, String> {
    let safe_name = Path::new(asset_name)
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Некорректное имя файла обновления".to_string())?;

    fs::create_dir_all(updates_dir)
        .map_err(|e| format!("Не удалось создать папку UserData/Updates: {e}"))?;

    let mut expected_sha256: Option<String> = None;
    if let Some(cs_url) = checksums_url.map(str::trim).filter(|s| !s.is_empty()) {
        emit_progress(app, "checksum", 5, 0.0, 0.0, "Загрузка контрольных сумм SHA-256...");
        if let Ok((resp, _)) = send_get_with_fallback(cs_url, "text/plain", current_version, 15).await
        {
            if let Ok(body) = resp.text().await {
                expected_sha256 = parse_checksum_for_asset(&body, safe_name);
            }
        }
    }

    emit_progress(
        app,
        "downloading",
        8,
        0.0,
        0.0,
        format!("Подключение к {safe_name}..."),
    );
    let (mut resp, via_proxy) =
        send_get_with_fallback(asset_url, "application/octet-stream", current_version, 300).await?;

    let total_bytes = resp.content_length().unwrap_or(0);
    let total_mb = total_bytes as f64 / (1024.0 * 1024.0);
    let part_path = updates_dir.join(format!("{safe_name}.part"));
    let final_path = updates_dir.join(safe_name);

    let mut file = File::create(&part_path)
        .map_err(|e| format!("Не удалось создать {}: {e}", part_path.display()))?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now();

    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if let Err(e) = file.write_all(&chunk) {
                    let _ = fs::remove_file(&part_path);
                    return Err(format!("Ошибка записи {}: {e}", part_path.display()));
                }
                hasher.update(&chunk);
                downloaded = downloaded.saturating_add(chunk.len() as u64);

                if last_emit.elapsed() >= Duration::from_millis(120) {
                    last_emit = Instant::now();
                    let dl_mb = downloaded as f64 / (1024.0 * 1024.0);
                    let pct = if total_bytes > 0 {
                        (10 + ((downloaded as f64 / total_bytes as f64) * 75.0) as u8).min(85)
                    } else {
                        45
                    };
                    let via = if via_proxy { " [SOCKS5h]" } else { "" };
                    emit_progress(
                        app,
                        "downloading",
                        pct,
                        dl_mb,
                        total_mb,
                        format!("Скачивание {safe_name}{via}: {dl_mb:.2} МБ"),
                    );
                }
            }
            Ok(None) => break,
            Err(e) => {
                let _ = fs::remove_file(&part_path);
                return Err(format!("Сбой загрузки {safe_name}: {e}"));
            }
        }
    }

    let _ = file.sync_all();
    drop(file);

    let dl_mb = downloaded as f64 / (1024.0 * 1024.0);
    if downloaded < MIN_UPDATE_BYTES {
        let _ = fs::remove_file(&part_path);
        return Err(format!(
            "Скачанный файл слишком мал ({downloaded} байт < 250 КБ) — возможно страница ошибки"
        ));
    }

    emit_progress(
        app,
        "verifying",
        87,
        dl_mb,
        total_mb,
        "Проверка контрольной суммы SHA-256...",
    );
    let actual_hex = hex::encode(hasher.finalize());
    if let Some(expected) = expected_sha256 {
        if !actual_hex.eq_ignore_ascii_case(&expected) {
            let _ = fs::remove_file(&part_path);
            return Err(format!(
                "Контрольная сумма SHA-256 не совпала! Ожидалось {expected}, получено {actual_hex}"
            ));
        }
    }

    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    fs::rename(&part_path, &final_path).map_err(|e| {
        let _ = fs::remove_file(&part_path);
        format!("Не удалось завершить загрузку файла: {e}")
    })?;

    Ok(final_path)
}
