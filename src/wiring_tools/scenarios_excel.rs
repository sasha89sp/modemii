use crate::app_state::AppRuntime;
use crate::core::events::{ModemEvent, ModemSnapshot};
use crate::core::excel::{default_columns, export_results};
use crate::core::scenario_runner::{run_batch_and_export, step_to_editor_fields, ProgressCallback};
use crate::core::scenarios::{CallTimelineAction, ErrorPolicy, Scenario, ScenarioStep};
use crate::core::storage::{default_excel_presets, default_scenarios, ExcelPresetConfig};
use crate::AppStore;
use chrono::Local;
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub fn wire_scenarios_and_excel(store: &AppStore<'_>, state: &AppRuntime) {
    // ---- 6. Multi-Scenario 7-Step Editor & Excel Column Builder + Presets ----
    {
        let st = state.clone();
        store.on_select_scenario(move |idx| {
            st.touch_activity();
            if let Ok(mut cur) = st.active_scenario_idx.lock() {
                *cur = idx.max(0) as usize;
            }
            st.for_each_store(|s| s.set_editing_step_idx(-1));
            st.refresh_scenarios_all();
        });
    }

    {
        let st = state.clone();
        store.on_create_scenario(move || {
            st.touch_activity();
            let new_idx = if let Ok(mut s) = st.settings.lock() {
                let n = s.scenarios.len() + 1;
                s.scenarios.push(Scenario {
                    id: format!("sc_{}_{n}", Local::now().timestamp()),
                    name: format!("Сценарий #{n}"),
                    operator_filter: None,
                    auto_run_on_register: false,
                    error_policy: ErrorPolicy::ContinueAndLog,
                    steps: vec![ScenarioStep::CheckBalance {
                        ussd_code: "*100#".into(),
                        wait_sms_timeout_sec: Some(3),
                        sender_filter: None,
                    }],
                });
                s.scenarios.len() - 1
            } else {
                0
            };
            if let Ok(mut cur) = st.active_scenario_idx.lock() {
                *cur = new_idx;
            }
            let _ = st.save_settings_now();
            st.refresh_scenarios_all();
        });
    }

    {
        let st = state.clone();
        store.on_duplicate_scenario(move || {
            st.touch_activity();
            let cur_idx = st.active_scenario_idx.lock().map(|g| *g).unwrap_or(0);
            let new_idx = if let Ok(mut s) = st.settings.lock() {
                if let Some(orig) = s.scenarios.get(cur_idx).cloned() {
                    let mut copy = orig;
                    copy.id = format!("sc_copy_{}", Local::now().timestamp());
                    copy.name = format!("{} (копия)", copy.name);
                    s.scenarios.push(copy);
                    s.scenarios.len() - 1
                } else {
                    cur_idx
                }
            } else {
                cur_idx
            };
            if let Ok(mut cur) = st.active_scenario_idx.lock() {
                *cur = new_idx;
            }
            let _ = st.save_settings_now();
            st.refresh_scenarios_all();
        });
    }

    {
        let st = state.clone();
        store.on_delete_scenario(move || {
            st.touch_activity();
            let cur_idx = st.active_scenario_idx.lock().map(|g| *g).unwrap_or(0);
            if let Ok(mut s) = st.settings.lock() {
                if s.scenarios.len() > 1 && cur_idx < s.scenarios.len() {
                    s.scenarios.remove(cur_idx);
                }
            }
            let _ = st.save_settings_now();
            st.refresh_scenarios_all();
        });
    }

    {
        let st = state.clone();
        store.on_save_scenario_meta(move |name, op_filter, auto_run, cont_err| {
            st.touch_activity();
            let cur_idx = st.active_scenario_idx.lock().map(|g| *g).unwrap_or(0);
            if let Ok(mut s) = st.settings.lock() {
                if let Some(sc) = s.scenarios.get_mut(cur_idx) {
                    let trimmed = name.trim();
                    if !trimmed.is_empty() {
                        sc.name = trimmed.to_string();
                    }
                    let op_clean = op_filter.trim().to_string();
                    sc.operator_filter = if op_clean.is_empty() { None } else { Some(op_clean) };
                    sc.auto_run_on_register = auto_run;
                    sc.error_policy = if cont_err {
                        ErrorPolicy::ContinueAndLog
                    } else {
                        ErrorPolicy::Stop
                    };
                }
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| {
                s.set_scenario_last_info("Параметры сценария сохранены в settings.json".into())
            });
            st.refresh_scenarios_all();
        });
    }

    {
        let st = state.clone();
        store.on_begin_edit_scenario_step(move |step_idx| {
            st.touch_activity();
            let cur_idx = st.active_scenario_idx.lock().map(|g| *g).unwrap_or(0);
            let step_opt = st.settings.lock().ok().and_then(|s| {
                s.scenarios
                    .get(cur_idx)
                    .and_then(|sc| sc.steps.get(step_idx.max(0) as usize))
                    .cloned()
            });
            if let Some(step) = step_opt {
                let (kind, a1, a2, a3, a4) = step_to_editor_fields(&step);
                st.for_each_store(|s| {
                    s.set_editing_step_idx(step_idx);
                    s.set_step_editor_type(kind.into());
                    s.set_step_editor_arg1(a1.clone().into());
                    s.set_step_editor_arg2(a2.clone().into());
                    s.set_step_editor_arg3(a3.clone().into());
                    s.set_step_editor_arg4(a4.clone().into());
                });
            }
        });
    }

    {
        let st = state.clone();
        store.on_cancel_edit_scenario_step(move || {
            st.touch_activity();
            st.for_each_store(|s| s.set_editing_step_idx(-1));
        });
    }

    {
        let st = state.clone();
        store.on_save_scenario_step(move |edit_idx, kind, a1, a2, a3, a4| {
            st.touch_activity();
            let step = build_scenario_step(
                kind.as_str(),
                a1.as_str(),
                a2.as_str(),
                a3.as_str(),
                a4.as_str(),
            );
            let cur_idx = st.active_scenario_idx.lock().map(|g| *g).unwrap_or(0);
            if let Ok(mut s) = st.settings.lock() {
                if let Some(sc) = s.scenarios.get_mut(cur_idx) {
                    if edit_idx >= 0 && (edit_idx as usize) < sc.steps.len() {
                        sc.steps[edit_idx as usize] = step;
                    } else {
                        sc.steps.push(step);
                    }
                }
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| s.set_editing_step_idx(-1));
            st.refresh_scenarios_all();
        });
    }

    {
        let st = state.clone();
        store.on_delete_scenario_step(move |step_idx| {
            st.touch_activity();
            let cur_idx = st.active_scenario_idx.lock().map(|g| *g).unwrap_or(0);
            if let Ok(mut s) = st.settings.lock() {
                if let Some(sc) = s.scenarios.get_mut(cur_idx) {
                    let i = step_idx.max(0) as usize;
                    if i < sc.steps.len() {
                        sc.steps.remove(i);
                    }
                }
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| s.set_editing_step_idx(-1));
            st.refresh_scenarios_all();
        });
    }

    {
        let st = state.clone();
        store.on_move_scenario_step(move |step_idx, delta| {
            st.touch_activity();
            let cur_idx = st.active_scenario_idx.lock().map(|g| *g).unwrap_or(0);
            if let Ok(mut s) = st.settings.lock() {
                if let Some(sc) = s.scenarios.get_mut(cur_idx) {
                    let i = step_idx as isize;
                    let target = i + delta as isize;
                    if i >= 0
                        && target >= 0
                        && (i as usize) < sc.steps.len()
                        && (target as usize) < sc.steps.len()
                    {
                        sc.steps.swap(i as usize, target as usize);
                    }
                }
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| s.set_editing_step_idx(-1));
            st.refresh_scenarios_all();
        });
    }

    {
        let st = state.clone();
        store.on_run_active_scenario(move || {
            st.touch_activity();
            let cur_idx = st.active_scenario_idx.lock().map(|g| *g).unwrap_or(0);
            let (cols, scenario) = st
                .settings
                .lock()
                .map(|s| {
                    let sc = s
                        .scenarios
                        .get(cur_idx)
                        .or_else(|| s.scenarios.first())
                        .cloned()
                        .unwrap_or_else(|| default_scenarios().remove(0));
                    (s.excel_columns.clone(), sc)
                })
                .unwrap_or_else(|_| (Vec::new(), default_scenarios().remove(0)));

            let target = st.active_modem().unwrap_or(ModemSnapshot {
                modem_id: "OFFLINE".into(),
                label: "Офлайн-модем".into(),
                port_at: String::new(),
                port_audio: None,
                port_ras: None,
                imei: "—".into(),
                imsi: "—".into(),
                firmware: "—".into(),
                cardlock: "—".into(),
                cvoice_status: "—".into(),
                operator_name: "Нет подключения".into(),
                network_type: "—".into(),
                signal_percent: 0,
                signal_dbm: -113,
                sim_ready: false,
                balance: None,
            });

            st.modem_batch_stop.store(false, Ordering::SeqCst);
            st.for_each_store(|s| {
                s.set_scenario_bar_status(format!("Сценарий: {}", scenario.name).into());
                s.set_scenario_last_info("Выполняются шаги сценария...".into());
            });

            let st_bg = st.clone();
            let st_prog = st.clone();
            let progress_cb: ProgressCallback = Arc::new(move |modem_id, pct, status| {
                st_prog.event_bus.publish(ModemEvent::ScenarioProgress {
                    modem_id: modem_id.to_string(),
                    percent: pct,
                    step: status.to_string(),
                });
                if let Ok(mut pmap) = st_prog.modem_progress.lock() {
                    pmap.insert(modem_id.to_string(), (pct, status.to_string()));
                }
                let st_ui = st_prog.clone();
                let info = format!("{status} ({pct}%)");
                let _ = slint::invoke_from_event_loop(move || {
                    st_ui.for_each_store(|s| s.set_scenario_last_info(info.clone().into()));
                    st_ui.refresh_modems_all();
                });
            });

            std::thread::spawn(move || {
                let (runs, excel_res) = run_batch_and_export(
                    vec![target],
                    scenario,
                    false,
                    0,
                    st_bg.baud_rate(),
                    st_bg.storage.sounds_dir(),
                    st_bg.storage.excel_path(),
                    cols,
                    st_bg.voice.clone(),
                    st_bg.db.clone(),
                    st_bg.modem_batch_stop.clone(),
                    Some(progress_cb),
                );
                let msg = match excel_res {
                    Ok(path) => {
                        let summary = runs
                            .first()
                            .map(|r| {
                                format!(
                                    "{} · {:.2} → {:.2} ₽ ({})",
                                    r.modem_label,
                                    r.balance_start,
                                    r.balance_end,
                                    if r.balance_matched { "СОВПАЛ" } else { "НЕ СОВПАЛ" }
                                )
                            })
                            .unwrap_or_default();
                        format!("{summary} · Excel: {}", path.display())
                    }
                    Err(e) => format!("Прогон завершён, ошибка Excel: {e}"),
                };

                let _ = slint::invoke_from_event_loop(move || {
                    st_bg.for_each_store(|s| {
                        s.set_scenario_bar_status("Ожидание".into());
                        s.set_scenario_last_info(msg.clone().into());
                    });
                    st_bg.refresh_scenarios_all();
                    st_bg.trigger_webdav_auto_sync();
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_rebuild_excel(move || {
            st.touch_activity();
            let cols = st
                .settings
                .lock()
                .map(|s| s.excel_columns.clone())
                .unwrap_or_default();
            let rows = st.db.list_scenario_runs().unwrap_or_default();
            let msg = match export_results(&st.storage.excel_path(), &cols, &rows) {
                Ok(p) => format!("Excel пересобран: {} ({} строк)", p.display(), rows.len()),
                Err(e) => format!("Ошибка Excel: {e}"),
            };
            st.for_each_store(|s| s.set_scenario_last_info(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_toggle_excel_col(move |idx| {
            st.touch_activity();
            if let Ok(mut s) = st.settings.lock() {
                if let Some(col) = s.excel_columns.get_mut(idx as usize) {
                    col.enabled = !col.enabled;
                }
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_move_excel_col(move |idx, delta| {
            st.touch_activity();
            if let Ok(mut s) = st.settings.lock() {
                let i = idx as isize;
                let target = i + delta as isize;
                if i >= 0
                    && target >= 0
                    && (i as usize) < s.excel_columns.len()
                    && (target as usize) < s.excel_columns.len()
                {
                    s.excel_columns.swap(i as usize, target as usize);
                }
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_rename_excel_col(move |idx, new_header| {
            st.touch_activity();
            let h = new_header.trim().to_string();
            if h.is_empty() {
                return;
            }
            if let Ok(mut s) = st.settings.lock() {
                if let Some(col) = s.excel_columns.get_mut(idx as usize) {
                    col.header = h;
                }
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| s.set_scenario_last_info("Заголовок колонки Excel обновлён".into()));
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_reset_excel_cols(move || {
            st.touch_activity();
            if let Ok(mut s) = st.settings.lock() {
                s.excel_columns = default_columns();
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| {
                s.set_active_excel_preset("Полный".into());
                s.set_scenario_last_info("Колонки Excel сброшены по умолчанию".into());
            });
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_select_excel_preset(move |name| {
            st.touch_activity();
            let target = name.trim().to_string();
            let mut applied = false;
            if let Ok(mut s) = st.settings.lock() {
                if let Some(p) = s.excel_presets.iter().find(|p| p.name == target).cloned() {
                    s.excel_columns = p.columns;
                    applied = true;
                }
            }
            if applied {
                let _ = st.save_settings_now();
                st.for_each_store(|s| {
                    s.set_active_excel_preset(target.clone().into());
                    s.set_scenario_last_info(
                        format!("Применён пресет колонок Excel: {target}").into(),
                    );
                });
                st.apply_settings_all();
            }
        });
    }

    {
        let st = state.clone();
        store.on_save_excel_preset(move |name| {
            st.touch_activity();
            let n = name.trim().to_string();
            if n.is_empty() {
                return;
            }
            if let Ok(mut s) = st.settings.lock() {
                let cols = s.excel_columns.clone();
                if let Some(existing) = s.excel_presets.iter_mut().find(|p| p.name == n) {
                    existing.columns = cols;
                } else {
                    s.excel_presets.push(ExcelPresetConfig {
                        name: n.clone(),
                        columns: cols,
                    });
                }
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| {
                s.set_active_excel_preset(n.clone().into());
                s.set_scenario_last_info(format!("Пресет колонок Excel «{n}» сохранён").into());
            });
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_delete_excel_preset(move |name| {
            st.touch_activity();
            let target = name.trim().to_string();
            let mut next_active = String::from("Полный");
            if let Ok(mut s) = st.settings.lock() {
                s.excel_presets.retain(|p| p.name != target);
                if s.excel_presets.is_empty() {
                    s.excel_presets = default_excel_presets();
                }
                if let Some(first) = s.excel_presets.first() {
                    next_active = first.name.clone();
                }
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| {
                s.set_active_excel_preset(next_active.clone().into());
                s.set_scenario_last_info(format!("Пресет колонок Excel «{target}» удалён").into());
            });
            st.apply_settings_all();
        });
    }
}

fn build_scenario_step(kind: &str, a1: &str, a2: &str, a3: &str, a4: &str) -> ScenarioStep {
    let p1 = a1.trim();
    let p2 = a2.trim();
    let p3 = a3.trim();
    let p4 = a4.trim();

    match kind {
        "own_num" => ScenarioStep::DetectOwnNumber {
            ussd_code: if p1.is_empty() { "*111*0887#".into() } else { p1.into() },
            parse_balance_too: true,
        },
        "balance" => ScenarioStep::CheckBalance {
            ussd_code: if p1.is_empty() { "*100#".into() } else { p1.into() },
            wait_sms_timeout_sec: p2.parse::<u32>().ok().or(Some(3)),
            sender_filter: if p3.is_empty() { None } else { Some(p3.into()) },
        },
        "sms" => ScenarioStep::SendSms {
            recipient: if p1.is_empty() { "+70000000000".into() } else { p1.into() },
            text: if p2.is_empty() { "Test".into() } else { p2.into() },
            min_balance_threshold: p3.replace(',', ".").parse::<f64>().ok(),
        },
        "pause" => ScenarioStep::Pause {
            duration_sec: p1.parse::<u32>().unwrap_or(5).clamp(1, 60),
        },
        "call" => {
            let mut timeline = Vec::new();
            for entry in p3.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                if let Some((sec_s, digits)) = entry.split_once(':') {
                    if let Ok(at_sec) = sec_s.trim().parse::<u32>() {
                        timeline.push(CallTimelineAction::SendDtmf {
                            at_sec,
                            digits: digits.trim().to_string(),
                        });
                    }
                }
            }
            for entry in p4.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                if let Some((sec_s, fname)) = entry.split_once(':') {
                    if let Ok(at_sec) = sec_s.trim().parse::<u32>() {
                        timeline.push(CallTimelineAction::PlayWav {
                            at_sec,
                            file_name: fname.trim().to_string(),
                        });
                    }
                }
            }
            ScenarioStep::VoiceCall {
                number: if p1.is_empty() { "0890".into() } else { p1.into() },
                duration_sec: p2.parse::<u32>().unwrap_or(10).clamp(1, 120),
                timeline,
            }
        }
        "dtmf" => ScenarioStep::SendDtmf {
            digits: if p1.is_empty() { "1".into() } else { p1.into() },
        },
        _ => ScenarioStep::UssdQuery {
            ussd_code: if p1.is_empty() { "*102#".into() } else { p1.into() },
            dcs: p2.parse::<u8>().unwrap_or(15),
        },
    }
}
