use crate::core_bridge::{dto_to_modem_snapshot, modem_snapshot_to_dto, scan_huawei_ports};
use crate::dto::{ApiResult, BootstrapSnapshotDto, ModemDto, RasConfigDto};
use crate::state::{save_settings_checked, AppState};
use huawei_e173_studio::core::scenario_runner::run_batch_and_export;
use huawei_e173_studio::core::secrets::{protect_secret, unprotect_secret, SecretMode};
use huawei_e173_studio::core::serial_session::SerialSession;
use huawei_e173_studio::platform::restart_huawei_usb_device;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::State;

fn active_port_and_baud(state: &AppState) -> Result<(String, u32, String), String> {
    let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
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
pub fn app_bootstrap(state: State<'_, AppState>) -> Result<ApiResult<BootstrapSnapshotDto>, String> {
    let t0 = Instant::now();
    let snap = state.snapshot()?;
    Ok(ApiResult::ok(
        snap,
        "Снимок состояния загружен (SQLite + PortableStorage)",
        t0.elapsed().as_millis() as u64,
    ))
}

#[tauri::command]
pub fn modem_scan_ports(state: State<'_, AppState>) -> Result<ApiResult<Vec<ModemDto>>, String> {
    let t0 = Instant::now();
    let (baud, manual_port, auto_pin, pin_obf, master_pw, labels, prev_attempted, db, profiler) = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        (
            g.settings.baud_rate.max(9600),
            g.settings.preferred_at_port.trim().to_string(),
            g.settings.auto_unlock_sim_pin,
            g.settings.sim_pin_obf.clone(),
            g.master_password.clone(),
            g.settings.modem_labels.clone(),
            g.attempted_pin_imeis.clone(),
            g.db.clone(),
            g.profiler.clone(),
        )
    };

    let (snapshots, newly_attempted_imeis, scan_errors) = scan_huawei_ports(
        baud,
        &manual_port,
        auto_pin,
        &pin_obf,
        master_pw.as_deref(),
        &prev_attempted,
        &db,
    );
    let elapsed = t0.elapsed();
    profiler.record("COM_SCAN", elapsed, scan_errors > 0 && snapshots.is_empty());

    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    for imei in newly_attempted_imeis {
        g.attempted_pin_imeis.insert(imei);
    }
    let _ = g.modem_manager.sync_snapshots(&snapshots);
    let dtos: Vec<ModemDto> = snapshots
        .iter()
        .map(|s| {
            g.source_port_by_imei
                .insert(s.imei.clone(), s.port_at.clone());
            modem_snapshot_to_dto(s, &labels, true, 0, "Ожидание")
        })
        .collect();
    g.modems = dtos.clone();
    if g.active_modem_id.is_empty() || !g.modems.iter().any(|m| m.id == g.active_modem_id) {
        g.active_modem_id = g
            .modems
            .first()
            .map(|m| m.id.clone())
            .unwrap_or_default();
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
    Ok(ApiResult::ok(dtos, msg, elapsed.as_millis() as u64))
}

#[tauri::command]
pub fn modem_set_active(
    state: State<'_, AppState>,
    modem_id: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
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
    Ok(ApiResult::ok(found.id, format!("Выбран {}", found.name), elapsed))
}

#[tauri::command]
pub fn modem_set_net_mode(
    state: State<'_, AppState>,
    mode: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let (port, baud, _) = active_port_and_baud(&state)?;
    let cmd = match mode.as_str() {
        "Только 2G (GSM)" => "AT^SYSCFG=13,1,3FFFFFFF,2,4",
        "Только 3G (WCDMA)" => "AT^SYSCFG=14,2,3FFFFFFF,2,4",
        _ => "AT^SYSCFG=2,2,3FFFFFFF,2,4",
    };
    let reply = if port.is_empty() {
        "Нет активного COM-порта".to_string()
    } else {
        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
        s.send_at(cmd, Duration::from_secs(2))
            .map_err(|e| format!("{e}"))?
            .trim()
            .to_string()
    };
    let elapsed = t0.elapsed().as_millis() as u64;
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    g.net_mode = mode.clone();
    g.activity.record(
        "TX",
        "AT",
        &port,
        "",
        &format!("{cmd} ({mode}) -> {reply}"),
        Some(elapsed),
        None,
    );
    Ok(ApiResult::ok(mode.clone(), format!("Режим сети: {mode}"), elapsed))
}

#[tauri::command]
pub fn modem_set_usb_comp(
    state: State<'_, AppState>,
    comp: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let (port, baud, _) = active_port_and_baud(&state)?;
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
        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
        s.send_at(u2diag, Duration::from_secs(2))
            .map_err(|e| format!("{e}"))?
            .trim()
            .to_string()
    };
    let elapsed = t0.elapsed().as_millis() as u64;
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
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
}

#[tauri::command]
pub fn modem_send_nck(
    state: State<'_, AppState>,
    nck: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let trimmed = nck.trim();
    if trimmed.len() != 8 || !trimmed.chars().all(|c| c.is_ascii_digit()) {
        return Err("NCK-код должен содержать ровно 8 цифр".into());
    }
    let (port, baud, _) = active_port_and_baud(&state)?;
    if port.is_empty() {
        return Err("Нет активного COM-порта".into());
    }
    let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
    let reply = s
        .send_at(&format!("AT^CARDLOCK=\"{trimmed}\""), Duration::from_secs(3))
        .map_err(|e| format!("{e}"))?;
    let elapsed = t0.elapsed().as_millis() as u64;
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    // Value is masked automatically by sanitize_log_text.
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
}

#[tauri::command]
pub fn modem_power_action(
    state: State<'_, AppState>,
    action: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let (port, baud, _) = active_port_and_baud(&state)?;
    let (tag, msg) = match action.as_str() {
        "cfun" => {
            if port.is_empty() {
                return Err("Нет активного COM-порта".into());
            }
            let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
            let _ = s.send_at("AT+CFUN=0", Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(400));
            let _ = s.send_at("AT+CFUN=1", Duration::from_secs(4));
            ("TX", "Перезапуск радиомодуля AT+CFUN=0/1 выполнен".to_string())
        }
        "reset" => {
            if port.is_empty() {
                return Err("Нет активного COM-порта".into());
            }
            let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
            let _ = s.send_at("AT^RESET", Duration::from_secs(3));
            ("TX", "Команда перезагрузки AT^RESET отправлена".to_string())
        }
        "usb_reset" => {
            let port_opt = (!port.is_empty()).then_some(port.as_str());
            let out = restart_huawei_usb_device(port_opt).map_err(|e| format!("{e}"))?;
            ("WARN", out)
        }
        _ => return Err(format!("Неизвестное действие питания: {action}")),
    };
    let elapsed = t0.elapsed().as_millis() as u64;
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    g.activity.record(tag, "Modem", &port, "", &msg, Some(elapsed), None);
    Ok(ApiResult::ok(action, msg, elapsed))
}

#[tauri::command]
pub fn modem_toggle_ras(
    state: State<'_, AppState>,
    config: RasConfigDto,
) -> Result<ApiResult<RasConfigDto>, String> {
    let t0 = Instant::now();
    let (pbk_path, effective_pass, was_connected) = {
        let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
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
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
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
}

#[tauri::command]
pub fn multimodem_rename(
    state: State<'_, AppState>,
    modem_id: String,
    name: String,
) -> Result<ApiResult<Vec<ModemDto>>, String> {
    let t0 = Instant::now();
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Имя модема не может быть пустым".into());
    }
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
    Ok(ApiResult::ok(
        g.modems.clone(),
        format!("Переименовано: {trimmed}"),
        elapsed,
    ))
}

#[tauri::command]
pub fn multimodem_run_batch(
    state: State<'_, AppState>,
    modem_ids: Vec<String>,
    mode: String,
    scenario: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    if modem_ids.is_empty() {
        return Err("Не выбраны модемы для пакетного запуска".into());
    }
    let (snaps, sc_opt, baud, sounds_dir, excel_path, cols, voice, db) = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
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
    let sc = sc_opt.ok_or_else(|| "Сценарий не найден".to_string())?;
    let parallel = mode.to_ascii_lowercase().contains("пар")
        || mode.eq_ignore_ascii_case("parallel");
    let stop_flag = Arc::new(AtomicBool::new(false));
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
        None,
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
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    g.activity
        .record("INFO", "MultiModem", "", "", &msg, Some(elapsed), None);
    Ok(ApiResult::ok(msg.clone(), msg, elapsed))
}
