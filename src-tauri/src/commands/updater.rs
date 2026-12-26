use crate::dto::APP_VERSION;
use crate::state::{save_settings_checked, AppState};
use crate::updater::apply::{
    apply_downloaded_update, create_profile_backup_zip, open_updates_directory,
};
use crate::updater::network::{check_github_updates, download_and_verify_asset};
use crate::updater::{
    current_build_number, emit_progress, open_source_licenses, AboutBundlePayload,
    AppUpdateCheckResult, DEFAULT_GITHUB_REPO,
};
use std::time::Duration;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn check_app_update(
    state: State<'_, AppState>,
    repo: Option<String>,
    include_prereleases: bool,
) -> Result<AppUpdateCheckResult, String> {
    let resolved_repo = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        let candidate = repo.unwrap_or_default();
        if !candidate.trim().is_empty() {
            candidate.trim().to_string()
        } else if !g.settings.github_repo.trim().is_empty() {
            g.settings.github_repo.trim().to_string()
        } else {
            DEFAULT_GITHUB_REPO.to_string()
        }
    };

    let build = current_build_number();
    let result = check_github_updates(&resolved_repo, APP_VERSION, build, include_prereleases).await;

    if let Ok(mut g) = state.inner.lock() {
        match &result {
            Ok(info) => {
                g.activity.record(
                    "DIAG",
                    "Updater",
                    "",
                    "",
                    &format!(
                        "Check ({}, ch={}): cur=v{}#{} -> latest={} (v{}#{}) avail={} asset={}",
                        info.source,
                        info.channel,
                        info.current_version,
                        info.current_build,
                        info.latest_tag,
                        info.latest_version,
                        info.latest_build,
                        info.update_available,
                        info.asset_name.as_deref().unwrap_or("—")
                    ),
                    None,
                    None,
                );
            }
            Err(err) => {
                g.activity.record(
                    "WARN",
                    "Updater",
                    "",
                    "",
                    &format!("Ошибка проверки обновлений (cur=v{APP_VERSION}#{build}): {err}"),
                    None,
                    Some("UPD_CHECK_ERR".into()),
                );
            }
        }
    }

    result
}

#[tauri::command]
pub async fn download_and_install_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_url: String,
    asset_name: String,
    checksums_url: Option<String>,
) -> Result<String, String> {
    let trimmed_url = asset_url.trim().to_string();
    if !trimmed_url.starts_with("https://") {
        return Err("Разрешены только HTTPS-ссылки GitHub Releases".into());
    }

    let (user_data_dir, read_only) = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        (g.storage.root_dir().to_path_buf(), g.storage.is_read_only())
    };
    if read_only {
        return Err(
            "Папка UserData/ открыта только для чтения — автообновление невозможно".into(),
        );
    }

    let updates_dir = user_data_dir.join("Updates");
    let downloaded = match download_and_verify_asset(
        Some(&app),
        &updates_dir,
        &trimmed_url,
        &asset_name,
        checksums_url.as_deref(),
        APP_VERSION,
    )
    .await
    {
        Ok(p) => p,
        Err(err) => {
            emit_progress(Some(&app), "error", 0, 0.0, 0.0, &err);
            if let Ok(mut g) = state.inner.lock() {
                g.activity.record(
                    "ERR",
                    "Updater",
                    "",
                    "",
                    &err,
                    None,
                    Some("UPD_DL_ERR".into()),
                );
            }
            return Err(err);
        }
    };

    emit_progress(
        Some(&app),
        "backing_up",
        90,
        0.0,
        0.0,
        "Сохранение SQLite WAL и ZIP-бэкап UserData/...",
    );

    {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.db.checkpoint_truncate();
        let _ = save_settings_checked(&g.storage, &g.settings);
    }

    if let Err(err) = create_profile_backup_zip(&user_data_dir, APP_VERSION) {
        emit_progress(Some(&app), "error", 90, 0.0, 0.0, &err);
        if let Ok(mut g) = state.inner.lock() {
            g.activity.record("ERR", "Updater", "", "", &format!("Бэкап перед обновлением не удался: {err}"), None, Some("UPD_BACKUP_ERR".into()));
        }
        return Err(err);
    }

    let outcome = match apply_downloaded_update(Some(&app), &downloaded, &user_data_dir) {
        Ok(res) => res,
        Err(err) => {
            emit_progress(Some(&app), "error", 94, 0.0, 0.0, &err);
            if let Ok(mut g) = state.inner.lock() {
                g.activity.record("ERR", "Updater", "", "", &format!("Ошибка горячей замены .exe: {err}"), None, Some("UPD_APPLY_ERR".into()));
            }
            return Err(err);
        }
    };

    if let Ok(mut g) = state.inner.lock() {
        g.activity.record(
            "INFO",
            "Updater",
            "",
            "",
            &outcome.message,
            None,
            None,
        );
    }

    if outcome.should_exit {
        let exit_handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(260));
            exit_handle.exit(0);
        });
    }

    Ok(outcome.message)
}

#[tauri::command]
pub fn open_updates_folder(state: State<'_, AppState>) -> Result<String, String> {
    let user_data_dir = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.storage.root_dir().to_path_buf()
    };
    open_updates_directory(&user_data_dir)
}

#[tauri::command]
pub fn get_about_bundle(state: State<'_, AppState>) -> Result<AboutBundlePayload, String> {
    let (repo, updates_dir) = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        let repo = if g.settings.github_repo.trim().is_empty() {
            DEFAULT_GITHUB_REPO.to_string()
        } else {
            g.settings.github_repo.trim().to_string()
        };
        let updates = g.storage.root_dir().join("Updates").to_string_lossy().to_string();
        (repo, updates)
    };

    Ok(AboutBundlePayload {
        app_name: "Huawei E173 Studio".into(),
        version: APP_VERSION.to_string(),
        build_number: current_build_number(),
        platform: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        repo,
        updates_dir,
        changelog_md: include_str!("../../../CHANGELOG.md").to_string(),
        licenses: open_source_licenses(),
    })
}
