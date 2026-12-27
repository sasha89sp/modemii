use crate::com_guard::acquire_com_lock;
use crate::core_bridge::{
    dto_to_modem_snapshot, modem_snapshot_to_dto, offload_sms_from_port,
    scan_huawei_ports_with_locks,
};
use crate::dto::{ApiResult, BootstrapSnapshotDto, ModemDto, RasConfigDto};
use crate::state::{save_settings_checked, AppInnerState, AppState};
use chrono::Local;
use huawei_e173_studio::core::scenario_runner::run_batch_and_export;
use huawei_e173_studio::core::secrets::{protect_secret, unprotect_secret, SecretMode};
use huawei_e173_studio::core::serial_session::SerialSession;
use huawei_e173_studio::platform::restart_huawei_usb_device;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

fn active_port_and_baud_inner(inner: &Arc<Mutex<AppInnerState>>) -> Result<(String, u32, String), String> {
    let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let active = g.modems.iter().find(|m| m.id == g.active_modem_id);
    let port = active
        .map(|m| m.active_port.clone())
        .filter(|p| !p.is_empty())
        .or_else(|| {
            (!g.settings.preferred_at_port.trim().is_empty())
                .then(|| g.settings.preferred_at_port.trim().to_string())
        })
        .unwrap_or_default();
    let imei = active.map(|m| m.imei.clone()).unwrap_or_default();
    Ok((port, g.settings.baud_rate.max(9600), imei))
}

#[tauri::command]
pub async fn app_bootstrap(
    state: State<'_, AppState>,
) -> Result<ApiResult<BootstrapSnapshotDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let tokio_rt_state = AppStateRefSnapshot(inner);
    let snap = tauri::async_runtime::spawn_blocking(move || tokio_rt_state.snapshot())
        .await
        .map_err(|e| format!("Ошибка потока bootstrap: {e}"))??;
    Ok(ApiResult::ok(
        snap,
        "Снимок состояния загружен (SQLite + PortableStorage)",
        t0.elapsed().as_millis() as u64,
    ))
}

struct AppStateRefSnapshot(Arc<Mutex<AppInnerState>>);

impl AppStateRefSnapshot {
    fn snapshot(&self) -> Result<BootstrapSnapshotDto, String> {
        // Build snapshot without holding any blocking work on the Tauri async executor.
        let g = self.0.lock().map_err(|_| "State lock poisoned".to_string())?;
        let crash_path = g.storage.crash_log_path();
        let (crash_exists, crash_size) = match std::fs::metadata(&crash_path) {
            Ok(m) => (true, m.len()),
            Err(_) => (false, 0),
        };
        let sms_messages = AppState::load_all_sms_dtos(&g);
        let contacts_raw = g.db.list_contacts().unwrap_or_default();
        let call_history = AppState::load_all_calls_dtos(&g);
        let contacts = contacts_raw
            .iter()
            .map(crate::core_bridge::contact_record_to_dto)
            .collect();
        let scenario_runs = g
            .db
            .list_scenario_runs()
            .unwrap_or_default()
            .iter()
            .map(crate::core_bridge::scenario_run_to_dto)
            .collect();
        let sc = g
            .settings
            .scenarios
            .get(g.active_scenario_idx)
            .or_else(|| g.settings.scenarios.first());
        let (scenario_name, scenario_op, scenario_auto_start, scenario_continue_on_err, scenario_steps) =
            match sc {
                Some(s) => {
                    let mut st_dtos = crate::core_bridge::scenario_steps_to_dto(&s.steps);
                    crate::core_bridge::apply_step_meta_to_steps(&g.settings.extra, &s.id, &mut st_dtos);
                    (
                        s.name.clone(),
                        s.operator_filter.clone().unwrap_or_default(),
                        s.auto_run_on_register,
                        !matches!(
                            s.error_policy,
                            huawei_e173_studio::core::scenarios::ErrorPolicy::Stop
                        ),
                        st_dtos,
                    )
                }
                None => (String::new(), String::new(), false, true, Vec::new()),
            };
        let excel_presets: Vec<String> = g
            .settings
            .excel_presets
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let (autostart_mode, _, _) = huawei_e173_studio::platform::inspect_autostart_status();
        let (resources, subsystems) = crate::core_bridge::sample_resources_and_subsystems(&g.profiler);
        let mut webdav = crate::core_bridge::webdav_dto_from_settings(&g.settings);
        webdav.status = g.webdav_status.clone();
        let mut counters = g.sms_counters.clone();
        counters.db_total = sms_messages.len() as u32;
        counters.tombstones_count = g.db.tombstone_count().max(0) as u32;
        let task_presets = g
            .settings
            .extra
            .get("taskPresets")
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        let excel_preset_cols = g
            .settings
            .excel_presets
            .iter()
            .map(|p| {
                (
                    p.name.clone(),
                    crate::core_bridge::excel_cols_to_dto(&p.columns),
                )
            })
            .collect();
        let scenario_names = g
            .settings
            .scenarios
            .iter()
            .map(|s| s.name.clone())
            .collect();

        let mut scenarios = crate::core_bridge::scenarios_list_to_dto(&g.settings.scenarios);
        crate::core_bridge::apply_step_meta_to_scenarios(&g.settings.extra, &mut scenarios);
        let active_scenario_idx = if g.active_scenario_idx < scenarios.len() {
            g.active_scenario_idx
        } else {
            0
        };
        Ok(BootstrapSnapshotDto {
            version: crate::dto::APP_VERSION.to_string(),
            session_id: g.activity.session_id.clone(),
            platform: std::env::consts::OS.to_string(),
            changelog_md: include_str!("../../../CHANGELOG.md").to_string(),
            active_modem_id: g.active_modem_id.clone(),
            modems: g.modems.clone(),
            net_mode: g.net_mode.clone(),
            usb_comp: g.usb_comp.clone(),
            ras: RasConfigDto {
                apn: g.settings.ras_apn.clone(),
                dial: g.settings.ras_dial.clone(),
                user: g.settings.ras_username.clone(),
                pass: String::new(),
                connected: g.ras_connected,
            },
            sms_messages,
            sms_counters: counters,
            ussd_mode: g.ussd_mode.clone(),
            ussd_dcs: g.ussd_dcs.clone(),
            ussd_log: g.ussd_log.clone(),
            ussd_presets: crate::core_bridge::ussd_presets_from_settings(&g.settings),
            call_history,
            wav_files: crate::core_bridge::scan_wav_files(&g.storage.sounds_dir()),
            scenario_name,
            scenario_op,
            scenario_auto_start,
            scenario_continue_on_err,
            scenario_steps,
            active_scenario_idx,
            scenarios,
            excel_preset: g.excel_preset.clone(),
            excel_presets,
            excel_cols: crate::core_bridge::excel_cols_to_dto(&g.settings.excel_columns),
            excel_preset_cols,
            scenario_names,
            scenario_runs,
            contacts,
            webdav,
            settings: crate::core_bridge::app_settings_to_dto(
                &g.settings,
                g.storage.root_dir(),
                autostart_mode,
            ),
            constructor_state: crate::core_bridge::constructor_state_from_settings(&g.settings),
            crash_log: crate::dto::CrashLogInfoDto {
                exists: crash_exists,
                path: crash_path.to_string_lossy().to_string(),
                size_bytes: crash_size,
            },
            resources,
            subsystems,
            read_only_warning: g.read_only_warning.clone(),
            task_presets,
        })
    }
}

#[tauri::command]
pub async fn modem_scan_ports(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ApiResult<Vec<ModemDto>>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    let (result, sync_payload_opt) = tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "modem_scan_ports", Duration::from_secs(12))?;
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
        ) = {
            let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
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
            )
        };

        let scan_out = scan_huawei_ports_with_locks(
            baud,
            &manual_port,
            auto_pin,
            &pin_obf,
            master_pw.as_deref(),
            &prev_attempted,
            &db,
            Some(&port_locks),
        );
        let elapsed = t0.elapsed();
        profiler.record(
            "COM_SCAN",
            elapsed,
            scan_out.scan_errors > 0 && scan_out.snapshots.is_empty() && scan_out.busy_ports.is_empty(),
        );

        let mut present_sessions: std::collections::HashSet<(String, String)> = scan_out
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
                    if let Some(_pg) = port_locks.try_acquire(&snap.port_at, "scan_sms_offload") {
                        offloads.push(offload_sms_from_port(
                            &snap.port_at,
                            baud,
                            &snap.imei,
                            &snap.imsi,
                            delete_after_db,
                            read_only,
                            &db,
                        ));
                    }
                }
            }
        }

        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        for imei in scan_out.newly_attempted_imeis {
            g.attempted_pin_imeis.insert(imei);
        }
        let prev_modems = g.modems.clone();
        let mut dtos: Vec<ModemDto> = scan_out
            .snapshots
            .iter()
            .map(|s| {
                g.source_port_by_imei
                    .insert(s.imei.clone(), s.port_at.clone());
                modem_snapshot_to_dto(s, &labels, true, 0, "Ожидание")
            })
            .collect();
        let mut merged_snapshots = scan_out.snapshots.clone();
        for prev in &prev_modems {
            let port_key = prev.active_port.trim().to_ascii_uppercase();
            if !port_key.is_empty()
                && scan_out.busy_ports.contains(&port_key)
                && !dtos.iter().any(|m| m.id == prev.id || m.active_port.eq_ignore_ascii_case(&prev.active_port))
            {
                dtos.push(prev.clone());
                merged_snapshots.push(dto_to_modem_snapshot(prev));
                if prev.online {
                    present_sessions.insert((prev.imei.clone(), prev.imsi.clone()));
                }
            }
        }
        let _ = g.modem_manager.sync_snapshots(&merged_snapshots);
        g.modems = dtos.clone();
        if g.active_modem_id.is_empty() || !g.modems.iter().any(|m| m.id == g.active_modem_id) {
            g.active_modem_id = g
                .modems
                .first()
                .map(|m| m.id.clone())
                .unwrap_or_default();
        }
        g.last_scan_diagnostics = scan_out.diagnostics.clone();
        g.last_scan_at = Local::now().format("%H:%M:%S").to_string();
        g.last_scan_ms = elapsed.as_millis() as u64;

        g.auto_offloaded_sessions
            .retain(|k| present_sessions.contains(k));

        let mut sms_offloaded = false;
        for st_off in offloads {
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
            sms_offloaded = true;
            if let Some(ref err) = st_off.error {
                g.activity.record(
                    "WARN",
                    "SMS_AutoOffload",
                    &st_off.port,
                    &st_off.port,
                    &format!("Ошибка автовыгрузки SMS при сканировании: {err}"),
                    None,
                    Some("SMS_OFFLOAD_ERR".into()),
                );
            } else {
                g.auto_offloaded_sessions
                    .insert((st_off.imei.clone(), st_off.imsi.clone()));
                let summary = format!(
                    "Выгрузка SMS при поиске: прочитано {}, новых +{}, очищено {}",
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
            }
        }
        if sms_offloaded {
            for folder in ["inbox", "sent", "trash"] {
                if let Ok(rows) = g.db.list_sms(folder) {
                    for r in rows {
                        g.sms_hashes.insert(r.id.to_string(), r.pdu_hash);
                    }
                }
            }
        }

        for d in &scan_out.diagnostics {
            g.activity.record(
                if d.status.starts_with("OK") {
                    "DIAG"
                } else if d.status.contains("Ошибка") || d.status.contains("Нет ответа") {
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

        let port_list: Vec<String> = dtos.iter().map(|m| m.active_port.clone()).collect();
        let msg = if dtos.is_empty() {
            "COM-порты Huawei не обнаружены (проверьте подключение или укажите порт вручную)".to_string()
        } else {
            format!("Найдено модемов: {} ({})", dtos.len(), port_list.join(", "))
        };
        g.activity.record(
            if dtos.is_empty() { "WARN" } else { "INFO" },
            "COM_SCAN",
            &port_list.join(","),
            "",
            &msg,
            Some(elapsed.as_millis() as u64),
            None,
        );
        let sync_ev = if sms_offloaded {
            Some(AppState::build_state_sync_event(&g, "manual_scan_sms"))
        } else {
            None
        };
        Ok((ApiResult::ok(dtos, msg, elapsed.as_millis() as u64), sync_ev))
    })
    .await
    .map_err(|e| format!("Ошибка сканирования COM: {e}"))??;

    if let Some(payload) = sync_payload_opt {
        let _ = app.emit("asrx://state-sync", &payload);
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    crate::tray::update_tray_summary(&app);

    Ok(result)
}

#[tauri::command]
pub fn modem_set_active(
    app: AppHandle,
    state: State<'_, AppState>,
    modem_id: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let res = {
        let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        let found = g
            .modems
            .iter()
            .find(|m| m.id == modem_id)
            .cloned()
            .ok_or_else(|| format!("Модем {modem_id} не найден"))?;
        g.active_modem_id = found.id.clone();
        let elapsed = t0.elapsed().as_millis() as u64;
        g.activity.record(
            "INFO",
            "Modem",
            &found.active_port,
            "",
            &format!("Активный модем: {} ({})", found.name, found.active_port),
            Some(elapsed),
            None,
        );
        ApiResult::ok(found.id, format!("Выбран {}", found.name), elapsed)
    };
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    crate::tray::update_tray_summary(&app);
    Ok(res)
}

#[tauri::command]
pub async fn modem_set_net_mode(
    state: State<'_, AppState>,
    mode: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "modem_cmd", Duration::from_secs(10))?;
        let (port, baud, _) = active_port_and_baud_inner(&inner)?;
        let cmd = match mode.as_str() {
            "Только 2G GSM" | "Только 2G (GSM)" | "Только 2G" => "AT^SYSCFG=13,1,3FFFFFFF,2,4",
            "Только 3G" | "Только 3G (WCDMA)" => "AT^SYSCFG=14,2,3FFFFFFF,2,4",
            "Приоритет 3G" => "AT^SYSCFG=2,2,3FFFFFFF,1,2",
            _ => "AT^SYSCFG=2,2,3FFFFFFF,2,4",
        };
        let reply = if port.is_empty() {
            "Нет активного COM-порта".to_string()
        } else {
            let _pg = port_locks.acquire(&port, "modem_net_mode", Duration::from_secs(8))?;
            let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e:#}"))?;
            s.send_at(cmd, Duration::from_secs(2))
                .map_err(|e| format!("{e:#}"))?
                .trim()
                .to_string()
        };
        let elapsed = t0.elapsed().as_millis() as u64;
        let is_bad = reply.contains("ERROR") || reply.trim().is_empty() || port.is_empty();
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.net_mode = mode.clone();
        g.activity.record(
            if is_bad { "WARN" } else { "TX" },
            "AT",
            &port,
            "",
            &format!("{cmd} ({mode}) -> {reply}"),
            Some(elapsed),
            None,
        );
        if reply.contains("ERROR") {
            return Err(format!("Модем отклонил {cmd}: {reply}"));
        }
        Ok(ApiResult::ok(
            mode.clone(),
            format!("Режим сети: {mode} ({cmd})"),
            elapsed,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn modem_set_usb_comp(
    state: State<'_, AppState>,
    comp: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "modem_cmd", Duration::from_secs(10))?;
        let (port, baud, _) = active_port_and_baud_inner(&inner)?;
        let u2diag = if comp.contains("256") {
            "AT^U2DIAG=256"
        } else if comp.contains("255") {
            "AT^U2DIAG=255"
        } else {
            "AT^U2DIAG=0"
        };
        let reply = if port.is_empty() {
            "Нет активного COM-порта".to_string()
        } else {
            let _pg = port_locks.acquire(&port, "modem_u2diag", Duration::from_secs(8))?;
            let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
            s.send_at(u2diag, Duration::from_secs(2))
                .map_err(|e| format!("{e}"))?
                .trim()
                .to_string()
        };
        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.usb_comp = comp.clone();
        g.activity.record(
            "TX",
            "AT",
            &port,
            "",
            &format!("{u2diag} ({comp}) -> {reply}"),
            Some(elapsed),
            None,
        );
        Ok(ApiResult::ok(
            comp.clone(),
            format!("USB-композиция: {comp}"),
            elapsed,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn modem_send_nck(
    state: State<'_, AppState>,
    nck: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let trimmed = nck.trim().to_string();
    if trimmed.len() != 8 || !trimmed.chars().all(|c| c.is_ascii_digit()) {
        return Err("NCK-код должен содержать ровно 8 цифр".into());
    }
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "modem_cmd", Duration::from_secs(10))?;
        let (port, baud, _) = active_port_and_baud_inner(&inner)?;
        if port.is_empty() {
            return Err("Нет активного COM-порта".into());
        }
        let _pg = port_locks.acquire(&port, "modem_nck", Duration::from_secs(8))?;
        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
        let reply = s
            .send_at(&format!("AT^CARDLOCK=\"{trimmed}\""), Duration::from_secs(3))
            .map_err(|e| format!("{e}"))?;
        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.activity.record(
            "TX",
            "AT",
            &port,
            "",
            &format!("AT^CARDLOCK=\"{trimmed}\""),
            Some(elapsed),
            None,
        );
        let ok_msg = if reply.contains("ERROR") {
            format!("Ответ модема: {}", reply.trim())
        } else {
            "NCK-код отправлен (маскирован в логах)".to_string()
        };
        Ok(ApiResult::ok(ok_msg.clone(), ok_msg, elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn modem_unlock_sim(
    app: AppHandle,
    state: State<'_, AppState>,
    pin: Option<String>,
    puk: Option<String>,
    new_pin: Option<String>,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let pin_trimmed = pin.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let puk_trimmed = puk.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let new_pin_trimmed = new_pin.as_deref().map(str::trim).filter(|s| !s.is_empty());

    let at_cpin_cmd = if let Some(puk_val) = puk_trimmed {
        if puk_val.len() != 8 || !puk_val.chars().all(|c| c.is_ascii_digit()) {
            return Err("PUK-код должен содержать ровно 8 цифр".into());
        }
        let Some(np_val) = new_pin_trimmed else {
            return Err("При вводе PUK необходимо указать новый PIN (4-8 цифр)".into());
        };
        if !(4..=8).contains(&np_val.len()) || !np_val.chars().all(|c| c.is_ascii_digit()) {
            return Err("Новый PIN должен содержать от 4 до 8 цифр".into());
        }
        format!("AT+CPIN=\"{puk_val}\",\"{np_val}\"")
    } else if let Some(pin_val) = pin_trimmed {
        if !(4..=8).contains(&pin_val.len()) || !pin_val.chars().all(|c| c.is_ascii_digit()) {
            return Err("PIN должен содержать от 4 до 8 цифр".into());
        }
        format!("AT+CPIN=\"{pin_val}\"")
    } else {
        return Err("Введите PIN или PUK-код".into());
    };

    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();
    let rescan_flag = state.rescan_flag.clone();

    let result = tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "modem_unlock", Duration::from_secs(10))?;
        let (port, baud, _) = active_port_and_baud_inner(&inner)?;
        if port.is_empty() {
            return Err("Нет активного COM-порта".into());
        }
        let _pg = port_locks.acquire(&port, "modem_cpin", Duration::from_secs(8))?;
        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
        let reply = s
            .send_at(&at_cpin_cmd, Duration::from_secs(4))
            .map_err(|e| format!("{e}"))?;
        let elapsed = t0.elapsed().as_millis() as u64;

        let clean_reply = reply.trim().replace(['\r', '\n'], " ");
        let failed = reply.contains("ERROR");

        if let Ok(mut g) = inner.lock() {
            g.activity.record(
                if failed { "WARN" } else { "TX" },
                "AT",
                &port,
                "",
                &format!("AT+CPIN=*** -> [{clean_reply}]"),
                Some(elapsed),
                failed.then(|| "CPIN_ERR".into()),
            );
        }

        if failed {
            if reply.contains("+CME ERROR: 16") {
                return Err("Неверный пароль PIN/PUK (+CME ERROR: 16)".into());
            } else if reply.contains("+CME ERROR: 17") {
                return Err("PIN заблокирован, требуется ввод PUK (+CME ERROR: 17)".into());
            } else if reply.contains("+CME ERROR: 18") {
                return Err("SIM-карта окончательно заблокирована (PUK исчерпан) (+CME ERROR: 18)".into());
            } else {
                return Err(format!("Ошибка разблокировки: {clean_reply}"));
            }
        }

        // Check new CPIN status
        std::thread::sleep(Duration::from_millis(600));
        let cpin_check = s.send_at("AT+CPIN?", Duration::from_secs(2)).unwrap_or_default();
        let status_msg = if cpin_check.contains("READY") {
            "SIM-карта успешно разблокирована (CPIN: READY)".to_string()
        } else {
            format!("Команда принята модемом: {clean_reply}")
        };

        rescan_flag.store(true, Ordering::SeqCst);
        Ok(ApiResult::ok(status_msg.clone(), status_msg, elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))??;

    let _ = app.emit("asrx://state-sync-requested", ());
    Ok(result)
}

#[tauri::command]
pub async fn modem_power_action(
    state: State<'_, AppState>,
    action: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();
    let rescan_flag = state.rescan_flag.clone();

    tauri::async_runtime::spawn_blocking(move || {
        // Hardware USB reset via pnputil MUST bypass com_mutex so it can recover a hung COM port.
        if action == "usb_reset" {
            let port = active_port_and_baud_inner(&inner).map(|(p, _, _)| p).unwrap_or_default();
            let port_opt = (!port.is_empty()).then_some(port.as_str());
            let out = restart_huawei_usb_device(port_opt).map_err(|e| format!("{e:#}"))?;
            let elapsed = t0.elapsed().as_millis() as u64;
            let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            g.activity.record("WARN", "Modem", &port, "", &out, Some(elapsed), None);
            // Schedule a forced COM rescan once USB re-enumeration settles.
            let flag_clone = rescan_flag.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(3));
                flag_clone.store(true, std::sync::atomic::Ordering::SeqCst);
            });
            return Ok(ApiResult::ok(action, out, elapsed));
        }

        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "modem_power_action", Duration::from_secs(10))?;
        let (port, baud, _) = active_port_and_baud_inner(&inner)?;
        let _pg = (!port.is_empty())
            .then(|| port_locks.acquire(&port, "modem_power", Duration::from_secs(8)))
            .transpose()?;
        let (tag, msg, schedule_rescan_sec) = match action.as_str() {
            "cfun" => {
                if port.is_empty() {
                    return Err("Нет активного COM-порта".into());
                }
                let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e:#}"))?;
                let r0 = s.send_at("AT+CFUN=0", Duration::from_secs(3)).unwrap_or_default();
                std::thread::sleep(Duration::from_millis(500));
                let r1 = s.send_at("AT+CFUN=1", Duration::from_secs(4)).unwrap_or_default();
                let r0_s = r0.trim().replace(['\r', '\n'], " ");
                let r1_s = r1.trim().replace(['\r', '\n'], " ");
                let bad = r0.contains("ERROR") || r1.contains("ERROR") || r1_s.is_empty();
                (
                    if bad { "WARN" } else { "TX" },
                    format!("AT+CFUN=0/1 -> [{r0_s}] / [{r1_s}]"),
                    Some(3u64),
                )
            }
            "reset" => {
                if port.is_empty() {
                    return Err("Нет активного COM-порта".into());
                }
                let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e:#}"))?;
                let r_reset = s.send_at("AT^RESET", Duration::from_secs(3)).unwrap_or_default();
                if r_reset.contains("ERROR") || r_reset.trim().is_empty() {
                    let r_cfun = s.send_at("AT+CFUN=1,1", Duration::from_secs(3)).unwrap_or_default();
                    let r1_s = r_cfun.trim().replace(['\r', '\n'], " ");
                    let r0_s = r_reset.trim().replace(['\r', '\n'], " ");
                    (
                        if r_cfun.contains("ERROR") { "WARN" } else { "TX" },
                        format!("AT^RESET -> [{r0_s}]; откат AT+CFUN=1,1 -> [{r1_s}]"),
                        Some(6u64),
                    )
                } else {
                    let r0_s = r_reset.trim().replace(['\r', '\n'], " ");
                    ("TX", format!("Перезагрузка AT^RESET -> [{r0_s}]"), Some(6u64))
                }
            }
            _ => return Err(format!("Неизвестное действие питания: {action}")),
        };
        if let Some(delay_sec) = schedule_rescan_sec {
            let flag_clone = rescan_flag.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(delay_sec));
                flag_clone.store(true, std::sync::atomic::Ordering::SeqCst);
            });
        }
        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.activity.record(tag, "Modem", &port, "", &msg, Some(elapsed), None);
        Ok(ApiResult::ok(action, msg, elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn modem_toggle_ras(
    state: State<'_, AppState>,
    config: RasConfigDto,
) -> Result<ApiResult<RasConfigDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let (pbk_path, effective_pass, was_connected) = {
            let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            g.settings.ras_apn = config.apn.trim().to_string();
            g.settings.ras_dial = config.dial.trim().to_string();
            g.settings.ras_username = config.user.trim().to_string();
            let mode = SecretMode::from_str_mode(&g.settings.secret_mode);
            let mp = g.master_password.clone();
            if !config.pass.is_empty() {
                if let Ok(enc) = protect_secret(&config.pass, mode, mp.as_deref()) {
                    g.settings.ras_password_obf = enc;
                }
            }
            let plain = if !config.pass.is_empty() {
                config.pass.clone()
            } else {
                unprotect_secret(&g.settings.ras_password_obf, mp.as_deref()).unwrap_or_default()
            };
            let _ = save_settings_checked(&g.storage, &g.settings);
            (g.storage.ras_pbk_path(), plain, g.ras_connected)
        };

        #[cfg(target_os = "windows")]
        let (next_connected, msg) = {
            use huawei_e173_studio::platform::windows::ras::{dial, hangup, RasProfile};
            let profile = RasProfile {
                apn: config.apn.trim().to_string(),
                dial_number: config.dial.trim().to_string(),
                username: config.user.trim().to_string(),
                password: effective_pass,
                ..RasProfile::default()
            };
            if was_connected {
                let m = hangup(&profile.entry_name).map_err(|e| format!("{e}"))?;
                (false, m)
            } else {
                let m = dial(&pbk_path, &profile).map_err(|e| format!("{e}"))?;
                (true, m)
            }
        };
        #[cfg(not(target_os = "windows"))]
        let (next_connected, msg) = {
            let _ = (pbk_path, effective_pass, was_connected);
            (false, "Windows RAS Dial-Up доступен в сборке Windows".to_string())
        };

        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.ras_connected = next_connected;
        g.activity.record(
            "INFO",
            "RAS",
            "",
            "",
            &format!("{msg} apn={} user={} pass=***", config.apn, config.user),
            Some(elapsed),
            None,
        );
        let mut out_cfg = config;
        out_cfg.pass = String::new();
        out_cfg.connected = next_connected;
        Ok(ApiResult::ok(out_cfg, msg, elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub fn multimodem_rename(
    app: AppHandle,
    state: State<'_, AppState>,
    modem_id: String,
    name: String,
) -> Result<ApiResult<Vec<ModemDto>>, String> {
    let t0 = Instant::now();
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Имя модема не может быть пустым".into());
    }
    let res = {
        let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        let mut port = String::new();
        let mut key = modem_id.clone();
        if let Some(m) = g.modems.iter_mut().find(|x| x.id == modem_id) {
            m.name = trimmed.to_string();
            port = m.active_port.clone();
            key = m.imei.clone();
        }
        g.settings.modem_labels.insert(key, trimmed.to_string());
        g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
        let _ = save_settings_checked(&g.storage, &g.settings);
        let elapsed = t0.elapsed().as_millis() as u64;
        g.activity.record(
            "INFO",
            "MultiModem",
            &port,
            "",
            &format!("Переименован модем -> {trimmed}"),
            Some(elapsed),
            None,
        );
        ApiResult::ok(
            g.modems.clone(),
            format!("Переименовано: {trimmed}"),
            elapsed,
        )
    };
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    crate::tray::update_tray_summary(&app);
    Ok(res)
}

#[tauri::command]
pub async fn multimodem_run_batch(
    app: AppHandle,
    state: State<'_, AppState>,
    modem_ids: Vec<String>,
    mode: String,
    scenario: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    if modem_ids.is_empty() {
        return Err("Не выбраны модемы для пакетного запуска".into());
    }
    let inner = state.inner.clone();
    let port_locks = state.port_locks.clone();
    let stop_flag = state.scenario_stop_flag.clone();
    stop_flag.store(false, Ordering::SeqCst);

    tauri::async_runtime::spawn_blocking(move || {
        let (snaps, sc_opt, baud, sounds_dir, excel_path, cols, voice, db) = {
            let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            let snaps = g
                .modems
                .iter()
                .filter(|m| modem_ids.contains(&m.id))
                .map(dto_to_modem_snapshot)
                .collect::<Vec<_>>();
            let sc_opt = g
                .settings
                .scenarios
                .iter()
                .find(|s| s.name == scenario)
                .or_else(|| g.settings.scenarios.first())
                .cloned();
            (
                snaps,
                sc_opt,
                g.settings.baud_rate.max(9600),
                g.storage.sounds_dir(),
                g.storage.excel_path(),
                g.settings.excel_columns.clone(),
                g.voice.clone(),
                g.db.clone(),
            )
        };
        if snaps.is_empty() {
            return Err("Выбранные модемы не подключены".into());
        }
        let sc = sc_opt.ok_or_else(|| "Сценарий не найден".to_string())?;
        // Acquire per-port locks so unrelated modems/UI operations don't serialize globally.
        let mut _guards = Vec::with_capacity(snaps.len());
        for s in &snaps {
            _guards.push(port_locks.acquire(&s.port_at, "multimodem_batch", Duration::from_secs(10))?);
        }

        let parallel = mode.to_ascii_lowercase().contains("пар")
            || mode.eq_ignore_ascii_case("parallel");
        let app_cb = app.clone();
        let inner_cb = inner.clone();
        let progress_cb: huawei_e173_studio::core::scenario_runner::ProgressCallback =
            Arc::new(move |modem_id: &str, pct: u8, text: &str| {
                let ev = crate::dto::ScenarioProgressEventDto {
                    modem_id: modem_id.to_string(),
                    pct,
                    text: text.to_string(),
                    step_id: None,
                    step_status: None,
                    step_command: None,
                    step_result: None,
                };
                let _ = app_cb.emit("asrx://multimodem-progress", &ev);
                if let Ok(mut g) = inner_cb.lock() {
                    if let Some(m) = g.modems.iter_mut().find(|x| x.id == modem_id) {
                        m.progress_pct = pct;
                        m.progress_note = text.to_string();
                    }
                    let (level, clean_text) = if let Some(rest) = text.strip_prefix("ERR: ") {
                        ("ERR", rest)
                    } else if let Some(rest) = text.strip_prefix("WARN: ") {
                        ("WARN", rest)
                    } else if let Some(rest) = text.strip_prefix("INFO: ") {
                        ("INFO", rest)
                    } else {
                        ("DIAG", text)
                    };
                    g.activity.record(level, "MultiModem", modem_id, "", clean_text, None, None);
                }
            });

        let (results, exp_res) = run_batch_and_export(
            snaps,
            sc,
            parallel,
            1500,
            baud,
            sounds_dir,
            excel_path,
            cols,
            voice,
            db,
            stop_flag,
            Some(progress_cb),
        );
        let elapsed = t0.elapsed().as_millis() as u64;
        let msg = match exp_res {
            Ok(p) => format!(
                "Пакетный запуск «{scenario}» ({mode}): {} отчётов -> {}",
                results.len(),
                p.display()
            ),
            Err(e) => format!(
                "Пакетный запуск «{scenario}»: {} отчётов (Excel: {e})",
                results.len()
            ),
        };
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.activity
            .record("INFO", "MultiModem", "", "", &msg, Some(elapsed), None);
        Ok(ApiResult::ok(msg.clone(), msg, elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}
