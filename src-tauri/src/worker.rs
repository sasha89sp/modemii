use crate::com_guard::{acquire_com_lock, try_acquire_com_lock};
use crate::core_bridge::{
    modem_snapshot_to_dto, offload_sms_from_port, scan_huawei_ports, scan_huawei_ports_fast,
};
use crate::dto::{ModemDto, PopupAlertDto};
use crate::state::AppState;
use chrono::Local;
use huawei_e173_studio::core::events::UrcEvent;
use huawei_e173_studio::core::modem_manager::{compute_poll_interval, PowerState};
use huawei_e173_studio::core::serial_session::SerialSession;
use huawei_e173_studio::platform::DiscoveredModemPorts;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, Wry};

pub fn spawn_background_worker(app: AppHandle<Wry>) {
    let Some(st) = app.try_state::<AppState>() else {
        return;
    };

    if let Ok(mut g) = st.inner.lock() {
        g.worker_running = true;
        g.activity.record(
            "INFO",
            "Worker",
            "",
            "",
            "Запущен фоновый мониторинг COM-портов, URC (+CMTI/+CLIP) и энергосбережения",
            None,
            None,
        );
    }

    #[cfg(target_os = "windows")]
    {
        let rescan_hp = st.rescan_flag.clone();
        let inner_hp = st.inner.clone();
        huawei_e173_studio::platform::windows::hotplug::UsbHotplugWatcher::spawn(move || {
            rescan_hp.store(true, Ordering::SeqCst);
            if let Ok(mut g) = inner_hp.lock() {
                g.activity.record(
                    "INFO",
                    "Hotplug",
                    "",
                    "",
                    "USB Hotplug (WM_DEVICECHANGE): запланировано пересканирование COM-портов",
                    None,
                    None,
                );
            }
        });
        if let Ok(mut g) = st.inner.lock() {
            g.hotplug_active = true;
        }
    }

    std::thread::spawn(move || {
        // Short initial delay so WebView2 renders the window immediately before probing COM ports.
        std::thread::sleep(Duration::from_millis(350));
        if let Some(st) = app.try_state::<AppState>() {
            let auto_connect = st
                .inner
                .lock()
                .map(|g| g.settings.auto_connect)
                .unwrap_or(true);
            if auto_connect {
                st.rescan_flag.store(true, Ordering::SeqCst);
            }
        }

        let mut last_poll = Instant::now() - Duration::from_secs(120);
        let mut last_urc = Instant::now();
        let mut last_sched = Instant::now();
        let mut last_outbox = Instant::now();

        loop {
            let Some(st) = app.try_state::<AppState>() else {
                break;
            };

            let (auto_connect, poll_dur) = {
                let Ok(g) = st.inner.lock() else {
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                };
                let sim_ready = g.modems.iter().any(|m| m.online);
                let power = if st.minimized_to_tray.load(Ordering::Relaxed) {
                    PowerState::MinimizedToTray
                } else if g.modems.is_empty() {
                    PowerState::Idle
                } else {
                    PowerState::Active
                };
                let dur = compute_poll_interval(
                    sim_ready,
                    power,
                    g.settings.poll_active_sec,
                    g.settings.poll_idle_sec,
                    g.settings.poll_tray_sec,
                    g.settings.poll_no_sim_sec,
                );
                (g.settings.auto_connect, dur)
            };

            let forced = st.rescan_flag.swap(false, Ordering::SeqCst);
            if forced || (auto_connect && last_poll.elapsed() >= poll_dur) {
                if run_scan_and_sync(&app, &st, forced) {
                    last_poll = Instant::now();
                }
            } else if last_poll.elapsed() >= Duration::from_millis(1500)
                && last_urc.elapsed() >= Duration::from_secs(2)
            {
                last_urc = Instant::now();
                poll_online_modems_urcs(&app, &st);
            }

            if last_sched.elapsed() >= Duration::from_secs(25) {
                last_sched = Instant::now();
                check_and_run_scheduler(&app, &st);
            }

            if last_outbox.elapsed() >= Duration::from_secs(15) {
                last_outbox = Instant::now();
                crate::automation_outbox::flush_outbox_if_due(&st);
            }

            std::thread::sleep(Duration::from_millis(750));
        }
    });
}

fn run_scan_and_sync(app: &AppHandle<Wry>, st: &AppState, forced: bool) -> bool {
    let _com_guard = if forced {
        match acquire_com_lock(&st.com_mutex, &st.com_owner, "worker_scan_forced", Duration::from_secs(10)) {
            Ok(g) => g,
            Err(err) => {
                if let Ok(mut g) = st.inner.lock() {
                    g.activity.record("WARN", "COM_LOCK", "", "", &err, None, Some("COM_BUSY".into()));
                }
                return false;
            }
        }
    } else {
        let Some(g) = try_acquire_com_lock(&st.com_mutex, &st.com_owner, "worker_scan") else {
            return false;
        };
        g
    };
    let t0 = Instant::now();
    let (
        baud,
        manual_port,
        auto_pin,
        pin_obf,
        master_pw,
        labels,
        prev_attempted,
        auto_offloaded,
        auto_sync_sms,
        delete_after_db,
        read_only,
        db,
        profiler,
        known_groups,
        prev_diag,
    ) = {
        let Ok(g) = st.inner.lock() else {
            return false;
        };
        let known: Vec<DiscoveredModemPorts> = g
            .modems
            .iter()
            .filter(|m| !m.active_port.is_empty())
            .map(|m| DiscoveredModemPorts {
                parent_id: format!("KNOWN_{}", m.imei),
                pc_ui_port: Some(m.active_port.clone()),
                voice_app_port: (m.voice_port != "—" && !m.voice_port.is_empty())
                    .then(|| m.voice_port.clone()),
                modem_ras_port: (m.ras_port != "—" && !m.ras_port.is_empty())
                    .then(|| m.ras_port.clone()),
            })
            .collect();
        (
            g.settings.baud_rate.max(9600),
            g.settings.preferred_at_port.trim().to_string(),
            g.settings.auto_unlock_sim_pin,
            g.settings.sim_pin_obf.clone(),
            g.master_password.clone(),
            g.settings.modem_labels.clone(),
            g.attempted_pin_imeis.clone(),
            g.auto_offloaded_sessions.clone(),
            g.settings.auto_sync_sms_on_attach,
            g.settings.delete_sms_from_modem,
            g.storage.is_read_only(),
            g.db.clone(),
            g.profiler.clone(),
            known,
            g.last_scan_diagnostics.clone(),
        )
    };

    let scan_out = if !forced && !known_groups.is_empty() {
        let fast = scan_huawei_ports_fast(
            baud,
            &manual_port,
            auto_pin,
            &pin_obf,
            master_pw.as_deref(),
            &prev_attempted,
            &db,
            &known_groups,
            &prev_diag,
        );
        if fast.snapshots.is_empty() {
            scan_huawei_ports(
                baud,
                &manual_port,
                auto_pin,
                &pin_obf,
                master_pw.as_deref(),
                &prev_attempted,
                &db,
            )
        } else {
            fast
        }
    } else {
        scan_huawei_ports(
            baud,
            &manual_port,
            auto_pin,
            &pin_obf,
            master_pw.as_deref(),
            &prev_attempted,
            &db,
        )
    };
    let elapsed = t0.elapsed();
    profiler.record(
        "COM_SCAN",
        elapsed,
        scan_out.scan_errors > 0 && scan_out.snapshots.is_empty(),
    );

    let present_sessions: std::collections::HashSet<(String, String)> = scan_out
        .snapshots
        .iter()
        .filter(|s| s.sim_ready)
        .map(|s| (s.imei.clone(), s.imsi.clone()))
        .collect();

    let mut offloads = Vec::new();
    if auto_sync_sms {
        for snap in &scan_out.snapshots {
            let key = (snap.imei.clone(), snap.imsi.clone());
            if snap.sim_ready && !auto_offloaded.contains(&key) {
                let stats = offload_sms_from_port(
                    &snap.port_at,
                    baud,
                    &snap.imei,
                    &snap.imsi,
                    delete_after_db,
                    read_only,
                    &db,
                );
                offloads.push(stats);
            }
        }
    }

    let (sync_payload_opt, total_sms_added_outer, sms_to_forward, popup_items) = {
        let Ok(mut g) = st.inner.lock() else {
            return false;
        };
        for imei in scan_out.newly_attempted_imeis {
            g.attempted_pin_imeis.insert(imei);
        }
        let _ = g.modem_manager.sync_snapshots(&scan_out.snapshots);

        let dtos: Vec<ModemDto> = scan_out
            .snapshots
            .iter()
            .map(|s| {
                g.source_port_by_imei
                    .insert(s.imei.clone(), s.port_at.clone());
                modem_snapshot_to_dto(s, &labels, true, 0, "Ожидание")
            })
            .collect();

        let prev_summary: Vec<(String, String, bool, u8)> = g
            .modems
            .iter()
            .map(|m| (m.id.clone(), m.active_port.clone(), m.online, m.signal_pct))
            .collect();
        let next_summary: Vec<(String, String, bool, u8)> = dtos
            .iter()
            .map(|m| (m.id.clone(), m.active_port.clone(), m.online, m.signal_pct))
            .collect();
        let modems_changed = prev_summary != next_summary;

        g.modems = dtos;
        if g.active_modem_id.is_empty() || !g.modems.iter().any(|m| m.id == g.active_modem_id) {
            g.active_modem_id = g
                .modems
                .first()
                .map(|m| m.id.clone())
                .unwrap_or_default();
        }
        let prev_diag_sig: Vec<(String, String)> = g
            .last_scan_diagnostics
            .iter()
            .map(|d| (d.port.clone(), d.status.clone()))
            .collect();
        let next_diag_sig: Vec<(String, String)> = scan_out
            .diagnostics
            .iter()
            .map(|d| (d.port.clone(), d.status.clone()))
            .collect();
        let diag_changed = prev_diag_sig != next_diag_sig;

        g.last_scan_diagnostics = scan_out.diagnostics.clone();
        g.last_scan_at = Local::now().format("%H:%M:%S").to_string();
        g.last_scan_ms = elapsed.as_millis() as u64;

        g.auto_offloaded_sessions
            .retain(|k| present_sessions.contains(k));

        let mut total_sms_added = 0u32;
        let mut total_sms_cleared = 0u32;
        let any_offload_done = !offloads.is_empty();
        let mut sms_to_forward = Vec::new();
        let mut popup_items: Vec<(String, String, String)> = Vec::new();
        for st_off in offloads {
            total_sms_added += st_off.added_count;
            total_sms_cleared += st_off.cleared_count;
            if let Some(ref cnmi) = st_off.cnmi {
                g.sms_counters.cnmi = cnmi.clone();
            }
            if let Some(ref cpms) = st_off.cpms {
                g.sms_counters.cpms = cpms.clone();
            }
            if let Some((u, t)) = st_off.sim_used {
                g.sms_counters.sim_used = u;
                g.sms_counters.sim_total = t;
            }
            if let Some((u, t)) = st_off.me_used {
                g.sms_counters.modem_used = u;
                g.sms_counters.modem_total = t;
            }
            if let Some(ref err) = st_off.error {
                g.activity.record(
                    "WARN",
                    "SMS_AutoOffload",
                    &st_off.port,
                    &st_off.port,
                    &format!("Ошибка автовыгрузки SMS (повторим при следующем опросе): {err}"),
                    None,
                    Some("SMS_OFFLOAD_ERR".into()),
                );
            } else {
                g.auto_offloaded_sessions
                    .insert((st_off.imei.clone(), st_off.imsi.clone()));
                let summary = format!(
                    "Автовыгрузка SMS: прочитано {}, новых +{}, очищено {}",
                    st_off.read_count, st_off.added_count, st_off.cleared_count
                );
                g.sms_counters.last_offload_summary = summary.clone();
                g.activity.record(
                    "INFO",
                    "SMS_AutoOffload",
                    &st_off.port,
                    &st_off.port,
                    &summary,
                    None,
                    None,
                );
                let modem_tag = crate::automation_outbox::build_modem_tag(&g, &st_off.imei, &st_off.port);
                for item in st_off.newly_added_sms.iter().take(3) {
                    popup_items.push((item.sender.clone(), modem_tag.clone(), item.body.clone()));
                }
                sms_to_forward.extend(crate::automation_outbox::collect_modem_sms_for_forwarding(
                    &mut g, &st_off,
                ));
            }
        }

        if total_sms_added > 0 {
            for folder in ["inbox", "sent", "trash"] {
                if let Ok(rows) = g.db.list_sms(folder) {
                    for r in rows {
                        g.sms_hashes.insert(r.id.to_string(), r.pdu_hash);
                    }
                }
            }
        }

        if forced || modems_changed || diag_changed {
            for d in &scan_out.diagnostics {
                g.activity.record(
                    if d.status.starts_with("OK") {
                        "DIAG"
                    } else if d.status.contains("Ошибка") {
                        "WARN"
                    } else {
                        "INFO"
                    },
                    "PNP",
                    &d.port,
                    "",
                    &format!(
                        "{} [{} · {} · {}] open={}мс probe={}мс -> {}: {}",
                        d.port,
                        d.source,
                        d.role,
                        d.vid_pid,
                        d.open_ms,
                        d.probe_ms,
                        d.status,
                        d.detail
                    ),
                    Some(d.open_ms + d.probe_ms),
                    None,
                );
            }
            let ports: Vec<String> = g.modems.iter().map(|m| m.active_port.clone()).collect();
            let modem_count = g.modems.len();
            let scan_level = if modem_count == 0 { "WARN" } else { "INFO" };
            g.activity.record(
                scan_level,
                "COM_SCAN",
                &ports.join(","),
                "",
                &format!(
                    "Фоновое сканирование завершено: найдено {modem_count} модем(ов), опрошено портов: {}",
                    scan_out.diagnostics.len()
                ),
                Some(elapsed.as_millis() as u64),
                None,
            );
        }

        let sync_ev = if forced || modems_changed || total_sms_added > 0 || total_sms_cleared > 0 || any_offload_done {
            Some(AppState::build_state_sync_event(
                &g,
                if total_sms_added > 0 || total_sms_cleared > 0 {
                    "scan_and_sms"
                } else {
                    "scan"
                },
            ))
        } else {
            None
        };
        (sync_ev, total_sms_added, sms_to_forward, popup_items)
    };

    if !sms_to_forward.is_empty() {
        crate::automation_outbox::dispatch_sms_batch_async(st, sms_to_forward);
    }

    if let Some(payload) = sync_payload_opt {
        if total_sms_added_outer > 0 {
            for (idx, (sender, label, body)) in popup_items.into_iter().take(3).enumerate() {
                crate::popups::trigger_rust_popup(
                    app,
                    st,
                    PopupAlertDto {
                        id: format!("sms_attach_{}_{}", idx, chrono::Local::now().timestamp_millis()),
                        kind: "sms".into(),
                        title: "Новое SMS (автовыгрузка)".into(),
                        subtitle: format!("{sender} ({label})"),
                        phone: sender,
                        body,
                    },
                );
            }
        }
        let _ = app.emit("asrx://state-sync", &payload);
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    crate::tray::update_tray_summary(app);
    true
}

fn poll_online_modems_urcs(app: &AppHandle<Wry>, st: &AppState) {
    let (targets, baud, auto_sync, delete_after_db, read_only, db) = {
        let Ok(g) = st.inner.lock() else {
            return;
        };
        let voice_active = g.voice.state.active.load(Ordering::Relaxed);
        let list: Vec<(String, String, String, String)> = g
            .modems
            .iter()
            .filter(|m| m.online && !m.active_port.is_empty())
            .filter(|m| !(voice_active && m.voice_port == m.active_port))
            .map(|m| {
                let tag = crate::automation_outbox::build_modem_tag(&g, &m.imei, &m.active_port);
                (m.active_port.clone(), m.imei.clone(), m.imsi.clone(), tag)
            })
            .collect();
        if list.is_empty() {
            return;
        }
        (
            list,
            g.settings.baud_rate.max(9600),
            g.settings.auto_sync_sms_on_attach,
            g.settings.delete_sms_from_modem,
            g.storage.is_read_only(),
            g.db.clone(),
        )
    };

    for (port, imei, imsi, modem_tag) in targets {
        poll_single_modem_urc(
            app,
            st,
            &port,
            &imei,
            &imsi,
            &modem_tag,
            baud,
            auto_sync,
            delete_after_db,
            read_only,
            &db,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn poll_single_modem_urc(
    app: &AppHandle<Wry>,
    st: &AppState,
    port: &str,
    imei: &str,
    imsi: &str,
    modem_tag: &str,
    baud: u32,
    auto_sync: bool,
    delete_after_db: bool,
    read_only: bool,
    db: &std::sync::Arc<huawei_e173_studio::core::db::Database>,
) {
    let Some(_port_guard) = st.port_locks.try_acquire(port, "worker_urc") else {
        return;
    };

    let Ok(mut sess) = SerialSession::open(port, baud) else {
        return;
    };
    let urcs = sess.poll_urcs();
    if urcs.is_empty() {
        return;
    }

    let mut need_sms_offload = false;
    let mut call_alerts: Vec<String> = Vec::new();
    {
        if let Ok(mut g) = st.inner.lock() {
            for u in &urcs {
                match u {
                    UrcEvent::IncomingSms { storage, index } => {
                        g.sms_counters.cmti_count = g.sms_counters.cmti_count.saturating_add(1);
                        g.activity.record(
                            "URC",
                            "Modem",
                            port,
                            port,
                            &format!("+CMTI: \"{storage}\",{index}"),
                            None,
                            None,
                        );
                        need_sms_offload = true;
                    }
                    UrcEvent::CallerId { number } => {
                        g.activity.record(
                            "URC",
                            "Voice",
                            port,
                            port,
                            &format!("+CLIP: входящий вызов от {number}"),
                            None,
                            None,
                        );
                        call_alerts.push(number.clone());
                        let _ = app.emit("asrx://urc-call", number);
                    }
                    UrcEvent::UssdResponse { status, text, dcs } => {
                        g.activity.record(
                            "URC",
                            "USSD",
                            port,
                            port,
                            &format!("+CUSD URC ({status}, DCS {dcs}): {text}"),
                            None,
                            None,
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    for number in call_alerts {
        crate::automation_outbox::dispatch_single_async(st, "call", modem_tag, &number, "");
        crate::popups::trigger_rust_popup(
            app,
            st,
            PopupAlertDto {
                id: format!("call_{number}"),
                kind: "call".into(),
                title: "Входящий звонок (+CLIP)".into(),
                subtitle: format!("{number} ({modem_tag})"),
                phone: number,
                body: String::new(),
            },
        );
    }

    if need_sms_offload && auto_sync {
        // Release the URC COM handle BEFORE opening the same port for SMS offload (Windows exclusive lock).
        drop(sess);
        std::thread::sleep(Duration::from_millis(80));
        let stats = offload_sms_from_port(port, baud, imei, imsi, delete_after_db, read_only, db);
        let (cmti_payload, sms_to_forward) = if let Ok(mut g) = st.inner.lock() {
            if let Some((u, t)) = stats.sim_used {
                g.sms_counters.sim_used = u;
                g.sms_counters.sim_total = t;
            }
            if let Some((u, t)) = stats.me_used {
                g.sms_counters.modem_used = u;
                g.sms_counters.modem_total = t;
            }
            if let Some(ref err) = stats.error {
                g.activity.record(
                    "WARN",
                    "SMS_AutoOffload",
                    port,
                    port,
                    &format!("URC +CMTI ошибка выгрузки: {err}"),
                    None,
                    Some("SMS_OFFLOAD_ERR".into()),
                );
            } else {
                g.sms_counters.last_offload_summary = format!(
                    "URC +CMTI -> SQLite: +{} (очищено {})",
                    stats.added_count, stats.cleared_count
                );
            }
            for folder in ["inbox", "sent", "trash"] {
                if let Ok(rows) = g.db.list_sms(folder) {
                    for r in rows {
                        g.sms_hashes.insert(r.id.to_string(), r.pdu_hash);
                    }
                }
            }
            let forward_batch =
                crate::automation_outbox::collect_modem_sms_for_forwarding(&mut g, &stats);
            (
                Some(AppState::build_state_sync_event(&g, "urc_cmti")),
                forward_batch,
            )
        } else {
            (None, Vec::new())
        };
        if !sms_to_forward.is_empty() {
            crate::automation_outbox::dispatch_sms_batch_async(st, sms_to_forward);
        }
        if let Some(payload) = cmti_payload {
            if stats.added_count > 0 {
                for (idx, item) in stats.newly_added_sms.iter().take(3).enumerate() {
                    crate::popups::trigger_rust_popup(
                        app,
                        st,
                        PopupAlertDto {
                            id: format!("sms_cmti_{}_{}", idx, chrono::Local::now().timestamp_millis()),
                            kind: "sms".into(),
                            title: "Новое SMS (+CMTI)".into(),
                            subtitle: format!("{} ({modem_tag})", item.sender),
                            phone: item.sender.clone(),
                            body: item.body.clone(),
                        },
                    );
                }
            }
            let _ = app.emit("asrx://state-sync", &payload);
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        crate::tray::update_tray_summary(app);
    }
}

fn check_and_run_scheduler(app: &AppHandle<Wry>, st: &AppState) {
    let now = Local::now();
    let today = now.format("%Y-%m-%d").to_string();
    let hhmm = now.format("%H:%M").to_string();

    let job = {
        let Ok(mut g) = st.inner.lock() else {
            return;
        };
        let cfg = crate::commands::automation::read_scheduler_config(&g);
        if !cfg.enabled || cfg.time_hhmm != hhmm || cfg.last_run_date == today {
            return;
        }
        let snaps: Vec<_> = if cfg.run_on_all_modems {
            g.modems.iter().filter(|m| m.online).map(crate::core_bridge::dto_to_modem_snapshot).collect()
        } else {
            g.modems
                .iter()
                .find(|m| m.id == g.active_modem_id && m.online)
                .map(crate::core_bridge::dto_to_modem_snapshot)
                .into_iter()
                .collect()
        };
        if snaps.is_empty() {
            return;
        }
        let sc_opt = g
            .settings
            .scenarios
            .iter()
            .find(|s| s.name == cfg.scenario_name)
            .or_else(|| g.settings.scenarios.first())
            .cloned();
        let Some(sc) = sc_opt else {
            return;
        };
        // Mark today's run before spawning so we never trigger twice in the same minute.
        g.settings.extra.insert(
            "schedulerConfig".into(),
            serde_json::json!({
                "enabled": cfg.enabled,
                "timeHhmm": cfg.time_hhmm,
                "scenarioName": cfg.scenario_name,
                "runOnAllModems": cfg.run_on_all_modems,
                "lastRunDate": today,
            }),
        );
        let _ = crate::state::save_settings_checked(&g.storage, &g.settings);
        g.activity.record(
            "INFO",
            "Scheduler",
            "",
            "",
            &format!("Плановый запуск сценария «{}» на {} модем(ах) в {}", sc.name, snaps.len(), hhmm),
            None,
            None,
        );
        (
            snaps,
            sc,
            g.settings.baud_rate.max(9600),
            g.storage.sounds_dir(),
            g.storage.excel_path(),
            g.settings.excel_columns.clone(),
            g.voice.clone(),
            g.db.clone(),
        )
    };

    let (snaps, sc, baud, sounds_dir, excel_path, cols, voice, db) = job;
    let inner = st.inner.clone();
    let port_locks = st.port_locks.clone();
    let stop_flag = st.scenario_stop_flag.clone();
    let app_clone = app.clone();
    std::thread::spawn(move || {
        let mut _guards = Vec::new();
        for s in &snaps {
            if let Ok(guard) = port_locks.acquire(&s.port_at, "scheduler_run", Duration::from_secs(10)) {
                _guards.push(guard);
            }
        }
        let sc_name = sc.name.clone();
        let (results, exp_res) = huawei_e173_studio::core::scenario_runner::run_batch_and_export(
            snaps,
            sc,
            true,
            1500,
            baud,
            sounds_dir,
            excel_path,
            cols,
            voice,
            db,
            stop_flag,
            None,
        );
        let msg = match exp_res {
            Ok(p) => format!("Планировщик «{sc_name}»: {} отчёт(ов) -> {}", results.len(), p.display()),
            Err(e) => format!("Планировщик «{sc_name}»: {} отчёт(ов) (Excel: {e})", results.len()),
        };
        if let Ok(mut g) = inner.lock() {
            g.activity.record("INFO", "Scheduler", "", "", &msg, None, None);
            let sync = AppState::build_state_sync_event(&g, "scheduler");
            let _ = app_clone.emit("asrx://state-sync", &sync);
        }
    });
}
