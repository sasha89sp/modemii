use crate::com_guard::acquire_com_lock;
use crate::core_bridge::{
    dto_to_excel_cols, dto_to_modem_snapshot, dto_to_scenario_steps, scenario_run_to_dto,
};
use crate::dto::{ApiResult, ExcelColumnDto, ScenarioRunDto, ScenarioStepDto};
use crate::state::{save_settings_checked, AppState};
use huawei_e173_studio::core::excel::export_results;
use huawei_e173_studio::core::scenario_runner::run_scenario_for_modem;
use huawei_e173_studio::core::scenarios::{ErrorPolicy, Scenario};
use huawei_e173_studio::core::storage::ExcelPresetConfig;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use tauri::State;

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
    let _ = save_settings_checked(&g.storage, &g.settings);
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
    if let Some(sc) = g.settings.scenarios.get_mut(idx) {
        sc.steps = dto_to_scenario_steps(&steps);
    }
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    let _ = save_settings_checked(&g.storage, &g.settings);
    Ok(ApiResult::ok(
        steps,
        "Шаги сценария сохранены в settings.json",
        t0.elapsed().as_millis() as u64,
    ))
}

#[tauri::command]
pub async fn scenario_run(state: State<'_, AppState>) -> Result<ApiResult<ScenarioRunDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "scenario_run", std::time::Duration::from_secs(10))?;
        let (snap, sc, baud, sounds_dir, excel_path, cols, voice, db) = {
            let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            let active = g
                .modems
                .iter()
                .find(|m| m.id == g.active_modem_id)
                .cloned()
                .ok_or_else(|| "Нет активного модема для запуска сценария".to_string())?;
            let idx = ensure_active_scenario(&mut g);
            let sc = g.settings.scenarios[idx].clone();
            (
                dto_to_modem_snapshot(&active),
                sc,
                g.settings.baud_rate.max(9600),
                g.storage.sounds_dir(),
                g.storage.excel_path(),
                g.settings.excel_columns.clone(),
                g.voice.clone(),
                g.db.clone(),
            )
        };
        let stop_flag = AtomicBool::new(false);
        let res = run_scenario_for_modem(&snap, &sc, baud, &sounds_dir, &voice, &db, &stop_flag, None);
        let all_rows = db.list_scenario_runs().unwrap_or_else(|_| vec![res.clone()]);
        let _ = export_results(&excel_path, &cols, &all_rows);
        let dto = scenario_run_to_dto(&res);
        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.activity.record(
            "INFO",
            "Scenario",
            &snap.port_at,
            &snap.port_at,
            &format!("Выполнен «{}» -> scenario_results.xlsx ({})", sc.name, dto.status),
            Some(elapsed),
            None,
        );
        Ok(ApiResult::ok(
            dto,
            "Сценарий выполнен и записан в Excel",
            elapsed,
        ))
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
