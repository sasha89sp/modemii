use crate::automation_outbox::{
    detect_telegram_chat_id, dispatch_single_async, prepare_dispatch, send_payload,
};
use crate::dto::{ApiResult, AutomationConfigDto, SchedulerConfigDto};
use crate::state::{save_settings_checked, AppInnerState, AppState};
use huawei_e173_studio::core::secrets::{protect_secret, unprotect_secret, SecretMode};
use serde_json::json;
use std::time::Instant;
use tauri::State;

pub fn read_automation_config(g: &AppInnerState) -> AutomationConfigDto {
    let obj = g.settings.extra.get("automationRules");
    let get_b = |k: &str, def: bool| obj.and_then(|v| v.get(k)).and_then(|v| v.as_bool()).unwrap_or(def);
    let get_s = |k: &str| {
        obj.and_then(|v| v.get(k))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let mode = get_s("smsForwardMode");
    let sms_forward_mode = if mode == "all_unread" {
        "all_unread".to_string()
    } else {
        "new_only".to_string()
    };
    AutomationConfigDto {
        enabled: get_b("enabled", false),
        forward_sms: get_b("forwardSms", true),
        forward_missed_call: get_b("forwardMissedCall", true),
        telegram_enabled: get_b("telegramEnabled", false),
        telegram_chat_id: get_s("telegramChatId"),
        has_telegram_token: !get_s("telegramBotTokenObf").is_empty(),
        webhook_enabled: get_b("webhookEnabled", false),
        webhook_url: get_s("webhookUrl"),
        sender_filter: get_s("senderFilter"),
        sms_forward_mode,
        gateway_use_proxy_fallback: get_b("gatewayUseProxyFallback", true),
    }
}

pub fn read_scheduler_config(g: &AppInnerState) -> SchedulerConfigDto {
    let obj = g.settings.extra.get("schedulerConfig");
    let get_b = |k: &str, def: bool| obj.and_then(|v| v.get(k)).and_then(|v| v.as_bool()).unwrap_or(def);
    let get_s = |k: &str, def: &str| {
        obj.and_then(|v| v.get(k))
            .and_then(|v| v.as_str())
            .unwrap_or(def)
            .to_string()
    };
    SchedulerConfigDto {
        enabled: get_b("enabled", false),
        time_hhmm: get_s("timeHhmm", "09:00"),
        scenario_name: get_s("scenarioName", ""),
        run_on_all_modems: get_b("runOnAllModems", false),
        last_run_date: get_s("lastRunDate", ""),
    }
}

#[tauri::command]
pub fn automation_get_config(
    state: State<'_, AppState>,
) -> Result<ApiResult<(AutomationConfigDto, SchedulerConfigDto)>, String> {
    let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    Ok(ApiResult::ok(
        (read_automation_config(&g), read_scheduler_config(&g)),
        "OK",
        0,
    ))
}

#[tauri::command]
pub fn automation_save_config(
    state: State<'_, AppState>,
    config: AutomationConfigDto,
    telegram_token: Option<String>,
) -> Result<ApiResult<AutomationConfigDto>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let existing_token_obf = g
        .settings
        .extra
        .get("automationRules")
        .and_then(|v| v.get("telegramBotTokenObf"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let next_token_obf = match telegram_token {
        Some(raw) if !raw.trim().is_empty() => {
            let mode = SecretMode::from_str_mode(&g.settings.secret_mode);
            let mp = g.master_password.clone();
            protect_secret(raw.trim(), mode, mp.as_deref())
                .map_err(|e| format!("Ошибка шифрования Telegram-токена: {e}"))?
        }
        Some(_) => String::new(),
        None => existing_token_obf,
    };

    let mut clean_webhook = config.webhook_url.trim().to_string();
    if !clean_webhook.is_empty()
        && !clean_webhook.starts_with("https://")
        && !clean_webhook.starts_with("http://")
    {
        return Err("Webhook URL должен начинаться с https:// или http://".into());
    }
    if clean_webhook.len() > 512 {
        clean_webhook.truncate(512);
    }

    let clean_mode = if config.sms_forward_mode == "all_unread" {
        "all_unread"
    } else {
        "new_only"
    };

    g.settings.extra.insert(
        "automationRules".into(),
        json!({
            "enabled": config.enabled,
            "forwardSms": config.forward_sms,
            "forwardMissedCall": config.forward_missed_call,
            "telegramEnabled": config.telegram_enabled,
            "telegramChatId": config.telegram_chat_id.trim(),
            "telegramBotTokenObf": next_token_obf,
            "webhookEnabled": config.webhook_enabled,
            "webhookUrl": clean_webhook,
            "senderFilter": config.sender_filter.trim(),
            "smsForwardMode": clean_mode,
            "gatewayUseProxyFallback": config.gateway_use_proxy_fallback,
        }),
    );
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    save_settings_checked(&g.storage, &g.settings)?;
    let out = read_automation_config(&g);
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity.record(
        "INFO",
        "Automation",
        "",
        "",
        &format!(
            "Правила пересылки сохранены (enabled={}, tg={}, mode={}, proxy={}, webhook={}, token=***)",
            out.enabled, out.telegram_enabled, out.sms_forward_mode, out.gateway_use_proxy_fallback, out.webhook_enabled
        ),
        Some(elapsed),
        None,
    );
    Ok(ApiResult::ok(out, "Правила автопересылки сохранены", elapsed))
}

#[tauri::command]
pub fn scheduler_save_config(
    state: State<'_, AppState>,
    config: SchedulerConfigDto,
) -> Result<ApiResult<SchedulerConfigDto>, String> {
    let t0 = Instant::now();
    let hhmm = config.time_hhmm.trim();
    let valid_time = hhmm.len() == 5
        && hhmm.as_bytes()[2] == b':'
        && hhmm[0..2].parse::<u32>().map(|h| h < 24).unwrap_or(false)
        && hhmm[3..5].parse::<u32>().map(|m| m < 60).unwrap_or(false);
    if !valid_time {
        return Err("Время должно быть в формате ЧЧ:ММ (например 09:00)".into());
    }
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let prev_date = read_scheduler_config(&g).last_run_date;
    g.settings.extra.insert(
        "schedulerConfig".into(),
        json!({
            "enabled": config.enabled,
            "timeHhmm": hhmm,
            "scenarioName": config.scenario_name.trim(),
            "runOnAllModems": config.run_on_all_modems,
            "lastRunDate": prev_date,
        }),
    );
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    save_settings_checked(&g.storage, &g.settings)?;
    let out = read_scheduler_config(&g);
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity.record(
        "INFO",
        "Scheduler",
        "",
        "",
        &format!(
            "Планировщик сохранён (enabled={}, время={}, сценарий=«{}», все_модемы={})",
            out.enabled, out.time_hhmm, out.scenario_name, out.run_on_all_modems
        ),
        Some(elapsed),
        None,
    );
    Ok(ApiResult::ok(out, "Расписание сценария сохранено", elapsed))
}

#[allow(dead_code)]
pub fn dispatch_automation_async(st: &AppState, kind: &str, sender: &str, body: &str) {
    dispatch_single_async(st, kind, "", sender, body);
}

#[tauri::command]
pub async fn automation_test_send(state: State<'_, AppState>) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let payload = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        prepare_dispatch(&g, "test", "", "HuaweiE173", "Связь работает", true)
            .ok_or_else(|| "Включите и заполните Telegram Bot или Webhook URL".to_string())?
    };
    let note = send_payload(payload).await?;
    let elapsed = t0.elapsed().as_millis() as u64;
    if let Ok(mut g) = state.inner.lock() {
        g.activity.record(
            "INFO",
            "Automation",
            "",
            "",
            &format!("Тест пересылки: {note}"),
            Some(elapsed),
            None,
        );
    }
    Ok(ApiResult::ok(note.clone(), format!("Тест успешен: {note}"), elapsed))
}

#[tauri::command]
pub async fn automation_detect_telegram_chat_id(
    state: State<'_, AppState>,
    telegram_token: Option<String>,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let (token, use_proxy) = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        let cfg = read_automation_config(&g);
        let entered = telegram_token.unwrap_or_default().trim().to_string();
        let tok = if !entered.is_empty() {
            entered
        } else {
            let raw_obf = g
                .settings
                .extra
                .get("automationRules")
                .and_then(|v| v.get("telegramBotTokenObf"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if raw_obf.is_empty() {
                String::new()
            } else {
                unprotect_secret(raw_obf, g.master_password.as_deref()).unwrap_or_default()
            }
        };
        if tok.trim().is_empty() {
            return Err("Сначала введите токен Telegram-бота (Bot Token)".into());
        }
        (tok, cfg.gateway_use_proxy_fallback)
    };

    let (chat_id, label) = detect_telegram_chat_id(&token, use_proxy).await?;
    let elapsed = t0.elapsed().as_millis() as u64;
    if let Ok(mut g) = state.inner.lock() {
        g.activity.record(
            "INFO",
            "Automation",
            "",
            "",
            &format!("Автопоиск Telegram Chat ID: {chat_id} ({label}, token=***)"),
            Some(elapsed),
            None,
        );
    }
    Ok(ApiResult::ok(
        chat_id.clone(),
        format!("Найден Chat ID: {chat_id} ({label})"),
        elapsed,
    ))
}

#[tauri::command]
pub fn sms_forward_get_config(
    state: State<'_, AppState>,
) -> Result<ApiResult<crate::dto::DesktopForwardConfigDto>, String> {
    let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    Ok(ApiResult::ok(
        crate::sms_forwarder::read_desktop_forward_config(&g),
        "OK",
        0,
    ))
}

#[tauri::command]
pub fn sms_forward_save_config(
    state: State<'_, AppState>,
    config: crate::dto::DesktopForwardConfigDto,
) -> Result<ApiResult<crate::dto::DesktopForwardConfigDto>, String> {
    let t0 = Instant::now();
    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let out = crate::sms_forwarder::save_desktop_forward_config(&mut g, config)?;
    let elapsed = t0.elapsed().as_millis() as u64;
    g.activity.record(
        "INFO",
        "DesktopForward",
        "",
        "",
        &format!(
            "Настройки автопересылки сохранены (enabled={}, mode={}, content={}, auto_send={}, delay={}мс)",
            out.enabled, out.mode, out.content_mode, out.auto_send, out.delay_ms
        ),
        Some(elapsed),
        None,
    );
    Ok(ApiResult::ok(
        out,
        "Настройки автопересылки (буфер / Telegram / окно) сохранены",
        elapsed,
    ))
}

#[tauri::command]
pub fn sms_forward_test(
    state: State<'_, AppState>,
    config: Option<crate::dto::DesktopForwardConfigDto>,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let msg = crate::sms_forwarder::enqueue_test_message(&g, config)?;
    let elapsed = t0.elapsed().as_millis() as u64;
    Ok(ApiResult::ok(msg.clone(), msg, elapsed))
}
