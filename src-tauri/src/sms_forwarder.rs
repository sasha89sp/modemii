//! Asynchronous FIFO SMS forwarder for Clipboard, Telegram Desktop (`tg://`), and App/Firefox windows.

use crate::core_bridge::OffloadedSmsItem;
use crate::dto::DesktopForwardConfigDto;
use crate::state::{save_settings_checked, AppInnerState, AppState};
use huawei_e173_studio::core::db::Database;
use huawei_e173_studio::core::sms_format::{
    format_sms_forward_text, sender_matches_filter, DEFAULT_FORWARD_TEMPLATE,
};
use huawei_e173_studio::platform::{execute_desktop_forward, DesktopForwardRequest};
use serde_json::json;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::Manager;
use tokio::sync::mpsc;

const FORWARD_CHANNEL_KEY: &str = "desktop_forward";
const QUEUE_SPACING_MS: u64 = 1000;

struct ForwardJob {
    sms_id: i64,
    modem_tag: String,
    sender: String,
    body: String,
    cfg: DesktopForwardConfigDto,
    is_test: bool,
}

static FORWARD_TX: OnceLock<mpsc::UnboundedSender<ForwardJob>> = OnceLock::new();
static LAST_STATUS: OnceLock<Mutex<String>> = OnceLock::new();

fn last_status_slot() -> &'static Mutex<String> {
    LAST_STATUS.get_or_init(|| Mutex::new(String::new()))
}

fn set_last_status(msg: String) {
    if let Ok(mut s) = last_status_slot().lock() {
        *s = msg;
    }
}

pub fn get_last_status() -> String {
    last_status_slot()
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

pub fn read_desktop_forward_config(g: &AppInnerState) -> DesktopForwardConfigDto {
    let obj = g.settings.extra.get("desktopSmsForward");
    let get_b = |k: &str, def: bool| {
        obj.and_then(|v| v.get(k))
            .and_then(|v| v.as_bool())
            .unwrap_or(def)
    };
    let get_s = |k: &str, def: &str| {
        obj.and_then(|v| v.get(k))
            .and_then(|v| v.as_str())
            .unwrap_or(def)
            .to_string()
    };
    let get_u = |k: &str, def: u64| {
        obj.and_then(|v| v.get(k))
            .and_then(|v| v.as_u64())
            .unwrap_or(def)
    };

    let mode_raw = get_s("mode", "telegram_deeplink");
    let mode = match mode_raw.as_str() {
        "clipboard_only" | "telegram_deeplink" | "window_match" => mode_raw,
        _ => "telegram_deeplink".to_string(),
    };
    let content_raw = get_s("contentMode", "full_text");
    let content_mode = if content_raw == "otp_only" {
        "otp_only".to_string()
    } else {
        "full_text".to_string()
    };
    let filter_raw = get_s("senderFilterMode", "ignore");
    let sender_filter_mode = if filter_raw == "only" {
        "only".to_string()
    } else {
        "ignore".to_string()
    };

    DesktopForwardConfigDto {
        enabled: get_b("enabled", false),
        mode,
        target: get_s("target", ""),
        exe_filter: get_s("exeFilter", "Telegram.exe"),
        title_filter: get_s("titleFilter", ""),
        browser_tab_index: get_u("browserTabIndex", 0).min(8) as u8,
        auto_send: get_b("autoSend", false),
        template: get_s("template", DEFAULT_FORWARD_TEMPLATE),
        content_mode,
        sender_filter_mode,
        sender_filter_list: get_s("senderFilterList", ""),
        delay_ms: (get_u("delayMs", 600) as u32).clamp(100, 5000),
        last_status: get_last_status(),
    }
}

pub fn save_desktop_forward_config(
    g: &mut AppInnerState,
    cfg: DesktopForwardConfigDto,
) -> Result<DesktopForwardConfigDto, String> {
    let mode = match cfg.mode.as_str() {
        "clipboard_only" | "telegram_deeplink" | "window_match" => cfg.mode.as_str(),
        _ => "telegram_deeplink",
    };
    let content_mode = if cfg.content_mode == "otp_only" {
        "otp_only"
    } else {
        "full_text"
    };
    let sender_filter_mode = if cfg.sender_filter_mode == "only" {
        "only"
    } else {
        "ignore"
    };
    let template = if cfg.template.trim().is_empty() {
        DEFAULT_FORWARD_TEMPLATE.to_string()
    } else {
        cfg.template.trim().chars().take(256).collect()
    };
    let delay_ms = cfg.delay_ms.clamp(100, 5000);
    let browser_tab_index = cfg.browser_tab_index.min(8);

    g.settings.extra.insert(
        "desktopSmsForward".to_string(),
        json!({
            "enabled": cfg.enabled,
            "mode": mode,
            "target": cfg.target.trim(),
            "exeFilter": cfg.exe_filter.trim(),
            "titleFilter": cfg.title_filter.trim(),
            "browserTabIndex": browser_tab_index,
            "autoSend": cfg.auto_send,
            "template": template,
            "contentMode": content_mode,
            "senderFilterMode": sender_filter_mode,
            "senderFilterList": cfg.sender_filter_list.trim(),
            "delayMs": delay_ms,
        }),
    );
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    save_settings_checked(&g.storage, &g.settings)?;
    Ok(read_desktop_forward_config(g))
}

fn target_summary(cfg: &DesktopForwardConfigDto) -> String {
    match cfg.mode.as_str() {
        "clipboard_only" => "clipboard".to_string(),
        "telegram_deeplink" => format!("tg:{}", cfg.target.trim()),
        "window_match" => {
            if cfg.browser_tab_index > 0 {
                format!(
                    "{}[tab={}]:{}",
                    cfg.exe_filter.trim(),
                    cfg.browser_tab_index,
                    cfg.title_filter.trim()
                )
            } else {
                format!("{}:{}", cfg.exe_filter.trim(), cfg.title_filter.trim())
            }
        }
        _ => cfg.mode.clone(),
    }
}

fn safe_target_for_log(cfg: &DesktopForwardConfigDto) -> String {
    match cfg.mode.as_str() {
        "clipboard_only" => "clipboard".to_string(),
        "telegram_deeplink" => {
            if cfg.target.trim().is_empty() {
                "tg:(empty)".to_string()
            } else {
                "tg:(set)".to_string()
            }
        }
        "window_match" => {
            if cfg.browser_tab_index > 0 {
                format!(
                    "{}[tab={}]:{}",
                    cfg.exe_filter.trim(),
                    cfg.browser_tab_index,
                    cfg.title_filter.trim()
                )
            } else {
                format!("{}:{}", cfg.exe_filter.trim(), cfg.title_filter.trim())
            }
        }
        _ => cfg.mode.clone(),
    }
}

fn record_activity(
    app: &tauri::AppHandle,
    level: &str,
    msg: &str,
    elapsed_ms: u64,
    err_code: Option<&str>,
) {
    if let Some(st) = app.try_state::<AppState>() {
        if let Ok(mut g) = st.inner.lock() {
            g.activity.record(
                level,
                "DesktopForward",
                "",
                "",
                msg,
                Some(elapsed_ms),
                err_code.map(|s| s.to_string()),
            );
        }
    }
}

fn db_from_app(app: &tauri::AppHandle) -> Option<Arc<Database>> {
    let st = app.try_state::<AppState>()?;
    let g = st.inner.lock().ok()?;
    Some(g.db.clone())
}

/// Starts the single asynchronous FIFO worker for desktop SMS forwarding.
pub fn init_worker(app: tauri::AppHandle) {
    let _ = FORWARD_TX.get_or_init(|| {
        let (tx, mut rx) = mpsc::unbounded_channel::<ForwardJob>();
        tauri::async_runtime::spawn(async move {
            while let Some(job) = rx.recv().await {
                let t0 = Instant::now();
                let target_lbl = target_summary(&job.cfg);
                let safe_target = safe_target_for_log(&job.cfg);
                let db_opt = db_from_app(&app);

                if !job.is_test && job.sms_id > 0 {
                    if let Some(ref db) = db_opt {
                        if db.is_sms_forwarded(job.sms_id, FORWARD_CHANNEL_KEY) {
                            let ms = t0.elapsed().as_millis() as u64;
                            record_activity(
                                &app,
                                "DIAG",
                                &format!(
                                    "SMS #{} пропущена как дубль (target={safe_target}, content={}, auto_send={})",
                                    job.sms_id, job.cfg.content_mode, job.cfg.auto_send
                                ),
                                ms,
                                None,
                            );
                            continue;
                        }
                    }
                }

                if !job.is_test
                    && !sender_matches_filter(
                        &job.sender,
                        &job.cfg.sender_filter_mode,
                        &job.cfg.sender_filter_list,
                    )
                {
                    if let Some(ref db) = db_opt {
                        let _ = db.record_sms_forward(
                            job.sms_id,
                            FORWARD_CHANNEL_KEY,
                            &target_lbl,
                            "skipped",
                        );
                    }
                    let ms = t0.elapsed().as_millis() as u64;
                    record_activity(
                        &app,
                        "INFO",
                        &format!(
                            "SMS #{} от «{}» пропущена фильтром (mode={}, target={safe_target}, content={}, auto_send={})",
                            job.sms_id, job.sender, job.cfg.sender_filter_mode, job.cfg.content_mode, job.cfg.auto_send
                        ),
                        ms,
                        None,
                    );
                    continue;
                }

                let text = format_sms_forward_text(
                    &job.cfg.template,
                    &job.modem_tag,
                    &job.sender,
                    &job.body,
                    &job.cfg.content_mode,
                );
                let req = DesktopForwardRequest {
                    mode: job.cfg.mode.clone(),
                    target: job.cfg.target.clone(),
                    exe_filter: job.cfg.exe_filter.clone(),
                    title_filter: job.cfg.title_filter.clone(),
                    browser_tab_index: job.cfg.browser_tab_index,
                    auto_send: job.cfg.auto_send,
                    delay_ms: job.cfg.delay_ms,
                    text,
                };

                let exec_res = tauri::async_runtime::spawn_blocking(move || {
                    execute_desktop_forward(&req)
                })
                .await;

                let elapsed_ms = t0.elapsed().as_millis() as u64;
                let now_str = chrono::Local::now().format("%H:%M:%S").to_string();
                match exec_res {
                    Ok(Ok(note)) => {
                        if !job.is_test && job.sms_id > 0 {
                            if let Some(ref db) = db_opt {
                                let _ = db.record_sms_forward(
                                    job.sms_id,
                                    FORWARD_CHANNEL_KEY,
                                    &target_lbl,
                                    "ok",
                                );
                            }
                        }
                        let prefix = if job.is_test { "Тест" } else { "SMS" };
                        let status_line = format!("{now_str} · OK: {note}");
                        set_last_status(status_line);
                        record_activity(
                            &app,
                            "TX",
                            &format!(
                                "{prefix} #{} ({}) → {note} [target={safe_target} content={} auto_send={}]",
                                job.sms_id, job.sender, job.cfg.content_mode, job.cfg.auto_send
                            ),
                            elapsed_ms,
                            None,
                        );
                    }
                    Ok(Err(e)) => {
                        if !job.is_test && job.sms_id > 0 {
                            if let Some(ref db) = db_opt {
                                let _ = db.record_sms_forward(
                                    job.sms_id,
                                    FORWARD_CHANNEL_KEY,
                                    &target_lbl,
                                    "err",
                                );
                            }
                        }
                        let err_msg = format!("{e:#}");
                        set_last_status(format!("{now_str} · Ошибка: {err_msg}"));
                        record_activity(
                            &app,
                            "ERR",
                            &format!(
                                "Ошибка пересылки SMS #{} ({}) [target={safe_target} content={} auto_send={}]: {err_msg}",
                                job.sms_id, job.sender, job.cfg.content_mode, job.cfg.auto_send
                            ),
                            elapsed_ms,
                            Some("SMS_FORWARD_ERR"),
                        );
                    }
                    Err(join_err) => {
                        let err_msg = format!("Ошибка потока: {join_err}");
                        set_last_status(format!("{now_str} · Ошибка: {err_msg}"));
                        record_activity(
                            &app,
                            "ERR",
                            &err_msg,
                            elapsed_ms,
                            Some("SMS_FORWARD_ERR"),
                        );
                    }
                }

                tokio::time::sleep(Duration::from_millis(QUEUE_SPACING_MS)).await;
            }
        });
        tx
    });
}

/// Enqueues newly persisted inbox SMS messages for desktop forwarding.
pub fn enqueue_sms_batch(
    st: &AppState,
    imei: &str,
    port: &str,
    items: &[OffloadedSmsItem],
) {
    if items.is_empty() {
        return;
    }
    let Some(tx) = FORWARD_TX.get() else {
        if let Ok(mut g) = st.inner.lock() {
            if read_desktop_forward_config(&g).enabled {
                g.activity.record(
                    "WARN",
                    "DesktopForward",
                    "",
                    port,
                    &format!(
                        "Очередь DesktopForward не инициализирована, пропущено {} SMS",
                        items.len()
                    ),
                    None,
                    Some("SMS_FWD_NOT_READY".into()),
                );
            }
        }
        return;
    };
    let (cfg, modem_tag) = match st.inner.lock() {
        Ok(g) => {
            let c = read_desktop_forward_config(&g);
            let lbl = g
                .settings
                .modem_labels
                .get(imei)
                .cloned()
                .unwrap_or_else(|| {
                    if !port.is_empty() {
                        port.to_string()
                    } else {
                        "Modem".to_string()
                    }
                });
            (c, lbl)
        }
        Err(_) => return,
    };
    if !cfg.enabled {
        return;
    }

    let mut skipped_no_id = 0usize;
    let mut send_errs = 0usize;
    let mut last_send_err = String::new();
    for item in items {
        let Some(sms_id) = item.sms_id else {
            skipped_no_id += 1;
            continue;
        };
        if let Err(e) = tx.send(ForwardJob {
            sms_id,
            modem_tag: modem_tag.clone(),
            sender: item.sender.clone(),
            body: item.body.clone(),
            cfg: cfg.clone(),
            is_test: false,
        }) {
            send_errs += 1;
            last_send_err = e.to_string();
        }
    }
    if skipped_no_id > 0 || send_errs > 0 {
        if let Ok(mut g) = st.inner.lock() {
            if skipped_no_id > 0 {
                g.activity.record(
                    "WARN",
                    "DesktopForward",
                    "",
                    port,
                    &format!(
                        "Пропущено {skipped_no_id} SMS без sms_id при постановке в очередь DesktopForward"
                    ),
                    None,
                    Some("SMS_FWD_NO_ID".into()),
                );
            }
            if send_errs > 0 {
                g.activity.record(
                    "ERR",
                    "DesktopForward",
                    "",
                    port,
                    &format!(
                        "Ошибка постановки {send_errs} SMS в очередь DesktopForward: {last_send_err}"
                    ),
                    None,
                    Some("SMS_FWD_ENQUEUE_ERR".into()),
                );
            }
        }
    }
}

/// Enqueues a synthetic test message using the currently saved desktop forward config.
pub fn enqueue_test_message(g: &AppInnerState, cfg_override: Option<DesktopForwardConfigDto>) -> Result<String, String> {
    let tx = FORWARD_TX
        .get()
        .ok_or_else(|| "Фоновая очередь пересылки ещё не запущена".to_string())?;
    let cfg = cfg_override.unwrap_or_else(|| read_desktop_forward_config(g));
    let target = target_summary(&cfg);
    tx.send(ForwardJob {
        sms_id: 0,
        modem_tag: "Тест".to_string(),
        sender: "HuaweiStudio".to_string(),
        body: "Проверка автопересылки SMS. Код подтверждения: 482910".to_string(),
        cfg,
        is_test: true,
    })
    .map_err(|e| format!("Не удалось поставить тест в очередь: {e}"))?;
    Ok(format!("Тестовое сообщение поставлено в очередь ({target})"))
}
