use crate::com_guard::acquire_com_lock;
use crate::core_bridge::call_record_to_dto;
use crate::dto::{ApiResult, CallHistoryDto, WavFileDto};
use crate::state::{AppInnerState, AppState};
use chrono::Local;
use huawei_e173_studio::core::serial_session::SerialSession;
use huawei_e173_studio::core::voice_service::VoiceService;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::State;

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

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "voice_cmd", Duration::from_secs(8))?;
        let (port, voice_port, baud, imei, label) = active_call_ctx_inner(&inner)?;
        if port.is_empty() {
            return Err("Нет активного COM-порта для вызова".into());
        }
        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
        let _ = s.send_at(&format!("ATD{num};"), Duration::from_secs(3));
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
pub async fn call_hangup(state: State<'_, AppState>) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "voice_cmd", Duration::from_secs(8))?;
        let (port, _, baud, _, _) = active_call_ctx_inner(&inner)?;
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
        g.activity
            .record("TX", "Voice", &port, "", "AT+CHUP", Some(elapsed), None);
        Ok(ApiResult::ok("OK".into(), "Вызов завершён (AT+CHUP)", elapsed))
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

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "voice_cmd", Duration::from_secs(8))?;
        let (port, _, baud, _, _) = active_call_ctx_inner(&inner)?;
        if port.is_empty() {
            return Err("Нет активного COM-порта".into());
        }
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

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "voice_cmd", Duration::from_secs(8))?;
        let (port, _, baud, _, _) = active_call_ctx_inner(&inner)?;
        if port.is_empty() {
            return Err("Нет активного COM-порта".into());
        }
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
