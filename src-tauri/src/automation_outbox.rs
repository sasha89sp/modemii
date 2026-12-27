use crate::core_bridge::AutoOffloadStats;
use crate::state::AppInnerState;
use crate::state::AppState;
use huawei_e173_studio::core::secrets::unprotect_secret;
use reqwest::{Client, Proxy, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::net::TcpStream;

const SOCKS_PORTS: [u16; 2] = [10808, 10809];
const MAX_OUTBOX_LEN: usize = 100;
const MAX_RETRY_ATTEMPTS: u32 = 12;

#[derive(Debug, Clone)]
pub struct ForwardSmsItem {
    pub modem_tag: String,
    pub sender: String,
    pub body: String,
}

#[derive(Clone)]
pub struct AutomationDispatchPayload {
    pub tg_url: Option<(String, String)>,
    pub webhook_url: Option<String>,
    pub use_proxy_fallback: bool,
    pub kind: String,
    pub modem_tag: String,
    pub sender: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistentOutboxItem {
    pub kind: String,
    pub modem_tag: String,
    pub sender: String,
    pub body: String,
    pub attempts: u32,
    pub enqueued_at: String,
}

#[derive(Clone)]
struct PendingOutboxItem {
    kind: String,
    modem_tag: String,
    sender: String,
    body: String,
    attempts: u32,
    next_retry_at: Instant,
    enqueued_at: String,
}

static OUTBOX_FILE_PATH: OnceLock<PathBuf> = OnceLock::new();

#[derive(Debug, Clone, Default)]
pub struct OutboxTelemetrySnapshot {
    pub pending: usize,
    pub sent_count: u64,
    pub retry_enqueued: u64,
    pub dropped_count: u64,
    pub flushing: bool,
    pub last_ok: Option<String>,
    pub last_err: Option<String>,
}

#[derive(Default)]
struct OutboxStats {
    sent_count: u64,
    retry_enqueued: u64,
    dropped_count: u64,
    last_ok: Option<String>,
    last_err: Option<String>,
}

static OUTBOX: OnceLock<Mutex<VecDeque<PendingOutboxItem>>> = OnceLock::new();
static OUTBOX_STATS: OnceLock<Mutex<OutboxStats>> = OnceLock::new();
static FLUSH_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

fn outbox_queue() -> &'static Mutex<VecDeque<PendingOutboxItem>> {
    OUTBOX.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn outbox_stats() -> &'static Mutex<OutboxStats> {
    OUTBOX_STATS.get_or_init(|| Mutex::new(OutboxStats::default()))
}

fn record_outbox_ok(note: &str) {
    if let Ok(mut s) = outbox_stats().lock() {
        s.sent_count = s.sent_count.saturating_add(1);
        s.last_ok = Some(format!("{} | {note}", chrono::Local::now().format("%H:%M:%S")));
    }
}

fn record_outbox_err(err: &str, retry_added: bool, dropped: bool) {
    if let Ok(mut s) = outbox_stats().lock() {
        if retry_added {
            s.retry_enqueued = s.retry_enqueued.saturating_add(1);
        }
        if dropped {
            s.dropped_count = s.dropped_count.saturating_add(1);
        }
        s.last_err = Some(format!("{} | {err}", chrono::Local::now().format("%H:%M:%S")));
    }
}

pub fn get_outbox_telemetry() -> OutboxTelemetrySnapshot {
    let pending = outbox_queue().lock().map(|q| q.len()).unwrap_or(0);
    let stats = outbox_stats().lock();
    match stats {
        Ok(s) => OutboxTelemetrySnapshot {
            pending,
            sent_count: s.sent_count,
            retry_enqueued: s.retry_enqueued,
            dropped_count: s.dropped_count,
            flushing: FLUSH_IN_PROGRESS.load(Ordering::Relaxed),
            last_ok: s.last_ok.clone(),
            last_err: s.last_err.clone(),
        },
        Err(_) => OutboxTelemetrySnapshot {
            pending,
            flushing: FLUSH_IN_PROGRESS.load(Ordering::Relaxed),
            ..OutboxTelemetrySnapshot::default()
        },
    }
}

async fn detect_local_socks5_port() -> Option<u16> {
    for port in SOCKS_PORTS {
        let addr = format!("127.0.0.1:{port}");
        let res = tokio::time::timeout(Duration::from_millis(150), TcpStream::connect(&addr)).await;
        if let Ok(Ok(_)) = res {
            return Some(port);
        }
    }
    None
}

fn build_http_client(socks_port: Option<u16>, timeout_secs: u64) -> Result<Client, String> {
    let mut builder = Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(timeout_secs));
    if let Some(port) = socks_port {
        let proxy = Proxy::all(format!("socks5h://127.0.0.1:{port}"))
            .map_err(|e| format!("Ошибка конфигурации SOCKS5h-прокси: {e}"))?;
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|e| format!("Ошибка HTTP-клиента: {e}"))
}

fn should_retry_via_proxy(status: StatusCode) -> bool {
    status == StatusCode::FORBIDDEN
        || status == StatusCode::TOO_MANY_REQUESTS
        || status.is_server_error()
}

fn classify_reqwest_err(label: &str, err: &reqwest::Error) -> String {
    if err.is_timeout() {
        format!("{label}: таймаут запроса (token=***)")
    } else if err.is_connect() {
        format!("{label}: ошибка соединения (token=***)")
    } else {
        format!("{label}: сбой отправки (token=***)")
    }
}

async fn send_post_with_fallback(
    url: &str,
    payload: &Value,
    use_proxy_fallback: bool,
    label: &str,
) -> Result<String, String> {
    let direct = build_http_client(None, 12)?;
    let fallback_err = match direct.post(url).json(payload).send().await {
        Ok(r) if r.status().is_success() => return Ok(format!("{label} OK")),
        Ok(r) if !use_proxy_fallback || !should_retry_via_proxy(r.status()) => {
            return Err(format!("{label} HTTP {}", r.status().as_u16()));
        }
        Ok(r) => format!("{label} HTTP {}", r.status().as_u16()),
        Err(e) => {
            let msg = classify_reqwest_err(label, &e);
            if !use_proxy_fallback {
                return Err(msg);
            }
            msg
        }
    };

    if let Some(port) = detect_local_socks5_port().await {
        let proxied = build_http_client(Some(port), 14)?;
        match proxied.post(url).json(payload).send().await {
            Ok(r) if r.status().is_success() => {
                return Ok(format!("{label} OK (SOCKS5h:{port})"));
            }
            Ok(r) => {
                return Err(format!(
                    "{label} HTTP {} через SOCKS5h:{port}",
                    r.status().as_u16()
                ));
            }
            Err(e) => {
                return Err(format!(
                    "{fallback_err}; SOCKS5h:{port} -> {}",
                    classify_reqwest_err(label, &e)
                ));
            }
        }
    }

    Err(fallback_err)
}

pub fn prepare_dispatch(
    g: &AppInnerState,
    kind: &str,
    modem_tag: &str,
    sender: &str,
    body: &str,
    ignore_enabled_flag: bool,
) -> Option<AutomationDispatchPayload> {
    let cfg = crate::commands::automation::read_automation_config(g);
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
        use_proxy_fallback: cfg.gateway_use_proxy_fallback,
        kind: kind.to_string(),
        modem_tag: modem_tag.to_string(),
        sender: sender.to_string(),
        body: body.to_string(),
    })
}

pub async fn send_payload(p: AutomationDispatchPayload) -> Result<String, String> {
    let mut notes = Vec::new();
    let mut errs = Vec::new();
    let tag_part = if p.modem_tag.trim().is_empty() {
        String::new()
    } else {
        format!(" [{}]", p.modem_tag.trim())
    };

    if let Some((token, chat_id)) = p.tg_url {
        let url = format!("https://api.telegram.org/bot{token}/sendMessage");
        let text = if p.kind == "sms" {
            format!("📩 SMS{tag_part}\nОт: {}\n\n{}", p.sender, p.body)
        } else if p.kind == "test" {
            format!("Huawei E173 Studio — тест пересылки: {}", p.body)
        } else {
            format!("📞 Вызов{tag_part}: {}", p.sender)
        };
        let body = json!({ "chat_id": chat_id, "text": text });
        match send_post_with_fallback(&url, &body, p.use_proxy_fallback, "Telegram").await {
            Ok(note) => notes.push(note),
            Err(err) => errs.push(err),
        }
    }

    if let Some(url) = p.webhook_url {
        let payload = json!({
            "source": "HuaweiE173Studio",
            "kind": p.kind,
            "modemTag": p.modem_tag,
            "sender": p.sender,
            "body": p.body,
            "timestamp": chrono::Local::now().to_rfc3339(),
        });
        match send_post_with_fallback(&url, &payload, p.use_proxy_fallback, "Webhook").await {
            Ok(note) => notes.push(note),
            Err(err) => errs.push(err),
        }
    }

    if !errs.is_empty() {
        return Err(errs.join("; "));
    }
    Ok(notes.join(", "))
}

pub fn init_outbox_persistence(root_dir: &Path) {
    let outbox_path = root_dir.join("outbox_queue.json");
    let _ = OUTBOX_FILE_PATH.set(outbox_path.clone());

    if outbox_path.exists() {
        if let Ok(bytes) = std::fs::read(&outbox_path) {
            if let Ok(items) = serde_json::from_slice::<Vec<PersistentOutboxItem>>(&bytes) {
                let count = items.len();
                if let Ok(mut q) = outbox_queue().lock() {
                    let now = Instant::now();
                    for it in items {
                        if q.len() < MAX_OUTBOX_LEN {
                            q.push_back(PendingOutboxItem {
                                kind: it.kind,
                                modem_tag: it.modem_tag,
                                sender: it.sender,
                                body: it.body,
                                attempts: it.attempts,
                                next_retry_at: now + Duration::from_secs(3),
                                enqueued_at: it.enqueued_at,
                            });
                        }
                    }
                }
                if count > 0 {
                    if let Ok(mut s) = outbox_stats().lock() {
                        s.retry_enqueued = s.retry_enqueued.saturating_add(count as u64);
                    }
                }
            }
        }
    }
}

fn sync_outbox_to_disk(q: &VecDeque<PendingOutboxItem>) {
    let Some(path) = OUTBOX_FILE_PATH.get() else {
        return;
    };
    if q.is_empty() {
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        return;
    }
    let persistent: Vec<PersistentOutboxItem> = q
        .iter()
        .map(|it| PersistentOutboxItem {
            kind: it.kind.clone(),
            modem_tag: it.modem_tag.clone(),
            sender: it.sender.clone(),
            body: it.body.clone(),
            attempts: it.attempts,
            enqueued_at: it.enqueued_at.clone(),
        })
        .collect();

    if let Ok(json_data) = serde_json::to_vec_pretty(&persistent) {
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, json_data).is_ok() {
            let _ = std::fs::rename(tmp, path);
        }
    }
}

fn enqueue_outbox(item: PendingOutboxItem) {
    if item.attempts >= MAX_RETRY_ATTEMPTS {
        return;
    }
    if let Ok(mut q) = outbox_queue().lock() {
        let dup = q.iter().any(|x| {
            x.kind == item.kind
                && x.sender == item.sender
                && x.body == item.body
                && x.modem_tag == item.modem_tag
        });
        if !dup {
            if q.len() >= MAX_OUTBOX_LEN {
                q.pop_front();
            }
            q.push_back(item);
        }
        sync_outbox_to_disk(&q);
    }
}

pub fn build_modem_tag(g: &AppInnerState, imei: &str, fallback_port: &str) -> String {
    if let Some(m) = g
        .modems
        .iter()
        .find(|m| (!imei.is_empty() && m.imei == imei) || (!fallback_port.is_empty() && m.active_port == fallback_port))
    {
        let mut parts = Vec::new();
        if !m.name.trim().is_empty() {
            parts.push(m.name.trim().to_string());
        }
        if !m.active_port.trim().is_empty() {
            parts.push(m.active_port.trim().to_string());
        }
        if !m.sim_num.trim().is_empty() && m.sim_num.trim() != "—" {
            parts.push(m.sim_num.trim().to_string());
        } else if !m.operator.trim().is_empty() && m.operator.trim() != "—" {
            parts.push(m.operator.trim().to_string());
        }
        if !parts.is_empty() {
            return parts.join(" · ");
        }
    }
    if let Some(lbl) = g.settings.modem_labels.get(imei) {
        if !fallback_port.is_empty() {
            return format!("{lbl} · {fallback_port}");
        }
        return lbl.clone();
    }
    fallback_port.to_string()
}

pub fn collect_modem_sms_for_forwarding(
    g: &mut AppInnerState,
    stats: &AutoOffloadStats,
) -> Vec<ForwardSmsItem> {
    let cfg = crate::commands::automation::read_automation_config(g);
    if !cfg.enabled || !cfg.forward_sms {
        return Vec::new();
    }
    if g.forwarded_sms_hashes.len() > 4000 {
        g.forwarded_sms_hashes.clear();
    }

    let modem_tag = build_modem_tag(g, &stats.imei, &stats.port);
    let mut out = Vec::new();

    if cfg.sms_forward_mode == "all_unread" {
        if let Ok(rows) = g.db.list_sms("inbox") {
            for r in rows.into_iter().rev() {
                if !r.unread || (!stats.imei.is_empty() && r.modem_imei != stats.imei) {
                    continue;
                }
                let key = if !r.pdu_hash.trim().is_empty() {
                    r.pdu_hash.clone()
                } else {
                    format!("{}|{}|{}|{}", r.modem_imei, r.sender, r.timestamp, r.body)
                };
                if g.forwarded_sms_hashes.insert(key) {
                    out.push(ForwardSmsItem {
                        modem_tag: modem_tag.clone(),
                        sender: r.sender,
                        body: r.body,
                    });
                }
            }
        }
        return out;
    }

    for item in &stats.newly_added_sms {
        let key = if !item.pdu_hash.trim().is_empty() {
            item.pdu_hash.clone()
        } else {
            format!("{}|{}|{}|{}", stats.imei, item.sender, item.timestamp, item.body)
        };
        if g.forwarded_sms_hashes.insert(key) {
            out.push(ForwardSmsItem {
                modem_tag: modem_tag.clone(),
                sender: item.sender.clone(),
                body: item.body.clone(),
            });
        }
    }
    out
}

pub fn dispatch_sms_batch_async(st: &AppState, items: Vec<ForwardSmsItem>) {
    if items.is_empty() {
        return;
    }
    let mut prepared = Vec::new();
    if let Ok(g) = st.inner.lock() {
        for item in items {
            if let Some(payload) = prepare_dispatch(
                &g,
                "sms",
                &item.modem_tag,
                &item.sender,
                &item.body,
                false,
            ) {
                prepared.push((item, payload));
            }
        }
    }
    if prepared.is_empty() {
        return;
    }
    let Ok(rt) = st.runtime() else {
        return;
    };
    let inner = st.inner.clone();
    rt.spawn(async move {
        for (idx, (item, payload)) in prepared.into_iter().enumerate() {
            if idx > 0 {
                tokio::time::sleep(Duration::from_millis(160)).await;
            }
            let res = send_payload(payload).await;
            match res {
                Ok(note) => {
                    record_outbox_ok(&note);
                    if let Ok(mut g) = inner.lock() {
                        g.activity.record(
                            "INFO",
                            "Automation",
                            "",
                            "",
                            &format!("Пересылка SMS ({}): {note}", item.sender),
                            None,
                            None,
                        );
                    }
                }
                Err(err) => {
                    record_outbox_err(&err, true, false);
                    enqueue_outbox(PendingOutboxItem {
                        kind: "sms".to_string(),
                        modem_tag: item.modem_tag,
                        sender: item.sender.clone(),
                        body: item.body,
                        attempts: 1,
                        next_retry_at: Instant::now() + Duration::from_secs(15),
                        enqueued_at: chrono::Local::now().to_rfc3339(),
                    });
                    if let Ok(mut g) = inner.lock() {
                        g.activity.record(
                            "WARN",
                            "Automation",
                            "",
                            "",
                            &format!("Отложено в очередь повтора ({}): {err}", item.sender),
                            None,
                            Some("AUTO_FWD_RETRY".into()),
                        );
                    }
                }
            }
        }
    });
}

pub fn dispatch_single_async(st: &AppState, kind: &str, modem_tag: &str, sender: &str, body: &str) {
    let payload_opt = st
        .inner
        .lock()
        .ok()
        .and_then(|g| prepare_dispatch(&g, kind, modem_tag, sender, body, false));
    let Some(payload) = payload_opt else {
        return;
    };
    let Ok(rt) = st.runtime() else {
        return;
    };
    let inner = st.inner.clone();
    let k = kind.to_string();
    let tag = modem_tag.to_string();
    let s = sender.to_string();
    let b = body.to_string();
    rt.spawn(async move {
        let res = send_payload(payload).await;
        match res {
            Ok(note) => {
                record_outbox_ok(&note);
                if let Ok(mut g) = inner.lock() {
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
            }
            Err(err) => {
                record_outbox_err(&err, true, false);
                enqueue_outbox(PendingOutboxItem {
                    kind: k.clone(),
                    modem_tag: tag,
                    sender: s,
                    body: b,
                    attempts: 1,
                    next_retry_at: Instant::now() + Duration::from_secs(15),
                    enqueued_at: chrono::Local::now().to_rfc3339(),
                });
                if let Ok(mut g) = inner.lock() {
                    g.activity.record(
                        "WARN",
                        "Automation",
                        "",
                        "",
                        &format!("Ошибка пересылки ({k}, поставлено в повтор): {err}"),
                        None,
                        Some("AUTO_FWD_ERR".into()),
                    );
                }
            }
        }
    });
}

pub fn flush_outbox_if_due(st: &AppState) {
    let now = Instant::now();
    let mut due_items = Vec::new();
    if let Ok(mut q) = outbox_queue().lock() {
        let mut keep = VecDeque::new();
        while let Some(item) = q.pop_front() {
            if item.next_retry_at <= now && due_items.len() < 10 {
                due_items.push(item);
            } else {
                keep.push_back(item);
            }
        }
        *q = keep;
        sync_outbox_to_disk(&q);
    }
    if due_items.is_empty() {
        return;
    }
    if FLUSH_IN_PROGRESS.swap(true, Ordering::SeqCst) {
        for item in due_items {
            enqueue_outbox(item);
        }
        return;
    }

    let Ok(rt) = st.runtime() else {
        FLUSH_IN_PROGRESS.store(false, Ordering::SeqCst);
        return;
    };
    let inner = st.inner.clone();
    rt.spawn(async move {
        for (idx, mut item) in due_items.into_iter().enumerate() {
            if idx > 0 {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            let payload_opt = inner.lock().ok().and_then(|g| {
                prepare_dispatch(&g, &item.kind, &item.modem_tag, &item.sender, &item.body, false)
            });
            let Some(payload) = payload_opt else {
                continue;
            };
            match send_payload(payload).await {
                Ok(note) => {
                    record_outbox_ok(&note);
                    if let Ok(mut g) = inner.lock() {
                        g.activity.record(
                            "INFO",
                            "Automation",
                            "",
                            "",
                            &format!("Повтор пересылки ({}) успешен: {note}", item.sender),
                            None,
                            None,
                        );
                    }
                }
                Err(err) => {
                    item.attempts = item.attempts.saturating_add(1);
                    let backoff_secs = (15u64 * item.attempts as u64).min(120);
                    item.next_retry_at = Instant::now() + Duration::from_secs(backoff_secs);
                    let exhausted = item.attempts >= MAX_RETRY_ATTEMPTS;
                    record_outbox_err(&err, false, exhausted);
                    if !exhausted {
                        enqueue_outbox(item.clone());
                    }
                    if exhausted {
                        if let Ok(mut g) = inner.lock() {
                            g.activity.record(
                                "WARN",
                                "Automation",
                                "",
                                "",
                                &format!("Отмена повтора ({}) после {} попыток: {err}", item.sender, item.attempts),
                                None,
                                Some("AUTO_FWD_DROP".into()),
                            );
                        }
                    }
                }
            }
        }
        FLUSH_IN_PROGRESS.store(false, Ordering::SeqCst);
        if let Ok(q) = outbox_queue().lock() {
            sync_outbox_to_disk(&q);
        }
    });
}

pub async fn detect_telegram_chat_id(
    token: &str,
    use_proxy_fallback: bool,
) -> Result<(String, String), String> {
    let url = format!("https://api.telegram.org/bot{}/getUpdates?limit=25", token.trim());
    let direct = build_http_client(None, 12)?;
    let mut proxy_used: Option<u16> = None;

    let resp = match direct.get(&url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) if !use_proxy_fallback || !should_retry_via_proxy(r.status()) => {
            return Err(format!("Telegram API вернул HTTP {}", r.status().as_u16()));
        }
        Ok(r) => {
            let st_code = r.status().as_u16();
            let Some(port) = detect_local_socks5_port().await else {
                return Err(format!("Telegram API вернул HTTP {st_code}"));
            };
            let proxied = build_http_client(Some(port), 14)?;
            proxy_used = Some(port);
            proxied
                .get(&url)
                .send()
                .await
                .map_err(|e| classify_reqwest_err("Telegram getUpdates", &e))?
        }
        Err(e) => {
            let direct_msg = classify_reqwest_err("Telegram getUpdates", &e);
            if !use_proxy_fallback {
                return Err(direct_msg);
            }
            let Some(port) = detect_local_socks5_port().await else {
                return Err(direct_msg);
            };
            let proxied = build_http_client(Some(port), 14)?;
            proxy_used = Some(port);
            proxied
                .get(&url)
                .send()
                .await
                .map_err(|pe| format!("{direct_msg}; SOCKS5h:{port} -> {}", classify_reqwest_err("Telegram", &pe)))?
        }
    };

    if !resp.status().is_success() {
        return Err(format!("Telegram API HTTP {}", resp.status().as_u16()));
    }

    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Ошибка разбора ответа Telegram: {e}"))?;
    if body.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        let desc = body
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("Неизвестная ошибка Telegram API");
        return Err(desc.to_string());
    }

    let results = body
        .get("result")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Пустой ответ getUpdates".to_string())?;

    for upd in results.iter().rev() {
        let chat = upd
            .get("message")
            .and_then(|m| m.get("chat"))
            .or_else(|| upd.get("edited_message").and_then(|m| m.get("chat")))
            .or_else(|| upd.get("channel_post").and_then(|m| m.get("chat")))
            .or_else(|| upd.get("my_chat_member").and_then(|m| m.get("chat")))
            .or_else(|| {
                upd.get("callback_query")
                    .and_then(|c| c.get("message"))
                    .and_then(|m| m.get("chat"))
            });
        if let Some(ch) = chat {
            if let Some(id) = ch.get("id").and_then(|v| v.as_i64()) {
                let title = ch
                    .get("title")
                    .and_then(|v| v.as_str())
                    .or_else(|| ch.get("username").and_then(|v| v.as_str()))
                    .or_else(|| ch.get("first_name").and_then(|v| v.as_str()))
                    .unwrap_or("Чат");
                let suffix = proxy_used
                    .map(|p| format!("{title} · SOCKS5h:{p}"))
                    .unwrap_or_else(|| title.to_string());
                return Ok((id.to_string(), suffix));
            }
        }
    }

    Err("Сообщений боту не найдено. Напишите боту /start в Telegram и повторите попытку.".into())
}
