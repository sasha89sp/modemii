use crate::app_state::{merge_builder_with_defaults, AppRuntime};
use crate::core::excel::{default_columns, export_results};
use crate::core::scenario_runner::{run_batch_and_export, step_to_editor_fields, ProgressCallback};
use crate::core::scenarios::{CallTimelineAction, ErrorPolicy, Scenario, ScenarioStep};
use crate::core::serial_session::SerialSession;
use crate::core::storage::{
    default_excel_presets, default_scenarios, encode_secret, BuilderPresetConfig, ExcelPresetConfig,
};
use crate::core::voice_service::VoiceService;
use crate::core::webdav::{SyncMode, WebDavClient, WebDavConfig};
use crate::AppStore;
use chrono::Local;
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub fn wire_tools_callbacks(store: &AppStore<'_>, state: &AppRuntime) {
    // ---- 6. Multi-Scenario 7-Step Editor & Excel Column Builder ----
    {
        let st = state.clone();
        store.on_select_scenario(move |idx| {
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
            st.for_each_store(|s| s.set_scenario_last_info("Параметры сценария сохранены в settings.json".into()));
            st.refresh_scenarios_all();
        });
    }

    {
        let st = state.clone();
        store.on_begin_edit_scenario_step(move |step_idx| {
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
            st.for_each_store(|s| s.set_editing_step_idx(-1));
        });
    }

    {
        let st = state.clone();
        store.on_save_scenario_step(move |edit_idx, kind, a1, a2, a3, a4| {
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

            let target = st.active_modem().unwrap_or(crate::core::events::ModemSnapshot {
                modem_id: "OFFLINE".into(),
                label: "Офлайн-модем".into(),
                port_at: String::new(),
                port_audio: None,
                port_ras: None,
                imei: "—".into(),
                imsi: "—".into(),
                firmware: "—".into(),
                cardlock: "—".into(),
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
                    s.set_scenario_last_info(format!("Применён пресет колонок Excel: {target}").into());
                });
                st.apply_settings_all();
            }
        });
    }

    {
        let st = state.clone();
        store.on_save_excel_preset(move |name| {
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

    // ---- 7. Contacts (Live Search + SIM AT+CPBR/CPBW UCS-2 + SIM Delete + SQLite) ----
    {
        let st = state.clone();
        store.on_search_contacts(move |q| {
            if let Ok(mut g) = st.contacts_search_state.lock() {
                *g = q.to_string();
            }
            st.refresh_contacts_all();
        });
    }

    {
        let st = state.clone();
        store.on_add_contact(move |name, number, to_sim| {
            let n = name.trim().to_string();
            let p = number.trim().to_string();
            if n.is_empty() || p.is_empty() {
                return;
            }
            let mut note = String::from("Контакт сохранён в SQLite");
            if to_sim {
                if let Some(modem) = st.active_modem() {
                    let _com = st.com_lock.lock();
                    if let Ok(mut sess) = SerialSession::open(&modem.port_at, st.baud_rate()) {
                        match sess.write_sim_contact(&n, &p) {
                            Ok(_) => note = "Контакт записан на SIM (UCS-2) и в SQLite".into(),
                            Err(e) => note = format!("Сохранено в SQLite, ошибка SIM: {e}"),
                        }
                    }
                } else {
                    note = "Модем не подключён — сохранено локально в SQLite".into();
                }
            }
            let _ = st
                .db
                .upsert_contact(&n, &p, if to_sim { "SIM" } else { "SQLite" });
            st.for_each_store(|s| s.set_contacts_status(note.clone().into()));
            st.refresh_contacts_all();
        });
    }

    {
        let st = state.clone();
        store.on_delete_contact(move |id| {
            let mut note = String::from("Контакт удалён из SQLite");
            if let Some(rec) = st.db.get_contact(id as i64) {
                if rec.storage == "SIM" {
                    if let Some(sim_idx) = rec.sim_index {
                        if let Some(modem) = st.active_modem() {
                            let _com = st.com_lock.lock();
                            match SerialSession::open(&modem.port_at, st.baud_rate())
                                .and_then(|mut s| s.delete_sim_contact(sim_idx))
                            {
                                Ok(_) => {
                                    note = format!("Контакт удалён с SIM (AT+CPBW={sim_idx}) и из SQLite");
                                    st.db.log_system(
                                        "INFO",
                                        &modem.label,
                                        &format!("Удалён SIM-контакт #{sim_idx} ({})", rec.name),
                                    );
                                }
                                Err(e) => {
                                    note = format!("Удалено из SQLite, ошибка SIM (AT+CPBW={sim_idx}): {e}");
                                }
                            }
                        } else {
                            note = "Модем не подключён — удалено только из SQLite".into();
                        }
                    }
                }
            }
            let _ = st.db.delete_contact(id as i64);
            st.for_each_store(|s| s.set_contacts_status(note.clone().into()));
            st.refresh_contacts_all();
        });
    }

    {
        let st = state.clone();
        store.on_refresh_sim_contacts(move || {
            let Some(modem) = st.active_modem() else {
                st.for_each_store(|s| {
                    s.set_contacts_status("Модем не подключён — показаны контакты SQLite".into());
                });
                st.refresh_contacts_all();
                return;
            };
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let _com = st_bg.com_lock.lock();
                let res = SerialSession::open(&modem.port_at, st_bg.baud_rate())
                    .and_then(|mut s| s.read_sim_contacts());
                let _ = slint::invoke_from_event_loop(move || match res {
                    Ok(list) => {
                        let count = list.len();
                        for (sim_idx, name, num) in list {
                            let _ = st_bg.db.upsert_contact_full(&name, &num, "SIM", Some(sim_idx));
                        }
                        let msg = format!("Считано контактов с SIM (AT+CPBR): {count}");
                        st_bg.for_each_store(|s| s.set_contacts_status(msg.clone().into()));
                        st_bg.refresh_contacts_all();
                    }
                    Err(e) => {
                        let msg = format!("Ошибка чтения SIM: {e}");
                        st_bg.for_each_store(|s| s.set_contacts_status(msg.clone().into()));
                    }
                });
            });
        });
    }

    // ---- 8. Terminal, CSV Export & System Log ----
    {
        let st = state.clone();
        store.on_send_at(move |cmd| {
            let cmd_s = cmd.trim().to_string();
            if cmd_s.is_empty() {
                return;
            }
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let reply = st_bg
                    .send_at_active(&cmd_s)
                    .unwrap_or_else(|e| format!("Ошибка: {e}"));
                let _ = slint::invoke_from_event_loop(move || {
                    st_bg.append_terminal(&cmd_s, &reply);
                    st_bg.refresh_debug_all();
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_clear_terminal_log(move || {
            if let Ok(mut log) = st.terminal_log_state.lock() {
                log.clear();
            }
            st.for_each_store(|s| s.set_terminal_log("".into()));
        });
    }

    {
        let st = state.clone();
        store.on_export_ops_csv(move || {
            let stamp = Local::now().format("%Y%m%d_%H%M%S");
            let path = st
                .storage
                .exports_dir()
                .join(format!("operations_{stamp}.csv"));
            let msg = match st.db.export_operations_csv(&path) {
                Ok(n) => format!("Экспортировано {n} записей → {}", path.display()),
                Err(e) => format!("Ошибка CSV: {e}"),
            };
            st.for_each_store(|s| s.set_ops_export_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_filter_syslog(move |lvl| {
            let level = lvl.to_string();
            if let Ok(mut f) = st.debug_filter_state.lock() {
                *f = level.clone();
            }
            st.refresh_syslog_all(&level);
        });
    }

    {
        let st = state.clone();
        store.on_clear_syslog(move || {
            let _ = st.db.clear_system_log();
            st.for_each_store(|s| s.set_debug_status("Журнал отладки очищен.".into()));
            st.refresh_debug_all();
        });
    }

    {
        let st = state.clone();
        store.on_refresh_debug_log(move |lvl| {
            let level = lvl.to_string();
            if let Ok(mut f) = st.debug_filter_state.lock() {
                *f = level.clone();
            }
            st.refresh_syslog_all(&level);
        });
    }

    {
        let st = state.clone();
        store.on_run_full_diagnostics(move || {
            let Some(modem) = st.active_modem() else {
                st.for_each_store(|s| {
                    s.set_debug_status(
                        "Активный модем не найден — подключите Huawei E173 и повторите.".into(),
                    );
                });
                return;
            };
            st.for_each_store(|s| {
                s.set_debug_status(
                    format!(
                        "Выполняется полная диагностика {} ({}) — подождите...",
                        modem.label, modem.port_at
                    )
                    .into(),
                );
            });
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let res: anyhow::Result<usize> = (|| {
                    let _com = st_bg.com_lock.lock();
                    let mut sess = SerialSession::open(&modem.port_at, st_bg.baud_rate())?;
                    let report = sess.run_full_diagnostics();
                    let count = report.len();
                    st_bg.db.log_system(
                        "DIAG",
                        &modem.label,
                        &format!(
                            "=== Полная диагностика {} (порт {}, скорость {} бод) ===",
                            modem.label,
                            modem.port_at,
                            st_bg.baud_rate()
                        ),
                    );
                    for (cmd, reply) in report {
                        st_bg
                            .db
                            .log_system("DIAG", &modem.label, &format!("{cmd} → {reply}"));
                    }
                    Ok(count)
                })();
                let _ = slint::invoke_from_event_loop(move || {
                    let status = match res {
                        Ok(n) => format!(
                            "Полная диагностика {} завершена ({n} AT-команд) — см. журнал ниже.",
                            modem.label
                        ),
                        Err(e) => format!("Ошибка диагностики {}: {e}", modem.port_at),
                    };
                    st_bg.for_each_store(|s| s.set_debug_status(status.clone().into()));
                    st_bg.refresh_debug_all();
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_export_debug_dump(move || {
            let stamp = Local::now().format("%Y%m%d_%H%M%S");
            let path = st
                .storage
                .exports_dir()
                .join(format!("debug_{stamp}.txt"));
            let mut out = String::new();
            out.push_str(&format!(
                "Huawei E173 Studio v{} — Диагностический дамп отладки\nВремя: {}\nКаталог: {}\n\n",
                env!("CARGO_PKG_VERSION"),
                Local::now().format("%Y-%m-%d %H:%M:%S"),
                st.storage.root_dir().display()
            ));
            out.push_str("=== Подключённые модемы ===\n");
            if let Ok(list) = st.modems.lock() {
                if list.is_empty() {
                    out.push_str("Модемы не обнаружены.\n");
                } else {
                    for m in list.iter() {
                        out.push_str(&format!(
                            "- {} | AT={} | Voice={} | RAS={} | IMEI={} | IMSI={} | FW={} | Op={} | Net={} | Sig={}% ({} dBm) | SIM={} | Lock={} | Bal={}\n",
                            m.label,
                            m.port_at,
                            m.port_audio.as_deref().unwrap_or("—"),
                            m.port_ras.as_deref().unwrap_or("—"),
                            m.imei,
                            m.imsi,
                            m.firmware,
                            m.operator_name,
                            m.network_type,
                            m.signal_percent,
                            m.signal_dbm,
                            if m.sim_ready { "READY" } else { "NO_SIM" },
                            m.cardlock,
                            m.balance.as_deref().unwrap_or("—")
                        ));
                    }
                }
            }
            out.push_str("\n=== Журнал отладки (последние записи) ===\n");
            for r in st.db.list_system_log("ALL").unwrap_or_default() {
                out.push_str(&format!(
                    "[{}] [{}] [{}] {}\n",
                    r.timestamp, r.level, r.modem_label, r.message
                ));
            }

            let msg = match std::fs::write(&path, out) {
                Ok(()) => format!("Дамп отладки сохранён: {}", path.display()),
                Err(e) => format!("Ошибка экспорта дампа: {e}"),
            };
            st.for_each_store(|s| s.set_debug_status(msg.clone().into()));
        });
    }

    // ---- 9. Profiler Toggle & .txt Diagnostic Report Export ----
    {
        let st = state.clone();
        store.on_toggle_profiler(move |enabled| {
            st.profiler.set_enabled(enabled);
            if let Ok(mut s) = st.settings.lock() {
                s.profiler_enabled = enabled;
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| s.set_profiler_enabled(enabled));
        });
    }

    {
        let st = state.clone();
        store.on_export_profiler_report(move || {
            #[cfg(target_os = "windows")]
            let m = crate::platform::windows::metrics::read_windows_process_metrics();
            #[cfg(not(target_os = "windows"))]
            let m = crate::platform::ProcessMetrics::default();

            let ports = st
                .modems
                .lock()
                .map(|list| {
                    if list.is_empty() {
                        "Подключённых модемов нет".into()
                    } else {
                        list.iter()
                            .map(|x| format!("{} — {} ({})", x.label, x.port_at, x.imei))
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                })
                .unwrap_or_default();

            let msg = match st
                .profiler
                .write_diagnostic_report(&st.storage.exports_dir(), &m, &ports)
            {
                Ok(p) => format!("Отчёт сохранён: {}", p.display()),
                Err(e) => format!("Ошибка отчёта: {e}"),
            };
            st.for_each_store(|s| s.set_prof_report_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_copy_profiler_report(move || {
            #[cfg(target_os = "windows")]
            let m = crate::platform::windows::metrics::read_windows_process_metrics();
            #[cfg(not(target_os = "windows"))]
            let m = crate::platform::ProcessMetrics::default();

            let ports = st
                .modems
                .lock()
                .map(|list| {
                    if list.is_empty() {
                        "Подключённых модемов нет".into()
                    } else {
                        list.iter()
                            .map(|x| format!("{} — {} ({})", x.label, x.port_at, x.imei))
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                })
                .unwrap_or_default();

            let report = st.profiler.build_diagnostic_report(&m, &ports);
            let msg = match crate::platform::copy_to_clipboard(&report) {
                Ok(()) => "Диагностический отчёт скопирован в буфер обмена Windows".into(),
                Err(e) => format!("Ошибка буфера обмена: {e}"),
            };
            st.for_each_store(|s| s.set_prof_report_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_filter_profiler_log(move |lvl| {
            let l = lvl.to_string();
            let txt = st.db.list_system_log(&l).unwrap_or_default().join("\n");
            st.for_each_store(|s| {
                s.set_prof_log_filter(l.clone().into());
                s.set_syslog_output(txt.clone().into());
            });
        });
    }

    {
        let st = state.clone();
        store.on_collect_about_diagnostics(move || {
            #[cfg(target_os = "windows")]
            let m = crate::platform::windows::metrics::read_windows_process_metrics();
            #[cfg(not(target_os = "windows"))]
            let m = crate::platform::ProcessMetrics::default();

            let ports = st
                .modems
                .lock()
                .map(|list| {
                    if list.is_empty() {
                        "Подключённых модемов нет".into()
                    } else {
                        list.iter()
                            .map(|x| {
                                format!(
                                    "{} — AT:{} Voice:{} RAS:{} (IMEI: {}, IMSI: {}, FW: {}, Cardlock: {})",
                                    x.label,
                                    x.port_at,
                                    x.port_audio.as_deref().unwrap_or("—"),
                                    x.port_ras.as_deref().unwrap_or("—"),
                                    x.imei,
                                    x.imsi,
                                    x.firmware,
                                    x.cardlock
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                })
                .unwrap_or_default();

            let msg = match st
                .profiler
                .write_diagnostic_report(&st.storage.exports_dir(), &m, &ports)
            {
                Ok(p) => {
                    st.db.log_system(
                        "DIAG",
                        "APP",
                        &format!("Собрана сводная диагностика: {}", p.display()),
                    );
                    format!("Диагностика собрана: {}", p.display())
                }
                Err(e) => format!("Ошибка сбора диагностики: {e}"),
            };
            st.for_each_store(|s| {
                s.set_settings_save_status(msg.clone().into());
                s.set_prof_report_status(msg.clone().into());
            });
            st.refresh_debug_all();
        });
    }

    // ---- 10. WebDAV (Async tokio: Test / Upload / Download / Smart Sync / Save) ----
    {
        let st = state.clone();
        store.on_save_webdav_config(move |url, dir, user, pass, inc_db, auto_sync| {
            if let Ok(mut s) = st.settings.lock() {
                s.webdav_url = url.to_string();
                s.webdav_remote_dir = dir.to_string();
                s.webdav_user = user.to_string();
                s.webdav_pass_obf = encode_secret(pass.as_str());
                s.webdav_include_db = inc_db;
                s.webdav_auto_sync = auto_sync;
            }
            let ok = st.save_settings_now().is_ok();
            let msg = if ok {
                "Настройки WebDAV сохранены в settings.json"
            } else {
                "Ошибка сохранения settings.json"
            };
            st.for_each_store(|s| s.set_webdav_status(msg.into()));
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_test_webdav(move |url, dir, user, pass| {
            let cfg = WebDavConfig {
                base_url: url.to_string(),
                remote_dir: dir.to_string(),
                username: user.to_string(),
                app_password: pass.to_string(),
            };
            st.for_each_store(|s| s.set_webdav_status("Проверка WebDAV...".into()));
            let st_bg = st.clone();
            st.rt.spawn(async move {
                let client = WebDavClient::new(cfg);
                let msg = match client.test_connection().await {
                    Ok(true) => "Соединение WebDAV успешно (OK)".into(),
                    Ok(false) => "WebDAV ответил отказом (проверьте логин/пароль приложения)".into(),
                    Err(e) => format!("Ошибка WebDAV: {e}"),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    st_bg.for_each_store(|s| s.set_webdav_status(msg.clone().into()));
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_upload_webdav(move |u, d, usr, pw, inc| {
            spawn_webdav_sync(st.clone(), SyncMode::Upload, u.into(), d.into(), usr.into(), pw.into(), inc);
        });
    }
    {
        let st = state.clone();
        store.on_download_webdav(move |u, d, usr, pw, inc| {
            spawn_webdav_sync(st.clone(), SyncMode::Download, u.into(), d.into(), usr.into(), pw.into(), inc);
        });
    }
    {
        let st = state.clone();
        store.on_smart_sync_webdav(move |u, d, usr, pw, inc| {
            spawn_webdav_sync(st.clone(), SyncMode::Smart, u.into(), d.into(), usr.into(), pw.into(), inc);
        });
    }

    // ---- 11. Settings Persistence + Theme Sync + Popup Tests ----
    {
        let st = state.clone();
        store.on_save_all_settings(move |dt, mt, ac, br, pp, ss, sp, ds, cr| {
            if let Ok(mut s) = st.settings.lock() {
                s.dark_theme = dt;
                s.minimize_to_tray = mt;
                s.auto_connect = ac;
                s.baud_rate = br.trim().parse::<u32>().unwrap_or(115200).clamp(9600, 921600);
                s.preferred_at_port = pp.trim().to_string();
                s.sms_sound_enabled = ss;
                s.sms_popup_enabled = sp;
                s.delete_sms_from_modem = ds;
                s.call_ringtone_enabled = cr;
            }
            let res = st.save_settings_now();
            st.set_all_dark_theme(dt);
            st.apply_settings_all();
            let msg = match res {
                Ok(()) => "Настройки сохранены в UserData/settings.json".into(),
                Err(e) => format!("Ошибка сохранения: {e}"),
            };
            st.for_each_store(|s| s.set_settings_save_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_save_advanced_settings(move |sms_vol, call_vol, p_act, p_idle, p_tray, p_nosim| {
            if let Ok(mut s) = st.settings.lock() {
                s.sms_sound_volume = sms_vol.trim().parse::<u8>().unwrap_or(80).min(100);
                s.call_ringtone_volume = call_vol.trim().parse::<u8>().unwrap_or(85).min(100);
                s.poll_active_sec = p_act.trim().parse::<u64>().unwrap_or(5).clamp(2, 300);
                s.poll_idle_sec = p_idle.trim().parse::<u64>().unwrap_or(15).clamp(5, 600);
                s.poll_tray_sec = p_tray.trim().parse::<u64>().unwrap_or(30).clamp(5, 600);
                s.poll_no_sim_sec = p_nosim.trim().parse::<u64>().unwrap_or(60).clamp(10, 600);
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_cycle_sms_sound_file(move || {
            let mut choices = vec![String::new()];
            choices.extend(VoiceService::list_wav_files(&st.storage.sounds_dir()));
            if let Ok(mut s) = st.settings.lock() {
                let pos = choices.iter().position(|c| c == &s.sms_sound_file).unwrap_or(0);
                s.sms_sound_file = choices[(pos + 1) % choices.len()].clone();
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_cycle_call_ringtone_file(move || {
            let mut choices = vec![String::new()];
            choices.extend(VoiceService::list_wav_files(&st.storage.sounds_dir()));
            if let Ok(mut s) = st.settings.lock() {
                let pos = choices
                    .iter()
                    .position(|c| c == &s.call_ringtone_file)
                    .unwrap_or(0);
                s.call_ringtone_file = choices[(pos + 1) % choices.len()].clone();
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_test_sms_sound(move || {
            st.play_notification_sound(false, true);
        });
    }

    {
        let st = state.clone();
        store.on_test_call_ringtone(move || {
            st.play_notification_sound(true, true);
        });
    }

    {
        let st = state.clone();
        store.on_test_sms_popup(move || {
            let label = st
                .active_modem()
                .map(|m| m.label)
                .unwrap_or_else(|| "Huawei E173".into());
            st.show_popup(
                "sms",
                "Новое SMS (+CMTI)",
                "MTS",
                "Баланс: 450.00 руб. Проверка всплывающего уведомления поверх всех окон.",
                &label,
            );
        });
    }

    {
        let st = state.clone();
        store.on_test_call_popup(move || {
            let label = st
                .active_modem()
                .map(|m| m.label)
                .unwrap_or_else(|| "Huawei E173".into());
            st.show_popup(
                "call",
                "Входящий звонок (+CLIP)",
                "+7 (918) 555-01-92",
                "Нажмите «Принять» для запуска аудиомоста 8 кГц PCM или «Сбросить».",
                &label,
            );
        });
    }

    // ---- 12. Dynamic Workspace Builder (Presets + 3-Column Grid Packing) ----
    {
        let st = state.clone();
        store.on_select_builder_preset(move |name| {
            let found = st.settings.lock().ok().and_then(|s| {
                s.builder_presets
                    .iter()
                    .find(|p| p.name == name.as_str())
                    .map(|p| p.modules.clone())
            });
            if let Some(mods) = found {
                if let Ok(mut items) = st.builder_items.lock() {
                    *items = merge_builder_with_defaults(&mods);
                }
                if let Ok(mut p) = st.builder_active_preset.lock() {
                    *p = name.to_string();
                }
                let msg = format!("Загружен пресет «{name}»");
                st.for_each_store(|s| s.set_builder_status(msg.clone().into()));
                st.refresh_builder_all();
            }
        });
    }

    {
        let st = state.clone();
        store.on_save_builder_preset(move |name| {
            let preset_name = if name.trim().is_empty() {
                format!("Пресет {}", Local::now().format("%H:%M"))
            } else {
                name.trim().to_string()
            };
            let current = st.builder_items.lock().map(|g| g.clone()).unwrap_or_default();
            if let Ok(mut s) = st.settings.lock() {
                if let Some(existing) = s.builder_presets.iter_mut().find(|p| p.name == preset_name) {
                    existing.modules = current;
                } else {
                    s.builder_presets.push(BuilderPresetConfig {
                        name: preset_name.clone(),
                        modules: current,
                    });
                }
            }
            if let Ok(mut p) = st.builder_active_preset.lock() {
                *p = preset_name.clone();
            }
            let _ = st.save_settings_now();
            let msg = format!("Пресет «{preset_name}» сохранён в settings.json");
            st.for_each_store(|s| s.set_builder_status(msg.clone().into()));
            st.apply_settings_all();
            st.refresh_builder_all();
        });
    }

    {
        let st = state.clone();
        store.on_toggle_builder_item(move |idx| {
            if let Ok(mut items) = st.builder_items.lock() {
                if let Some(it) = items.get_mut(idx as usize) {
                    it.enabled = !it.enabled;
                }
            }
            st.refresh_builder_all();
        });
    }

    {
        let st = state.clone();
        store.on_cycle_builder_span(move |idx| {
            if let Ok(mut items) = st.builder_items.lock() {
                if let Some(it) = items.get_mut(idx as usize) {
                    it.span = match it.span {
                        1 => 2,
                        2 => 3,
                        _ => 1,
                    };
                }
            }
            st.refresh_builder_all();
        });
    }

    {
        let st = state.clone();
        store.on_move_builder_item(move |idx, delta| {
            if let Ok(mut items) = st.builder_items.lock() {
                let i = idx as isize;
                let target = i + delta as isize;
                if i >= 0
                    && target >= 0
                    && (i as usize) < items.len()
                    && (target as usize) < items.len()
                {
                    items.swap(i as usize, target as usize);
                }
            }
            st.refresh_builder_all();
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

fn spawn_webdav_sync(
    st: AppRuntime,
    mode: SyncMode,
    url: String,
    dir: String,
    user: String,
    pass: String,
    inc_db: bool,
) {
    st.for_each_store(|s| s.set_webdav_status("Синхронизация WebDAV...".into()));
    let cfg = WebDavConfig {
        base_url: url,
        remote_dir: dir,
        username: user,
        app_password: pass,
    };
    let st_bg = st.clone();
    st.rt.spawn(async move {
        let client = WebDavClient::new(cfg);
        let msg = match client.sync_bundle(&st_bg.storage, inc_db, mode).await {
            Ok(ok) => {
                st_bg.db.log_operation("WebDAV", "Синхронизация", &ok);
                ok
            }
            Err(e) => {
                st_bg.db.log_system("ERR", "WebDAV", &e.to_string());
                format!("Ошибка WebDAV: {e}")
            }
        };
        let _ = slint::invoke_from_event_loop(move || {
            st_bg.for_each_store(|s| s.set_webdav_status(msg.clone().into()));
        });
    });
}
