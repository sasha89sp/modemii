use crate::app_state::AppRuntime;
use crate::core::serial_session::SerialSession;
use crate::AppStore;
use chrono::Local;

pub fn wire_sms(store: &AppStore<'_>, state: &AppRuntime) {
    // ---- 3. SMS (Search, Bulk Select/Delete, CNMI/CPMS/+CDS Diagnostics, PDU Sync/Send) ----
    {
        let st = state.clone();
        store.on_change_sms_folder(move |folder| {
            st.touch_activity();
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
            st.touch_activity();
            if let Ok(mut q) = st.sms_search_state.lock() {
                *q = query.to_string();
            }
            st.refresh_sms_all();
        });
    }

    {
        let st = state.clone();
        store.on_toggle_sms_selected(move |id| {
            st.touch_activity();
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
            st.touch_activity();
            let visible_ids: Vec<i64> = st.filtered_sms_rows().into_iter().map(|r| r.id).collect();
            if let Ok(mut sel) = st.selected_sms_ids.lock() {
                let all_checked =
                    !visible_ids.is_empty() && visible_ids.iter().all(|id| sel.contains(id));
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
            st.touch_activity();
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
            st.touch_activity();
            let Some(modem) = st.active_modem() else {
                st.for_each_store(|s| {
                    s.set_sms_status("Модем не подключён для запроса CNMI/CPMS".into())
                });
                return;
            };
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let _com = st_bg.com_lock.lock();
                let diag = SerialSession::open(&modem.port_at, st_bg.baud_rate()).map(|mut s| {
                    let counts = s.query_sms_storage_usage();
                    let d = s.query_sms_diagnostics();
                    (d, counts)
                });
                drop(_com);
                let _ = slint::invoke_from_event_loop(move || match diag {
                    Ok(((cnmi, cpms), counts)) => {
                        if let Ok(mut u) = st_bg.sms_storage_usage.lock() {
                            *u = counts;
                        }
                        if let Ok(mut d) = st_bg.sms_diag_state.lock() {
                            d.0 = cnmi.clone();
                            d.1 = cpms.clone();
                        }
                        st_bg.for_each_store(|s| {
                            s.set_sms_diag_cnmi(cnmi.clone().into());
                            s.set_sms_diag_cpms(cpms.clone().into());
                            s.set_sms_status("Диагностика AT+CNMI? / AT+CPMS? обновлена".into());
                        });
                        st_bg.refresh_sms_all();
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
            st.touch_activity();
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
                let res: anyhow::Result<usize> = (|| {
                    let _com = st_bg.com_lock.lock();
                    let mut sess = SerialSession::open(&modem.port_at, st_bg.baud_rate())?;
                    let items = sess.sync_sms_all_storages()?;
                    let total_found = items.len();
                    for (storage, indices, part) in items {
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
                            if !storage.is_empty() {
                                let _ = sess.select_sms_storage(&storage);
                            }
                            for idx in indices {
                                let _ = sess.delete_sms_index(idx);
                            }
                        }
                    }
                    let counts = sess.query_sms_storage_usage();
                    if let Ok(mut u) = st_bg.sms_storage_usage.lock() {
                        *u = counts;
                    }
                    diag_pair = Some(sess.query_sms_diagnostics());
                    Ok(total_found)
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
                        Ok(total) => {
                            let msg = format!(
                                "Синхронизация SIM+Модем завершена (прочитано {total}, +{added} новых)"
                            );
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
                                        Some(name) if !name.trim().is_empty() => {
                                            format!("{name} ({sender})")
                                        }
                                        _ => sender,
                                    };
                                    st_bg.show_popup(
                                        "sms",
                                        "Новое SMS",
                                        &sender_disp,
                                        &body,
                                        &modem.label,
                                    );
                                }
                            }
                        }
                        Err(e) => {
                            let msg = format!("Ошибка синхронизации SMS: {e}");
                            st_bg.for_each_store(|s| s.set_sms_status(msg.clone().into()));
                        }
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_sync_sms_sim(move || {
            st.touch_activity();
            let Some(modem) = st.active_modem() else {
                st.for_each_store(|s| {
                    s.set_sms_status("Модем не подключён для чтения памяти SIM (SM)".into());
                });
                return;
            };
            st.for_each_store(|s| s.set_sms_status("Чтение SMS с SIM-карты (AT+CPMS=\"SM\")...".into()));
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let mut added = 0usize;
                let mut diag_pair: Option<(String, String)> = None;
                let res: anyhow::Result<usize> = (|| {
                    let _com = st_bg.com_lock.lock();
                    let mut sess = SerialSession::open(&modem.port_at, st_bg.baud_rate())?;
                    let items = sess.sync_sms_from_storage("SM")?;
                    let total = items.len();
                    for (_indices, part) in items {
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
                        }
                    }
                    let counts = sess.query_sms_storage_usage();
                    if let Ok(mut u) = st_bg.sms_storage_usage.lock() {
                        *u = counts;
                    }
                    diag_pair = Some(sess.query_sms_diagnostics());
                    Ok(total)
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
                        Ok(total) => {
                            let msg = format!(
                                "Загрузка с SIM (SM) завершена: на SIM {total}, добавлено новых +{added}"
                            );
                            st_bg.for_each_store(|s| s.set_sms_status(msg.clone().into()));
                            st_bg.refresh_sms_all();
                        }
                        Err(e) => {
                            let msg = format!("Ошибка чтения SIM (SM): {e}");
                            st_bg.for_each_store(|s| s.set_sms_status(msg.clone().into()));
                        }
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_clear_sim_sms(move || {
            st.touch_activity();
            let Some(modem) = st.active_modem() else {
                st.for_each_store(|s| {
                    s.set_sms_status("Модем не подключён для очистки памяти SIM (SM)".into());
                });
                return;
            };
            st.for_each_store(|s| s.set_sms_status("Очистка SMS из памяти SIM (AT+CPMS=\"SM\" + AT+CMGD)...".into()));
            let st_bg = st.clone();
            std::thread::spawn(move || {
                let mut diag_pair: Option<(String, String)> = None;
                let res: anyhow::Result<usize> = (|| {
                    let _com = st_bg.com_lock.lock();
                    let mut sess = SerialSession::open(&modem.port_at, st_bg.baud_rate())?;
                    let deleted = sess.clear_sms_storage("SM")?;
                    let counts = sess.query_sms_storage_usage();
                    if let Ok(mut u) = st_bg.sms_storage_usage.lock() {
                        *u = counts;
                    }
                    diag_pair = Some(sess.query_sms_diagnostics());
                    Ok(deleted)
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
                        Ok(deleted) => {
                            let msg = if deleted == 0 {
                                "Память SIM (SM) уже пуста".to_string()
                            } else {
                                format!("Память SIM (SM) очищена (удалено слотов: {deleted})")
                            };
                            st_bg.db.log_operation(&modem.label, "Очистка SMS на SIM (SM)", &msg);
                            st_bg.db.log_system("INFO", "SMS", &msg);
                            st_bg.for_each_store(|s| s.set_sms_status(msg.clone().into()));
                            st_bg.refresh_sms_all();
                            st_bg.refresh_debug_all();
                        }
                        Err(e) => {
                            let msg = format!("Ошибка очистки SIM (SM): {e}");
                            st_bg.db.log_system("WARN", "SMS", &msg);
                            st_bg.for_each_store(|s| s.set_sms_status(msg.clone().into()));
                            st_bg.refresh_debug_all();
                        }
                    }
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_send_sms(move |to, body| {
            st.touch_activity();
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
            st.touch_activity();
            let _ = st.db.mark_sms_read(id as i64);
            st.refresh_sms_all();
        });
    }

    {
        let st = state.clone();
        store.on_trash_sms(move |id| {
            st.touch_activity();
            let _ = st.db.move_sms_folder(id as i64, "trash");
            st.refresh_sms_all();
        });
    }

    {
        let st = state.clone();
        store.on_restore_sms(move |id| {
            st.touch_activity();
            let _ = st.db.move_sms_folder(id as i64, "inbox");
            st.refresh_sms_all();
        });
    }

    {
        let st = state.clone();
        store.on_delete_sms_forever(move |id, hash| {
            st.touch_activity();
            let _ = st.db.permanently_delete_sms(id as i64, hash.as_str());
            st.refresh_sms_all();
        });
    }
}
