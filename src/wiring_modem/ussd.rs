use crate::app_state::AppRuntime;
use crate::core::serial_session::SerialSession;
use crate::core::storage::SavedUssdEntry;
use crate::AppStore;
use std::sync::atomic::Ordering;
use std::time::Duration;

pub fn wire_ussd(store: &AppStore<'_>, state: &AppRuntime) {
    // ---- 4. USSD (Single, Saved List, Batch Runner) ----
    {
        let st = state.clone();
        store.on_send_ussd(move |code, dcs| {
            st.touch_activity();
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
            st.touch_activity();
            let reply = st.send_at_active("AT+CUSD=2").unwrap_or_else(|e| format!("{e}"));
            st.append_ussd_log(&format!("> AT+CUSD=2 → {}", reply.trim()));
            st.refresh_debug_all();
        });
    }

    {
        let st = state.clone();
        store.on_clear_ussd_log(move || {
            st.touch_activity();
            if let Ok(mut log) = st.ussd_log_state.lock() {
                log.clear();
            }
            st.for_each_store(|s| s.set_ussd_log("".into()));
        });
    }

    {
        let st = state.clone();
        store.on_add_saved_ussd(move |name, code, dcs| {
            st.touch_activity();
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
            st.touch_activity();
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
            st.touch_activity();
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
            st.touch_activity();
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
            st.touch_activity();
            st.ussd_batch_stop.store(true, Ordering::SeqCst);
        });
    }
}
