use crate::core_bridge::{
    app_settings_to_dto, apply_dto_to_app_settings, save_constructor_state_to_settings,
};
use crate::dto::{
    ApiResult, AppSettingsDto, ConstructorStateDto, PopupAlertDto, UpdateCheckResultDto,
    APP_VERSION,
};
use crate::popups::{resize_popup_overlay, sync_popup_overlay};
use crate::state::{save_settings_checked, AppState};
use huawei_e173_studio::core::secrets::{protect_secret, unprotect_secret, SecretMode};
use huawei_e173_studio::core::updater::check_github_release;
use huawei_e173_studio::platform::{apply_autostart_mode, inspect_autostart_status, AutostartMode};
use std::sync::atomic::Ordering;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager, State};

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
        let (current_mode, cur_repair, cur_detail) = inspect_autostart_status();
        let needs_reapply = target_autostart != current_mode
            || (cur_repair && target_autostart != AutostartMode::Disabled);
        let (applied_mode, applied_repair, applied_detail, autostart_note) = if needs_reapply {
            match apply_autostart_mode(target_autostart) {
                Ok((m, rep, detail)) => (m, rep, detail.clone(), format!("Автозапуск -> {m:?} ({detail}, repair={rep})")),
                Err(err) => (current_mode, cur_repair, cur_detail, format!("Ошибка смены автозапуска: {err}")),
            }
        } else {
            (current_mode, cur_repair, cur_detail, String::new())
        };

        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        apply_dto_to_app_settings(&mut g.settings, &settings);
        save_settings_checked(&g.storage, &g.settings)?;
        let out = app_settings_to_dto(
            &g.settings,
            g.storage.root_dir(),
            applied_mode,
            applied_repair,
            applied_detail,
        );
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
                "Настройки сохранены (rev={}, trayOnClose={}, autostart={}, balance_opts: cusd_reset={}, ussd_retry={}s, post_call={}s)",
                out.settings_revision,
                out.tray_on_close,
                out.autostart,
                out.balance_cusd_reset_before,
                out.balance_ussd_retry_sec,
                out.balance_post_call_cooldown_sec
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
pub async fn settings_repair_autostart(
    state: State<'_, AppState>,
) -> Result<ApiResult<AppSettingsDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let (cur_mode, cur_repair, cur_detail) = inspect_autostart_status();
        let (applied_mode, applied_repair, applied_detail, msg) = if cur_mode == AutostartMode::Disabled {
            (cur_mode, cur_repair, cur_detail, "Автозапуск отключён — исправление не требуется".to_string())
        } else {
            match apply_autostart_mode(cur_mode) {
                Ok((m, rep, detail)) => (m, rep, detail.clone(), format!("Путь автозапуска обновлён: {detail}")),
                Err(err) => {
                    let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
                    g.activity.record(
                        "WARN",
                        "Autostart",
                        "",
                        "",
                        &format!("Ошибка исправления пути автозапуска ({cur_mode:?}): {err}"),
                        Some(t0.elapsed().as_millis() as u64),
                        Some("AUTOSTART_REPAIR_ERR".into()),
                    );
                    return Err(format!("Не удалось обновить автозапуск: {err}"));
                }
            }
        };

        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        let out = app_settings_to_dto(
            &g.settings,
            g.storage.root_dir(),
            applied_mode,
            applied_repair,
            applied_detail,
        );
        let elapsed = t0.elapsed().as_millis() as u64;
        g.activity.record(
            if applied_repair { "WARN" } else { "INFO" },
            "Autostart",
            "",
            "",
            &format!("{msg} (repair={applied_repair})"),
            Some(elapsed),
            None,
        );
        Ok(ApiResult::ok(out, msg, elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub fn settings_set_master_password(
    state: State<'_, AppState>,
    password: String,
) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    let trimmed = password.trim().to_string();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    if !trimmed.is_empty() {
        // Clone the first Argon2 secret before calling activity.record() to avoid E0502 borrow conflict on `g`.
        let argon2_candidate = [
            g.settings.sim_pin_obf.as_str(),
            g.settings.webdav_pass_obf.as_str(),
            g.settings.ras_password_obf.as_str(),
        ]
        .into_iter()
        .find(|s| s.starts_with("argon2:"))
        .map(ToString::to_string);

        if let Some(candidate) = argon2_candidate {
            if let Err(err) = unprotect_secret(&candidate, Some(&trimmed)) {
                let elapsed = t0.elapsed().as_millis() as u64;
                g.activity.record(
                    "WARN",
                    "SecretStore",
                    "",
                    "",
                    "Неверный мастер-пароль при проверке сохранённого секрета (***)",
                    Some(elapsed),
                    Some("SECRET_MP_MISMATCH".into()),
                );
                return Err(format!("Проверка мастер-пароля не пройдена: {err}"));
            }
        }
    }
    let has_mp = !trimmed.is_empty();
    g.master_password = has_mp.then_some(trimmed);
    let elapsed = t0.elapsed().as_millis() as u64;
    let msg = if has_mp {
        "Мастер-пароль применён в текущей сессии (секрет маскирован)"
    } else {
        "Мастер-пароль очищен в текущей сессии"
    };
    g.activity
        .record("INFO", "SecretStore", "", "", msg, Some(elapsed), None);
    Ok(ApiResult::ok(has_mp, msg, elapsed))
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

pub fn trigger_app_restart(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let (exe_path, data_dir, has_custom_dir) = {
        let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        let exe = std::env::current_exe()
            .map_err(|e| format!("Не удалось определить путь к exe: {e}"))?;
        let _ = save_settings_checked(&g.storage, &g.settings);
        g.activity.record(
            "INFO",
            "Runtime",
            "",
            "",
            "Полный перезапуск приложения запрошен пользователем",
            None,
            None,
        );
        g.db.checkpoint_truncate();
        (exe, g.storage.root_dir().to_path_buf(), g.has_custom_data_dir)
    };

    let mut cmd = std::process::Command::new(&exe_path);
    cmd.arg("--wait-pid").arg(std::process::id().to_string());
    if has_custom_dir {
        cmd.arg("--data-dir").arg(&data_dir);
    }
    cmd.spawn()
        .map_err(|e| format!("Не удалось запустить новый экземпляр: {e}"))?;

    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(160));
        handle.exit(0);
    });
    Ok(())
}

#[tauri::command]
pub fn app_restart(app: AppHandle, state: State<'_, AppState>) -> Result<ApiResult<bool>, String> {
    trigger_app_restart(&app, &state)?;
    Ok(ApiResult::ok(true, "Перезапуск Huawei E173 Studio...", 1))
}

#[tauri::command]
pub fn popup_push(
    app: AppHandle,
    state: State<'_, AppState>,
    alert: PopupAlertDto,
) -> Result<ApiResult<Vec<PopupAlertDto>>, String> {
    let (list, corner) = {
        let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.popups.retain(|p| p.id != alert.id);
        g.popups.push(alert);
        if g.popups.len() > 4 {
            let overflow = g.popups.len() - 4;
            g.popups.drain(0..overflow);
        }
        let corner = if g.settings.popup_corner.is_empty() {
            "bottom-right".to_string()
        } else {
            g.settings.popup_corner.clone()
        };
        (g.popups.clone(), corner)
    };
    sync_popup_overlay(&app, &list, &corner);
    Ok(ApiResult::ok(list, "Уведомление показано", 1))
}

#[tauri::command]
pub fn popup_dismiss(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<ApiResult<Vec<PopupAlertDto>>, String> {
    let (list, corner) = {
        let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.popups.retain(|p| p.id != id);
        let corner = if g.settings.popup_corner.is_empty() {
            "bottom-right".to_string()
        } else {
            g.settings.popup_corner.clone()
        };
        (g.popups.clone(), corner)
    };
    sync_popup_overlay(&app, &list, &corner);
    Ok(ApiResult::ok(list, "Уведомление закрыто", 1))
}

#[tauri::command]
pub fn popup_get_all(state: State<'_, AppState>) -> Result<ApiResult<Vec<PopupAlertDto>>, String> {
    let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    Ok(ApiResult::ok(g.popups.clone(), "OK", 0))
}

#[tauri::command]
pub fn popup_get_theme(state: State<'_, AppState>) -> Result<ApiResult<String>, String> {
    let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    Ok(ApiResult::ok(g.settings.theme_mode.clone(), "OK", 0))
}

#[tauri::command]
pub fn popup_resize(
    app: AppHandle,
    state: State<'_, AppState>,
    height: f64,
) -> Result<ApiResult<bool>, String> {
    let corner = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        if g.settings.popup_corner.is_empty() {
            "bottom-right".to_string()
        } else {
            g.settings.popup_corner.clone()
        }
    };
    resize_popup_overlay(&app, height, &corner);
    Ok(ApiResult::ok(true, "OK", 0))
}

#[tauri::command]
pub fn popup_action(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    action: String,
) -> Result<ApiResult<bool>, String> {
    let (removed, remaining, corner) = {
        let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        let removed = g.popups.iter().find(|p| p.id == id).cloned();
        g.popups.retain(|p| p.id != id);
        let corner = if g.settings.popup_corner.is_empty() {
            "bottom-right".to_string()
        } else {
            g.settings.popup_corner.clone()
        };
        (removed, g.popups.clone(), corner)
    };
    sync_popup_overlay(&app, &remaining, &corner);
    if let Some(alert) = removed {
        if action == "accept" || action == "open" {
            if let Some(main_win) = app.get_webview_window("main") {
                let _ = main_win.unminimize();
                let _ = main_win.show();
                let _ = main_win.set_focus();
            }
        }
        let payload = serde_json::json!({ "action": action, "alert": alert });
        let _ = app.emit_to("main", "asrx://popup-action", payload);
    }
    Ok(ApiResult::ok(true, "OK", 1))
}

#[tauri::command]
pub fn test_alert_sound(
    state: State<'_, AppState>,
    kind: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let (sounds_dir, file) = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        let f = if kind == "call" {
            g.settings.call_ringtone_file.clone()
        } else {
            g.settings.sms_sound_file.clone()
        };
        (g.storage.sounds_dir(), f)
    };
    let msg = crate::sound::play_alert_sound(&sounds_dir, &file, &kind);
    let elapsed = t0.elapsed().as_millis() as u64;
    if let Ok(mut g) = state.inner.lock() {
        g.activity.record("DIAG", "Sound", "", "", &msg, Some(elapsed), None);
    }
    Ok(ApiResult::ok(msg.clone(), msg, elapsed))
}

#[tauri::command]
pub fn window_save_active_tab(
    state: State<'_, AppState>,
    tab: String,
) -> Result<ApiResult<bool>, String> {
    let trimmed = tab.trim();
    if trimmed.is_empty() {
        return Ok(ApiResult::ok(false, "empty", 0));
    }
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    if g.settings.last_active_tab != trimmed {
        g.settings.last_active_tab = trimmed.to_string();
        let _ = save_settings_checked(&g.storage, &g.settings);
    }
    Ok(ApiResult::ok(true, "OK", 0))
}

#[tauri::command]
pub fn window_mark_ready(
    app: AppHandle,
    state: State<'_, AppState>,
    ui_ready_ms: Option<u64>,
) -> Result<ApiResult<bool>, String> {
    let (started_minimized, should_maximize) = {
        let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.boot_ui_ms = ui_ready_ms;
        let max = g.settings.remember_window_state
            && g.settings
                .main_window_geo
                .as_ref()
                .map(|geo| geo.maximized)
                .unwrap_or(false);
        (g.started_minimized, max)
    };
    let in_tray = state.minimized_to_tray.load(Ordering::Relaxed);
    let already_shown = state.main_window_shown.swap(true, Ordering::SeqCst);
    state.minimize_trim_seq.fetch_add(1, Ordering::SeqCst);

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        if !started_minimized && !in_tray && !already_shown {
            if let Some(win) = app.get_webview_window("main") {
                if should_maximize {
                    let _ = win.maximize();
                }
                let _ = win.show();
                let _ = win.set_focus();
            }
            if let Ok(mut g) = state.inner.lock() {
                g.activity.record(
                    "INFO",
                    "Boot",
                    "",
                    "",
                    &format!(
                        "Главное окно показано плавно после готовности UI (ui={}мс, maximize={})",
                        ui_ready_ms.unwrap_or(0),
                        should_maximize
                    ),
                    ui_ready_ms,
                    None,
                );
            }
        } else if started_minimized || in_tray {
            if let Some(win) = app.get_webview_window("main") {
                if !already_shown {
                    let _ = win.hide();
                }
            }
            if let Ok(mut g) = state.inner.lock() {
                g.activity.record(
                    "DIAG",
                    "Boot",
                    "",
                    "",
                    &format!(
                        "UI прогрет в фоне (ui={}мс, --minimized: окно остаётся скрытым в трее)",
                        ui_ready_ms.unwrap_or(0)
                    ),
                    ui_ready_ms,
                    None,
                );
            }
        }
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (&app, should_maximize, already_shown);
        if let Ok(mut g) = state.inner.lock() {
            g.activity.record(
                "INFO",
                "Boot",
                "",
                "",
                &format!("UI готов (ui={}мс)", ui_ready_ms.unwrap_or(0)),
                ui_ready_ms,
                None,
            );
        }
    }

    Ok(ApiResult::ok(!started_minimized && !in_tray, "OK", ui_ready_ms.unwrap_or(0)))
}

#[tauri::command]
pub fn clipboard_copy_text(
    state: State<'_, AppState>,
    text: String,
) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    match huawei_e173_studio::platform::copy_to_clipboard(&text) {
        Ok(()) => {
            let elapsed = t0.elapsed().as_millis() as u64;
            if let Ok(mut g) = state.inner.lock() {
                g.activity.record(
                    "DIAG",
                    "Clipboard",
                    "",
                    "",
                    &format!("Скопировано в буфер обмена ОС (len={})", text.chars().count()),
                    Some(elapsed),
                    None,
                );
            }
            Ok(ApiResult::ok(true, "Скопировано в буфер обмена", elapsed))
        }
        Err(e) => {
            let elapsed = t0.elapsed().as_millis() as u64;
            let err_msg = format!("Ошибка копирования в буфер ОС: {e:#}");
            if let Ok(mut g) = state.inner.lock() {
                g.activity.record(
                    "WARN",
                    "Clipboard",
                    "",
                    "",
                    &err_msg,
                    Some(elapsed),
                    Some("CLIPBOARD_ERR".into()),
                );
            }
            Err(err_msg)
        }
    }
}
