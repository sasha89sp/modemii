use crate::com_guard::acquire_com_lock;
use crate::core_bridge::{call_record_to_dto, dto_to_modem_snapshot, scan_wav_files};
use crate::dto::{
    ApiResult, AudioDevicesDto, CallHistoryDto, CallStateDto, ScenarioProgressEventDto, WavFileDto,
};
use crate::state::{AppInnerState, AppState};
use chrono::Local;
use huawei_e173_studio::core::scenario_parsers::parse_call_timeline_spec;
use huawei_e173_studio::core::serial_session::SerialSession;
use huawei_e173_studio::core::voice_call_exec::{
    execute_voice_call_with_opts, VoiceCallOptions, MAX_VOICE_CALL_SEC,
};
use huawei_e173_studio::core::voice_service::{VoiceService, WavRecordSession};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

static ACTIVE_WAV_REC: OnceLock<Mutex<Option<WavRecordSession>>> = OnceLock::new();

fn active_wav_rec() -> &'static Mutex<Option<WavRecordSession>> {
    ACTIVE_WAV_REC.get_or_init(|| Mutex::new(None))
}

fn active_call_ctx_inner(
    inner: &Arc<Mutex<AppInnerState>>,
) -> Result<(String, Option<String>, u32, String, String), String> {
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
    let voice_port = active
        .and_then(|m| (m.voice_port != "—" && !m.voice_port.is_empty()).then(|| m.voice_port.clone()));
    let imei = active.map(|m| m.imei.clone()).unwrap_or_default();
    let label = active
        .map(|m| format!("{} ({})", m.name, m.active_port))
        .unwrap_or_else(|| "SQLite".into());
    Ok((port, voice_port, g.settings.baud_rate.max(9600), imei, label))
}

#[tauri::command]
pub async fn call_dial(
    state: State<'_, AppState>,
    number: String,
) -> Result<ApiResult<CallHistoryDto>, String> {
    let t0 = Instant::now();
    let num = number.trim().to_string();
    if num.is_empty() {
        return Err("Введите номер абонента".into());
    }
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "voice_cmd", Duration::from_secs(8))?;
        let (port, voice_port, baud, imei, label) = active_call_ctx_inner(&inner)?;
        if port.is_empty() {
            return Err("Нет активного COM-порта для вызова".into());
        }
        let _pg = port_locks.acquire(&port, "voice_dial", Duration::from_secs(8))?;
        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e:#}"))?;
        let dial_reply = s
            .send_at(&format!("ATD{num};"), Duration::from_secs(3))
            .map_err(|e| format!("{e:#}"))?;
        let dial_clean = dial_reply.trim().replace(['\r', '\n'], " ");
        let dial_failed = dial_reply.contains("ERROR")
            || dial_reply.contains("NO CARRIER")
            || dial_reply.contains("BUSY")
            || dial_reply.contains("NO DIALTONE");
        if dial_failed {
            let elapsed = t0.elapsed().as_millis() as u64;
            if let Ok(mut g) = inner.lock() {
                g.activity.record(
                    "WARN",
                    "Voice",
                    &port,
                    &port,
                    &format!("ATD{num}; отклонено модемом -> [{dial_clean}]"),
                    Some(elapsed),
                    Some("ATD_ERR".into()),
                );
            }
            return Err(format!("Ошибка вызова {num}: {dial_clean}"));
        }
        let _ = s.send_at("AT^DDSETEX=2", Duration::from_secs(2));

        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.voice.start_bridge(voice_port, baud);
        let _ = g.db.insert_call(&imei, &label, &num, "Исходящий", 0);
        let entry = g
            .db
            .list_calls()
            .ok()
            .and_then(|rows| rows.first().cloned())
            .map(|r| {
                let in_c = g.db.lookup_contact_name(&r.number).is_some();
                call_record_to_dto(&r, in_c)
            })
            .unwrap_or_else(|| CallHistoryDto {
                id: format!("ch_{}", Local::now().timestamp_millis()),
                number: num.clone(),
                label: String::new(),
                call_type: "Исходящий".into(),
                dur: "00:00".into(),
                cached_label: label,
                source_port: port.clone(),
                date: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
                in_contacts: false,
            });
        let elapsed = t0.elapsed().as_millis() as u64;
        g.activity
            .record("TX", "Voice", &port, &port, &format!("ATD{num};"), Some(elapsed), None);
        Ok(ApiResult::ok(entry, format!("Вызов: {num}"), elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn call_answer(
    state: State<'_, AppState>,
    number: Option<String>,
) -> Result<ApiResult<CallHistoryDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "voice_cmd", Duration::from_secs(8))?;
        let (port, voice_port, baud, imei, label) = active_call_ctx_inner(&inner)?;
        if port.is_empty() {
            return Err("Нет активного COM-порта для ответа".into());
        }
        let _pg = port_locks.acquire(&port, "voice_answer", Duration::from_secs(8))?;
        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e:#}"))?;
        let answer_reply = s
            .send_at("ATA", Duration::from_secs(4))
            .map_err(|e| format!("{e:#}"))?;
        let clean = answer_reply.trim().replace(['\r', '\n'], " ");
        let answer_failed = answer_reply.contains("ERROR") || answer_reply.contains("NO CARRIER");
        if answer_failed {
            let elapsed = t0.elapsed().as_millis() as u64;
            if let Ok(mut g) = inner.lock() {
                g.activity.record(
                    "WARN",
                    "Voice",
                    &port,
                    &port,
                    &format!("ATA отклонено модемом -> [{clean}]"),
                    Some(elapsed),
                    Some("ATA_ERR".into()),
                );
            }
            return Err(format!("Ошибка ответа на звонок (ATA): {clean}"));
        }

        let _ = s.send_at("AT^DDSETEX=2", Duration::from_secs(2));
        let _ = s.send_at("AT+CLVL=5", Duration::from_secs(1));

        let num = number.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| {
            inner
                .lock()
                .ok()
                .and_then(|g| g.pending_incoming_call.as_ref().map(|p| p.number.clone()))
                .unwrap_or_else(|| "Входящий".into())
        });

        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        if let Some(ref mut p) = g.pending_incoming_call {
            p.answered = true;
        }
        g.voice.start_bridge(voice_port, baud);
        let _ = g.db.insert_call(&imei, &label, &num, "Входящий", 0);
        let entry = g
            .db
            .list_calls()
            .ok()
            .and_then(|rows| rows.first().cloned())
            .map(|r| {
                let in_c = g.db.lookup_contact_name(&r.number).is_some();
                call_record_to_dto(&r, in_c)
            })
            .unwrap_or_else(|| CallHistoryDto {
                id: format!("ch_{}", Local::now().timestamp_millis()),
                number: num.clone(),
                label: String::new(),
                call_type: "Входящий".into(),
                dur: "00:00".into(),
                cached_label: label,
                source_port: port.clone(),
                date: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
                in_contacts: false,
            });
        let elapsed = t0.elapsed().as_millis() as u64;
        g.activity.record(
            "TX",
            "Voice",
            &port,
            &port,
            &format!("ATA: ответ на входящий звонок от {num}"),
            Some(elapsed),
            None,
        );
        Ok(ApiResult::ok(entry, format!("Разговор начат: {num}"), elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn call_hangup(
    state: State<'_, AppState>,
    number: Option<String>,
    duration_sec: Option<u32>,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let (port, _, baud, _, label) = active_call_ctx_inner(&inner)?;
        let _port_guard = port_locks.acquire(&port, "voice_hangup", Duration::from_secs(8))?;
        {
            let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            g.voice.stop_bridge();
        }
        if !port.is_empty() {
            if let Ok(mut s) = SerialSession::open(&port, baud) {
                let _ = s.send_at("AT+CHUP", Duration::from_secs(2));
            }
        }
        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        
        if let Some(pending) = g.pending_incoming_call.take() {
            if !pending.answered {
                let _ = g.db.insert_call(&pending.imei, &label, &pending.number, "Пропущенный", 0);
                g.activity.record(
                    "INFO",
                    "Voice",
                    &port,
                    "",
                    &format!("Входящий вызов от {} отклонён (Пропущенный)", pending.number),
                    Some(elapsed),
                    None,
                );
            }
        }

        let raw_dur = duration_sec.unwrap_or(0);
        let dur_valid = if raw_dur > 14_400 {
            g.activity.record(
                "DIAG",
                "Voice",
                &port,
                "",
                &format!("Сброшена аномальная длительность вызова (raw={raw_dur}с -> 0с; вероятно сон ПК или зависший таймер)"),
                None,
                Some("CALL_DUR_SAN".into()),
            );
            0
        } else {
            raw_dur
        };
        if duration_sec.is_some() {
            let num_ref = number.as_deref().unwrap_or("");
            let _ = g.db.update_latest_call_duration(num_ref, dur_valid);
        }
        g.activity.record(
            "TX",
            "Voice",
            &port,
            "",
            &format!("AT+CHUP (dur={dur_valid}с)"),
            Some(elapsed),
            None,
        );
        Ok(ApiResult::ok("OK".into(), "Вызов завершён (AT+CHUP)", elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn call_poll_state(state: State<'_, AppState>) -> Result<ApiResult<CallStateDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let (port, _, baud, _, _) = active_call_ctx_inner(&inner)?;
        if port.is_empty() {
            return Ok(ApiResult::ok(
                CallStateDto { state: "idle".into(), code: -1, number: String::new(), active: false },
                "idle",
                0,
            ));
        }
        let Some(_pg) = port_locks.try_acquire(&port, "voice_clcc") else {
            return Ok(ApiResult::ok(
                CallStateDto { state: "busy".into(), code: -2, number: String::new(), active: true },
                "busy",
                0,
            ));
        };
        let mut s = match SerialSession::open(&port, baud) {
            Ok(s) => s,
            Err(_) => {
                return Ok(ApiResult::ok(
                    CallStateDto { state: "idle".into(), code: -1, number: String::new(), active: false },
                    "idle",
                    0,
                ));
            }
        };
        let out = match s.query_call_state_clcc() {
            Ok(Some((code, number))) => {
                let state_name = match code {
                    0 => "active",
                    1 => "held",
                    2 => "dialing",
                    3 => "alerting",
                    4 => "incoming",
                    5 => "waiting",
                    _ => "unknown",
                };
                CallStateDto {
                    state: state_name.into(),
                    code: code as i32,
                    number,
                    active: true,
                }
            }
            _ => CallStateDto {
                state: "idle".into(),
                code: -1,
                number: String::new(),
                active: false,
            },
        };
        Ok(ApiResult::ok(out, "CLCC", t0.elapsed().as_millis() as u64))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn call_dtmf(
    state: State<'_, AppState>,
    tone: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "voice_cmd", Duration::from_secs(8))?;
        let (port, _, baud, _, _) = active_call_ctx_inner(&inner)?;
        if port.is_empty() {
            return Err("Нет активного COM-порта".into());
        }
        let _pg = port_locks.acquire(&port, "voice_dtmf", Duration::from_secs(8))?;
        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
        let _ = s.send_at(&format!("AT+VTS=\"{tone}\""), Duration::from_millis(600));
        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.activity
            .record("TX", "Voice", &port, "", &format!("AT+VTS=\"{tone}\""), Some(elapsed), None);
        Ok(ApiResult::ok(tone.clone(), format!("DTMF: {tone}"), elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn call_check_cvoice(state: State<'_, AppState>) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "voice_cmd", Duration::from_secs(8))?;
        let (port, _, baud, _, _) = active_call_ctx_inner(&inner)?;
        if port.is_empty() {
            return Err("Нет активного COM-порта".into());
        }
        let _pg = port_locks.acquire(&port, "voice_cvoice", Duration::from_secs(8))?;
        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
        let status = s.query_cvoice_status();
        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.activity
            .record("TX", "Voice", &port, "", &format!("AT^CVOICE? -> {status}"), Some(elapsed), None);
        Ok(ApiResult::ok(status.clone(), format!("AT^CVOICE? -> {status}"), elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn call_wav_record(
    state: State<'_, AppState>,
    name: String,
) -> Result<ApiResult<WavFileDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let stem = name.trim().trim_end_matches(".wav").to_string();
        let (sounds_dir, input_dev) = {
            let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            (g.storage.sounds_dir(), g.voice.current_input_device())
        };
        let path = VoiceService::record_mic_wav(&sounds_dir, &stem, 5, &input_dev)
            .map_err(|e| format!("{e}"))?;
        let fname = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("phrase.wav")
            .to_string();
        let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let duration_sec = (size_bytes.saturating_sub(44) as f32 / 16_000.0).max(0.0);
        let item = WavFileDto {
            name: fname.clone(),
            meta: format!("8 кГц · 16-бит моно · {duration_sec:.1} с"),
            duration_sec,
            size_bytes,
        };
        let elapsed = t0.elapsed().as_millis() as u64;
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.activity
            .record("INFO", "Voice", "", "", &format!("Записан WAV: {fname}"), Some(elapsed), None);
        Ok(ApiResult::ok(item, format!("Записано: {fname}"), elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn call_wav_record_start(
    state: State<'_, AppState>,
    name: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();

    tauri::async_runtime::spawn_blocking(move || {
        {
            let guard = active_wav_rec()
                .lock()
                .map_err(|_| "Блокировка записи WAV повреждена".to_string())?;
            if guard.is_some() {
                return Err("Запись WAV уже идёт — сначала остановите текущую запись".into());
            }
        }
        let stem = name.trim().trim_end_matches(".wav").to_string();
        let (sounds_dir, input_dev) = {
            let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            (g.storage.sounds_dir(), g.voice.current_input_device())
        };
        let session = match VoiceService::start_mic_recording(&sounds_dir, &stem, &input_dev) {
            Ok(s) => s,
            Err(e) => {
                if let Ok(mut g) = inner.lock() {
                    g.activity.record(
                        "ERR",
                        "Voice",
                        "",
                        "",
                        &format!("Ошибка старта записи WAV ({stem}): {e}"),
                        Some(t0.elapsed().as_millis() as u64),
                        None,
                    );
                }
                return Err(format!("{e}"));
            }
        };
        let fname = session.file_name().to_string();
        {
            let mut guard = active_wav_rec()
                .lock()
                .map_err(|_| "Блокировка записи WAV повреждена".to_string())?;
            *guard = Some(session);
        }
        let elapsed = t0.elapsed().as_millis() as u64;
        if let Ok(mut g) = inner.lock() {
            g.activity.record(
                "INFO",
                "Voice",
                "",
                "",
                &format!("Старт записи WAV: {fname}"),
                Some(elapsed),
                None,
            );
        }
        Ok(ApiResult::ok(
            fname.clone(),
            format!("Идёт запись: {fname}"),
            elapsed,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn call_wav_record_stop(
    state: State<'_, AppState>,
) -> Result<ApiResult<WavFileDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let session = {
            let mut guard = active_wav_rec()
                .lock()
                .map_err(|_| "Блокировка записи WAV повреждена".to_string())?;
            guard
                .take()
                .ok_or_else(|| "Активная запись WAV не найдена".to_string())?
        };
        let planned_name = session.file_name().to_string();
        let rec_sec = session.elapsed_sec();
        let path = match session.stop_and_save() {
            Ok(p) => p,
            Err(e) => {
                if let Ok(mut g) = inner.lock() {
                    g.activity.record(
                        "ERR",
                        "Voice",
                        "",
                        "",
                        &format!("Ошибка сохранения WAV ({planned_name}, {rec_sec}с): {e}"),
                        Some(t0.elapsed().as_millis() as u64),
                        None,
                    );
                }
                return Err(format!("{e}"));
            }
        };
        let fname = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("phrase.wav")
            .to_string();
        let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let duration_sec = (size_bytes.saturating_sub(44) as f32 / 16_000.0).max(0.0);
        let item = WavFileDto {
            name: fname.clone(),
            meta: format!("8 кГц · 16-бит моно · {duration_sec:.1} с"),
            duration_sec,
            size_bytes,
        };
        let elapsed = t0.elapsed().as_millis() as u64;
        if let Ok(mut g) = inner.lock() {
            g.activity.record(
                "INFO",
                "Voice",
                "",
                "",
                &format!("Записан WAV: {fname} ({duration_sec:.1}с, {size_bytes} Б)"),
                Some(elapsed),
                None,
            );
        }
        Ok(ApiResult::ok(
            item,
            format!("Записано: {fname} ({duration_sec:.1} с)"),
            elapsed,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub fn call_wav_delete(
    state: State<'_, AppState>,
    name: String,
) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    let sounds_dir = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.storage.sounds_dir()
    };
    VoiceService::delete_wav_file(&sounds_dir, &name).map_err(|e| format!("{e}"))?;
    Ok(ApiResult::ok(
        true,
        format!("Удалено: {name}"),
        t0.elapsed().as_millis() as u64,
    ))
}

#[tauri::command]
pub fn call_delete(state: State<'_, AppState>, id: String) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    let num_id = id.parse::<i64>().map_err(|_| "Некорректный ID звонка".to_string())?;
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    g.db.delete_call(num_id).map_err(|e| format!("{e}"))?;
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity
        .record("INFO", "Voice", "", "", &format!("Удалена запись звонка #{num_id}"), Some(elapsed), None);
    Ok(ApiResult::ok(true, "Запись удалена", elapsed))
}

#[tauri::command]
pub fn call_clear_all(state: State<'_, AppState>) -> Result<ApiResult<usize>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let removed = g.db.clear_all_calls().map_err(|e| format!("{e}"))?;
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity
        .record("WARN", "Voice", "", "", &format!("Журнал звонков очищен: {removed} записей"), Some(elapsed), None);
    Ok(ApiResult::ok(removed, format!("Удалено записей: {removed}"), elapsed))
}

#[tauri::command]
pub async fn call_set_cvoice_zero(state: State<'_, AppState>) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "voice_cmd", Duration::from_secs(8))?;
        let (port, _, baud, _, _) = active_call_ctx_inner(&inner)?;
        if port.is_empty() {
            return Err("Нет активного COM-порта".into());
        }
        let _pg = port_locks.acquire(&port, "voice_cvoice_zero", Duration::from_secs(8))?;
        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e:#}"))?;
        let reply = s
            .send_at("AT^CVOICE=0", Duration::from_secs(2))
            .map_err(|e| format!("{e:#}"))?;
        let clean = reply.trim().replace(['\r', '\n'], " ");
        let elapsed = t0.elapsed().as_millis() as u64;
        let bad = reply.contains("ERROR") || clean.is_empty();
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.activity.record(
            if bad { "WARN" } else { "TX" },
            "Voice",
            &port,
            "",
            &format!("AT^CVOICE=0 -> [{clean}]"),
            Some(elapsed),
            None,
        );
        if reply.contains("ERROR") {
            return Err(format!("AT^CVOICE=0 отклонён: {clean}"));
        }
        Ok(ApiResult::ok(
            clean.clone(),
            format!("AT^CVOICE=0 -> {clean}"),
            elapsed,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn call_list_audio_devices(
    state: State<'_, AppState>,
) -> Result<ApiResult<AudioDevicesDto>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let (inputs, outputs) = VoiceService::list_audio_devices();
        let elapsed = t0.elapsed().as_millis() as u64;
        if let Ok(mut g) = inner.lock() {
            g.activity.record(
                "DIAG",
                "Voice",
                "",
                "",
                &format!(
                    "Обновлены аудиоустройства: входов={}, выходов={}",
                    inputs.len(),
                    outputs.len()
                ),
                Some(elapsed),
                None,
            );
        }
        Ok(ApiResult::ok(
            AudioDevicesDto { inputs, outputs },
            "Аудиоустройства обновлены",
            elapsed,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub fn call_set_audio_device(
    state: State<'_, AppState>,
    output: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    g.voice.set_output_device(&output);
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity.record(
        "INFO",
        "Voice",
        "",
        "",
        &format!("Выбран вывод аудио: {output}"),
        Some(elapsed),
        None,
    );
    Ok(ApiResult::ok(output, "Устройство вывода выбрано", elapsed))
}

#[tauri::command]
pub fn call_wav_list(state: State<'_, AppState>) -> Result<ApiResult<Vec<WavFileDto>>, String> {
    let t0 = Instant::now();
    let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let files = scan_wav_files(&g.storage.sounds_dir());
    let count = files.len();
    Ok(ApiResult::ok(
        files,
        format!("Библиотека WAV обновлена ({count})"),
        t0.elapsed().as_millis() as u64,
    ))
}

#[tauri::command]
pub async fn call_wav_import(
    state: State<'_, AppState>,
    name: String,
    bytes: Vec<u8>,
) -> Result<ApiResult<WavFileDto>, String> {
    let t0 = Instant::now();
    if bytes.is_empty() {
        return Err("Файл WAV пуст".into());
    }
    if bytes.len() > 20 * 1024 * 1024 {
        return Err("Размер WAV превышает 20 МБ".into());
    }
    let inner = state.inner.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let sounds_dir = {
            let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            g.storage.sounds_dir()
        };
        let _ = std::fs::create_dir_all(&sounds_dir);
        let safe_stem: String = name
            .trim()
            .trim_end_matches(".wav")
            .trim_end_matches(".WAV")
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        let tmp_name = if safe_stem.is_empty() {
            format!("_import_{}.wav", Local::now().timestamp_millis())
        } else {
            format!("_tmp_{safe_stem}.wav")
        };
        let tmp_path = sounds_dir.join(&tmp_name);
        std::fs::write(&tmp_path, &bytes).map_err(|e| format!("Ошибка записи временного WAV: {e}"))?;
        let import_res = VoiceService::import_wav_file(&tmp_path, &sounds_dir);
        let _ = std::fs::remove_file(&tmp_path);
        let target = import_res.map_err(|e| format!("Ошибка импорта WAV: {e}"))?;
        let fname = target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("imported.wav")
            .to_string();
        let size_bytes = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
        let duration_sec = (size_bytes.saturating_sub(44) as f32 / 16_000.0).max(0.0);
        let item = WavFileDto {
            name: fname.clone(),
            meta: format!("8 кГц · 16-бит моно · {duration_sec:.1} с"),
            duration_sec,
            size_bytes,
        };
        let elapsed = t0.elapsed().as_millis() as u64;
        if let Ok(mut g) = inner.lock() {
            g.activity.record(
                "INFO",
                "Voice",
                "",
                "",
                &format!("Импортирован WAV (8 кГц моно): {fname}"),
                Some(elapsed),
                None,
            );
        }
        Ok(ApiResult::ok(item, format!("Импортирован: {fname}"), elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub fn call_wav_play(
    state: State<'_, AppState>,
    name: String,
    volume: Option<u8>,
) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    let (sounds_dir, out_dev) = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        (g.storage.sounds_dir(), g.voice.current_output_device())
    };
    let vol = volume.unwrap_or(85).min(100);
    VoiceService::play_wav_on_speaker(&sounds_dir, &name, vol, &out_dev)
        .map_err(|e| format!("Ошибка воспроизведения {name}: {e}"))?;
    let elapsed = t0.elapsed().as_millis() as u64;
    if let Ok(mut g) = state.inner.lock() {
        g.activity.record(
            "INFO",
            "Voice",
            "",
            "",
            &format!("Прослушивание WAV: {name} (громкость {vol}%)"),
            Some(elapsed),
            None,
        );
    }
    Ok(ApiResult::ok(true, format!("Прослушивание: {name}"), elapsed))
}

#[tauri::command]
pub fn call_wav_inject(
    state: State<'_, AppState>,
    name: String,
) -> Result<ApiResult<usize>, String> {
    let t0 = Instant::now();
    let (sounds_dir, voice) = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        (g.storage.sounds_dir(), g.voice.clone())
    };
    let queued = voice
        .queue_wav_phrase(&sounds_dir, &name)
        .map_err(|e| format!("Ошибка отправки WAV в линию: {e}"))?;
    let elapsed = t0.elapsed().as_millis() as u64;
    if let Ok(mut g) = state.inner.lock() {
        g.activity.record(
            "INFO",
            "Voice",
            "",
            "",
            &format!("WAV в линию: {name} ({queued} байт PCM)"),
            Some(elapsed),
            None,
        );
    }
    Ok(ApiResult::ok(
        queued,
        format!("В линию поставлен WAV: {name}"),
        elapsed,
    ))
}

fn parse_voice_talk_progress(msg: &str) -> Option<(u32, u32)> {
    let (_, tail) = msg.split_once("разговор ")?;
    let (el_s, rest) = tail.split_once('/')?;
    let tot_s = rest.split('с').next()?;
    let el = el_s.trim().parse::<u32>().ok()?;
    let tot = tot_s.trim().parse::<u32>().ok()?;
    Some((el, tot))
}

fn fmt_voice_mm_ss(sec: u32) -> String {
    format!("{}:{:02}", sec / 60, sec % 60)
}

#[tauri::command]
pub async fn call_run_voice_preset(
    app: AppHandle,
    state: State<'_, AppState>,
    number: String,
    duration_sec: u32,
    timeline_spec: String,
    step_id: Option<String>,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let num = number.trim().to_string();
    if num.is_empty() {
        return Err("Введите номер для голосового вызова".into());
    }
    let dur = duration_sec.clamp(1, MAX_VOICE_CALL_SEC);
    let timeline = parse_call_timeline_spec(&timeline_spec);

    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();
    let port_locks = state.port_locks.clone();
    let stop_flag = state.scenario_stop_flag.clone();
    stop_flag.store(false, Ordering::SeqCst);

    let app_exec = app.clone();
    let step_id_exec = step_id.clone();

    let res = tauri::async_runtime::spawn_blocking(move || -> Result<ApiResult<String>, String> {
        let emit_step = |modem_id: &str, pct: u8, st: &str, cmd: &str, result: &str| {
            let ev = ScenarioProgressEventDto {
                modem_id: modem_id.to_string(),
                pct,
                text: result.to_string(),
                step_id: step_id_exec.clone(),
                step_status: step_id_exec.as_ref().map(|_| st.to_string()),
                step_command: step_id_exec.as_ref().map(|_| cmd.to_string()),
                step_result: step_id_exec.as_ref().map(|_| result.to_string()),
            };
            let _ = app_exec.emit("asrx://scenario-progress", &ev);
        };

        let _com_guard = match acquire_com_lock(
            &com_mutex,
            &com_owner,
            "call_run_voice_preset",
            Duration::from_secs(12),
        ) {
            Ok(g) => g,
            Err(e) => {
                emit_step("", 0, "error", &format!("ATD{num};"), &e);
                return Err(e);
            }
        };
        let (modem_snap, baud, sounds_dir, voice, db, vad_opts) = {
            let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            let active = g
                .modems
                .iter()
                .find(|m| m.id == g.active_modem_id)
                .cloned()
                .ok_or_else(|| "Нет активного модема для голосового вызова".to_string())?;
            let vad_opts = VoiceCallOptions {
                vad_threshold: g.settings.vad_rms_threshold.clamp(80, 5000),
                default_vad_max_wait_sec: g.settings.vad_max_wait_sec.clamp(5, 300),
                mute_mic_during_call: g.settings.mute_mic_in_scenario,
                delayed_balance_sms_wait_sec: g.settings.delayed_balance_sms_wait_sec.min(600),
                balance_cusd_reset_before: g.settings.balance_cusd_reset_before,
                balance_ussd_retry_sec: g.settings.balance_ussd_retry_sec.min(60),
                balance_post_call_cooldown_sec: g.settings.balance_post_call_cooldown_sec.min(60),
            };
            (
                dto_to_modem_snapshot(&active),
                g.settings.baud_rate.max(9600),
                g.storage.sounds_dir(),
                g.voice.clone(),
                g.db.clone(),
                vad_opts,
            )
        };
        if modem_snap.port_at.is_empty() || modem_snap.port_at == "—" {
            let msg = "Нет активного COM-порта для голосового вызова".to_string();
            emit_step(&modem_snap.modem_id, 0, "error", &format!("ATD{num};"), &msg);
            return Err(msg);
        }
        let _pg = match port_locks.acquire(
            &modem_snap.port_at,
            "call_run_voice_preset",
            Duration::from_secs(10),
        ) {
            Ok(pg) => pg,
            Err(e) => {
                emit_step(&modem_snap.modem_id, 0, "error", &format!("ATD{num};"), &e);
                return Err(e);
            }
        };
        let mut session = match SerialSession::open(&modem_snap.port_at, baud) {
            Ok(s) => s,
            Err(e) => {
                let msg = format!("Ошибка открытия {}: {e}", modem_snap.port_at);
                emit_step(&modem_snap.modem_id, 0, "error", &format!("ATD{num};"), &msg);
                return Err(msg);
            }
        };

        emit_step(
            &modem_snap.modem_id,
            5,
            "running",
            &format!("ATD{num}; (дозвон)"),
            &format!("Дозвон на {num}..."),
        );

        let port_for_log = modem_snap.port_at.clone();
        let modem_id_cb = modem_snap.modem_id.clone();
        let num_cb = num.clone();
        let mut on_status = |msg: &str| {
            let is_wav_err = msg.contains("ошибка WAV") || msg.contains("ошибка VAD WAV");
            let is_warn = is_wav_err || msg.starts_with("WARN:");
            if let Ok(mut g) = inner.lock() {
                g.activity.record(
                    if is_warn { "WARN" } else { "INFO" },
                    "VoicePreset",
                    &port_for_log,
                    "",
                    msg,
                    None,
                    None,
                );
            }
            let (pct, cmd_live) = if let Some((el, tot)) = parse_voice_talk_progress(msg) {
                let frac = ((el as f32 / tot.max(1) as f32) * 70.0).clamp(5.0, 75.0) as u8;
                (
                    15 + frac,
                    format!(
                        "ATD{num_cb}; · разг. {} / {}",
                        fmt_voice_mm_ss(el),
                        fmt_voice_mm_ss(tot)
                    ),
                )
            } else if msg.contains("Ожидание SMS") || msg.contains("Проверка SMS") {
                (90, format!("ATD{num_cb}; · ожидание SMS"))
            } else {
                (15, format!("ATD{num_cb};"))
            };
            emit_step(&modem_id_cb, pct, "running", &cmd_live, msg);
        };

        let outcome = match execute_voice_call_with_opts(
            &mut session,
            &modem_snap,
            &num,
            dur,
            &timeline,
            baud,
            &sounds_dir,
            &voice,
            &db,
            &stop_flag,
            &vad_opts,
            &mut on_status,
        ) {
            Ok(o) => o,
            Err(e) => {
                let msg = format!("Ошибка голосового пресета {num}: {e}");
                emit_step(&modem_snap.modem_id, 0, "error", &format!("ATD{num};"), &msg);
                return Err(msg);
            }
        };

        let elapsed = t0.elapsed().as_millis() as u64;
        let final_status = if outcome.stopped_by_user
            || outcome.wav_errors > 0
            || !outcome.answered
            || (outcome.used_fallback && outcome.sms_confirmed.is_none())
        {
            "warn"
        } else {
            "ok"
        };
        let final_cmd = format!(
            "ATD{num}; · разг. {}",
            fmt_voice_mm_ss(outcome.total_talk_sec)
        );
        emit_step(
            &modem_snap.modem_id,
            if outcome.stopped_by_user { 0 } else { 100 },
            final_status,
            &final_cmd,
            &outcome.summary,
        );

        if let Ok(mut g) = inner.lock() {
            let detail = if outcome.events.is_empty() {
                outcome.summary.clone()
            } else {
                format!("{} | шаги: {}", outcome.summary, outcome.events.join(" ; "))
            };
            g.activity.record(
                if outcome.stopped_by_user
                    || outcome.wav_errors > 0
                    || (outcome.used_fallback && outcome.sms_confirmed.is_none())
                {
                    "WARN"
                } else {
                    "TX"
                },
                "VoicePreset",
                &port_for_log,
                "",
                &detail,
                Some(elapsed),
                None,
            );
        }
        Ok(ApiResult::ok(
            outcome.summary.clone(),
            outcome.summary,
            elapsed,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))??;

    let _ = app.emit("asrx://state-sync-requested", ());
    Ok(res)
}
