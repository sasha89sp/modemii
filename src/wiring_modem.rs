use crate::app_state::AppRuntime;
use crate::core::scenario_runner::{run_batch_and_export, ProgressCallback};
use crate::core::serial_session::SerialSession;
use crate::core::storage::{default_scenarios, encode_secret, SavedUssdEntry};
use crate::core::voice_service::VoiceService;
use crate::AppStore;
use chrono::Local;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub fn wire_modem_callbacks(store: &AppStore<'_>, state: &AppRuntime) {
    // ---- 1. Network: AT^SYSCFG, AT^U2DIAG, Portable RAS Dial-Up, NCK, CFUN, Rescan ----
    {
        let st = state.clone();
        store.on_set_network_mode(move |mode| {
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
            if let Ok(mut s) = st.settings.lock() {
                s.ras_apn = apn.to_string();
                s.ras_dial = dial.to_string();
                s.ras_username = user.to_string();
                s.ras_password_obf = encode_secret(pass.as_str());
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
        store.on_reboot_modem(move || {
            let reply = st
                .send_at_active("AT+CFUN=1,1")
                .unwrap_or_else(|e| format!("Ошибка: {e}"));
            st.db.log_operation("Модем", "AT+CFUN=1,1", reply.trim());
            st.append_terminal("AT+CFUN=1,1", &reply);
        });
    }

    {
        let st = state.clone();
        store.on_rescan_modems(move || {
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
            if let Ok(mut guard) = st.active_modem_id.lock() {
                *guard = Some(id.to_string());
            }
            st.refresh_modems_all();
        });
    }

    {
        let st = state.clone();
        store.on_toggle_modem_selected(move |id| {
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
            st.modem_batch_stop.store(true, Ordering::SeqCst);
            st.for_each_store(|s| {
                s.set_batch_running(false);
                s.set_scenario_bar_status("Остановлено пользователем".into());
            });
        });
    }

    // ---- 3. SMS (Search, Bulk Select/Delete, CNMI/CPMS/+CDS Diagnostics, PDU Sync/Send) ----
    {
        let st = state.clone();
        store.on_change_sms_folder(move |folder| {
            if let Ok(mut f) = st.sms_folder_state.lock() {
                *f = folder.to_string();
            }
            if let Ok(mut sel) = st.selected_sms_ids.lock() {
                sel.clear();
            }
            st.refresh_sms_all();
        });
    }

    {
        let st = state.clone();
        store.on_search_sms(move |query| {
            if let Ok(mut q) = st.sms_search_state.lock() {
                *q = query.to_string();
            }
            st.refresh_sms_all();
        });
    }

    {
        let st = state.clone();
        store.on_toggle_sms_selected(move |id| {
            let key = id as i64;
            if let Ok(mut sel) = st.selected_sms_ids.lock() {
                if !sel.remove(&key) {
                    sel.insert(key);
                }
            }
            st.refresh_sms_all();
        });
    }

    {
        let st = state.clone();
        store.on_select_all_sms(move || {
            let visible_ids: Vec<i64> = st.filtered_sms_rows().into_iter().map(|r| r.id).collect();
            if let Ok(mut sel) = st.selected_sms_ids.lock() {
                let all_checked = !visible_ids.is_empty() && visible_ids.iter().all(|id| sel.contains(id));
                if all_checked {
                    sel.clear();
                } else {
                    for id in visible_ids {
                        sel.insert(id);
                    }
                }
            }
            st.refresh_sms_all();
        });
    }

    {
        let st = state.clone();
        store.on_delete_selected_sms(move || {
            let folder = st
                .sms_folder_state
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| "inbox".into());
            let selected = st
                .selected_sms_ids
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            if selected.is_empty() {
                return;
            }
            let visible = st.filtered_sms_rows();
            let mut affected = 0usize;
            for r in visible {
                if selected.contains(&r.id) {
                    if folder == "trash" {
                        let _ = st.db.permanently_delete_sms(r.id, &r.pdu_hash);
                    } else {
                        let _ = st.db.move_sms_folder(r.id, "trash");
                    }
                    affected += 1;
                }
            }
            if let Ok(mut sel) = st.selected_sms_ids.lock() {
                sel.clear();
            }
            let status = if folder == "trash" {
                format!("Удалено навсегда (+tombstones): {affected}")
            } else {
                format!("Перемещено в корзину: {affected}")
            };
            st.for_each_store(|s| s.set_sms_status(status.clone().into()));
            st.refresh_sms_all();
        });
    }

    {
        let st = state.clone();
        store.on_refresh_sms_diag(move || {
            let Some(modem) = st.active_modem() else {
                st.for_each_store(|s| s.set_sms_status("Модем не подключён для запроса CNMI/CPMS".into()));
                return;
            };
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let _com = st_bg.com_lock.lock();
                let diag = SerialSession::open(&modem.port_at, st_bg.baud_rate())
                    .map(|mut s| s.query_sms_diagnostics());
                let _ = slint::invoke_from_event_loop(move || match diag {
                    Ok((cnmi, cpms)) => {
                        if let Ok(mut d) = st_bg.sms_diag_state.lock() {
                            d.0 = cnmi.clone();
                            d.1 = cpms.clone();
                        }
                        st_bg.for_each_store(|s| {
                            s.set_sms_diag_cnmi(cnmi.clone().into());
                            s.set_sms_diag_cpms(cpms.clone().into());
                            s.set_sms_status("Диагностика AT+CNMI? / AT+CPMS? обновлена".into());
                        });
                    }
                    Err(e) => {
                        let msg = format!("Ошибка CNMI/CPMS: {e}");
                        st_bg.for_each_store(|s| s.set_sms_status(msg.clone().into()));
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_sync_sms(move || {
            let Some(modem) = st.active_modem() else {
                st.for_each_store(|s| {
                    s.set_sms_status("Модем не подключён — показаны сохранённые SMS из SQLite".into());
                });
                st.refresh_sms_all();
                return;
            };
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let del_after = st_bg
                    .settings
                    .lock()
                    .map(|s| s.delete_sms_from_modem)
                    .unwrap_or(false);
                let mut added = 0usize;
                let mut newest_preview: Option<(String, String)> = None;
                let mut diag_pair: Option<(String, String)> = None;
                let res: anyhow::Result<()> = (|| {
                    let _com = st_bg.com_lock.lock();
                    let mut sess = SerialSession::open(&modem.port_at, st_bg.baud_rate())?;
                    diag_pair = Some(sess.query_sms_diagnostics());
                    let items = sess.sync_sms_cmgl()?;
                    for (indices, part) in items {
                        let inserted = st_bg.db.insert_sms_if_new(
                            &modem.imei,
                            "inbox",
                            &part.sender,
                            &part.body,
                            &part.timestamp,
                            true,
                            &part.pdu_hash,
                        )?;
                        if inserted {
                            added += 1;
                            newest_preview = Some((part.sender, part.body));
                        }
                        if del_after {
                            for idx in indices {
                                let _ = sess.delete_sms_index(idx);
                            }
                        }
                    }
                    Ok(())
                })();

                let _ = slint::invoke_from_event_loop(move || {
                    if let Some((cnmi, cpms)) = diag_pair {
                        if let Ok(mut d) = st_bg.sms_diag_state.lock() {
                            d.0 = cnmi.clone();
                            d.1 = cpms.clone();
                        }
                        st_bg.for_each_store(|s| {
                            s.set_sms_diag_cnmi(cnmi.clone().into());
                            s.set_sms_diag_cpms(cpms.clone().into());
                        });
                    }
                    match res {
                        Ok(()) => {
                            let msg = format!("Синхронизация AT+CMGL=4 завершена (+{added} новых)");
                            st_bg.for_each_store(|s| s.set_sms_status(msg.clone().into()));
                            st_bg.refresh_sms_all();
                            let show_pop = st_bg
                                .settings
                                .lock()
                                .map(|s| s.sms_popup_enabled)
                                .unwrap_or(true);
                            if show_pop {
                                if let Some((sender, body)) = newest_preview {
                                    let sender_disp = match st_bg.db.lookup_contact_name(&sender) {
                                        Some(name) if !name.trim().is_empty() => format!("{name} ({sender})"),
                                        _ => sender,
                                    };
                                    st_bg.show_popup("sms", "Новое SMS", &sender_disp, &body, &modem.label);
                                }
                            }
                        }
                        Err(e) => {
                            let msg = format!("Ошибка CMGL: {e}");
                            st_bg.for_each_store(|s| s.set_sms_status(msg.clone().into()));
                        }
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_send_sms(move |to, body| {
            let to_s = to.trim().to_string();
            let body_s = body.trim().to_string();
            if to_s.is_empty() || body_s.is_empty() {
                return;
            }
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let res: anyhow::Result<String> = (|| {
                    let modem = st_bg
                        .active_modem()
                        .ok_or_else(|| anyhow::anyhow!("Активный модем не подключён"))?;
                    let _com = st_bg.com_lock.lock();
                    let mut sess = SerialSession::open(&modem.port_at, st_bg.baud_rate())?;
                    let resp = sess.send_sms_ucs2(&to_s, &body_s, true)?;
                    let ts = Local::now().format("%Y-%m-%d %H:%M").to_string();
                    let hash = crate::core::pdu::hash_pdu(&format!("SENT:{to_s}:{body_s}:{ts}"));
                    let _ = st_bg
                        .db
                        .insert_sms_if_new(&modem.imei, "sent", &to_s, &body_s, &ts, false, &hash);
                    st_bg
                        .db
                        .log_operation(&modem.label, &format!("SMS → {to_s}"), "Отправлено (UCS-2)");
                    Ok(resp)
                })();
                let _ = slint::invoke_from_event_loop(move || match res {
                    Ok(_) => {
                        let msg = format!("SMS на {to_s} отправлено (UCS-2 +CDS)");
                        st_bg.for_each_store(|s| s.set_sms_status(msg.clone().into()));
                        st_bg.refresh_sms_all();
                    }
                    Err(e) => {
                        let msg = format!("Ошибка отправки SMS: {e}");
                        st_bg.for_each_store(|s| s.set_sms_status(msg.clone().into()));
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_mark_sms_read(move |id| {
            let _ = st.db.mark_sms_read(id as i64);
            st.refresh_sms_all();
        });
    }

    {
        let st = state.clone();
        store.on_trash_sms(move |id| {
            let _ = st.db.move_sms_folder(id as i64, "trash");
            st.refresh_sms_all();
        });
    }

    {
        let st = state.clone();
        store.on_restore_sms(move |id| {
            let _ = st.db.move_sms_folder(id as i64, "inbox");
            st.refresh_sms_all();
        });
    }

    {
        let st = state.clone();
        store.on_delete_sms_forever(move |id, hash| {
            let _ = st.db.permanently_delete_sms(id as i64, hash.as_str());
            st.refresh_sms_all();
        });
    }

    // ---- 4. USSD (Single, Saved List, Batch Runner) ----
    {
        let st = state.clone();
        store.on_send_ussd(move |code, dcs| {
            let code_s = code.trim().to_string();
            if code_s.is_empty() {
                return;
            }
            st.append_ussd_log(&format!("> USSD {code_s} (DCS {dcs}) — ожидание ответа сети..."));
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let mut balance_updated = false;
                let res: anyhow::Result<String> = (|| {
                    let modem = st_bg
                        .active_modem()
                        .ok_or_else(|| anyhow::anyhow!("Активный модем не подключён"))?;
                    let _com = st_bg.com_lock.lock();
                    st_bg
                        .db
                        .log_system("TX", &modem.label, &format!("USSD {code_s} (DCS {dcs})"));
                    let mut sess = SerialSession::open(&modem.port_at, st_bg.baud_rate())?;
                    let (reply, raw_trace) = sess.send_ussd(&code_s, dcs as u8)?;
                    st_bg.db.log_system(
                        "DIAG",
                        &modem.label,
                        &format!("USSD {code_s} raw: {raw_trace}"),
                    );
                    st_bg
                        .db
                        .log_system("RX", &modem.label, &format!("USSD {code_s} → {reply}"));
                    st_bg
                        .db
                        .log_operation(&modem.label, &format!("USSD {code_s}"), &reply);

                    let lower = reply.to_lowercase();
                    let looks_like_balance = code_s.contains("100")
                        || code_s.contains("102")
                        || lower.contains("баланс")
                        || lower.contains("bal")
                        || lower.contains("руб")
                        || lower.contains("р.")
                        || lower.contains("rub")
                        || lower.contains("rur")
                        || lower.contains('₽');
                    if looks_like_balance {
                        if let Some(bal) = crate::core::scenario_runner::extract_balance_value(&reply)
                        {
                            if let Ok(mut list) = st_bg.modems.lock() {
                                if let Some(m) = list.iter_mut().find(|x| x.modem_id == modem.modem_id)
                                {
                                    m.balance = Some(format!("{bal:.2} ₽"));
                                    balance_updated = true;
                                }
                            }
                        }
                    }
                    Ok(reply)
                })();
                if let Err(ref e) = res {
                    let lbl = st_bg
                        .active_modem()
                        .map(|m| m.label)
                        .unwrap_or_else(|| "USSD".into());
                    st_bg
                        .db
                        .log_system("ERR", &lbl, &format!("USSD {code_s}: {e}"));
                }
                let _ = slint::invoke_from_event_loop(move || {
                    let line = match res {
                        Ok(reply) => format!("< {reply}"),
                        Err(e) => format!("! {e}"),
                    };
                    st_bg.append_ussd_log(&line);
                    if balance_updated {
                        st_bg.refresh_modems_all();
                    }
                    st_bg.refresh_debug_all();
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_close_ussd(move || {
            let reply = st.send_at_active("AT+CUSD=2").unwrap_or_else(|e| format!("{e}"));
            st.append_ussd_log(&format!("> AT+CUSD=2 → {}", reply.trim()));
            st.refresh_debug_all();
        });
    }

    {
        let st = state.clone();
        store.on_clear_ussd_log(move || {
            if let Ok(mut log) = st.ussd_log_state.lock() {
                log.clear();
            }
            st.for_each_store(|s| s.set_ussd_log("".into()));
        });
    }

    {
        let st = state.clone();
        store.on_add_saved_ussd(move |name, code, dcs| {
            let code_s = code.trim().to_string();
            if code_s.is_empty() {
                return;
            }
            let name_s = if name.trim().is_empty() {
                code_s.clone()
            } else {
                name.trim().to_string()
            };
            if let Ok(mut s) = st.settings.lock() {
                s.saved_ussd.push(SavedUssdEntry {
                    name: name_s,
                    code: code_s,
                    dcs: dcs as u8,
                    enabled: true,
                });
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_toggle_saved_ussd(move |idx| {
            if let Ok(mut s) = st.settings.lock() {
                if let Some(item) = s.saved_ussd.get_mut(idx as usize) {
                    item.enabled = !item.enabled;
                }
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_delete_saved_ussd(move |idx| {
            if let Ok(mut s) = st.settings.lock() {
                let i = idx as usize;
                if i < s.saved_ussd.len() {
                    s.saved_ussd.remove(i);
                }
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_start_batch_ussd(move |pause_str, repeats_str| {
            let pause_sec = pause_str.trim().parse::<u64>().unwrap_or(3).clamp(1, 60);
            let repeats = repeats_str.trim().parse::<usize>().unwrap_or(1).clamp(1, 50);
            let list: Vec<_> = st
                .settings
                .lock()
                .map(|s| s.saved_ussd.iter().filter(|u| u.enabled).cloned().collect())
                .unwrap_or_default();
            if list.is_empty() {
                st.append_ussd_log("! Нет отмеченных (✓) USSD-команд для пакетного запуска.");
                return;
            }
            st.ussd_batch_stop.store(false, Ordering::SeqCst);
            st.for_each_store(|s| s.set_ussd_batch_running(true));
            let st_bg = st.clone();
            std::thread::spawn(move || {
                'outer: for r in 1..=repeats {
                    for item in &list {
                        if st_bg.ussd_batch_stop.load(Ordering::SeqCst) {
                            break 'outer;
                        }
                        let reply = {
                            let _com = st_bg.com_lock.lock();
                            match st_bg.active_modem() {
                                Some(m) => match SerialSession::open(&m.port_at, st_bg.baud_rate())
                                    .and_then(|mut s| s.send_ussd(&item.code, item.dcs))
                                {
                                    Ok((decoded, raw)) => {
                                        st_bg.db.log_system(
                                            "DIAG",
                                            &m.label,
                                            &format!("Batch USSD {} raw: {raw}", item.code),
                                        );
                                        decoded
                                    }
                                    Err(e) => {
                                        st_bg.db.log_system(
                                            "ERR",
                                            &m.label,
                                            &format!("Batch USSD {}: {e}", item.code),
                                        );
                                        format!("Ошибка: {e}")
                                    }
                                },
                                None => "Модем не подключён".into(),
                            }
                        };
                        let line = format!("[Круг {r}/{repeats}] {} ({}) → {reply}", item.name, item.code);
                        let st_step = st_bg.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            st_step.append_ussd_log(&line);
                            st_step.refresh_debug_all();
                        });
                        std::thread::sleep(Duration::from_secs(pause_sec));
                    }
                }
                let _ = slint::invoke_from_event_loop(move || {
                    st_bg.for_each_store(|s| s.set_ussd_batch_running(false));
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_stop_batch_ussd(move || {
            st.ussd_batch_stop.store(true, Ordering::SeqCst);
        });
    }

    // ---- 5. Voice Calls, Redial, 8 kHz PCM Bridge, WAV Preview/Play/Record/Delete ----
    {
        let st = state.clone();
        store.on_dial_or_hangup(move |number| {
            if st.call_active_state.load(Ordering::Relaxed) {
                hangup_active_call(&st);
            } else {
                start_outgoing_call(&st, number.trim());
            }
        });
    }

    {
        let st = state.clone();
        store.on_redial_number(move |number| {
            let num = number.trim().to_string();
            if num.is_empty() {
                return;
            }
            if st.call_active_state.load(Ordering::Relaxed) {
                hangup_active_call(&st);
            }
            st.for_each_store(|s| s.set_dial_number(num.clone().into()));
            start_outgoing_call(&st, &num);
        });
    }

    {
        let st = state.clone();
        store.on_send_dtmf(move |d| {
            let _ = st.send_at_active(&format!("AT+VTS={d}"));
        });
    }

    {
        let st = state.clone();
        store.on_enable_cvoice(move || {
            let res = st
                .send_at_active("AT^CVOICE=0")
                .unwrap_or_else(|e| format!("Ошибка: {e}"));
            let msg = format!("AT^CVOICE=0 → {}", res.trim());
            st.for_each_store(|s| s.set_voice_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_toggle_mute_mic(move |muted| {
            st.voice.state.mute_mic.store(muted, Ordering::Relaxed);
            st.for_each_store(|s| s.set_mute_mic(muted));
        });
    }

    {
        let st = state.clone();
        store.on_toggle_mute_spk(move |muted| {
            st.voice.state.mute_speaker.store(muted, Ordering::Relaxed);
            st.for_each_store(|s| s.set_mute_spk(muted));
        });
    }

    {
        let st = state.clone();
        store.on_cycle_mic_device(move || {
            let devs = st
                .audio_inputs
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| vec!["По умолчанию".into()]);
            let cur = st.voice.current_input_device();
            let cur_display = if cur.is_empty() { "По умолчанию" } else { cur.as_str() };
            let pos = devs.iter().position(|d| d == cur_display).unwrap_or(0);
            let next = devs
                .get((pos + 1) % devs.len().max(1))
                .cloned()
                .unwrap_or_else(|| "По умолчанию".into());
            st.voice.set_input_device(&next);
            if let Ok(mut s) = st.settings.lock() {
                s.audio_input_device = if next == "По умолчанию" {
                    String::new()
                } else {
                    next.clone()
                };
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| {
                s.set_selected_mic_device(next.clone().into());
                s.set_voice_status(format!("Микрофон переключён: {next}").into());
            });
        });
    }

    {
        let st = state.clone();
        store.on_cycle_spk_device(move || {
            let devs = st
                .audio_outputs
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| vec!["По умолчанию".into()]);
            let cur = st.voice.current_output_device();
            let cur_display = if cur.is_empty() { "По умолчанию" } else { cur.as_str() };
            let pos = devs.iter().position(|d| d == cur_display).unwrap_or(0);
            let next = devs
                .get((pos + 1) % devs.len().max(1))
                .cloned()
                .unwrap_or_else(|| "По умолчанию".into());
            st.voice.set_output_device(&next);
            if let Ok(mut s) = st.settings.lock() {
                s.audio_output_device = if next == "По умолчанию" {
                    String::new()
                } else {
                    next.clone()
                };
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| {
                s.set_selected_spk_device(next.clone().into());
                s.set_voice_status(format!("Динамик переключён: {next}").into());
            });
        });
    }

    {
        let st = state.clone();
        store.on_refresh_audio_devices(move || {
            let (ins, outs) = VoiceService::list_audio_devices();
            let ic = ins.len().saturating_sub(1);
            let oc = outs.len().saturating_sub(1);
            if let Ok(mut g) = st.audio_inputs.lock() {
                *g = ins;
            }
            if let Ok(mut g) = st.audio_outputs.lock() {
                *g = outs;
            }
            st.for_each_store(|s| {
                s.set_voice_status(format!("Найдено аудиоустройств: микрофонов {ic}, динамиков {oc}").into());
            });
        });
    }

    {
        let st = state.clone();
        store.on_play_wav(move |file| {
            let msg = match st.voice.queue_wav_phrase(&st.storage.sounds_dir(), file.as_str()) {
                Ok(bytes) => format!("WAV {file} поставлен в линию ({bytes} байт PCM)"),
                Err(e) => format!("Ошибка WAV: {e}"),
            };
            st.for_each_store(|s| s.set_voice_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_preview_wav(move |file| {
            let out_dev = st.voice.current_output_device();
            let msg = match VoiceService::play_wav_on_speaker(
                &st.storage.sounds_dir(),
                file.as_str(),
                100,
                &out_dev,
            ) {
                Ok(()) => format!("Прослушивание {file} на динамике ПК..."),
                Err(e) => format!("Ошибка прослушивания WAV: {e}"),
            };
            st.for_each_store(|s| s.set_voice_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_delete_wav(move |file| {
            let msg = match VoiceService::delete_wav_file(&st.storage.sounds_dir(), file.as_str()) {
                Ok(()) => format!("Файл {file} удалён из UserData/Sounds/"),
                Err(e) => format!("Ошибка удаления WAV: {e}"),
            };
            st.for_each_store(|s| s.set_voice_status(msg.clone().into()));
            st.refresh_calls_and_wavs_all();
        });
    }

    {
        let st = state.clone();
        store.on_record_wav(move |name| {
            let stem = name.to_string();
            let sounds_dir = st.storage.sounds_dir();
            let in_dev = st.voice.current_input_device();
            let st_bg = st.clone();
            st.for_each_store(|s| s.set_voice_status("● Идёт запись с микрофона ПК (5 сек)...".into()));
            std::thread::spawn(move || {
                let res = VoiceService::record_mic_wav(&sounds_dir, &stem, 5, &in_dev);
                let _ = slint::invoke_from_event_loop(move || {
                    let msg = match res {
                        Ok(path) => {
                            st_bg.refresh_calls_and_wavs_all();
                            format!("Записано: {}", path.display())
                        }
                        Err(e) => format!("Ошибка записи микрофона: {e}"),
                    };
                    st_bg.for_each_store(|s| s.set_voice_status(msg.clone().into()));
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_import_wav(move || {
            let sounds_dir = st.storage.sounds_dir();
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let outcome = match crate::platform::pick_wav_file() {
                    Some(src) => match VoiceService::import_wav_file(&src, &sounds_dir) {
                        Ok(dst) => Some(format!(
                            "Импортировано с ресэмплингом 8 кГц → {}",
                            dst.file_name().and_then(|n| n.to_str()).unwrap_or("WAV")
                        )),
                        Err(e) => Some(format!("Ошибка импорта WAV: {e}")),
                    },
                    None => None,
                };
                if let Some(msg) = outcome {
                    let _ = slint::invoke_from_event_loop(move || {
                        st_bg.refresh_calls_and_wavs_all();
                        st_bg.for_each_store(|s| s.set_voice_status(msg.clone().into()));
                    });
                }
            });
        });
    }

    {
        let st = state.clone();
        store.on_refresh_wavs(move || {
            st.refresh_calls_and_wavs_all();
        });
    }

    {
        let st = state.clone();
        store.on_add_call_contact(move |number| {
            let _ = st.db.upsert_contact("Из истории звонков", number.as_str(), "SQLite");
            st.refresh_contacts_all();
            st.refresh_calls_and_wavs_all();
        });
    }
}

fn start_outgoing_call(st: &AppRuntime, num: &str) {
    if num.is_empty() {
        return;
    }
    let dial_res = st.send_at_active(&format!("ATD{num};"));
    let _ = st.send_at_active("AT^DDSETEX=2");
    let audio_port = st.active_modem().and_then(|m| m.port_audio);
    st.voice.start_bridge(audio_port, st.baud_rate());
    if let Ok(mut guard) = st.active_call_start.lock() {
        *guard = Some((Instant::now(), num.to_string()));
    }
    st.call_answered_state.store(false, Ordering::Relaxed);
    st.call_active_state.store(true, Ordering::Relaxed);
    let status = match dial_res {
        Ok(_) => format!("Набор {num} · ожидание ответа (^CONN: / AT+CLCC)..."),
        Err(e) => format!("Локальный аудиомост ({e})"),
    };
    st.for_each_store(|s| {
        s.set_call_active(true);
        s.set_call_clcc_state("Набор номера...".into());
        s.set_voice_status(status.clone().into());
    });
}

fn hangup_active_call(st: &AppRuntime) {
    let _ = st.send_at_active("AT+CHUP");
    st.voice.stop_bridge();
    if let Ok(mut guard) = st.active_call_start.lock() {
        if let Some((started, num)) = guard.take() {
            let dur = started.elapsed().as_secs() as u32;
            let (imei, label) = st
                .active_modem()
                .map(|m| (m.imei, m.label))
                .unwrap_or_else(|| ("OFFLINE".into(), "Локально".into()));
            let _ = st.db.insert_call(&imei, &label, &num, "Исходящий", dur);
        }
    }
    st.call_answered_state.store(false, Ordering::Relaxed);
    st.call_active_state.store(false, Ordering::Relaxed);
    st.for_each_store(|s| {
        s.set_call_active(false);
        s.set_call_clcc_state("Ожидание".into());
        s.set_voice_status("Вызов завершён (AT+CHUP)".into());
    });
    st.refresh_calls_and_wavs_all();
}
