use crate::app_state::AppRuntime;
use crate::core::events::{ModemEvent, ModemSnapshot, UrcEvent};
use crate::core::modem_manager::compute_poll_interval;
use crate::core::scenario_runner::{run_batch_and_export, ProgressCallback};
use crate::core::serial_session::SerialSession;
use crate::MainWindow;
use chrono::Local;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Spawns the background COM discovery, 4-tier power-saving poll, URC listener, and AT+CLCC loop.
pub fn spawn_background_modem_worker(runtime: AppRuntime, _wm_bg: slint::Weak<MainWindow>) {
    std::thread::spawn(move || {
        let mut last_poll = Instant::now() - Duration::from_secs(120);
        let mut last_clcc = Instant::now() - Duration::from_secs(10);
        let mut last_backup_check = Instant::now() - Duration::from_secs(55);
        loop {
            let auto_conn = runtime
                .settings
                .lock()
                .map(|s| s.auto_connect)
                .unwrap_or(true);
            let forced = runtime.rescan_flag.swap(false, Ordering::SeqCst);
            let sim_ready = runtime.active_modem().map(|m| m.sim_ready).unwrap_or(false);
            let power_tier = runtime.current_power_state();
            let poll_dur = runtime
                .settings
                .lock()
                .map(|s| {
                    compute_poll_interval(
                        sim_ready,
                        power_tier,
                        s.poll_active_sec,
                        s.poll_idle_sec,
                        s.poll_tray_sec,
                        s.poll_no_sim_sec,
                    )
                })
                .unwrap_or_else(|_| Duration::from_secs(15));

            if auto_conn && (forced || last_poll.elapsed() >= poll_dur) {
                let scanned_opt = if forced {
                    Some(runtime.rescan_hardware_modems())
                } else {
                    runtime.try_poll_known_modems_telemetry()
                };
                if let Some((scanned, changed)) = scanned_opt {
                    last_poll = Instant::now();
                    runtime.try_auto_unlock_sim_pins(&scanned);
                    runtime.try_auto_offload_attached_modems(&scanned);
                    check_operator_autorun(&runtime, &scanned);

                    // Zero idle UI redraws when modem snapshot has not changed
                    if forced || changed {
                        let st_ui = runtime.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            st_ui.refresh_modems_all();
                        });
                    }
                }
            }

            if let Some(modem) = runtime.active_modem() {
                let voice_uses_same_port = runtime.voice.state.active.load(Ordering::Relaxed)
                    && modem.port_audio.as_deref() == Some(modem.port_at.as_str());
                if !voice_uses_same_port {
                    if let Ok(_com) = runtime.com_lock.try_lock() {
                        if let Ok(mut sess) =
                            SerialSession::open(&modem.port_at, runtime.baud_rate())
                        {
                            handle_urcs(&runtime, &modem, &mut sess);

                            if runtime.call_active_state.load(Ordering::Relaxed)
                                && last_clcc.elapsed() >= Duration::from_secs(2)
                            {
                                last_clcc = Instant::now();
                                poll_clcc_state(&runtime, &modem, &mut sess);
                            } else if !runtime.call_active_state.load(Ordering::Relaxed)
                                && last_clcc.elapsed() >= Duration::from_secs(2)
                            {
                                last_clcc = Instant::now();
                                runtime.check_pending_missed_call(&mut sess);
                            }
                        }
                    }
                }
            } else if runtime.call_active_state.load(Ordering::Relaxed) {
                let elapsed_sec = runtime
                    .active_call_start
                    .lock()
                    .ok()
                    .and_then(|g| g.as_ref().map(|(s, _)| s.elapsed().as_secs()))
                    .unwrap_or(0);
                if elapsed_sec >= 5 {
                    runtime.finalize_ended_call(
                        None,
                        0,
                        "Связь с модемом потеряна — вызов завершён",
                    );
                }
            }

            if last_backup_check.elapsed() >= Duration::from_secs(60) {
                last_backup_check = Instant::now();
                check_scheduled_backup(&runtime);
            }

            std::thread::sleep(Duration::from_millis(750));
        }
    });
}

fn handle_urcs(st_bg: &AppRuntime, modem: &ModemSnapshot, sess: &mut SerialSession) {
    for urc in sess.poll_urcs() {
        st_bg.event_bus.publish(ModemEvent::UrcReceived {
            modem_id: modem.modem_id.clone(),
            urc: urc.clone(),
        });
        match urc {
            UrcEvent::CallerId { number } => {
                let mut is_new_ring = true;
                if let Ok(mut pending) = st_bg.incoming_call_pending.lock() {
                    if let Some((_, _, prev_num, started, false)) = pending.as_ref() {
                        if prev_num == &number && started.elapsed() < Duration::from_secs(25) {
                            is_new_ring = false;
                        }
                    }
                    if is_new_ring {
                        *pending = Some((
                            modem.imei.clone(),
                            modem.label.clone(),
                            number.clone(),
                            Instant::now(),
                            false,
                        ));
                    }
                }
                if !is_new_ring {
                    continue;
                }
                st_bg.empty_clcc_streak.store(0, Ordering::Relaxed);
                if let Ok(mut dir) = st_bg.call_direction_state.lock() {
                    *dir = "Входящий".into();
                }
                st_bg.db.log_system(
                    "URC",
                    &modem.label,
                    &format!("+CLIP: входящий вызов от {number}"),
                );
                let st_u = st_bg.clone();
                let m_lbl = modem.label.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    let cname = st_u.db.lookup_contact_name(&number).unwrap_or_default();
                    let display = if cname.is_empty() {
                        number
                    } else {
                        format!("{cname} ({number})")
                    };
                    st_u.show_popup(
                        "call",
                        "Входящий звонок (+CLIP)",
                        &display,
                        "Голосовой вызов по линии модема",
                        &m_lbl,
                    );
                    st_u.refresh_debug_all();
                });
            }
            UrcEvent::CallConnected { call_id, .. } => {
                st_bg.empty_clcc_streak.store(0, Ordering::Relaxed);
                st_bg.call_answered_state.store(true, Ordering::Relaxed);
                if let Ok(mut pending) = st_bg.incoming_call_pending.lock() {
                    if let Some(ref mut p) = *pending {
                        p.4 = true;
                        let p_num = p.2.clone();
                        if let Ok(mut dir) = st_bg.call_direction_state.lock() {
                            *dir = "Входящий".into();
                        }
                        if let Ok(mut guard) = st_bg.active_call_start.lock() {
                            if guard.is_none() {
                                *guard = Some((Instant::now(), p_num));
                            }
                        }
                        st_bg.call_active_state.store(true, Ordering::Relaxed);
                    }
                }
                if let Ok(mut guard) = st_bg.active_call_start.lock() {
                    if let Some((_, num)) = guard.as_ref() {
                        *guard = Some((Instant::now(), num.clone()));
                    }
                }
                let _ = sess.send_at("AT^DDSETEX=2", Duration::from_millis(600));
                let _ = sess.send_at("AT+CLVL=5", Duration::from_millis(400));
                st_bg.db.log_system(
                    "URC",
                    &modem.label,
                    &format!("^CONN: собеседник ответил (call_id={call_id}), активирован AT^DDSETEX=2 + CLVL=5"),
                );
                let st_u = st_bg.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    st_u.for_each_store(|s| {
                        s.set_call_clcc_state("Разговор (^CONN:)".into());
                        s.set_voice_status(
                            "Собеседник ответил (^CONN:) · аудиомост 8 кГц PCM активен".into(),
                        );
                    });
                    st_u.refresh_debug_all();
                });
            }
            UrcEvent::CallEnded { duration_sec, .. } => {
                let unanswered_incoming = st_bg
                    .incoming_call_pending
                    .lock()
                    .ok()
                    .map(|g| g.as_ref().map(|p| !p.4).unwrap_or(false))
                    .unwrap_or(false);
                if unanswered_incoming && !st_bg.call_answered_state.load(Ordering::Relaxed) {
                    st_bg.log_pending_missed_call("Входящий звонок пропущен (^CEND:)");
                } else {
                    st_bg.finalize_ended_call(
                        Some(modem),
                        duration_sec,
                        "Вызов завершён сетью (^CEND:)",
                    );
                }
            }
            UrcEvent::IncomingSms { .. } => {
                let cnt = st_bg.sms_cmti_count.fetch_add(1, Ordering::Relaxed) + 1;
                st_bg.db.log_system(
                    "URC",
                    &modem.label,
                    "Получено событие +CMTI — автовыгрузка SMS в SQLite",
                );
                let st_u = st_bg.clone();
                let target_id = modem.modem_id.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    st_u.for_each_store(|s| s.set_sms_cmti_count(cnt as i32));
                });
                let st_off = st_bg.clone();
                std::thread::spawn(move || {
                    st_off.offload_sms_for_modems(Some(&[target_id]), false);
                });
            }
            UrcEvent::DeliveryReport { raw } => {
                let ts = Local::now().format("%H:%M:%S");
                let summary = format!("+CDS [{ts}]: {}", raw.trim());
                if let Ok(mut d) = st_bg.sms_diag_state.lock() {
                    d.2 = summary.clone();
                }
                st_bg.db.log_system("URC", &modem.label, &summary);
                let st_u = st_bg.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    st_u.for_each_store(|s| s.set_sms_diag_cds(summary.clone().into()));
                    st_u.refresh_debug_all();
                });
            }
            UrcEvent::UssdResponse { status, text, dcs } => {
                st_bg.db.log_system(
                    "URC",
                    &modem.label,
                    &format!("+CUSD ({status}, DCS {dcs}): {text}"),
                );
                let st_u = st_bg.clone();
                let line = format!("< [URC +CUSD] {text}");
                let _ = slint::invoke_from_event_loop(move || {
                    st_u.append_ussd_log(&line);
                    st_u.refresh_debug_all();
                });
            }
            _ => {}
        }
    }
}

fn poll_clcc_state(st_bg: &AppRuntime, modem: &ModemSnapshot, sess: &mut SerialSession) {
    if let Ok(clcc_opt) = sess.query_call_state_clcc() {
        if clcc_opt.is_none() {
            let streak = st_bg.empty_clcc_streak.fetch_add(1, Ordering::Relaxed) + 1;
            let answered = st_bg.call_answered_state.load(Ordering::Relaxed);
            let elapsed_sec = st_bg
                .active_call_start
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|(s, _)| s.elapsed().as_secs()))
                .unwrap_or(0);
            if streak >= 2 && (answered || elapsed_sec >= 4) {
                st_bg.finalize_ended_call(
                    Some(modem),
                    0,
                    "Линия свободна (AT+CLCC пуст) — вызов завершён",
                );
                return;
            }
        } else {
            st_bg.empty_clcc_streak.store(0, Ordering::Relaxed);
        }

        let label_txt = match clcc_opt {
            Some((0, _)) => {
                if !st_bg.call_answered_state.swap(true, Ordering::Relaxed) {
                    let _ = sess.send_at("AT+CLVL=5", Duration::from_millis(400));
                    if let Ok(mut guard) = st_bg.active_call_start.lock() {
                        if let Some((_, num)) = guard.as_ref() {
                            *guard = Some((Instant::now(), num.clone()));
                        }
                    }
                }
                "Разговор (CLCC=0)"
            }
            Some((2, _)) => "Набор номера (CLCC=2)",
            Some((3, _)) => "Идут гудки (CLCC=3)",
            Some((4, _)) => "Входящий (CLCC=4)",
            Some((5, _)) => "Ожидание (CLCC=5)",
            Some(_) => "Активный вызов (CLCC)",
            None => "Линия свободна",
        };
        let st_u = st_bg.clone();
        let clcc_s = label_txt.to_string();
        let _ = slint::invoke_from_event_loop(move || {
            st_u.for_each_store(|s| s.set_call_clcc_state(clcc_s.clone().into()));
        });
    }
}

fn check_scheduled_backup(st: &AppRuntime) {
    if st.storage.is_read_only() {
        return;
    }
    let (enabled, interval_h, last_epoch) = st
        .settings
        .lock()
        .map(|s| {
            (
                s.scheduled_backup_enabled,
                s.scheduled_backup_interval_hours.max(1) as u64,
                s.last_scheduled_backup_epoch.max(0) as u64,
            )
        })
        .unwrap_or((false, 24, 0));
    if !enabled {
        return;
    }
    let now_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if now_epoch.saturating_sub(last_epoch) >= interval_h.saturating_mul(3600) {
        st.trigger_scheduled_backup(false);
    }
}

/// Triggers auto-run scenarios once per IMEI+IMSI session when a matching SIM registers.
pub fn check_operator_autorun(st: &AppRuntime, modems: &[ModemSnapshot]) {
    let (scenarios, cols) = match st.settings.lock() {
        Ok(s) => (s.scenarios.clone(), s.excel_columns.clone()),
        Err(_) => return,
    };
    let auto_scenarios: Vec<_> = scenarios
        .into_iter()
        .filter(|sc| sc.auto_run_on_register)
        .collect();
    if auto_scenarios.is_empty() {
        return;
    }

    for modem in modems
        .iter()
        .filter(|m| m.sim_ready && !m.imsi.is_empty() && m.imsi != "—")
    {
        let op_lower = modem.operator_name.to_lowercase();
        let matched = auto_scenarios.iter().find(|sc| match sc.operator_filter.as_deref() {
            None | Some("") => true,
            Some(f) => op_lower.contains(&f.trim().to_lowercase()),
        });
        let Some(scenario) = matched.cloned() else {
            continue;
        };

        let claimed = st
            .auto_run_guard
            .lock()
            .map(|mut g| g.try_claim(&modem.imei, &modem.imsi))
            .unwrap_or(false);
        if !claimed {
            continue;
        }

        st.db.log_system(
            "INFO",
            &modem.label,
            &format!("Автозапуск сценария «{}» при регистрации SIM", scenario.name),
        );

        let st_bg = st.clone();
        let st_prog = st.clone();
        let target = modem.clone();
        let cols_c = cols.clone();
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
            let (_runs, excel_res) = run_batch_and_export(
                vec![target],
                scenario.clone(),
                false,
                0,
                st_bg.baud_rate(),
                st_bg.storage.sounds_dir(),
                st_bg.storage.excel_path(),
                cols_c,
                st_bg.voice.clone(),
                st_bg.db.clone(),
                st_bg.modem_batch_stop.clone(),
                Some(progress_cb),
            );
            let note = match excel_res {
                Ok(p) => format!("Автозапуск «{}» завершён → {}", scenario.name, p.display()),
                Err(e) => format!("Автозапуск «{}»: ошибка Excel {e}", scenario.name),
            };
            let _ = slint::invoke_from_event_loop(move || {
                st_bg.for_each_store(|s| s.set_scenario_last_info(note.clone().into()));
                st_bg.refresh_scenarios_all();
                st_bg.refresh_modems_all();
                st_bg.trigger_webdav_auto_sync();
            });
        });
    }
}
