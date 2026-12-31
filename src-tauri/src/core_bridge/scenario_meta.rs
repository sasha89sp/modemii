use crate::dto::{ScenarioItemDto, ScenarioStepDto};
use huawei_e173_studio::core::scenario_parsers::parse_call_timeline_spec;
use huawei_e173_studio::core::scenarios::{ErrorPolicy, Scenario, ScenarioStep};
use huawei_e173_studio::core::storage::AppSettings;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;

const STEP_META_KEY: &str = "scenarioStepMeta";
const LEGACY_PRESETS_KEY: &str = "taskPresets";
const LEGACY_MIGRATED_KEY: &str = "taskPresetsMigrated";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioStepMeta {
    #[serde(default)]
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub last_run_at: String,
}

fn default_true() -> bool {
    true
}

fn read_meta_map(extra: &HashMap<String, Value>) -> Map<String, Value> {
    extra
        .get(STEP_META_KEY)
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default()
}

pub fn get_scenario_step_meta(
    extra: &HashMap<String, Value>,
    scenario_id: &str,
) -> Vec<ScenarioStepMeta> {
    extra
        .get(STEP_META_KEY)
        .and_then(|v| v.as_object())
        .and_then(|m| m.get(scenario_id))
        .and_then(|arr| serde_json::from_value::<Vec<ScenarioStepMeta>>(arr.clone()).ok())
        .unwrap_or_default()
}

pub fn save_scenario_step_meta(
    extra: &mut HashMap<String, Value>,
    scenario_id: &str,
    dtos: &[ScenarioStepDto],
) {
    let mut map = read_meta_map(extra);
    let metas: Vec<ScenarioStepMeta> = dtos
        .iter()
        .enumerate()
        .map(|(i, d)| ScenarioStepMeta {
            id: if d.id.trim().is_empty() {
                format!("st{}", i + 1)
            } else {
                d.id.clone()
            },
            enabled: d.enabled,
            note: d.note.clone(),
            last_run_at: d.last_run_at.clone(),
        })
        .collect();
    if let Ok(val) = serde_json::to_value(metas) {
        map.insert(scenario_id.to_string(), val);
    }
    extra.insert(STEP_META_KEY.into(), Value::Object(map));
}

pub fn stamp_step_last_run_at(
    extra: &mut HashMap<String, Value>,
    scenario_id: &str,
    step_id: &str,
    total_steps: usize,
    ts: &str,
) {
    let mut metas = get_scenario_step_meta(extra, scenario_id);
    if metas.len() < total_steps {
        for idx in metas.len()..total_steps {
            metas.push(ScenarioStepMeta {
                id: format!("st{}", idx + 1),
                enabled: true,
                note: String::new(),
                last_run_at: String::new(),
            });
        }
    }
    for m in &mut metas {
        if m.id == step_id {
            m.last_run_at = ts.to_string();
        }
    }
    let mut map = read_meta_map(extra);
    if let Ok(val) = serde_json::to_value(metas) {
        map.insert(scenario_id.to_string(), val);
    }
    extra.insert(STEP_META_KEY.into(), Value::Object(map));
}

pub fn copy_scenario_step_meta(extra: &mut HashMap<String, Value>, src_id: &str, dst_id: &str) {
    let src_meta = get_scenario_step_meta(extra, src_id);
    if src_meta.is_empty() {
        return;
    }
    let mut map = read_meta_map(extra);
    if let Ok(val) = serde_json::to_value(src_meta) {
        map.insert(dst_id.to_string(), val);
    }
    extra.insert(STEP_META_KEY.into(), Value::Object(map));
}

pub fn remove_scenario_step_meta(extra: &mut HashMap<String, Value>, scenario_id: &str) {
    if let Some(Value::Object(map)) = extra.get_mut(STEP_META_KEY) {
        map.remove(scenario_id);
    }
}

pub fn apply_step_meta_to_steps(
    extra: &HashMap<String, Value>,
    scenario_id: &str,
    steps: &mut [ScenarioStepDto],
) {
    let metas = get_scenario_step_meta(extra, scenario_id);
    for (i, st) in steps.iter_mut().enumerate() {
        if let Some(m) = metas.get(i) {
            if !m.id.trim().is_empty() {
                st.id = m.id.clone();
            }
            st.enabled = m.enabled;
            st.note = m.note.clone();
            st.last_run_at = m.last_run_at.clone();
        }
    }
}

pub fn apply_step_meta_to_scenarios(extra: &HashMap<String, Value>, items: &mut [ScenarioItemDto]) {
    for item in items.iter_mut() {
        apply_step_meta_to_steps(extra, &item.id, &mut item.steps);
    }
}

/// Returns a cloned `Scenario` containing only steps with `enabled != false`,
/// along with each retained step's UI DTO identifier (`meta.id` or `st{n}`).
pub fn filter_enabled_steps_with_ids(
    sc: &Scenario,
    extra: &HashMap<String, Value>,
) -> (Scenario, Vec<String>) {
    let metas = get_scenario_step_meta(extra, &sc.id);
    let mut filtered = Vec::new();
    let mut ids = Vec::new();
    for (i, step) in sc.steps.iter().enumerate() {
        let meta = metas.get(i);
        let enabled = meta.map(|m| m.enabled).unwrap_or(true);
        if !enabled {
            continue;
        }
        let id = meta
            .map(|m| m.id.trim())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("st{}", i + 1));
        filtered.push(step.clone());
        ids.push(id);
    }
    (
        Scenario {
            steps: filtered,
            ..sc.clone()
        },
        ids,
    )
}

/// Returns a cloned `Scenario` containing only steps with `enabled != false`.
pub fn filter_enabled_steps(sc: &Scenario, extra: &HashMap<String, Value>) -> Scenario {
    filter_enabled_steps_with_ids(sc, extra).0
}

/// One-time lossless migration of legacy `extra.taskPresets` profiles into regular `Scenario` items.
/// Preserves the legacy JSON key for safe rollback and marks `extra.taskPresetsMigrated = true`.
pub fn migrate_legacy_task_presets(settings: &mut AppSettings) -> usize {
    if settings
        .extra
        .get(LEGACY_MIGRATED_KEY)
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return 0;
    }
    let Some(legacy_val) = settings.extra.get(LEGACY_PRESETS_KEY).cloned() else {
        return 0;
    };
    let Some(profiles) = legacy_val.get("profiles").and_then(|v| v.as_array()) else {
        settings
            .extra
            .insert(LEGACY_MIGRATED_KEY.into(), Value::Bool(true));
        return 0;
    };

    let mut migrated = 0usize;
    let mut meta_map = read_meta_map(&settings.extra);

    for (p_idx, profile) in profiles.iter().enumerate() {
        let kind = profile.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        let name = profile
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Задачи");
        let Some(rows) = profile.get("rows").and_then(|v| v.as_array()) else {
            continue;
        };
        if rows.is_empty() {
            continue;
        }
        let fallback_id = p_idx.to_string();
        let raw_id = profile
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or(&fallback_id);
        let sc_id = format!("sc_migr_{raw_id}");
        if settings.scenarios.iter().any(|s| s.id == sc_id) {
            continue;
        }

        let mut steps = Vec::new();
        let mut metas = Vec::new();

        for (r_idx, row) in rows.iter().enumerate() {
            let row_id = row
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("st_{r_idx}"));
            let checked = row.get("checked").and_then(|v| v.as_bool()).unwrap_or(true);
            let target = row.get("target").and_then(|v| v.as_str()).unwrap_or("").trim();
            let param_a = row.get("paramA").and_then(|v| v.as_str()).unwrap_or("").trim();
            let param_b = row.get("paramB").and_then(|v| v.as_str()).unwrap_or("").trim();
            let delay_sec = row.get("delaySec").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let note = row.get("note").and_then(|v| v.as_str()).unwrap_or("").to_string();

            if target.is_empty() {
                continue;
            }

            let step = match kind {
                "calls" => ScenarioStep::VoiceCall {
                    number: target.to_string(),
                    duration_sec: param_a.parse::<u32>().unwrap_or(15).clamp(1, 1800),
                    timeline: parse_call_timeline_spec(param_b),
                },
                "ussd" => ScenarioStep::UssdQuery {
                    ussd_code: target.to_string(),
                    dcs: if param_a.contains("72") { 72 } else { 15 },
                },
                "sms" => ScenarioStep::SendSms {
                    recipient: target.to_string(),
                    text: param_a.to_string(),
                    min_balance_threshold: None,
                },
                "contacts" => ScenarioStep::AddContact {
                    name: target.to_string(),
                    number: param_a.to_string(),
                    storage: if param_b.to_ascii_uppercase().contains("SIM") {
                        "SIM".into()
                    } else {
                        "SQLite".into()
                    },
                },
                _ => continue,
            };

            steps.push(step);
            metas.push(ScenarioStepMeta {
                id: row_id.clone(),
                enabled: checked,
                note,
                last_run_at: String::new(),
            });

            if delay_sec > 0 {
                steps.push(ScenarioStep::Pause {
                    duration_sec: delay_sec.min(600),
                });
                metas.push(ScenarioStepMeta {
                    id: format!("{row_id}_pause"),
                    enabled: checked,
                    note: "Пауза после шага".into(),
                    last_run_at: String::new(),
                });
            }
        }

        if steps.is_empty() {
            continue;
        }
        settings.scenarios.push(Scenario {
            id: sc_id.clone(),
            name: format!("Пресет: {name}"),
            operator_filter: None,
            auto_run_on_register: false,
            error_policy: ErrorPolicy::ContinueAndLog,
            steps,
        });
        if let Ok(val) = serde_json::to_value(metas) {
            meta_map.insert(sc_id, val);
        }
        migrated += 1;
    }

    if migrated > 0 {
        settings.extra.insert(STEP_META_KEY.into(), Value::Object(meta_map));
    }
    settings
        .extra
        .insert(LEGACY_MIGRATED_KEY.into(), Value::Bool(true));
    migrated
}
