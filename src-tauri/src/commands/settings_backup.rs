use crate::core_bridge::{
    app_settings_to_dto, apply_dto_to_app_settings, save_constructor_state_to_settings,
};
use crate::dto::{ApiResult, AppSettingsDto, ConstructorStateDto, UpdateCheckResultDto, APP_VERSION};
use crate::state::{save_settings_checked, AppState};
use huawei_e173_studio::core::secrets::{protect_secret, SecretMode};
use huawei_e173_studio::core::updater::check_github_release;
use huawei_e173_studio::platform::{apply_autostart_mode, inspect_autostart_status, AutostartMode};
use std::time::Instant;
use tauri::State;

#[tauri::command]
pub async fn settings_save(
    state: State<'_, AppState>,
    settings: AppSettingsDto,
) -> Result<ApiResult<AppSettingsDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let target_autostart = if settings.autostart.contains("HKCU") {
            AutostartMode::RegistryRun
        } else if settings.autostart.contains("Startup") {
            AutostartMode::StartupShortcut
        } else {
            AutostartMode::Disabled
        };
        let (current_mode, _, _) = inspect_autostart_status();
        let (applied_mode, autostart_note) = if target_autostart != current_mode {
            match apply_autostart_mode(target_autostart) {
                Ok((m, _rep, detail)) => (m, format!("Автозапуск -> {m:?} ({detail})")),
                Err(err) => (current_mode, format!("Ошибка смены автозапуска: {err}")),
            }
        } else {
            (current_mode, String::new())
        };

        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        apply_dto_to_app_settings(&mut g.settings, &settings);
        save_settings_checked(&g.storage, &g.settings)?;
        let out = app_settings_to_dto(&g.settings, g.storage.root_dir(), applied_mode);
        let elapsed = t0.elapsed().as_millis() as u64;
        if !autostart_note.is_empty() {
            g.activity.record(
                if autostart_note.starts_with("Ошибка") { "WARN" } else { "INFO" },
                "Autostart",
                "",
                "",
                &autostart_note,
                Some(elapsed),
                None,
            );
        }
        g.activity.record(
            "INFO",
            "Settings",
            "",
            "",
            &format!(
                "Настройки сохранены (rev={}, trayOnClose={}, autostart={})",
                out.settings_revision, out.tray_on_close, out.autostart
            ),
            Some(elapsed),
            None,
        );
        Ok(ApiResult::ok(out, "Сохранено в UserData/settings.json", elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub fn settings_save_pin(
    state: State<'_, AppState>,
    pin: String,
) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    let trimmed = pin.trim();
    if !trimmed.is_empty()
        && (!(4..=8).contains(&trimmed.len()) || !trimmed.chars().all(|c| c.is_ascii_digit()))
    {
        return Err("PIN должен содержать от 4 до 8 цифр (либо пусто для сброса)".into());
    }
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    if trimmed.is_empty() {
        g.settings.sim_pin_obf = String::new();
    } else {
        let mode = SecretMode::from_str_mode(&g.settings.secret_mode);
        let mp = g.master_password.clone();
        let enc = protect_secret(trimmed, mode, mp.as_deref()).map_err(|e| format!("{e}"))?;
        g.settings.sim_pin_obf = enc;
    }
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    save_settings_checked(&g.storage, &g.settings)?;
    let has_pin = !g.settings.sim_pin_obf.is_empty();
    let elapsed = t0.elapsed().as_millis() as u64;
    let status = if has_pin {
        "PIN зашифрован и сохранён в SecretStore"
    } else {
        "PIN очищен"
    };
    g.activity.record(
        "INFO",
        "SecretStore",
        "",
        "",
        &format!("{status} pin=***"),
        Some(elapsed),
        None,
    );
    Ok(ApiResult::ok(has_pin, status, elapsed))
}

#[tauri::command]
pub async fn backup_create_now(state: State<'_, AppState>) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let (storage, db) = {
            let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            (g.storage.clone(), g.db.clone())
        };
        let dir = storage
            .create_scheduled_full_backup(&db)
            .map_err(|e| format!("{e}"))?;
        let path = dir.to_string_lossy().to_string();
        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.activity.record(
            "INFO",
            "Backup",
            "",
            "",
            &format!("Создан полный бэкап (VACUUM INTO) -> {path}"),
            Some(elapsed),
            None,
        );
        Ok(ApiResult::ok(
            path,
            "Бэкап создан в UserData/Backups/",
            elapsed,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn updater_check_releases(
    state: State<'_, AppState>,
) -> Result<ApiResult<UpdateCheckResultDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let rt = state.runtime()?;

    tauri::async_runtime::spawn_blocking(move || {
        let (enabled, repo) = {
            let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            (g.settings.check_updates_enabled, g.settings.github_repo.clone())
        };
        if !enabled {
            let res = UpdateCheckResultDto {
                current_version: APP_VERSION.into(),
                latest_version: APP_VERSION.into(),
                update_available: false,
                release_url: format!("https://github.com/{repo}/releases"),
                message: "Проверка GitHub Releases отключена в настройках (включите опцию при необходимости)".into(),
            };
            return Ok(ApiResult::ok(
                res,
                "Проверка обновлений отключена",
                t0.elapsed().as_millis() as u64,
            ));
        }

        let outcome = rt
            .block_on(check_github_release(&repo, APP_VERSION))
            .map_err(|e| format!("Ошибка проверки GitHub Releases: {e}"))?;
        let msg = if outcome.has_update {
            format!(
                "Доступна новая версия v{} (текущая v{}). Автоскачивание отключено.",
                outcome.latest_version, outcome.current_version
            )
        } else {
            format!(
                "Установлена актуальная версия v{} (автоскачивание отключено)",
                outcome.current_version
            )
        };
        let res = UpdateCheckResultDto {
            current_version: outcome.current_version,
            latest_version: outcome.latest_version,
            update_available: outcome.has_update,
            release_url: outcome.release_url,
            message: msg.clone(),
        };
        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.activity
            .record("INFO", "Updater", "", "", &msg, Some(elapsed), None);
        Ok(ApiResult::ok(res, "Проверка обновлений завершена", elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub fn constructor_save_state(
    state: State<'_, AppState>,
    constructor_state: ConstructorStateDto,
) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    save_constructor_state_to_settings(&mut g.settings, &constructor_state);
    let _ = save_settings_checked(&g.storage, &g.settings);
    Ok(ApiResult::ok(
        true,
        "Конструктор сохранён в settings.json",
        t0.elapsed().as_millis() as u64,
    ))
}

#[tauri::command]
pub fn task_presets_save(
    state: State<'_, AppState>,
    presets: serde_json::Value,
) -> Result<ApiResult<serde_json::Value>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    g.settings.extra.insert("taskPresets".into(), presets.clone());
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    save_settings_checked(&g.storage, &g.settings)?;
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity.record(
        "INFO",
        "TaskPresets",
        "",
        "",
        "Таблица пресетов задач сохранена в UserData/settings.json",
        Some(elapsed),
        None,
    );
    Ok(ApiResult::ok(
        presets,
        "Пресеты задач сохранены в settings.json",
        elapsed,
    ))
}
