use crate::com_guard::acquire_com_lock;
use crate::core_bridge::contact_record_to_dto;
use crate::dto::{ApiResult, ContactDto};
use crate::state::{AppInnerState, AppState};
use chrono::Local;
use huawei_e173_studio::core::serial_session::SerialSession;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::State;

fn active_serial_info_inner(inner: &Arc<Mutex<AppInnerState>>) -> Result<(String, u32), String> {
    let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let port = g
        .modems
        .iter()
        .find(|m| m.id == g.active_modem_id)
        .map(|m| m.active_port.clone())
        .filter(|p| !p.is_empty())
        .or_else(|| {
            (!g.settings.preferred_at_port.trim().is_empty())
                .then(|| g.settings.preferred_at_port.trim().to_string())
        })
        .unwrap_or_default();
    Ok((port, g.settings.baud_rate.max(9600)))
}

#[tauri::command]
pub async fn contacts_add(
    state: State<'_, AppState>,
    name: String,
    phone: String,
    target: String,
) -> Result<ApiResult<ContactDto>, String> {
    let t0 = Instant::now();
    let n = name.trim().to_string();
    let p = phone.trim().to_string();
    if n.is_empty() || p.is_empty() {
        return Err("Введите имя и номер контакта".into());
    }
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "contacts_at_cmd", Duration::from_secs(10))?;
        let is_sim = target.eq_ignore_ascii_case("sim");
        let (port, baud) = active_serial_info_inner(&inner)?;
        if is_sim && !port.is_empty() {
            let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
            let _ = s.write_sim_contact(&n, &p);
        }

        let storage = if is_sim { "SIM" } else { "SQLite" };
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.db.upsert_contact_full(&n, &p, storage, None)
            .map_err(|e| format!("{e}"))?;
        let item = g
            .db
            .list_contacts()
            .ok()
            .and_then(|list| {
                list.into_iter()
                    .find(|c| c.number == p && c.storage.eq_ignore_ascii_case(storage))
            })
            .map(|r| contact_record_to_dto(&r))
            .unwrap_or_else(|| ContactDto {
                id: format!("c_{}", Local::now().timestamp_millis()),
                name: n.clone(),
                phone: p.clone(),
                source: storage.into(),
                slot: storage.into(),
            });
        let elapsed = t0.elapsed().as_millis() as u64;
        g.activity.record(
            "INFO",
            "Contacts",
            &port,
            "",
            &format!("Добавлен контакт {n} ({storage})"),
            Some(elapsed),
            None,
        );
        Ok(ApiResult::ok(item, "Контакт сохранён", elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn contacts_delete(
    state: State<'_, AppState>,
    id: String,
) -> Result<ApiResult<bool>, String> {
    let t0 = Instant::now();
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "contacts_at_cmd", Duration::from_secs(10))?;
        let (port, baud) = active_serial_info_inner(&inner)?;
        let sim_idx = {
            let g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
            id.parse::<i64>()
                .ok()
                .and_then(|num_id| g.db.get_contact(num_id))
                .and_then(|c| c.sim_index)
        };
        if let (Some(idx), false) = (sim_idx, port.is_empty()) {
            if let Ok(mut s) = SerialSession::open(&port, baud) {
                let _ = s.delete_sim_contact(idx);
            }
        }
        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        if let Ok(num_id) = id.parse::<i64>() {
            let _ = g.db.delete_contact(num_id);
        }
        let elapsed = t0.elapsed().as_millis() as u64;
        g.activity.record(
            "INFO",
            "Contacts",
            &port,
            "",
            &format!("Удалён контакт {id} (SIM+БД)"),
            Some(elapsed),
            None,
        );
        Ok(ApiResult::ok(true, "Контакт удалён", elapsed))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}

#[tauri::command]
pub async fn at_send_command(
    state: State<'_, AppState>,
    command: String,
) -> Result<ApiResult<Vec<String>>, String> {
    let t0 = Instant::now();
    let cmd = command.trim().to_string();
    if cmd.is_empty() {
        return Err("Введите AT-команду".into());
    }
    let inner = state.inner.clone();
    let com_mutex = state.com_mutex.clone();
    let com_owner = state.com_owner.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _com_guard = acquire_com_lock(&com_mutex, &com_owner, "contacts_at_cmd", Duration::from_secs(10))?;
        let (port, baud) = active_serial_info_inner(&inner)?;
        if port.is_empty() {
            return Err("Нет активного COM-порта для отправки AT-команды".into());
        }
        let mut s = SerialSession::open(&port, baud).map_err(|e| format!("{e}"))?;
        let raw = s
            .send_at(&cmd, Duration::from_secs(3))
            .map_err(|e| format!("{e}"))?;
        let lines: Vec<String> = raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(ToString::to_string)
            .collect();
        let elapsed = t0.elapsed();

        let mut g = inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.profiler.record("AT", elapsed, raw.contains("ERROR"));
        g.activity.record(
            "TX",
            "AT",
            &port,
            "",
            &cmd,
            Some(elapsed.as_millis() as u64),
            None,
        );
        if let Some(first) = lines.first() {
            let tag = if raw.contains("ERROR") { "ERR" } else { "RX" };
            g.activity.record(
                tag,
                "AT",
                &port,
                "",
                first,
                Some(elapsed.as_millis() as u64),
                None,
            );
        }
        Ok(ApiResult::ok(
            lines,
            format!("Выполнена AT-команда на {port}"),
            elapsed.as_millis() as u64,
        ))
    })
    .await
    .map_err(|e| format!("Ошибка потока: {e}"))?
}
