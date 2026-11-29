use crate::app_state::AppRuntime;
use crate::core::serial_session::SerialSession;
use crate::AppStore;
use chrono::Local;

pub fn wire_contacts_and_debug(store: &AppStore<'_>, state: &AppRuntime) {
    // ---- 7. Contacts (Live Search + SIM AT+CPBR/CPBW UCS-2 + SIM Delete + SQLite) ----
    {
        let st = state.clone();
        store.on_search_contacts(move |q| {
            st.touch_activity();
            if let Ok(mut g) = st.contacts_search_state.lock() {
                *g = q.to_string();
            }
            st.refresh_contacts_all();
        });
    }

    {
        let st = state.clone();
        store.on_set_contacts_filter(move |filter| {
            st.touch_activity();
            if let Ok(mut g) = st.contacts_filter_state.lock() {
                *g = filter.to_string();
            }
            st.refresh_contacts_all();
        });
    }

    {
        let st = state.clone();
        store.on_add_contact(move |name, number, to_sim| {
            st.touch_activity();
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
            st.touch_activity();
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
                                    note = format!(
                                        "Контакт удалён с SIM (AT+CPBW={sim_idx}) и из SQLite"
                                    );
                                    st.db.log_system(
                                        "INFO",
                                        &modem.label,
                                        &format!("Удалён SIM-контакт #{sim_idx} ({})", rec.name),
                                    );
                                }
                                Err(e) => {
                                    note = format!(
                                        "Удалено из SQLite, ошибка SIM (AT+CPBW={sim_idx}): {e}"
                                    );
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
            st.touch_activity();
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
                let res = SerialSession::open(&modem.port_at, st_bg.baud_rate()).and_then(|mut s| {
                    let usage = s.query_sim_phonebook_usage().ok();
                    let list = s.read_sim_contacts()?;
                    Ok((list, usage))
                });
                drop(_com);
                let _ = slint::invoke_from_event_loop(move || match res {
                    Ok((list, usage)) => {
                        let count = list.len();
                        if let Ok(mut u) = st_bg.sim_contacts_usage.lock() {
                            *u = usage.or(Some((count as u32, 250)));
                        }
                        for (sim_idx, name, num) in list {
                            let _ = st_bg.db.upsert_contact_full(&name, &num, "SIM", Some(sim_idx));
                        }
                        let msg = match usage {
                            Some((used, total)) => {
                                format!("Считано контактов с SIM: {count} (память SIM: {used} из {total})")
                            }
                            None => format!("Считано контактов с SIM (AT+CPBR): {count}"),
                        };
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

    // ---- 8. Terminal, CSV Export, System Log & Debug Diagnostics ----
    {
        let st = state.clone();
        store.on_send_at(move |cmd| {
            st.touch_activity();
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
            st.touch_activity();
            if let Ok(mut log) = st.terminal_log_state.lock() {
                log.clear();
            }
            st.for_each_store(|s| s.set_terminal_log("".into()));
        });
    }

    {
        let st = state.clone();
        store.on_export_ops_csv(move || {
            st.touch_activity();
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
            st.touch_activity();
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
            st.touch_activity();
            let _ = st.db.clear_system_log();
            st.for_each_store(|s| s.set_debug_status("Журнал отладки очищен.".into()));
            st.refresh_debug_all();
        });
    }

    {
        let st = state.clone();
        store.on_refresh_debug_log(move |lvl| {
            st.touch_activity();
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
            st.touch_activity();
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
            st.touch_activity();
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
                            "- {} | AT={} | Voice={} | RAS={} | IMEI={} | IMSI={} | FW={} | Op={} | Net={} | Sig={}% ({} dBm) | SIM={} | Lock={} | CVoice={} | Bal={}\n",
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
                            m.cvoice_status,
                            m.balance.as_deref().unwrap_or("—")
                        ));
                    }
                }
            }
            out.push_str("\n=== Журнал отладки (последние записи) ===\n");
            out.push_str(&st.format_system_log("ALL"));
            out.push('\n');

            let msg = match std::fs::write(&path, out) {
                Ok(()) => format!("Дамп отладки сохранён: {}", path.display()),
                Err(e) => format!("Ошибка экспорта дампа: {e}"),
            };
            st.for_each_store(|s| s.set_debug_status(msg.clone().into()));
        });
    }
}
