use crate::core_bridge::{
    apply_step_meta_to_scenarios, copy_scenario_step_meta, dto_to_excel_cols,
    dto_to_modem_snapshot, dto_to_scenario_steps, filter_enabled_steps_with_ids,
    remove_scenario_step_meta, save_scenario_step_meta, scenario_run_to_dto,
    scenarios_list_to_dto, stamp_step_last_run_at,
};
use crate::dto::{
    ApiResult, ExcelColumnDto, ScenarioListStateDto, ScenarioProgressEventDto, ScenarioRunDto,
    ScenarioStepDto,
};
use crate::state::{save_settings_checked, AppState};
use huawei_e173_studio::core::excel::export_results;
use huawei_e173_studio::core::scenario_runner::{
    run_scenario_for_modem_tracked, ProgressCallback, ScenarioStepUpdate, StepEventCallback,
};
use huawei_e173_studio::core::scenarios::{ErrorPolicy, Scenario};
use huawei_e173_studio::core::storage::ExcelPresetConfig;
use huawei_e173_studio::core::voice_call_exec::VoiceCallOptions;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;
use tauri::{AppHandle, Emitter, State};

fn ensure_active_scenario(g: &mut crate::state::AppInnerState) -> usize {
    if g.settings.scenarios.is_empty() {
        g.settings.scenarios.push(Scenario {
            id: "sc_custom".into(),
            name: "Новый сценарий".into(),
            operator_filter: None,
            auto_run_on_register: false,
            error_policy: ErrorPolicy::ContinueAndLog,
            steps: Vec::new(),
        });
        g.active_scenario_idx = 0;
    } else if g.active_scenario_idx >= g.settings.scenarios.len() {
        g.active_scenario_idx = 0;
    }
    g.active_scenario_idx
}

fn list_state(g: &mut crate::state::AppInnerState) -> ScenarioListStateDto {
    let idx = ensure_active_scenario(g);
    let mut items = scenarios_list_to_dto(&g.settings.scenarios);
    apply_step_meta_to_scenarios(&g.settings.extra, &mut items);
    ScenarioListStateDto {
        active_index: idx,
        items,
    }
}

fn persist_active_scenario_idx(g: &mut crate::state::AppInnerState) {
    g.settings.extra.insert(
        "activeScenarioIdx".into(),
        serde_json::json!(g.active_scenario_idx),
    );
}

#[tauri::command]
pub fn scenario_select(
    state: State<'_, AppState>,
    index: usize,
) -> Result<ApiResult<ScenarioListStateDto>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    if index >= g.settings.scenarios.len() {
        return Err("Сценарий не найден".into());
    }
    g.active_scenario_idx = index;
    persist_active_scenario_idx(&mut g);
    let _ = save_settings_checked(&g.storage, &g.settings);
    let payload = list_state(&mut g);
    let name = payload
        .items
        .get(payload.active_index)
        .map(|s| s.name.clone())
        .unwrap_or_default();
    Ok(ApiResult::ok(
        payload,
        format!("Открыт сценарий «{name}»"),
        t0.elapsed().as_millis() as u64,
    ))
}

#[tauri::command]
pub fn scenario_create(
    state: State<'_, AppState>,
    name: String,
) -> Result<ApiResult<ScenarioListStateDto>, String> {
    let t0 = Instant::now();
    let trimmed = name.trim();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let sc_name = if trimmed.is_empty() {
        format!("Сценарий #{}", g.settings.scenarios.len() + 1)
    } else {
        trimmed.to_string()
    };
    let sc_id = format!("sc_{}", chrono::Local::now().timestamp_millis());
    g.settings.scenarios.push(Scenario {
        id: sc_id,
        name: sc_name.clone(),
        operator_filter: None,
        auto_run_on_register: false,
        error_policy: ErrorPolicy::ContinueAndLog,
        steps: Vec::new(),
    });
    g.active_scenario_idx = g.settings.scenarios.len() - 1;
    persist_active_scenario_idx(&mut g);
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    save_settings_checked(&g.storage, &g.settings)?;
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity.record(
        "INFO",
        "Scenario",
        "",
        "",
        &format!("Создан сценарий «{sc_name}»"),
        Some(elapsed),
        None,
    );
    Ok(ApiResult::ok(
        list_state(&mut g),
        format!("Создан сценарий «{sc_name}»"),
        elapsed,
    ))
}

#[tauri::command]
pub fn scenario_duplicate(
    state: State<'_, AppState>,
    index: usize,
) -> Result<ApiResult<ScenarioListStateDto>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let src = g
        .settings
        .scenarios
        .get(index)
        .cloned()
        .ok_or_else(|| "Сценарий не найден".to_string())?;
    let new_name = format!("{} (копия)", src.name);
    let new_id = format!("sc_{}", chrono::Local::now().timestamp_millis());
    copy_scenario_step_meta(&mut g.settings.extra, &src.id, &new_id);
    g.settings.scenarios.push(Scenario {
        id: new_id,
        name: new_name.clone(),
        ..src
    });
    g.active_scenario_idx = g.settings.scenarios.len() - 1;
    persist_active_scenario_idx(&mut g);
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    save_settings_checked(&g.storage, &g.settings)?;
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity.record(
        "INFO",
        "Scenario",
        "",
        "",
        &format!("Дублирован сценарий -> «{new_name}»"),
        Some(elapsed),
        None,
    );
    Ok(ApiResult::ok(
        list_state(&mut g),
        format!("Создана копия «{new_name}»"),
        elapsed,
    ))
}

#[tauri::command]
pub fn scenario_move(
    state: State<'_, AppState>,
    from_index: usize,
    to_index: usize,
) -> Result<ApiResult<ScenarioListStateDto>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let len = g.settings.scenarios.len();
    if from_index >= len || to_index >= len {
        return Err("Некорректный индекс сценария".into());
    }
    if from_index == to_index {
        return Ok(ApiResult::ok(list_state(&mut g), "Порядок не изменился", 0));
    }
    let active_id = g
        .settings
        .scenarios
        .get(g.active_scenario_idx)
        .map(|s| s.id.clone());
    let moved = g.settings.scenarios.remove(from_index);
    let moved_name = moved.name.clone();
    g.settings.scenarios.insert(to_index, moved);
    if let Some(aid) = active_id {
        if let Some(new_active) = g.settings.scenarios.iter().position(|s| s.id == aid) {
            g.active_scenario_idx = new_active;
        }
    }
    persist_active_scenario_idx(&mut g);
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    save_settings_checked(&g.storage, &g.settings)?;
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity.record(
        "INFO",
        "Scenario",
        "",
        "",
        &format!(
            "Перемещён сценарий «{moved_name}»: #{} → #{}",
            from_index + 1,
            to_index + 1
        ),
        Some(elapsed),
        None,
    );
    Ok(ApiResult::ok(
        list_state(&mut g),
        format!("«{moved_name}» перемещён на позицию #{}", to_index + 1),
        elapsed,
    ))
}

#[tauri::command]
pub fn scenario_delete(
    state: State<'_, AppState>,
    index: usize,
) -> Result<ApiResult<ScenarioListStateDto>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    if g.settings.scenarios.len() <= 1 {
        return Err("Нельзя удалить последний сценарий".into());
    }
    if index >= g.settings.scenarios.len() {
        return Err("Сценарий не найден".into());
    }
    let removed = g.settings.scenarios.remove(index);
    remove_scenario_step_meta(&mut g.settings.extra, &removed.id);
    if g.active_scenario_idx >= g.settings.scenarios.len() {
        g.active_scenario_idx = g.settings.scenarios.len() - 1;
    }
    persist_active_scenario_idx(&mut g);
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    save_settings_checked(&g.storage, &g.settings)?;
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity.record(
        "WARN",
        "Scenario",
        "",
        "",
        &format!("Удалён сценарий «{}»", removed.name),
        Some(elapsed),
        None,
    );
    Ok(ApiResult::ok(
        list_state(&mut g),
        format!("Удалён сценарий «{}»", removed.name),
        elapsed,
    ))
}

#[tauri::command]
pub fn scenario_stop(state: State<'_, AppState>) -> Result<ApiResult<bool>, String> {
    state.scenario_stop_flag.store(true, Ordering::SeqCst);
    if let Ok(mut g) = state.inner.lock() {
        g.activity.record("WARN", "Scenario", "", "", "Запрошена остановка сценария", None, None);
    }
    Ok(ApiResult::ok(true, "Запрошена остановка сценария", 1))
}

#[tauri::command]
pub fn scenario_save_header(
    state: State<'_, AppState>,
    name: String,
    op_filter: String,
    auto_start: bool,
    continue_on_err: bool,
) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let idx = ensure_active_scenario(&mut g);
    if let Some(sc) = g.settings.scenarios.get_mut(idx) {
        sc.name = name;
        sc.operator_filter = (!op_filter.trim().is_empty()).then(|| op_filter.trim().to_string());
        sc.auto_run_on_register = auto_start;
        sc.error_policy = if continue_on_err {
            ErrorPolicy::ContinueAndLog
        } else {
            ErrorPolicy::Stop
        };
    }
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    save_settings_checked(&g.storage, &g.settings)?;
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity
        .record("INFO", "Scenario", "", "", "Сохранена шапка сценария", Some(elapsed), None);
    Ok(ApiResult::ok(true, "Шапка сценария сохранена", elapsed))
}

#[tauri::command]
pub fn scenario_save_steps(
    state: State<'_, AppState>,
    steps: Vec<ScenarioStepDto>,
) -> Result<ApiResult<Vec<ScenarioStepDto>>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let idx = ensure_active_scenario(&mut g);
    let sc_id = g.settings.scenarios.get(idx).map(|s| s.id.clone());
    if let Some(sc) = g.settings.scenarios.get_mut(idx) {
        sc.steps = dto_to_scenario_steps(&steps);
    }
    if let Some(ref sid) = sc_id {
        save_scenario_step_meta(&mut g.settings.extra, sid, &steps);
    }
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    save_settings_checked(&g.storage, &g.settings)?;
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity.record(
        "INFO",
        "Scenario",
        "",
        "",
        &format!("Сохранены шаги сценария ({})", steps.len()),
        Some(elapsed),
        None,
    );
    Ok(ApiResult::ok(
        steps,
        "Шаги сценария сохранены в settings.json",
        elapsed,
    ))
}

#[tauri::command]
pub async fn scenario_run(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ApiResult<ScenarioRunDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let port_locks = state.port_locks.clone();
    let stop_flag = state.scenario_stop_flag.clone();
    stop_flag.store(false, Ordering::SeqCst);

    tauri::async_runtime::spawn_blocking(move || {
        let (snap, sc, sc_id_orig, sc_total_orig, enabled_step_ids, baud, sounds_dir, excel_path, cols, voice, db, vad_opts) = {
            let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            let active = g
                .modems
                .iter()
                .find(|m| m.id == g.active_modem_id)
                .cloned()
                .ok_or_else(|| "Нет активного модема для запуска сценария".to_string())?;
            let idx = ensure_active_scenario(&mut g);
            let sc_id_orig = g.settings.scenarios[idx].id.clone();
            let sc_total_orig = g.settings.scenarios[idx].steps.len();
            let (sc, enabled_step_ids) =
                filter_enabled_steps_with_ids(&g.settings.scenarios[idx], &g.settings.extra);
            let vad_opts = VoiceCallOptions {
                vad_threshold: g.settings.vad_rms_threshold.clamp(80, 5000),
                default_vad_max_wait_sec: g.settings.vad_max_wait_sec.clamp(5, 300),
                mute_mic_during_call: g.settings.mute_mic_in_scenario,
                delayed_balance_sms_wait_sec: g.settings.delayed_balance_sms_wait_sec.min(600),
                balance_cusd_reset_before: g.settings.balance_cusd_reset_before,
                balance_ussd_retry_sec: g.settings.balance_ussd_retry_sec.min(60),
                balance_post_call_cooldown_sec: g.settings.balance_post_call_cooldown_sec.min(60),
            };
            g.activity.record(
                "INFO",
                "Scenario",
                &active.active_port,
                &active.active_port,
                &format!(
                    "Старт сценария «{}» ({} активных шагов, VAD порог={}, макс. ожидание={}с, mute_mic={}, дозаполнение SMS={}с, cusd_reset={}, ussd_retry={}с, post_call={}с)",
                    sc.name,
                    sc.steps.len(),
                    vad_opts.vad_threshold,
                    vad_opts.default_vad_max_wait_sec,
                    vad_opts.mute_mic_during_call,
                    vad_opts.delayed_balance_sms_wait_sec,
                    vad_opts.balance_cusd_reset_before,
                    vad_opts.balance_ussd_retry_sec,
                    vad_opts.balance_post_call_cooldown_sec
                ),
                None,
                None,
            );
            (
                dto_to_modem_snapshot(&active),
                sc,
                sc_id_orig,
                sc_total_orig,
                enabled_step_ids,
                g.settings.baud_rate.max(9600),
                g.storage.sounds_dir(),
                g.storage.excel_path(),
                g.settings.excel_columns.clone(),
                g.voice.clone(),
                g.db.clone(),
                vad_opts,
            )
        };
        let _port_guard = port_locks.acquire(&snap.port_at, "scenario_run", std::time::Duration::from_secs(10))?;

        let app_cb = app.clone();
        let inner_cb = inner.clone();
        let port_cb = snap.port_at.clone();
        let progress_cb: ProgressCallback = Arc::new(move |modem_id: &str, pct: u8, text: &str| {
            let ev = ScenarioProgressEventDto {
                modem_id: modem_id.to_string(),
                pct,
                text: text.to_string(),
                step_id: None,
                step_status: None,
                step_command: None,
                step_result: None,
            };
            let _ = app_cb.emit("asrx://scenario-progress", &ev);
            // Keep UI live ticks every ~2s, but throttle persistent journal entries for ongoing talk timer.
            let is_talk_tick = text.contains(": разговор ");
            let log_talk = if is_talk_tick {
                text.split("разговор ")
                    .nth(1)
                    .and_then(|s| s.split('/').next())
                    .and_then(|s| s.trim().parse::<u64>().ok())
                    .map(|sec| sec % 10 == 0)
                    .unwrap_or(false)
            } else {
                true
            };
            if log_talk {
                if let Ok(mut g) = inner_cb.lock() {
                    let (level, clean_text) = if let Some(rest) = text.strip_prefix("ERR: ") {
                        ("ERR", rest)
                    } else if let Some(rest) = text.strip_prefix("WARN: ") {
                        ("WARN", rest)
                    } else if let Some(rest) = text.strip_prefix("INFO: ") {
                        ("INFO", rest)
                    } else {
                        ("DIAG", text)
                    };
                    g.activity
                        .record(level, "Scenario", &port_cb, &port_cb, clean_text, None, None);
                }
            }
        });

        let app_scb = app.clone();
        let inner_scb = inner.clone();
        let modem_id_scb = snap.modem_id.clone();
        let total_scb = sc.steps.len().max(1);
        let sc_id_scb = sc_id_orig.clone();
        let step_cb: StepEventCallback = Arc::new(move |upd: ScenarioStepUpdate| {
            let step_id = enabled_step_ids.get(upd.step_index).cloned();
            if let Some(ref sid) = step_id {
                if upd.status != "running" {
                    if let Ok(mut g) = inner_scb.lock() {
                        let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                        stamp_step_last_run_at(&mut g.settings.extra, &sc_id_scb, sid, sc_total_orig, &ts);
                    }
                }
            }
            let pct = ((upd.step_index * 100) / total_scb) as u8;
            let ev = ScenarioProgressEventDto {
                modem_id: modem_id_scb.clone(),
                pct,
                text: String::new(),
                step_id,
                step_status: Some(upd.status.to_string()),
                step_command: Some(upd.command),
                step_result: Some(upd.result),
            };
            let _ = app_scb.emit("asrx://scenario-progress", &ev);
        });

        let res = run_scenario_for_modem_tracked(
            &snap,
            &sc,
            baud,
            &sounds_dir,
            &voice,
            &db,
            &stop_flag,
            &vad_opts,
            Some(&progress_cb),
            Some(&step_cb),
        );
        let was_stopped = stop_flag.load(Ordering::SeqCst);
        let all_rows = db.list_scenario_runs().unwrap_or_else(|_| vec![res.clone()]);
        let exp_note = match export_results(&excel_path, &cols, &all_rows) {
            Ok(_) => "scenario_results.xlsx обновлён".to_string(),
            Err(e) => format!("Excel ошибка: {e}"),
        };
        let dto = scenario_run_to_dto(&res);
        let elapsed = t0.elapsed().as_millis() as u64;
        let msg = if was_stopped {
            format!("Сценарий «{}» остановлен ({})", sc.name, exp_note)
        } else {
            format!("Сценарий «{}» завершён: {} ({})", sc.name, dto.status, exp_note)
        };
        if let Ok(mut g) = inner.lock() {
            if let Err(e) = save_settings_checked(&g.storage, &g.settings) {
                g.activity.record(
                    "WARN",
                    "Scenario",
                    &snap.port_at,
                    &snap.port_at,
                    &format!("Ошибка сохранения lastRunAt шагов сценария: {e}"),
                    None,
                    None,
                );
            }
            g.activity.record(
                if was_stopped { "WARN" } else { "INFO" },
                "Scenario",
                &snap.port_at,
                &snap.port_at,
                &msg,
                Some(elapsed),
                None,
            );
            let sync = AppState::build_state_sync_event(&g, "scenario_run");
            let _ = app.emit("asrx://state-sync", &sync);
        }
        Ok(ApiResult::ok(dto, msg, elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub fn excel_save_columns(
    state: State<'_, AppState>,
    preset: String,
    presets: Vec<String>,
    cols: Vec<ExcelColumnDto>,
) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let core_cols = dto_to_excel_cols(&cols);
    if !presets.is_empty() {
        g.settings
            .excel_presets
            .retain(|p| presets.iter().any(|name| name == &p.name));
    }
    g.settings.excel_columns = core_cols.clone();
    g.excel_preset = preset.clone();
    if let Some(p) = g.settings.excel_presets.iter_mut().find(|x| x.name == preset) {
        p.columns = core_cols;
    } else if !preset.trim().is_empty() {
        g.settings.excel_presets.push(ExcelPresetConfig {
            name: preset,
            columns: core_cols,
        });
    }
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    save_settings_checked(&g.storage, &g.settings)?;
    Ok(ApiResult::ok(
        true,
        "Колонки Excel сохранены в settings.json",
        t0.elapsed().as_millis() as u64,
    ))
}

#[tauri::command]
pub async fn excel_rebuild(state: State<'_, AppState>) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let (excel_path, cols, db) = {
            let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            (
                g.storage.excel_path(),
                g.settings.excel_columns.clone(),
                g.db.clone(),
            )
        };
        let rows = db.list_scenario_runs().unwrap_or_default();
        let out_path = export_results(&excel_path, &cols, &rows).map_err(|e| format!("{e}"))?;
        let path_str = out_path.to_string_lossy().to_string();
        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.activity
            .record("INFO", "Excel", "", "", &format!("Пересобран {path_str}"), Some(elapsed), None);
        Ok(ApiResult::ok(
            path_str,
            "Excel пересобран: scenario_results.xlsx",
            elapsed,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}
