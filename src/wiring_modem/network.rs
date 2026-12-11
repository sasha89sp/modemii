use crate::app_state::AppRuntime;
use crate::core::events::ModemEvent;
use crate::core::scenario_runner::{run_batch_and_export, ProgressCallback};
use crate::core::storage::default_scenarios;
use crate::AppStore;
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub fn wire_network_and_multimodem(store: &AppStore<'_>, state: &AppRuntime) {
    // ---- 1. Network: AT^SYSCFG, AT^U2DIAG, Portable RAS Dial-Up, NCK, CFUN, Rescan ----
    {
        let st = state.clone();
        store.on_set_network_mode(move |mode| {
            st.touch_activity();
            let cmd = match mode.as_str() {
                "3g_pref" => "AT^SYSCFG=2,2,3FFFFFFF,1,2",
                "3g_only" => "AT^SYSCFG=14,2,3FFFFFFF,1,2",
                "2g_only" => "AT^SYSCFG=13,1,3FFFFFFF,1,2",
                _ => "AT^SYSCFG=2,0,3FFFFFFF,1,2",
            };
            let mode_s = mode.to_string();
            st.for_each_store(|s| s.set_net_mode(mode_s.clone().into()));
            let reply = st
                .send_at_active(cmd)
                .unwrap_or_else(|e| format!("Ошибка: {e}"));
            st.db.log_operation("Модем", cmd, reply.trim());
            st.append_terminal(cmd, &reply);
        });
    }

    {
        let st = state.clone();
        store.on_set_usb_comp(move |comp| {
            st.touch_activity();
            let cmd = match comp.as_str() {
                "modem_only" => "AT^U2DIAG=0",
                "factory" => "AT^U2DIAG=255",
                _ => "AT^U2DIAG=256",
            };
            let comp_s = comp.to_string();
            st.for_each_store(|s| s.set_usb_comp(comp_s.clone().into()));
            let reply = st
                .send_at_active(cmd)
                .unwrap_or_else(|e| format!("Ошибка: {e}"));
            st.db.log_operation("Модем", cmd, reply.trim());
            st.append_terminal(cmd, &reply);
        });
    }

    {
        let st = state.clone();
        store.on_toggle_ras(move |apn, dial, user, pass| {
            st.touch_activity();
            let protected_pass = st.protect_setting_secret(pass.as_str()).unwrap_or_default();
            if let Ok(mut s) = st.settings.lock() {
                s.ras_apn = apn.to_string();
                s.ras_dial = dial.to_string();
                s.ras_username = user.to_string();
                s.ras_password_obf = protected_pass;
            }
            let _ = st.save_settings_now();

            let currently_on = st.ras_connected_state.load(Ordering::Relaxed);
            let apn_s = apn.to_string();
            let dial_s = dial.to_string();
            let user_s = user.to_string();
            let pass_s = pass.to_string();
            let st_bg = st.clone();

            st.for_each_store(|s| {
                s.set_ras_status_note(
                    if currently_on {
                        "Отключение RAS..."
                    } else {
                        "Подключение RAS (UserData/rasphone.pbk)..."
                    }
                    .into(),
                );
            });

            std::thread::spawn(move || {
                #[cfg(target_os = "windows")]
                let outcome = {
                    let profile = crate::platform::windows::ras::RasProfile {
                        apn: apn_s.clone(),
                        dial_number: dial_s.clone(),
                        username: user_s.clone(),
                        password: pass_s.clone(),
                        ..Default::default()
                    };
                    if currently_on {
                        crate::platform::windows::ras::hangup(&profile.entry_name)
                    } else {
                        let _ = st_bg.send_at_active(&format!("AT+CGDCONT=1,\"IP\",\"{apn_s}\""));
                        crate::platform::windows::ras::dial(&st_bg.storage.ras_pbk_path(), &profile)
                    }
                };
                #[cfg(not(target_os = "windows"))]
                let outcome: anyhow::Result<String> = {
                    let _ = (&apn_s, &dial_s, &user_s, &pass_s);
                    Err(anyhow::anyhow!("RAS доступен только в Windows"))
                };

                let _ = slint::invoke_from_event_loop(move || match outcome {
                    Ok(msg) => {
                        let next_on = !currently_on;
                        st_bg.ras_connected_state.store(next_on, Ordering::Relaxed);
                        st_bg.for_each_store(|s| {
                            s.set_ras_connected(next_on);
                            s.set_ras_status_note(msg.clone().into());
                        });
                        st_bg.db.log_operation(
                            "RAS",
                            if currently_on { "Отключение" } else { "Подключение" },
                            &msg,
                        );
                    }
                    Err(e) => {
                        let err_txt = format!("{e}");
                        st_bg.for_each_store(|s| s.set_ras_status_note(err_txt.clone().into()));
                        st_bg.db.log_system("ERR", "RAS", &err_txt);
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_send_nck(move |code| {
            st.touch_activity();
            let clean = code.trim();
            if clean.is_empty() {
                return;
            }
            let cmd = format!("AT^CARDLOCK=\"{clean}\"");
            let reply = st
                .send_at_active(&cmd)
                .unwrap_or_else(|e| format!("Ошибка: {e}"));
            st.append_terminal(&cmd, &reply);
        });
    }

    {
        let st = state.clone();
        store.on_reset_modem_radio(move || {
            st.touch_activity();
            st.for_each_store(|s| {
                s.set_modem_service_status(
                    "Переподключение к сотовой сети (AT+CFUN=0 → пауза 2с → AT+CFUN=1)...".into(),
                );
            });
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let r0 = st_bg
                    .send_at_active("AT+CFUN=0")
                    .unwrap_or_else(|e| format!("Ошибка: {e}"));
                std::thread::sleep(std::time::Duration::from_secs(2));
                let r1 = st_bg
                    .send_at_active("AT+CFUN=1")
                    .unwrap_or_else(|e| format!("Ошибка: {e}"));
                let ok = !r1.starts_with("Ошибка") && !r1.contains("ERROR");
                let summary = if ok {
                    "Радиомодуль перезапущен (AT+CFUN=0/1) — ожидание регистрации в сети...".into()
                } else {
                    format!("Ответ AT+CFUN=0/1: {} / {}", r0.trim(), r1.trim())
                };
                st_bg.db.log_operation("Модем", "AT+CFUN=0/1", &summary);
                st_bg.db.log_system("INFO", "MODEM", &summary);
                let _ = slint::invoke_from_event_loop(move || {
                    st_bg.append_terminal("AT+CFUN=0; AT+CFUN=1", &format!("{r0}\n{r1}"));
                    st_bg.for_each_store(|s| s.set_modem_service_status(summary.clone().into()));
                    st_bg.refresh_debug_all();
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_reboot_modem(move || {
            st.touch_activity();
            st.for_each_store(|s| {
                s.set_modem_service_status(
                    "Полная перезагрузка модема (AT^RESET / AT+CFUN=1,1)...".into(),
                );
            });
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let (cmd_used, reply) = match st_bg.send_at_active("AT^RESET") {
                    Ok(r) if !r.contains("ERROR") && !r.contains("COMMAND NOT SUPPORT") => {
                        ("AT^RESET", r)
                    }
                    _ => (
                        "AT+CFUN=1,1",
                        st_bg
                            .send_at_active("AT+CFUN=1,1")
                            .unwrap_or_else(|e| format!("Ошибка: {e}")),
                    ),
                };
                let note = if reply.starts_with("Ошибка") {
                    format!("Перезагрузка модема: {reply}")
                } else {
                    format!("Команда {cmd_used} принята — модем перезагружается (автопоиск COM через 6с)...")
                };
                st_bg.db.log_operation("Модем", cmd_used, &note);
                st_bg.db.log_system("INFO", "MODEM", &note);
                let st_ui = st_bg.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    st_ui.append_terminal(cmd_used, &reply);
                    st_ui.for_each_store(|s| s.set_modem_service_status(note.clone().into()));
                    st_ui.refresh_debug_all();
                });
                std::thread::sleep(std::time::Duration::from_secs(6));
                st_bg.rescan_flag.store(true, Ordering::SeqCst);
            });
        });
    }

    {
        let st = state.clone();
        store.on_restart_usb_modem(move || {
            st.touch_activity();
            let active_com = st.active_modem().map(|m| m.port_at);
            st.for_each_store(|s| {
                s.set_modem_service_status(
                    "Запрос прав администратора (UAC) для сброса USB-устройства Huawei...".into(),
                );
            });
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let res = crate::platform::restart_huawei_usb_device(active_com.as_deref());
                let (lvl, note, trigger_rescan) = match res {
                    Ok(msg) => ("INFO", msg, true),
                    Err(e) => ("WARN", format!("{e}"), false),
                };
                st_bg.db.log_operation("USB PnP", "Сброс USB-модема", &note);
                st_bg.db.log_system(lvl, "USB", &note);
                let st_ui = st_bg.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    st_ui.for_each_store(|s| s.set_modem_service_status(note.clone().into()));
                    st_ui.refresh_debug_all();
                });
                if trigger_rescan {
                    std::thread::sleep(std::time::Duration::from_secs(4));
                    st_bg.rescan_flag.store(true, Ordering::SeqCst);
                }
            });
        });
    }

    {
        let st = state.clone();
        store.on_rescan_modems(move || {
            st.touch_activity();
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let _ = st_bg.rescan_hardware_modems();
                let _ = slint::invoke_from_event_loop(move || {
                    st_bg.refresh_modems_all();
                });
            });
        });
    }

    // ---- 2. Multi-Modem: Selection, Checkboxes, Rename, Scenario Batch & Live Progress ----
    {
        let st = state.clone();
        store.on_select_modem(move |id| {
            st.touch_activity();
            if let Ok(mut guard) = st.active_modem_id.lock() {
                *guard = Some(id.to_string());
            }
            st.refresh_modems_all();
            st.refresh_sms_all();
            st.refresh_calls_and_wavs_all();
        });
    }

    {
        let st = state.clone();
        store.on_cycle_active_modem(move || {
            st.touch_activity();
            let list = st.modems.lock().map(|g| g.clone()).unwrap_or_default();
            if list.len() > 1 {
                if let Ok(mut guard) = st.active_modem_id.lock() {
                    let cur = guard.as_deref().unwrap_or("");
                    let pos = list.iter().position(|m| m.modem_id == cur).unwrap_or(0);
                    *guard = Some(list[(pos + 1) % list.len()].modem_id.clone());
                }
                st.refresh_modems_all();
                st.refresh_sms_all();
                st.refresh_calls_and_wavs_all();
            }
        });
    }

    {
        let st = state.clone();
        store.on_toggle_calls_modem_filter(move || {
            st.touch_activity();
            st.calls_modem_filter_active.fetch_xor(true, Ordering::Relaxed);
            st.refresh_calls_and_wavs_all();
        });
    }

    {
        let st = state.clone();
        store.on_toggle_modem_selected(move |id| {
            st.touch_activity();
            let key = id.to_string();
            if let Ok(mut sel) = st.selected_modem_ids.lock() {
                if !sel.remove(&key) {
                    sel.insert(key);
                }
            }
            st.refresh_modems_all();
        });
    }

    {
        let st = state.clone();
        store.on_rename_modem(move |id, new_name| {
            st.touch_activity();
            let name_clean = new_name.trim().to_string();
            if name_clean.is_empty() {
                return;
            }
            let target_id = id.to_string();
            let mut found_imei: Option<String> = None;
            if let Ok(mut list) = st.modems.lock() {
                if let Some(m) = list.iter_mut().find(|m| m.modem_id == target_id) {
                    m.label = name_clean.clone();
                    if !m.imei.is_empty() && m.imei != "—" {
                        found_imei = Some(m.imei.clone());
                    }
                }
            }
            if let Ok(mut s) = st.settings.lock() {
                if let Some(imei) = found_imei {
                    s.modem_labels.insert(imei, name_clean.clone());
                }
                if !target_id.is_empty() {
                    s.modem_labels.insert(target_id, name_clean);
                }
            }
            let _ = st.save_settings_now();
            st.refresh_modems_all();
        });
    }

    {
        let st = state.clone();
        store.on_start_batch_modems(move |mode, scenario_idx, stagger_str| {
            st.touch_activity();
            st.modem_batch_stop.store(false, Ordering::SeqCst);
            let all_modems = st.modems.lock().map(|g| g.clone()).unwrap_or_default();
            let selected_ids = st
                .selected_modem_ids
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            let mut target_modems: Vec<_> = all_modems
                .iter()
                .filter(|m| selected_ids.contains(&m.modem_id))
                .cloned()
                .collect();
            if target_modems.is_empty() {
                target_modems = all_modems;
            }

            if target_modems.is_empty() {
                st.for_each_store(|s| {
                    s.set_batch_running(false);
                    s.set_scenario_bar_status("Нет подключённых модемов".into());
                });
                return;
            }

            let parallel = mode.as_str() == "parallel";
            let stagger_ms = stagger_str
                .trim()
                .parse::<u64>()
                .unwrap_or(2)
                .clamp(0, 30)
                * 1000;

            let (cols, scenario) = st
                .settings
                .lock()
                .map(|s| {
                    let sc = s
                        .scenarios
                        .get(scenario_idx.max(0) as usize)
                        .or_else(|| s.scenarios.first())
                        .cloned()
                        .unwrap_or_else(|| default_scenarios().remove(0));
                    (s.excel_columns.clone(), sc)
                })
                .unwrap_or_else(|_| (Vec::new(), default_scenarios().remove(0)));

            if let Ok(mut pmap) = st.modem_progress.lock() {
                for m in &target_modems {
                    pmap.insert(m.modem_id.clone(), (1, "Запуск...".into()));
                }
            }
            st.for_each_store(|s| {
                s.set_batch_running(true);
                s.set_scenario_bar_status(format!("Массовый запуск: {}", scenario.name).into());
            });
            st.refresh_modems_all();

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
                let _ = slint::invoke_from_event_loop(move || {
                    st_ui.refresh_modems_all();
                });
            });

            std::thread::spawn(move || {
                let (runs, excel_res) = run_batch_and_export(
                    target_modems,
                    scenario,
                    parallel,
                    stagger_ms,
                    st_bg.baud_rate(),
                    st_bg.storage.sounds_dir(),
                    st_bg.storage.excel_path(),
                    cols,
                    st_bg.voice.clone(),
                    st_bg.db.clone(),
                    st_bg.modem_batch_stop.clone(),
                    Some(progress_cb),
                );
                let note = match excel_res {
                    Ok(p) => format!("Готово ({} модемов) → {}", runs.len(), p.display()),
                    Err(e) => format!("Готово ({} модемов), ошибка Excel: {e}", runs.len()),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    st_bg.for_each_store(|s| {
                        s.set_batch_running(false);
                        s.set_scenario_bar_status("Завершено".into());
                        s.set_scenario_last_info(note.clone().into());
                    });
                    st_bg.refresh_scenarios_all();
                    st_bg.refresh_modems_all();
                    st_bg.trigger_webdav_auto_sync();
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_stop_batch_modems(move || {
            st.touch_activity();
            st.modem_batch_stop.store(true, Ordering::SeqCst);
            st.for_each_store(|s| {
                s.set_batch_running(false);
                s.set_scenario_bar_status("Остановлено пользователем".into());
            });
        });
    }
}
