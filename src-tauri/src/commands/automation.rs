use crate::dto::{ApiResult, AutomationConfigDto, SchedulerConfigDto};
use crate::state::{save_settings_checked, AppInnerState, AppState};
use huawei_e173_studio::core::secrets::{protect_secret, unprotect_secret, SecretMode};
use serde_json::json;
use std::time::{Duration, Instant};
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
            "Правила пересылки сохранены (enabled={}, tg={}, webhook={}, token=***)",
            out.enabled, out.telegram_enabled, out.webhook_enabled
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

#[derive(Clone)]
pub struct AutomationDispatchPayload {
    pub tg_url: Option<(String, String)>,
    pub webhook_url: Option<String>,
    pub kind: String,
    pub sender: String,
    pub body: String,
}

fn prepare_dispatch(
    g: &AppInnerState,
    kind: &str,
    sender: &str,
    body: &str,
    ignore_enabled_flag: bool,
) -> Option<AutomationDispatchPayload> {
    let cfg = read_automation_config(g);
    if !ignore_enabled_flag {
        if !cfg.enabled {
            return None;
        }
        if kind == "sms" && !cfg.forward_sms {
            return None;
        }
        if kind == "call" && !cfg.forward_missed_call {
            return None;
        }
        if !cfg.sender_filter.trim().is_empty() {
            let s_lc = sender.to_ascii_lowercase();
            let matched = cfg
                .sender_filter
                .split(',')
                .map(|p| p.trim().to_ascii_lowercase())
                .filter(|p| !p.is_empty())
                .any(|p| s_lc.contains(&p));
            if !matched {
                return None;
            }
        }
    }

    let tg_url = if cfg.telegram_enabled && !cfg.telegram_chat_id.is_empty() {
        let raw_obf = g
            .settings
            .extra
            .get("automationRules")
            .and_then(|v| v.get("telegramBotTokenObf"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if !raw_obf.is_empty() {
            unprotect_secret(raw_obf, g.master_password.as_deref())
                .ok()
                .filter(|t| !t.trim().is_empty())
                .map(|tok| (tok, cfg.telegram_chat_id.clone()))
        } else {
            None
        }
    } else {
        None
    };

    let webhook_url = if cfg.webhook_enabled && !cfg.webhook_url.is_empty() {
        Some(cfg.webhook_url)
    } else {
        None
    };

    if tg_url.is_none() && webhook_url.is_none() {
        return None;
    }
    Some(AutomationDispatchPayload {
        tg_url,
        webhook_url,
        kind: kind.to_string(),
        sender: sender.to_string(),
        body: body.to_string(),
    })
}

async fn send_payload(p: AutomationDispatchPayload) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    let mut notes = Vec::new();
    let mut errs = Vec::new();

    if let Some((token, chat_id)) = p.tg_url {
        let url = format!("https://api.telegram.org/bot{token}/sendMessage");
        let text = if p.kind == "sms" {
            format!("SMS от {}:\n{}", p.sender, p.body)
        } else if p.kind == "test" {
            format!("Huawei E173 Studio — тест пересылки: {}", p.body)
        } else {
            format!("Входящий / пропущенный вызов: {}", p.sender)
        };
        match client
            .post(&url)
            .json(&json!({ "chat_id": chat_id, "text": text }))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => notes.push("Telegram OK".to_string()),
            Ok(r) => errs.push(format!("Telegram HTTP {}", r.status().as_u16())),
            Err(e) => errs.push(format!(
                "Telegram err: {}",
                if e.is_timeout() {
                    "таймаут запроса (token=***)"
                } else if e.is_connect() {
                    "ошибка соединения (token=***)"
                } else {
                    "сбой отправки (token=***)"
                }
            )),
        }
    }

    if let Some(url) = p.webhook_url {
        let payload = json!({
            "source": "HuaweiE173Studio",
            "kind": p.kind,
            "sender": p.sender,
            "body": p.body,
            "timestamp": chrono::Local::now().to_rfc3339(),
        });
        match client.post(&url).json(&payload).send().await {
            Ok(r) if r.status().is_success() => notes.push("Webhook OK".to_string()),
            Ok(r) => errs.push(format!("Webhook HTTP {}", r.status().as_u16())),
            Err(e) => errs.push(format!("Webhook err: {e}")),
        }
    }

    if !errs.is_empty() {
        return Err(errs.join("; "));
    }
    Ok(notes.join(", "))
}

pub fn dispatch_automation_async(st: &AppState, kind: &str, sender: &str, body: &str) {
    let payload_opt = st
        .inner
        .lock()
        .ok()
        .and_then(|g| prepare_dispatch(&g, kind, sender, body, false));
    let Some(payload) = payload_opt else {
        return;
    };
    let inner = st.inner.clone();
    let Ok(rt) = st.runtime() else {
        return;
    };
    let k = kind.to_string();
    rt.spawn(async move {
        let res = send_payload(payload).await;
        if let Ok(mut g) = inner.lock() {
            match res {
                Ok(note) => {
                    g.activity.record(
                        "INFO",
                        "Automation",
                        "",
                        "",
                        &format!("Пересылка ({k}): {note}"),
                        None,
                        None,
                    );
                }
                Err(err) => {
                    g.activity.record(
                        "WARN",
                        "Automation",
                        "",
                        "",
                        &format!("Ошибка пересылки ({k}): {err}"),
                        None,
                        Some("AUTO_FWD_ERR".into()),
                    );
                }
            }
        }
    });
}

#[tauri::command]
pub async fn automation_test_send(state: State<'_, AppState>) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let payload = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        prepare_dispatch(&g, "test", "HuaweiE173", "Связь работает", true)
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
