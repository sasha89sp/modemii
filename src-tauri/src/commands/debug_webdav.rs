use crate::automation_outbox::get_outbox_telemetry;
use crate::com_guard::{acquire_com_lock, describe_com_lock_owner, drain_pending_contentions};
use crate::diagnostics::{
    build_debug_telemetry, build_full_session_report, collect_runtime_diag_snapshot,
};
use crate::dto::{
    ActivityEventDto, ActivityPageDto, ApiResult, DebugTelemetryDto, ExportBundleResultDto,
    ScreenshotResultDto, SessionReportResultDto, WebDavConfigDto,
};
use crate::state::{save_settings_checked, AppState};
use huawei_e173_studio::core::secrets::{protect_secret, unprotect_secret, SecretMode};
use huawei_e173_studio::core::serial_session::SerialSession;
use huawei_e173_studio::core::webdav::{SyncMode, WebDavClient, WebDavConfig};
use std::time::Instant;
use tauri::State;

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn activity_record(
    state: State<'_, AppState>,
    tag: String,
    source: String,
    active_port: String,
    source_port: String,
    message: String,
    duration_ms: Option<u64>,
    error_code: Option<String>,
) -> Result<ApiResult<ActivityEventDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        let ev = g.activity.record(
            &tag,
            &source,
            &active_port,
            &source_port,
            &message,
            duration_ms,
            error_code,
        );
        Ok(ApiResult::ok(
            ev,
            "Событие записано",
            t0.elapsed().as_millis() as u64,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn activity_query(
    state: State<'_, AppState>,
    scope: String,
    tag_filter: String,
    offset: usize,
    limit: usize,
) -> Result<ApiResult<ActivityPageDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        let page = g.activity.query(&scope, &tag_filter, offset, limit);
        Ok(ApiResult::ok(
            page,
            "Журнал получен",
            t0.elapsed().as_millis() as u64,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub fn activity_clear_session(state: State<'_, AppState>) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    g.activity.clear_session();
    Ok(ApiResult::ok(
        true,
        "Журнал текущей сессии очищен",
        t0.elapsed().as_millis() as u64,
    ))
}

#[tauri::command]
pub async fn debug_get_telemetry(
    state: State<'_, AppState>,
) -> Result<ApiResult<DebugTelemetryDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let minimized = state.minimized_to_tray.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        let dto = build_debug_telemetry(&g, &minimized);
        Ok(ApiResult::ok(
            dto,
            "Телеметрия отладчика обновлена",
            t0.elapsed().as_millis() as u64,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn debug_run_full_diag(state: State<'_, AppState>) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "debug_run_full_diag", std::time::Duration::from_secs(10))?;
        let (port, baud) = {
            let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            let p = g
                .modems
                .iter()
                .find(|m| m.id == g.active_modem_id)
                .map(|m| m.active_port.clone())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    (!g.settings.preferred_at_port.trim().is_empty())
                        .then(|| g.settings.preferred_at_port.trim().to_string())
                })
                .unwrap_or_default();
            (p, g.settings.baud_rate.max(9600))
        };
        if port.is_empty() {
            return Err("Нет активного COM-порта для диагностики".into());
        }
        let _pg = port_locks.acquire(&port, "debug_full_diag", std::time::Duration::from_secs(8))?;
        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
        let results = s.run_full_diagnostics();
        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        for (cmd, resp) in &results {
            g.activity
                .record("DIAG", "Diagnostics", &port, "", &format!("{cmd} -> {resp}"), None, None);
        }
        let summary = format!("Полная AT-диагностика ({} команд) на {port}: завершена", results.len());
        g.activity
            .record("INFO", "Diagnostics", &port, "", &summary, Some(elapsed), None);
        Ok(ApiResult::ok(summary.clone(), summary, elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub fn debug_capture_screenshot(
    state: State<'_, AppState>,
    note: String,
) -> Result<ApiResult<ScreenshotResultDto>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let res = g.activity.record_screenshot(&note)?;
    Ok(ApiResult::ok(
        res,
        "Скриншот F9 обработан",
        t0.elapsed().as_millis() as u64,
    ))
}

#[tauri::command]
pub fn debug_mark_f8(
    state: State<'_, AppState>,
    active_tab: String,
    active_modem: String,
    active_port: String,
    note: String,
) -> Result<ApiResult<ScreenshotResultDto>, String> {
    let t0 = Instant::now();
    let com_owner_desc = describe_com_lock_owner(&state.com_owner);
    let port_locks = state.port_locks.snapshot();
    let outbox = get_outbox_telemetry();
    let contentions = drain_pending_contentions();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    for c in contentions {
        let tag = if c.timed_out { "WARN" } else { "DIAG" };
        g.activity.record(
            tag,
            "COM_GUARD",
            &c.target,
            "",
            &format!(
                "Ожидание блокировки {}: запрос='{}' держал='{}' wait={}мс timeout={}",
                c.target, c.requester, c.holder, c.waited_ms, c.timed_out
            ),
            Some(c.waited_ms),
            c.timed_out.then(|| "LOCK_TIMEOUT".to_string()),
        );
    }
    let locks_txt = if port_locks.is_empty() {
        "none".to_string()
    } else {
        port_locks
            .iter()
            .map(|p| format!("{}:{}({}ms)", p.port, p.owner, p.held_ms))
            .collect::<Vec<_>>()
            .join(",")
    };
    let ctx_suffix = format!(
        "modems={} online={} com={} locks=[{}] outbox={}",
        g.modems.len(),
        g.modems.iter().filter(|m| m.online).count(),
        com_owner_desc,
        locks_txt,
        outbox.pending,
    );
    let enriched_note = if note.trim().is_empty() {
        ctx_suffix
    } else {
        format!("{} | {ctx_suffix}", note.trim())
    };
    let res = g
        .activity
        .record_visual_mark(&active_tab, &active_modem, &active_port, &enriched_note)?;
    Ok(ApiResult::ok(
        res,
        "Визуальная отметка F8 зафиксирована",
        t0.elapsed().as_millis() as u64,
    ))
}

#[tauri::command]
pub async fn debug_build_session_report(
    state: State<'_, AppState>,
    scope: String,
    active_tab: String,
    extra_header: String,
) -> Result<ApiResult<SessionReportResultDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let minimized = state.minimized_to_tray.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let contentions = drain_pending_contentions();
        let rt_diag = collect_runtime_diag_snapshot(&com_owner, &port_locks);
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        for c in contentions {
            let tag = if c.timed_out { "WARN" } else { "DIAG" };
            g.activity.record(
                tag,
                "COM_GUARD",
                &c.target,
                "",
                &format!(
                    "Ожидание блокировки {}: запрос='{}' держал='{}' wait={}мс timeout={}",
                    c.target, c.requester, c.holder, c.waited_ms, c.timed_out
                ),
                Some(c.waited_ms),
                c.timed_out.then(|| "LOCK_TIMEOUT".to_string()),
            );
        }
        let report = build_full_session_report(
            &g,
            &minimized,
            &scope,
            &active_tab,
            &extra_header,
            Some(&rt_diag),
        );
        let msg = format!(
            "Полный отчёт сессии сформирован ({} событий, {} отметок F8, {} байт)",
            report.entries_count, report.marks_count, report.size_bytes
        );
        Ok(ApiResult::ok(report, msg, t0.elapsed().as_millis() as u64))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn debug_export_unified_bundle(
    state: State<'_, AppState>,
    scope: String,
    extra_header: String,
    active_tab: Option<String>,
) -> Result<ApiResult<ExportBundleResultDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let minimized = state.minimized_to_tray.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let contentions = drain_pending_contentions();
        let rt_diag = collect_runtime_diag_snapshot(&com_owner, &port_locks);
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        for c in contentions {
            let tag = if c.timed_out { "WARN" } else { "DIAG" };
            g.activity.record(
                tag,
                "COM_GUARD",
                &c.target,
                "",
                &format!(
                    "Ожидание блокировки {}: запрос='{}' держал='{}' wait={}мс timeout={}",
                    c.target, c.requester, c.holder, c.waited_ms, c.timed_out
                ),
                Some(c.waited_ms),
                c.timed_out.then(|| "LOCK_TIMEOUT".to_string()),
            );
        }
        let report = build_full_session_report(
            &g,
            &minimized,
            &scope,
            active_tab.as_deref().unwrap_or(""),
            &extra_header,
            Some(&rt_diag),
        );
        let bundle = g
            .activity
            .write_report_file(&report.text, report.entries_count)?;
        Ok(ApiResult::ok(
            bundle,
            "Полный дамп сессии (.txt) экспортирован в UserData/Logs/",
            t0.elapsed().as_millis() as u64,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub fn webdav_save_config(
    state: State<'_, AppState>,
    config: WebDavConfigDto,
) -> Result<ApiResult<WebDavConfigDto>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    g.settings.webdav_url = config.url.trim().to_string();
    g.settings.webdav_remote_dir = config.folder.trim().to_string();
    g.settings.webdav_user = config.user.trim().to_string();
    g.settings.webdav_include_db = config.sync_db;
    g.settings.webdav_auto_sync = config.auto_sync;

    let mode = SecretMode::from_str_mode(&g.settings.secret_mode);
    let mp = g.master_password.clone();
    if !config.pass.is_empty() {
        let enc = protect_secret(&config.pass, mode, mp.as_deref()).map_err(|e| format!("{e}"))?;
        g.settings.webdav_pass_obf = enc;
    }
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    let _ = save_settings_checked(&g.storage, &g.settings);

    let mut next = config;
    next.pass = String::new();
    next.status = if next.url.trim().is_empty() || next.user.trim().is_empty() {
        "не настроен".into()
    } else {
        "настроен".into()
    };
    g.webdav_status = next.status.clone();
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity.record(
        "INFO",
        "WebDAV",
        "",
        "",
        &format!("Сохранены параметры WebDAV url={} user={} pass=***", next.url, next.user),
        Some(elapsed),
        None,
    );
    Ok(ApiResult::ok(
        next,
        "Настройки WebDAV сохранены в settings.json",
        elapsed,
    ))
}

#[tauri::command]
pub async fn webdav_action(
    state: State<'_, AppState>,
    action: String,
) -> Result<ApiResult<WebDavConfigDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let rt = state.runtime()?;

    tauri::async_runtime::spawn_blocking(move || {
        let (storage, db, settings, master_pw) = {
            let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            (
                g.storage.clone(),
                g.db.clone(),
                g.settings.clone(),
                g.master_password.clone(),
            )
        };
        let app_password =
            unprotect_secret(&settings.webdav_pass_obf, master_pw.as_deref()).unwrap_or_default();
        let cfg = WebDavConfig {
            base_url: settings.webdav_url.clone(),
            username: settings.webdav_user.clone(),
            app_password,
            remote_dir: settings.webdav_remote_dir.clone(),
        };
        let client = WebDavClient::new(cfg);

        let (status_label, msg, merged_opt) = match action.as_str() {
            "check" => {
                let ok = rt
                    .block_on(client.test_connection())
                    .map_err(|e| format!("Ошибка WebDAV: {e}"))?;
                if ok {
                    ("доступен", "Соединение WebDAV: OK".to_string(), None)
                } else {
                    ("ошибка", "WebDAV отклонил запрос проверки".to_string(), None)
                }
            }
            "upload" => {
                let out = rt
                    .block_on(client.sync_bundle_safe(
                        &storage,
                        &db,
                        &settings,
                        settings.webdav_include_db,
                        SyncMode::Upload,
                    ))
                    .map_err(|e| format!("Ошибка выгрузки WebDAV: {e}"))?;
                ("выгружен", out.message, out.merged_settings)
            }
            "download" => {
                let out = rt
                    .block_on(client.sync_bundle_safe(
                        &storage,
                        &db,
                        &settings,
                        settings.webdav_include_db,
                        SyncMode::Download,
                    ))
                    .map_err(|e| format!("Ошибка загрузки WebDAV: {e}"))?;
                ("загружен", out.message, out.merged_settings)
            }
            "sync" => {
                let out = rt
                    .block_on(client.sync_bundle_safe(
                        &storage,
                        &db,
                        &settings,
                        settings.webdav_include_db,
                        SyncMode::Smart,
                    ))
                    .map_err(|e| format!("Ошибка синхронизации WebDAV: {e}"))?;
                let lbl = if out.db_conflict_detected {
                    "конфликт БД"
                } else {
                    "синхронизирован"
                };
                (lbl, out.message, out.merged_settings)
            }
            _ => return Err(format!("Неизвестное действие WebDAV: {action}")),
        };

        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        if let Some(merged) = merged_opt {
            g.settings = merged;
        }
        g.webdav_status = status_label.to_string();
        g.activity
            .record("INFO", "WebDAV", "", "", &msg, Some(elapsed), None);
        let mut dto = crate::core_bridge::webdav_dto_from_settings(&g.settings);
        dto.status = g.webdav_status.clone();
        Ok(ApiResult::ok(dto, msg, elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}
