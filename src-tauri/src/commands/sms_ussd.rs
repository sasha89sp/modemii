use crate::com_guard::acquire_com_lock;
use crate::core_bridge::{delete_sms_raw_slots, sms_record_to_dto};
use crate::dto::{
    ApiResult, SmsCountersDto, SmsMessageDto, SmsSyncResultDto, UssdLogDto, UssdPresetDto,
};
use crate::state::{save_settings_checked, AppInnerState, AppState};
use chrono::Local;
use huawei_e173_studio::core::pdu::hash_pdu;
use huawei_e173_studio::core::scenario_parsers::{extract_balance_value, is_balance_ussd_code};
use huawei_e173_studio::core::serial_session::SerialSession;
use huawei_e173_studio::core::storage::SavedUssdEntry;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{AppHandle, State};

fn active_modem_info_inner(
    inner: &Arc<Mutex<AppInnerState>>,
) -> Result<(String, u32, String, String, bool), String> {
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
    let label = active
        .map(|m| format!("{} ({})", m.name, m.active_port))
        .unwrap_or_else(|| "SQLite".into());
    Ok((
        port,
        g.settings.baud_rate.max(9600),
        imei,
        label,
        g.settings.delete_sms_from_modem,
    ))
}

#[tauri::command]
pub async fn sms_check_sim(
    state: State<'_, AppState>,
) -> Result<ApiResult<SmsCountersDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "sms_ussd_cmd", std::time::Duration::from_secs(10))?;
        let (port, baud, _, _, _) = active_modem_info_inner(&inner)?;
        let (cnmi, cpms, sm_opt, me_opt) = if !port.is_empty() {
            let _pg = port_locks.acquire(&port, "sms_check_sim", std::time::Duration::from_secs(8))?;
            let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
            let (cnmi, cpms) = s.query_sms_diagnostics();
            let (sm, me) = s.query_sms_storage_usage();
            (cnmi, cpms, sm, me)
        } else {
            ("—".into(), "—".into(), None, None)
        };
        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        if cnmi != "—" {
            g.sms_counters.cnmi = cnmi;
        }
        if cpms != "—" {
            g.sms_counters.cpms = cpms;
        }
        if let Some((u, t)) = sm_opt {
            g.sms_counters.sim_used = u;
            g.sms_counters.sim_total = t;
        }
        if let Some((u, t)) = me_opt {
            g.sms_counters.modem_used = u;
            g.sms_counters.modem_total = t;
        }
        g.sms_counters.db_total = AppState::load_all_sms_dtos(&g).len() as u32;
        g.sms_counters.tombstones_count = g.db.tombstone_count().max(0) as u32;
        g.activity
            .record("TX", "SMS", &port, "", "AT+CNMI? / AT+CPMS?", Some(elapsed), None);
        Ok(ApiResult::ok(
            g.sms_counters.clone(),
            "Проверка памяти SIM/модема выполнена",
            elapsed,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn sms_sync_all(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ApiResult<SmsSyncResultDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    let result = tauri::async_runtime::spawn_blocking(move || -> Result<ApiResult<SmsSyncResultDto>, String> {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "sms_sync_all", std::time::Duration::from_secs(10))?;
        let (port, baud, imei, _, delete_after_db) = active_modem_info_inner(&inner)?;
        if port.is_empty() {
            let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            let messages = AppState::load_all_sms_dtos(&g);
            g.sms_counters.db_total = messages.len() as u32;
            g.sms_counters.tombstones_count = g.db.tombstone_count().max(0) as u32;
            return Ok(ApiResult::ok(
                SmsSyncResultDto {
                    counters: g.sms_counters.clone(),
                    messages,
                    added_count: 0,
                    read_count: 0,
                    cleared_count: 0,
                },
                "Нет активного COM-порта — показана история SQLite",
                t0.elapsed().as_millis() as u64,
            ));
        }
        let _pg = port_locks.acquire(&port, "sms_sync_all", std::time::Duration::from_secs(8))?;

        let (db, imsi, read_only) = {
            let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            let imsi = g
                .modems
                .iter()
                .find(|m| m.id == g.active_modem_id)
                .map(|m| m.imsi.clone())
                .unwrap_or_default();
            (g.db.clone(), imsi, g.storage.is_read_only())
        };

        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
        let (cnmi, cpms) = s.query_sms_diagnostics();
        let bundle = s
            .sync_sms_all_storages_with_raw()
            .map_err(|e| format!("{e}"))?;
        let read_count = bundle.decoded.len() as u32;
        let mut added = 0u32;
        let mut cleared = 0u32;
        if read_only {
            return Err(
                "БД в режиме «только чтение» — сохранение и очистка SMS с модема отменены".into(),
            );
        }
        for (_storage, _indices, part) in &bundle.decoded {
            match db.insert_sms_if_new(
                &imei,
                "inbox",
                &part.sender,
                &part.body,
                &part.timestamp,
                true,
                &part.pdu_hash,
            ) {
                Ok(true) => added += 1,
                Ok(false) => {}
                Err(e) => {
                    return Err(format!(
                        "Ошибка записи SMS в SQLite (очистка памяти модема отменена): {e}"
                    ));
                }
            }
        }
        if delete_after_db && !bundle.raw_slots.is_empty() {
            let (n, _del_err) = delete_sms_raw_slots(&mut s, &bundle.raw_slots);
            cleared = n;
        }
        let (sm, me) = s.query_sms_storage_usage();
        let elapsed = t0.elapsed();

        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.profiler.record("SMS_SYNC", elapsed, !bundle.sm_ok || !bundle.me_ok);
        let fully_ok = bundle.sm_ok && bundle.me_ok && bundle.undecoded_slots.is_empty();
        if !imei.is_empty() && bundle.sm_ok && bundle.me_ok {
            g.auto_offloaded_sessions.insert((imei.clone(), imsi.clone()));
            g.offload_retry_state.remove(&(imei.clone(), imsi));
        }
        if !bundle.sm_ok || !bundle.me_ok || !bundle.undecoded_slots.is_empty() {
            g.activity.record(
                "WARN",
                "SMS",
                &port,
                &port,
                &format!(
                    "SMS_SYNC_DIAG: sm_ok={} (read={}, err={:?}), me_ok={} (read={}, err={:?}), undecoded={}, truncated={}",
                    bundle.sm_ok,
                    bundle.sm_read,
                    bundle.sm_error,
                    bundle.me_ok,
                    bundle.me_read,
                    bundle.me_error,
                    bundle.undecoded_slots.len(),
                    bundle.cmgl_truncated
                ),
                Some(elapsed.as_millis() as u64),
                Some("SMS_SYNC_PARTIAL".into()),
            );
        }
        if cnmi != "—" {
            g.sms_counters.cnmi = cnmi;
        }
        if cpms != "—" {
            g.sms_counters.cpms = cpms;
        }
        for folder in ["inbox", "sent", "trash"] {
            if let Ok(rows) = g.db.list_sms(folder) {
                for r in rows {
                    g.sms_hashes.insert(r.id.to_string(), r.pdu_hash);
                }
            }
        }
        if let Some((u, t)) = sm {
            g.sms_counters.sim_used = u;
            g.sms_counters.sim_total = t;
        }
        if let Some((u, t)) = me {
            g.sms_counters.modem_used = u;
            g.sms_counters.modem_total = t;
        }
        let messages = AppState::load_all_sms_dtos(&g);
        g.sms_counters.db_total = messages.len() as u32;
        g.sms_counters.tombstones_count = g.db.tombstone_count().max(0) as u32;
        let summary = if fully_ok {
            format!(
                "Выгружено в SQLite: +{added} (всего прочитано {read_count}, очищено слотов: {cleared})"
            )
        } else {
            format!(
                "Выгружено в SQLite: +{added} (прочитано {read_count}, очищено {cleared}, недекод. слотов: {}, SM={}/ME={})",
                bundle.undecoded_slots.len(),
                if bundle.sm_ok { "OK" } else { "ERR" },
                if bundle.me_ok { "OK" } else { "ERR" }
            )
        };
        g.sms_counters.last_offload_summary = summary.clone();
        g.activity.record(
            if fully_ok { "INFO" } else { "WARN" },
            "SMS",
            &port,
            &port,
            &summary,
            Some(elapsed.as_millis() as u64),
            None,
        );
        Ok(ApiResult::ok(
            SmsSyncResultDto {
                counters: g.sms_counters.clone(),
                messages,
                added_count: added,
                read_count,
                cleared_count: cleared,
            },
            summary,
            elapsed.as_millis() as u64,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))??;

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    crate::tray::update_tray_summary(&app);

    Ok(result)
}

#[tauri::command]
pub async fn sms_send(
    state: State<'_, AppState>,
    to: String,
    text: String,
) -> Result<ApiResult<SmsMessageDto>, String> {
    let t0 = Instant::now();
    let recipient = to.trim().to_string();
    let body = text.trim().to_string();
    if recipient.is_empty() || body.is_empty() {
        return Err("Введите номер получателя и текст SMS".into());
    }
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "sms_ussd_cmd", std::time::Duration::from_secs(10))?;
        let (port, baud, imei, label, _) = active_modem_info_inner(&inner)?;
        if port.is_empty() {
            return Err("Нет активного COM-порта для отправки SMS".into());
        }
        let _pg = port_locks.acquire(&port, "sms_send", std::time::Duration::from_secs(8))?;
        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
        s.send_sms_ucs2(&recipient, &body, true)
            .map_err(|e| format!("{e}"))?;
        let ts = Local::now().format("%Y-%m-%d %H:%M").to_string();
        let pdu_hash = hash_pdu(&format!("SENT|{recipient}|{ts}|{body}"));

        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        let _ = g
            .db
            .insert_sms_if_new(&imei, "sent", &recipient, &body, &ts, false, &pdu_hash);
        let dto = g
            .db
            .list_sms("sent")
            .ok()
            .and_then(|rows| rows.first().cloned())
            .map(|r| {
                g.sms_hashes.insert(r.id.to_string(), r.pdu_hash.clone());
                sms_record_to_dto(&r, &g.settings.modem_labels, &g.source_port_by_imei)
            })
            .unwrap_or_else(|| {
                let utf16_len = body.encode_utf16().count();
                let parts = if utf16_len <= 70 {
                    1
                } else {
                    ((utf16_len + 66) / 67).min(255) as u8
                };
                SmsMessageDto {
                    id: format!("s_{}", Local::now().timestamp_millis()),
                    folder: "sent".into(),
                    sender: recipient.clone(),
                    cached_label: label,
                    source_port: port.clone(),
                    date: ts,
                    text: body.clone(),
                    unread: false,
                    selected: false,
                    parts_count: parts,
                }
            });
        g.sms_counters.db_total = AppState::load_all_sms_dtos(&g).len() as u32;
        let elapsed = t0.elapsed().as_millis() as u64;
        g.activity.record(
            "TX",
            "SMS",
            &port,
            &port,
            &format!("AT+CMGS=\"{recipient}\" ({} ч., UCS-2 +CDS)", dto.parts_count),
            Some(elapsed),
            None,
        );
        Ok(ApiResult::ok(
            dto.clone(),
            format!("SMS отправлено ({} ч.)", dto.parts_count),
            elapsed,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub fn sms_mark_read(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        if let Ok(num_id) = id.parse::<i64>() {
            let _ = g.db.mark_sms_read(num_id);
        }
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    crate::tray::update_tray_summary(&app);
    Ok(ApiResult::ok(
        true,
        "Отмечено прочитанным",
        t0.elapsed().as_millis() as u64,
    ))
}

#[tauri::command]
pub fn sms_move_trash(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        if let Ok(num_id) = id.parse::<i64>() {
            let _ = g.db.move_sms_folder(num_id, "trash");
            let _ = g.db.mark_sms_read(num_id);
        }
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    crate::tray::update_tray_summary(&app);
    Ok(ApiResult::ok(
        true,
        "Перемещено в корзину",
        t0.elapsed().as_millis() as u64,
    ))
}

#[tauri::command]
pub fn sms_save_draft(
    state: State<'_, AppState>,
    to: String,
    text: String,
) -> Result<ApiResult<SmsMessageDto>, String> {
    let t0 = Instant::now();
    let body = text.trim().to_string();
    if body.is_empty() {
        return Err("Введите текст черновика SMS".into());
    }
    let sender = if to.trim().is_empty() {
        "Без адресата".to_string()
    } else {
        to.trim().to_string()
    };
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let imei = g
        .modems
        .iter()
        .find(|m| m.id == g.active_modem_id)
        .map(|m| m.imei.clone())
        .unwrap_or_default();
    let id = g
        .db
        .insert_draft_sms(&imei, &sender, &body)
        .map_err(|e| format!("{e}"))?;
    let dto = SmsMessageDto {
        id: id.to_string(),
        folder: "drafts".into(),
        sender,
        cached_label: "Черновик".into(),
        source_port: String::new(),
        date: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        text: body,
        unread: false,
        selected: false,
        parts_count: 1,
    };
    g.sms_counters.db_total = AppState::load_all_sms_dtos(&g).len() as u32;
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity
        .record("INFO", "SMS", "", "", "Черновик SMS сохранён в SQLite", Some(elapsed), None);
    Ok(ApiResult::ok(dto, "Черновик SMS сохранён", elapsed))
}

#[tauri::command]
pub fn sms_delete_selected(
    app: AppHandle,
    state: State<'_, AppState>,
    folder: String,
    ids: Vec<String>,
) -> Result<ApiResult<usize>, String> {
    let t0 = Instant::now();
    let res = {
        let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        let mut removed = 0usize;
        for id in &ids {
            if let Ok(num_id) = id.parse::<i64>() {
                if folder == "drafts" {
                    if g.db.delete_draft_sms(num_id).is_ok() {
                        removed += 1;
                    }
                } else if folder == "trash" {
                    let hash = g.sms_hashes.remove(id).unwrap_or_default();
                    if g.db.permanently_delete_sms(num_id, &hash).is_ok() {
                        removed += 1;
                    }
                } else if g.db.move_sms_folder(num_id, "trash").is_ok() {
                    removed += 1;
                }
            }
        }
        g.sms_counters.db_total = AppState::load_all_sms_dtos(&g).len() as u32;
        let tombstones = g.db.tombstone_count().max(0) as u32;
        g.sms_counters.tombstones_count = tombstones;
        let elapsed = t0.elapsed().as_millis() as u64;
        g.activity.record(
            "INFO",
            "SMS",
            "",
            "",
            &format!("Удалено SMS из {folder}: {removed} (tombstones={tombstones})"),
            Some(elapsed),
            None,
        );
        ApiResult::ok(removed, format!("Удалено: {removed}"), elapsed)
    };
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    crate::tray::update_tray_summary(&app);
    Ok(res)
}

#[tauri::command]
pub async fn sms_clear_sim(
    state: State<'_, AppState>,
) -> Result<ApiResult<SmsCountersDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "sms_ussd_cmd", std::time::Duration::from_secs(10))?;
        {
            let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            if g.storage.is_read_only() {
                g.activity.record(
                    "WARN",
                    "SMS",
                    "",
                    "",
                    "Очистка SIM (AT+CMGD=1,4) отменена: БД в режиме «только чтение»",
                    None,
                    Some("SMS_CLEAR_RO".into()),
                );
                return Err("БД в режиме «только чтение» — очистка SIM запрещена, чтобы не потерять SMS".into());
            }
        }
        let (port, baud, _, _, _) = active_modem_info_inner(&inner)?;
        if port.is_empty() {
            return Err("Нет активного COM-порта".into());
        }
        let _pg = port_locks.acquire(&port, "sms_clear_sim", std::time::Duration::from_secs(8))?;
        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
        let deleted = s.clear_sms_storage("SM").map_err(|e| format!("{e}"))?;
        let (sm, me) = s.query_sms_storage_usage();
        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        if let Some((u, t)) = sm {
            g.sms_counters.sim_used = u;
            g.sms_counters.sim_total = t;
        } else {
            g.sms_counters.sim_used = 0;
        }
        if let Some((u, t)) = me {
            g.sms_counters.modem_used = u;
            g.sms_counters.modem_total = t;
        }
        let level = if deleted == 0 { "INFO" } else { "WARN" };
        g.activity.record(
            level,
            "SMS",
            &port,
            "",
            &format!("AT+CMGD=1,4 очистка SIM: удалено {deleted}"),
            Some(elapsed),
            None,
        );
        Ok(ApiResult::ok(
            g.sms_counters.clone(),
            format!("Память SIM очищена (удалено {deleted})"),
            elapsed,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn ussd_send(
    state: State<'_, AppState>,
    cmd: String,
    dcs: String,
    mode: Option<String>,
) -> Result<ApiResult<UssdLogDto>, String> {
    let t0 = Instant::now();
    let code = cmd.trim().to_string();
    let is_cancel = dcs.trim().eq_ignore_ascii_case("CUSD=2");
    if code.is_empty() && !is_cancel {
        return Err("Введите USSD-код".into());
    }
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "sms_ussd_cmd", std::time::Duration::from_secs(10))?;
        let (port, baud, imei, label, _) = active_modem_info_inner(&inner)?;
        if port.is_empty() {
            return Err("Нет активного COM-порта для отправки USSD".into());
        }
        let reset_before = {
            let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            g.settings.balance_cusd_reset_before
        };
        let _pg = port_locks.acquire(&port, "ussd_send", std::time::Duration::from_secs(8))?;
        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e:#}"))?;
        let mut reset_diag: Option<String> = None;
        if !is_cancel && reset_before && is_balance_ussd_code(&code) {
            match s.send_at("AT+CUSD=2", std::time::Duration::from_millis(1200)) {
                Ok(r) => {
                    let clean: String = r.split_whitespace().collect::<Vec<_>>().join(" ");
                    let short: String = clean.chars().take(60).collect();
                    reset_diag = Some(format!("USSD_RESET перед {code}: AT+CUSD=2 -> {short}"));
                    std::thread::sleep(std::time::Duration::from_millis(150));
                }
                Err(e) => {
                    reset_diag = Some(format!("USSD_RESET перед {code} ошибка: {e:#}"));
                }
            }
        }
        let (resp, trace, effective_dcs, shown_cmd) = if is_cancel {
            let r = s
                .send_at("AT+CUSD=2", std::time::Duration::from_secs(2))
                .map_err(|e| format!("{e:#}"))?;
            (r.trim().to_string(), r, "CUSD=2".to_string(), "AT+CUSD=2".to_string())
        } else {
            let dcs_num: u8 = if dcs.contains("72") { 72 } else { 15 };
            let (resp, trace) = s.send_ussd(&code, dcs_num).map_err(|e| format!("{e:#}"))?;
            (resp, trace, format!("DCS {dcs_num}"), code.clone())
        };
        let full_ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let entry = UssdLogDto {
            ts: full_ts.clone(),
            cmd: shown_cmd.clone(),
            dcs: effective_dcs.clone(),
            resp: resp.clone(),
            source_port: port.clone(),
        };
        let elapsed = t0.elapsed();
        let mode_note = mode.as_deref().unwrap_or("Авто CS+PS");
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.profiler.record("USSD", elapsed, false);
        if let Err(e) = g.db.insert_ussd_history(
            &full_ts,
            &imei,
            &label,
            &port,
            &shown_cmd,
            &effective_dcs,
            &resp,
            &trace,
        ) {
            g.activity.record(
                "WARN",
                "USSD",
                &port,
                &port,
                &format!("Ошибка записи истории USSD в SQLite: {e:#}"),
                None,
                Some("DB_USSD_ERR".into()),
            );
        }
        if !is_cancel {
            let mut last_runs = g
                .settings
                .extra
                .get("ussdPresetLastRun")
                .and_then(|v| v.as_object())
                .cloned()
                .unwrap_or_default();
            last_runs.insert(shown_cmd.trim().to_string(), serde_json::json!(full_ts));
            g.settings
                .extra
                .insert("ussdPresetLastRun".into(), serde_json::Value::Object(last_runs));
            if let Err(e) = save_settings_checked(&g.storage, &g.settings) {
                g.activity.record(
                    "WARN",
                    "USSD",
                    &port,
                    &port,
                    &format!("Ошибка сохранения ussdPresetLastRun в settings.json: {e}"),
                    None,
                    None,
                );
            }
        }
        if shown_cmd.contains("100") || resp.to_lowercase().contains("баланс") {
            if let Some(bal) = extract_balance_value(&resp) {
                let active_id = g.active_modem_id.clone();
                if let Some(m) = g.modems.iter_mut().find(|m| m.id == active_id) {
                    m.balance = format!("{bal:.2} ₽");
                }
            }
        }
        g.ussd_log.insert(0, entry.clone());
        if g.ussd_log.len() > 100 {
            g.ussd_log.truncate(100);
        }
        if let Some(rd) = reset_diag {
            g.activity.record(
                if rd.contains("ошибка") { "WARN" } else { "DIAG" },
                "USSD_AT",
                &port,
                &port,
                &rd,
                None,
                None,
            );
        }
        if !trace.trim().is_empty() {
            g.activity.record(
                "DIAG",
                "USSD_AT",
                &port,
                &port,
                &format!(
                    "USSD trace ({mode_note}): {}",
                    trace
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .collect::<Vec<_>>()
                        .join(" | ")
                ),
                Some(elapsed.as_millis() as u64),
                None,
            );
        }
        g.activity.record(
            "RX",
            "USSD",
            &port,
            &port,
            &format!("USSD {shown_cmd} ({effective_dcs}) -> {resp}"),
            Some(elapsed.as_millis() as u64),
            None,
        );
        Ok(ApiResult::ok(
            entry,
            format!("USSD {shown_cmd}: {resp}"),
            elapsed.as_millis() as u64,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub fn ussd_save_preset(
    state: State<'_, AppState>,
    title: String,
    code: String,
    dcs: String,
    checked: Option<bool>,
) -> Result<ApiResult<UssdPresetDto>, String> {
    let t0 = Instant::now();
    if title.trim().is_empty() || code.trim().is_empty() {
        return Err("Заполните название и USSD-код".into());
    }
    let is_checked = checked.unwrap_or(true);
    let dcs_num: u8 = if dcs.contains("72") { 72 } else { 15 };
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    g.settings.saved_ussd.push(SavedUssdEntry {
        name: title.trim().to_string(),
        code: code.trim().to_string(),
        dcs: dcs_num,
        enabled: is_checked,
    });
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    let _ = save_settings_checked(&g.storage, &g.settings);
    let last_run_at = g
        .settings
        .extra
        .get("ussdPresetLastRun")
        .and_then(|v| v.as_object())
        .and_then(|m| m.get(code.trim()))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let preset = UssdPresetDto {
        id: format!("u{}", g.settings.saved_ussd.len()),
        code: code.trim().to_string(),
        title: title.trim().to_string(),
        dcs: format!("DCS {dcs_num}"),
        checked: is_checked,
        last_run_at,
    };
    Ok(ApiResult::ok(
        preset,
        "USSD-пресет сохранён в settings.json",
        t0.elapsed().as_millis() as u64,
    ))
}

#[tauri::command]
pub fn ussd_toggle_preset(
    state: State<'_, AppState>,
    id: String,
    checked: bool,
) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let mut updated = false;
    if let Some(idx_str) = id.strip_prefix('u') {
        if let Ok(idx1) = idx_str.parse::<usize>() {
            if let Some(entry) = g.settings.saved_ussd.get_mut(idx1.saturating_sub(1)) {
                entry.enabled = checked;
                updated = true;
            }
        }
    }
    if updated {
        g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
        save_settings_checked(&g.storage, &g.settings)?;
    }
    Ok(ApiResult::ok(
        updated,
        "Флаг USSD-пресета сохранён",
        t0.elapsed().as_millis() as u64,
    ))
}

#[tauri::command]
pub fn ussd_delete_preset(
    state: State<'_, AppState>,
    id: String,
) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    if let Some(idx_str) = id.strip_prefix('u') {
        if let Ok(idx1) = idx_str.parse::<usize>() {
            if idx1 >= 1 && idx1 <= g.settings.saved_ussd.len() {
                g.settings.saved_ussd.remove(idx1 - 1);
                g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
                let _ = save_settings_checked(&g.storage, &g.settings);
            }
        }
    }
    Ok(ApiResult::ok(
        true,
        "USSD-пресет удалён",
        t0.elapsed().as_millis() as u64,
    ))
}

#[tauri::command]
pub fn ussd_clear_history(state: State<'_, AppState>) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let prev_count = g.db.count_ussd_history();
    g.db.clear_ussd_history()
        .map_err(|e| format!("Ошибка очистки истории USSD: {e:#}"))?;
    g.ussd_log.clear();
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity.record(
        "INFO",
        "USSD",
        "",
        "",
        &format!("История USSD очищена (удалено {prev_count} записей из SQLite)"),
        Some(elapsed),
        None,
    );
    Ok(ApiResult::ok(true, "История USSD очищена", elapsed))
}
