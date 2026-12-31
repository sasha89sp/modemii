pub use crate::core::scenario_parsers::{
    describe_step, extract_balance_value, extract_phone_number, format_call_timeline_spec,
    parse_call_timeline_spec, step_to_editor_fields,
};

use crate::core::balance_reconcile::reconcile_pending_balance_runs;
use crate::core::db::{Database, PendingBalanceJob};
use crate::core::events::ModemSnapshot;
use crate::core::excel::{export_results, ExcelColumnConfig};
use crate::core::scenario_parsers::{
    is_balance_ussd_code, is_own_number_ussd_code, reply_hints_sms_balance,
    reply_hints_sms_own_number,
};
use crate::core::scenarios::{ErrorPolicy, Scenario, ScenarioRunResult, ScenarioStep};
use crate::core::serial_session::SerialSession;
use crate::core::voice_call_exec::{execute_voice_call_with_opts, VoiceCallOptions};
use crate::core::voice_service::VoiceService;
use chrono::Local;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub type ProgressCallback = Arc<dyn Fn(&str, u8, &str) + Send + Sync>;

/// Live per-step execution update emitted for the React/Tauri step table.
#[derive(Debug, Clone)]
pub struct ScenarioStepUpdate {
    pub step_index: usize,
    pub status: &'static str,
    pub command: String,
    pub result: String,
}

pub type StepEventCallback = Arc<dyn Fn(ScenarioStepUpdate) + Send + Sync>;

fn format_mm_ss(sec: u64) -> String {
    format!("{}:{:02}", sec / 60, sec % 60)
}

pub fn format_step_command(step: &ScenarioStep) -> String {
    match step {
        ScenarioStep::DetectOwnNumber { ussd_code, .. } => format!("AT+CUSD ({ussd_code})"),
        ScenarioStep::UssdQuery { ussd_code, dcs } => format!("AT+CUSD ({ussd_code}, DCS {dcs})"),
        ScenarioStep::CheckBalance { ussd_code, .. } => format!("AT+CUSD ({ussd_code})"),
        ScenarioStep::SendSms { recipient, .. } => format!("SMS → {recipient}"),
        ScenarioStep::Pause { duration_sec } => format!("Пауза {duration_sec}с"),
        ScenarioStep::VoiceCall {
            number,
            duration_sec,
            ..
        } => format!("ATD{number}; ({duration_sec}с)"),
        ScenarioStep::SendDtmf { digits } => format!("AT+VTS={digits}"),
        ScenarioStep::AddContact { name, number, storage } => {
            format!("Контакт ({storage}): {name} {number}")
        }
    }
}

fn parse_talk_progress(msg: &str) -> Option<(u64, u64)> {
    let idx = msg.find("разговор ")?;
    let tail = &msg[idx + "разговор ".len()..];
    let num_part = tail.split(|c: char| !c.is_ascii_digit() && c != '/').next()?;
    let (el_s, tot_s) = num_part.split_once('/')?;
    let el = el_s.parse::<u64>().ok()?;
    let tot = tot_s.parse::<u64>().ok()?;
    Some((el, tot))
}

const DEFAULT_BALANCE_SMS_WAIT_SEC: u32 = 20;

fn sleep_interruptible_ms(total_ms: u64, stop_flag: &AtomicBool) -> bool {
    let mut elapsed_ms = 0u64;
    while elapsed_ms < total_ms {
        if stop_flag.load(Ordering::SeqCst) {
            return false;
        }
        let chunk = (total_ms - elapsed_ms).min(500);
        std::thread::sleep(Duration::from_millis(chunk));
        elapsed_ms += chunk;
    }
    !stop_flag.load(Ordering::SeqCst)
}

fn sleep_interruptible(total_sec: u32, stop_flag: &AtomicBool) -> bool {
    sleep_interruptible_ms(u64::from(total_sec) * 1000, stop_flag)
}

fn inbox_baseline(db: &Database) -> (i64, HashSet<String>) {
    let mut max_id = 0i64;
    let mut hashes = HashSet::new();
    if let Ok(list) = db.list_sms("inbox") {
        for sms in list {
            if sms.id > max_id {
                max_id = sms.id;
            }
            if !sms.pdu_hash.is_empty() {
                hashes.insert(sms.pdu_hash);
            }
        }
    }
    (max_id, hashes)
}

#[allow(clippy::too_many_arguments)]
fn poll_balance_from_new_sms(
    session: &mut SerialSession,
    db: &Database,
    modem_imei: &str,
    modem_id: &str,
    pct: u8,
    wait_sec: u32,
    sender_filter: Option<&str>,
    baseline_id: i64,
    baseline_hashes: &HashSet<String>,
    stop_flag: &AtomicBool,
    on_progress: Option<&ProgressCallback>,
) -> Option<(f64, String)> {
    let filter_lc = sender_filter
        .map(|f| f.trim().to_lowercase())
        .filter(|f| !f.is_empty());
    let wait_start = Instant::now();
    let deadline = wait_start + Duration::from_secs(u64::from(wait_sec));

    if !sleep_interruptible_ms(1000, stop_flag) {
        return None;
    }

    loop {
        if stop_flag.load(Ordering::SeqCst) {
            return None;
        }
        if let Ok(sms_list) = session.sync_sms_cmgl() {
            for (_indices, p) in &sms_list {
                let _ = db.insert_sms_if_new(
                    modem_imei,
                    "inbox",
                    &p.sender,
                    &p.body,
                    &p.timestamp,
                    true,
                    &p.pdu_hash,
                );
                let is_new = p.pdu_hash.is_empty() || !baseline_hashes.contains(&p.pdu_hash);
                let sender_ok = filter_lc
                    .as_ref()
                    .map(|f| p.sender.to_lowercase().contains(f))
                    .unwrap_or(true);
                if is_new && sender_ok {
                    if let Some(val) = extract_balance_value(&p.body) {
                        let elapsed = wait_start.elapsed().as_secs_f32();
                        let short: String = p.body.chars().take(72).collect();
                        return Some((
                            val,
                            format!("из SMS от {} [{}] за {elapsed:.1}с: {short}", p.sender, p.timestamp),
                        ));
                    }
                }
            }
        }
        // Also check SQLite inbox (newest first) in case worker already offloaded the SMS.
        if let Ok(rows) = db.list_sms("inbox") {
            for sms in rows {
                let is_new = sms.id > baseline_id
                    || (!sms.pdu_hash.is_empty() && !baseline_hashes.contains(&sms.pdu_hash));
                if !is_new {
                    continue;
                }
                let sender_ok = filter_lc
                    .as_ref()
                    .map(|f| sms.sender.to_lowercase().contains(f))
                    .unwrap_or(true);
                if !sender_ok {
                    continue;
                }
                if let Some(val) = extract_balance_value(&sms.body) {
                    let elapsed = wait_start.elapsed().as_secs_f32();
                    let short: String = sms.body.chars().take(72).collect();
                    return Some((
                        val,
                        format!("из SMS от {} [{}] за {elapsed:.1}с: {short}", sms.sender, sms.timestamp),
                    ));
                }
            }
        }

        if Instant::now() >= deadline {
            return None;
        }
        let left = deadline.saturating_duration_since(Instant::now()).as_secs();
        if let Some(cb) = on_progress {
            cb(modem_id, pct, &format!("Ожидание SMS баланса (осталось {left}с)..."));
        }
        if !sleep_interruptible_ms(1500, stop_flag) {
            return None;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn poll_phone_number_from_new_sms(
    session: &mut SerialSession,
    db: &Database,
    modem_imei: &str,
    modem_imsi: &str,
    modem_id: &str,
    pct: u8,
    wait_sec: u32,
    baseline_id: i64,
    baseline_hashes: &HashSet<String>,
    stop_flag: &AtomicBool,
    on_progress: Option<&ProgressCallback>,
) -> Option<(String, String)> {
    let wait_start = Instant::now();
    let deadline = wait_start + Duration::from_secs(u64::from(wait_sec));

    if !sleep_interruptible_ms(1000, stop_flag) {
        return None;
    }

    loop {
        if stop_flag.load(Ordering::SeqCst) {
            return None;
        }
        if let Ok(sms_list) = session.sync_sms_cmgl() {
            for (_indices, p) in &sms_list {
                let _ = db.insert_sms_if_new(
                    modem_imei,
                    "inbox",
                    &p.sender,
                    &p.body,
                    &p.timestamp,
                    true,
                    &p.pdu_hash,
                );
                let is_new = p.pdu_hash.is_empty() || !baseline_hashes.contains(&p.pdu_hash);
                if is_new {
                    if let Some(num) = extract_phone_number(&p.body) {
                        db.set_cached_own_number(modem_imsi, &num);
                        let elapsed = wait_start.elapsed().as_secs_f32();
                        let short: String = p.body.chars().take(72).collect();
                        return Some((
                            num,
                            format!("из SMS от {} [{}] за {elapsed:.1}с: {short}", p.sender, p.timestamp),
                        ));
                    }
                }
            }
        }
        if let Ok(rows) = db.list_sms("inbox") {
            for sms in rows {
                let is_new = sms.id > baseline_id
                    || (!sms.pdu_hash.is_empty() && !baseline_hashes.contains(&sms.pdu_hash));
                if !is_new {
                    continue;
                }
                if let Some(num) = extract_phone_number(&sms.body) {
                    db.set_cached_own_number(modem_imsi, &num);
                    let elapsed = wait_start.elapsed().as_secs_f32();
                    let short: String = sms.body.chars().take(72).collect();
                    return Some((
                        num,
                        format!("из SMS от {} [{}] за {elapsed:.1}с: {short}", sms.sender, sms.timestamp),
                    ));
                }
            }
        }

        if Instant::now() >= deadline {
            return None;
        }
        let left = deadline.saturating_duration_since(Instant::now()).as_secs();
        if let Some(cb) = on_progress {
            cb(modem_id, pct, &format!("Ожидание SMS с номером (осталось {left}с)..."));
        }
        if !sleep_interruptible_ms(1500, stop_flag) {
            return None;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn prepare_balance_ussd_safeguards(
    session: &mut SerialSession,
    modem: &ModemSnapshot,
    pct: u8,
    ussd_code: &str,
    vad_opts: &VoiceCallOptions,
    last_voice_call_ended_at: Option<Instant>,
    stop_flag: &AtomicBool,
    on_progress: Option<&ProgressCallback>,
) -> bool {
    if vad_opts.balance_post_call_cooldown_sec > 0 {
        if let Some(ended_at) = last_voice_call_ended_at {
            let target_ms = u64::from(vad_opts.balance_post_call_cooldown_sec.min(60)) * 1000;
            let elapsed_ms = ended_at.elapsed().as_millis() as u64;
            if elapsed_ms < target_ms {
                let wait_ms = target_ms - elapsed_ms;
                if let Some(cb) = on_progress {
                    cb(
                        &modem.modem_id,
                        pct,
                        &format!(
                            "DIAG: POST_CALL_COOLDOWN — после звонка прошло {:.1}с, добираем {:.1}с перед {ussd_code}",
                            elapsed_ms as f64 / 1000.0,
                            wait_ms as f64 / 1000.0
                        ),
                    );
                }
                if !sleep_interruptible_ms(wait_ms, stop_flag) {
                    return false;
                }
            }
        }
    }
    if vad_opts.balance_cusd_reset_before {
        match session.send_at("AT+CUSD=2", Duration::from_millis(1200)) {
            Ok(resp) => {
                let clean: String = resp.split_whitespace().collect::<Vec<_>>().join(" ");
                let short: String = clean.chars().take(60).collect();
                if let Some(cb) = on_progress {
                    cb(
                        &modem.modem_id,
                        pct,
                        &format!("DIAG: USSD_RESET перед {ussd_code}: AT+CUSD=2 -> {short}"),
                    );
                }
            }
            Err(e) => {
                if let Some(cb) = on_progress {
                    cb(
                        &modem.modem_id,
                        pct,
                        &format!("WARN: USSD_RESET перед {ussd_code}: ошибка AT+CUSD=2 ({e:#})"),
                    );
                }
            }
        }
        if !sleep_interruptible_ms(150, stop_flag) {
            return false;
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
pub fn run_scenario_for_modem(
    modem: &ModemSnapshot,
    scenario: &Scenario,
    baud: u32,
    sounds_dir: &Path,
    voice: &VoiceService,
    db: &Database,
    stop_flag: &AtomicBool,
    on_progress: Option<&ProgressCallback>,
) -> ScenarioRunResult {
    run_scenario_for_modem_with_opts(
        modem,
        scenario,
        baud,
        sounds_dir,
        voice,
        db,
        stop_flag,
        &VoiceCallOptions::default(),
        on_progress,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn run_scenario_for_modem_with_opts(
    modem: &ModemSnapshot,
    scenario: &Scenario,
    baud: u32,
    sounds_dir: &Path,
    voice: &VoiceService,
    db: &Database,
    stop_flag: &AtomicBool,
    vad_opts: &VoiceCallOptions,
    on_progress: Option<&ProgressCallback>,
) -> ScenarioRunResult {
    run_scenario_for_modem_tracked(
        modem,
        scenario,
        baud,
        sounds_dir,
        voice,
        db,
        stop_flag,
        vad_opts,
        on_progress,
        None,
    )
}

#[derive(Debug, Clone)]
struct BalanceCheckpoint {
    req_ms: i64,
    baseline_sms_id: i64,
    value: Option<f64>,
    pending_sms: bool,
    sender_filter: String,
}

pub fn run_scenario_for_modem_tracked(
    modem: &ModemSnapshot,
    scenario: &Scenario,
    baud: u32,
    sounds_dir: &Path,
    voice: &VoiceService,
    db: &Database,
    stop_flag: &AtomicBool,
    vad_opts: &VoiceCallOptions,
    on_progress: Option<&ProgressCallback>,
    on_step: Option<&StepEventCallback>,
) -> ScenarioRunResult {
    let mut own_number = {
        let trimmed = modem.own_number.trim();
        if !trimmed.is_empty() && trimmed != "—" {
            trimmed.to_string()
        } else {
            db.get_cached_own_number(&modem.imsi).unwrap_or_default()
        }
    };
    let mut last_known_balance: Option<f64> = modem.balance.as_deref().and_then(extract_balance_value);
    let mut checkpoints: Vec<BalanceCheckpoint> = Vec::new();
    let mut last_voice_call_ended_at: Option<Instant> = None;

    let mut session = SerialSession::open(&modem.port_at, baud).ok();
    let total_steps = scenario.steps.len().max(1);

    for (idx, step) in scenario.steps.iter().enumerate() {
        if stop_flag.load(Ordering::SeqCst) {
            if let Some(cb) = on_progress {
                cb(&modem.modem_id, 0, "WARN: Остановлено пользователем");
            }
            if let Some(scb) = on_step {
                scb(ScenarioStepUpdate {
                    step_index: idx,
                    status: "skipped",
                    command: format_step_command(step),
                    result: "Остановлено пользователем".into(),
                });
            }
            break;
        }
        let step_num = idx + 1;
        let pct = ((idx * 100) / total_steps) as u8;
        let base_cmd = format_step_command(step);
        let step_t0 = Instant::now();
        let mut step_warn = false;
        if let Some(cb) = on_progress {
            cb(&modem.modem_id, pct, &format!("Шаг {step_num}/{total_steps}: {}", describe_step(step)));
        }
        if let Some(scb) = on_step {
            scb(ScenarioStepUpdate {
                step_index: idx,
                status: "running",
                command: base_cmd.clone(),
                result: "Выполняется…".into(),
            });
        }

        let outcome: anyhow::Result<String> = (|| -> anyhow::Result<String> {
            match step {
                ScenarioStep::DetectOwnNumber {
                    ussd_code,
                    parse_balance_too,
                } => {
                    if let Some(cached) = db.get_cached_own_number(&modem.imsi) {
                        own_number = cached.clone();
                        if !*parse_balance_too {
                            return Ok(format!("Номер из кэша IMSI: {cached}"));
                        }
                    }
                    if let Some(ref mut s) = session {
                        if *parse_balance_too
                            && !prepare_balance_ussd_safeguards(
                                s,
                                modem,
                                pct,
                                ussd_code,
                                vad_opts,
                                last_voice_call_ended_at,
                                stop_flag,
                                on_progress,
                            )
                        {
                            return Err(anyhow::anyhow!("Остановлено пользователем"));
                        }
                        let (baseline_sms_id, baseline_hashes) = inbox_baseline(db);
                        let req_ms = Local::now().timestamp_millis();
                        let (reply, _raw) = s.send_ussd(ussd_code, 15)?;
                        let mut num_found = false;
                        if let Some(num) = extract_phone_number(&reply) {
                            own_number = num.clone();
                            db.set_cached_own_number(&modem.imsi, &num);
                            num_found = true;
                        } else if reply_hints_sms_own_number(ussd_code, &reply) {
                            if let Some(cb) = on_progress {
                                cb(
                                    &modem.modem_id,
                                    pct,
                                    &format!("USSD {ussd_code} -> номер будет в SMS, ожидаем до 20с..."),
                                );
                            }
                            if let Some((num, detail)) = poll_phone_number_from_new_sms(
                                s,
                                db,
                                &modem.imei,
                                &modem.imsi,
                                &modem.modem_id,
                                pct,
                                20,
                                baseline_sms_id,
                                &baseline_hashes,
                                stop_flag,
                                on_progress,
                            ) {
                                own_number = num.clone();
                                db.set_cached_own_number(&modem.imsi, &num);
                                num_found = true;
                                if !*parse_balance_too {
                                    return Ok(format!("Номер: {num} ({detail})"));
                                }
                            } else {
                                step_warn = true;
                            }
                        }
                        if *parse_balance_too {
                            if let Some(bal) = extract_balance_value(&reply) {
                                last_known_balance = Some(bal);
                                checkpoints.push(BalanceCheckpoint {
                                    req_ms,
                                    baseline_sms_id,
                                    value: Some(bal),
                                    pending_sms: false,
                                    sender_filter: String::new(),
                                });
                                return Ok(format!("{bal:.2} ₽ ({reply})"));
                            } else if reply_hints_sms_balance(ussd_code, &reply) {
                                step_warn = true;
                                checkpoints.push(BalanceCheckpoint {
                                    req_ms,
                                    baseline_sms_id,
                                    value: None,
                                    pending_sms: true,
                                    sender_filter: String::new(),
                                });
                                if let Some(cb) = on_progress {
                                    let snippet: String = reply.chars().take(120).collect();
                                    cb(
                                        &modem.modem_id,
                                        pct,
                                        &format!("WARN: Баланс будет доставлен в SMS ({ussd_code}): {snippet}"),
                                    );
                                }
                                return Ok(format!("{reply} (ожидается SMS)"));
                            } else {
                                step_warn = true;
                                if let Some(cb) = on_progress {
                                    let snippet: String = reply.chars().take(120).collect();
                                    cb(
                                        &modem.modem_id,
                                        pct,
                                        &format!(
                                            "WARN: Баланс не распознан из ответа USSD ({ussd_code}): {snippet}"
                                        ),
                                    );
                                }
                            }
                        }
                        if num_found {
                            Ok(format!("Номер: {own_number} ({reply})"))
                        } else {
                            Ok(reply)
                        }
                    } else if !own_number.is_empty() {
                        Ok(format!("Номер из кэша IMSI: {own_number}"))
                    } else {
                        Err(anyhow::anyhow!("COM-порт {} недоступен", modem.port_at))
                    }
                }
                ScenarioStep::UssdQuery { ussd_code, dcs } => {
                    if let Some(ref mut s) = session {
                        if is_balance_ussd_code(ussd_code)
                            && !prepare_balance_ussd_safeguards(
                                s,
                                modem,
                                pct,
                                ussd_code,
                                vad_opts,
                                last_voice_call_ended_at,
                                stop_flag,
                                on_progress,
                            )
                        {
                            return Err(anyhow::anyhow!("Остановлено пользователем"));
                        }
                        let (baseline_sms_id, baseline_hashes) = inbox_baseline(db);
                        let req_ms = Local::now().timestamp_millis();
                        let (reply, _) = s.send_ussd(ussd_code, *dcs)?;
                        if is_balance_ussd_code(ussd_code) {
                            if let Some(bal) = extract_balance_value(&reply) {
                                last_known_balance = Some(bal);
                                checkpoints.push(BalanceCheckpoint {
                                    req_ms,
                                    baseline_sms_id,
                                    value: Some(bal),
                                    pending_sms: false,
                                    sender_filter: String::new(),
                                });
                                return Ok(format!("{bal:.2} ₽ ({reply})"));
                            } else if reply_hints_sms_balance(ussd_code, &reply) {
                                step_warn = true;
                                checkpoints.push(BalanceCheckpoint {
                                    req_ms,
                                    baseline_sms_id,
                                    value: None,
                                    pending_sms: true,
                                    sender_filter: String::new(),
                                });
                                return Ok(format!("{reply} (ожидается SMS)"));
                            }
                        } else if is_own_number_ussd_code(ussd_code) {
                            if let Some(num) = extract_phone_number(&reply) {
                                own_number = num.clone();
                                db.set_cached_own_number(&modem.imsi, &num);
                                return Ok(format!("{num} ({reply})"));
                            } else if reply_hints_sms_own_number(ussd_code, &reply) {
                                step_warn = true;
                                if let Some(cb) = on_progress {
                                    cb(
                                        &modem.modem_id,
                                        pct,
                                        &format!("USSD {ussd_code} -> номер будет в SMS, ожидаем до 20с..."),
                                    );
                                }
                                if let Some((num, detail)) = poll_phone_number_from_new_sms(
                                    s,
                                    db,
                                    &modem.imei,
                                    &modem.imsi,
                                    &modem.modem_id,
                                    pct,
                                    20,
                                    baseline_sms_id,
                                    &baseline_hashes,
                                    stop_flag,
                                    on_progress,
                                ) {
                                    own_number = num.clone();
                                    db.set_cached_own_number(&modem.imsi, &num);
                                    step_warn = false;
                                    return Ok(format!("{num} ({detail})"));
                                }
                                return Ok(format!("{reply} (ожидается SMS с номером)"));
                            }
                        } else if reply_hints_sms_balance(ussd_code, &reply) {
                            step_warn = true;
                            checkpoints.push(BalanceCheckpoint {
                                req_ms,
                                baseline_sms_id,
                                value: None,
                                pending_sms: true,
                                sender_filter: String::new(),
                            });
                            return Ok(format!("{reply} (ожидается SMS)"));
                        } else if let Some(num) = extract_phone_number(&reply) {
                            own_number = num.clone();
                            db.set_cached_own_number(&modem.imsi, &num);
                        }
                        Ok(reply)
                    } else {
                        Err(anyhow::anyhow!("COM-порт {} недоступен", modem.port_at))
                    }
                }
                ScenarioStep::CheckBalance {
                    ussd_code,
                    wait_sms_timeout_sec,
                    sender_filter,
                } => {
                    if let Some(ref mut s) = session {
                        if !prepare_balance_ussd_safeguards(
                            s,
                            modem,
                            pct,
                            ussd_code,
                            vad_opts,
                            last_voice_call_ended_at,
                            stop_flag,
                            on_progress,
                        ) {
                            return Err(anyhow::anyhow!("Остановлено пользователем"));
                        }
                        let (baseline_sms_id, baseline_hashes) = inbox_baseline(db);
                        let req_ms = Local::now().timestamp_millis();
                        let sent_at = Local::now().format("%H:%M:%S").to_string();
                        let (mut reply, _raw) = s.send_ussd(ussd_code, 15)?;
                        if let Some(cb) = on_progress {
                            cb(&modem.modem_id, pct, &format!("USSD {ussd_code} [{sent_at}] -> {reply}"));
                        }
                        let mut parsed = extract_balance_value(&reply).map(|v| (v, reply.clone()));
                        if parsed.is_none()
                            && vad_opts.balance_ussd_retry_sec > 0
                            && reply_hints_sms_balance(ussd_code, &reply)
                        {
                            let retry_sec = vad_opts.balance_ussd_retry_sec.clamp(1, 60);
                            if let Some(cb) = on_progress {
                                cb(
                                    &modem.modem_id,
                                    pct,
                                    &format!(
                                        "DIAG: USSD_RETRY — ответ похож на переадресацию в SMS, ждём {retry_sec}с (проверяя SMS) перед повтором {ussd_code}"
                                    ),
                                );
                            }
                            parsed = poll_balance_from_new_sms(
                                s,
                                db,
                                &modem.imei,
                                &modem.modem_id,
                                pct,
                                retry_sec,
                                sender_filter.as_deref(),
                                baseline_sms_id,
                                &baseline_hashes,
                                stop_flag,
                                on_progress,
                            );
                            if parsed.is_none() && !stop_flag.load(Ordering::SeqCst) {
                                if vad_opts.balance_cusd_reset_before {
                                    let _ = s.send_at("AT+CUSD=2", Duration::from_millis(1200));
                                    let _ = sleep_interruptible_ms(150, stop_flag);
                                }
                                let retry_at = Local::now().format("%H:%M:%S").to_string();
                                match s.send_ussd(ussd_code, 15) {
                                    Ok((reply2, _)) => {
                                        if let Some(cb) = on_progress {
                                            cb(
                                                &modem.modem_id,
                                                pct,
                                                &format!(
                                                    "DIAG: USSD_RETRY повтор {ussd_code} [{retry_at}] -> {reply2}"
                                                ),
                                            );
                                        }
                                        if let Some(val2) = extract_balance_value(&reply2) {
                                            parsed = Some((
                                                val2,
                                                format!("повтор USSD через {retry_sec}с: {reply2}"),
                                            ));
                                            if let Some(cb) = on_progress {
                                                cb(
                                                    &modem.modem_id,
                                                    pct,
                                                    &format!(
                                                        "INFO: USSD_RETRY успешно получил баланс {val2:.2} ₽ со 2-й попытки"
                                                    ),
                                                );
                                            }
                                        } else if !reply2.trim().is_empty() {
                                            reply = reply2;
                                        }
                                    }
                                    Err(e) => {
                                        if let Some(cb) = on_progress {
                                            cb(
                                                &modem.modem_id,
                                                pct,
                                                &format!(
                                                    "WARN: USSD_RETRY ошибка повторного {ussd_code}: {e:#}"
                                                ),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                        if parsed.is_none() {
                            let reply_hints_sms = reply_hints_sms_balance(ussd_code, &reply);
                            let eff_wait_sec = match wait_sms_timeout_sec {
                                Some(0) => 0,
                                Some(w) => (*w).clamp(1, 120),
                                None if reply_hints_sms => DEFAULT_BALANCE_SMS_WAIT_SEC,
                                None => 0,
                            };
                            if eff_wait_sec > 0 {
                                if let Some(cb) = on_progress {
                                    cb(
                                        &modem.modem_id,
                                        pct,
                                        &format!(
                                            "Баланс не в USSD, ждём новую SMS до {eff_wait_sec}с (baseline_id={baseline_sms_id})..."
                                        ),
                                    );
                                }
                                parsed = poll_balance_from_new_sms(
                                    s,
                                    db,
                                    &modem.imei,
                                    &modem.modem_id,
                                    pct,
                                    eff_wait_sec,
                                    sender_filter.as_deref(),
                                    baseline_sms_id,
                                    &baseline_hashes,
                                    stop_flag,
                                    on_progress,
                                );
                            }
                        }
                        if let Some((val, detail)) = parsed {
                            last_known_balance = Some(val);
                            checkpoints.push(BalanceCheckpoint {
                                req_ms,
                                baseline_sms_id,
                                value: Some(val),
                                pending_sms: false,
                                sender_filter: sender_filter.clone().unwrap_or_default(),
                            });
                            Ok(format!("{val:.2} ₽ ({detail})"))
                        } else if vad_opts.delayed_balance_sms_wait_sec > 0
                            && reply_hints_sms_balance(ussd_code, &reply)
                        {
                            step_warn = true;
                            checkpoints.push(BalanceCheckpoint {
                                req_ms,
                                baseline_sms_id,
                                value: None,
                                pending_sms: true,
                                sender_filter: sender_filter.clone().unwrap_or_default(),
                            });
                            Ok(format!(
                                "{reply} (ожидается SMS до {}с)",
                                vad_opts.delayed_balance_sms_wait_sec
                            ))
                        } else {
                            checkpoints.push(BalanceCheckpoint {
                                req_ms,
                                baseline_sms_id,
                                value: None,
                                pending_sms: false,
                                sender_filter: sender_filter.clone().unwrap_or_default(),
                            });
                            Err(anyhow::anyhow!(
                                "Не удалось распознать сумму баланса (USSD: {reply})"
                            ))
                        }
                    } else {
                        Err(anyhow::anyhow!("COM-порт {} недоступен", modem.port_at))
                    }
                }
                ScenarioStep::SendSms {
                    recipient,
                    text,
                    min_balance_threshold,
                } => {
                    if let Some(min_bal) = min_balance_threshold {
                        if let Some(cur) = last_known_balance {
                            if cur < *min_bal {
                                let warn_msg = format!(
                                    "Шаг {step_num}: баланс {cur:.2} < порога {min_bal:.2}, SMS пропущено"
                                );
                                db.log_system("WARN", &modem.label, &warn_msg);
                                if let Some(cb) = on_progress {
                                    cb(&modem.modem_id, pct, &format!("WARN: {warn_msg}"));
                                }
                                step_warn = true;
                                return Ok("Пропущено по порогу баланса".into());
                            }
                        }
                    }
                    if let Some(ref mut s) = session {
                        s.send_sms_ucs2(recipient, text, true)
                    } else {
                        Err(anyhow::anyhow!("COM-порт {} недоступен", modem.port_at))
                    }
                }
                ScenarioStep::Pause { duration_sec } => {
                    let capped = (*duration_sec).min(600);
                    if !sleep_interruptible(capped, stop_flag) {
                        return Ok("Пауза прервана пользователем".into());
                    }
                    Ok(format!("Пауза {} сек", capped))
                }
                ScenarioStep::VoiceCall {
                    number,
                    duration_sec,
                    timeline,
                } => {
                    if let Some(ref mut s) = session {
                        let modem_id = modem.modem_id.clone();
                        let modem_lbl = modem.label.clone();
                        let call_num = number.clone();
                        let mut status_cb = |msg: &str| {
                            if let Some(cb) = on_progress {
                                cb(&modem_id, pct, msg);
                            }
                            if let Some(scb) = on_step {
                                let cmd_live = if let Some((el, tot)) = parse_talk_progress(msg) {
                                    format!(
                                        "ATD{call_num}; · разг. {} / {}",
                                        format_mm_ss(el),
                                        format_mm_ss(tot)
                                    )
                                } else {
                                    format!("ATD{call_num};")
                                };
                                scb(ScenarioStepUpdate {
                                    step_index: idx,
                                    status: "running",
                                    command: cmd_live,
                                    result: msg.to_string(),
                                });
                            }
                            db.log_system("INFO", &modem_lbl, msg);
                        };
                        let call_res = execute_voice_call_with_opts(
                            s,
                            modem,
                            number,
                            *duration_sec,
                            timeline,
                            baud,
                            sounds_dir,
                            voice,
                            db,
                            stop_flag,
                            vad_opts,
                            &mut status_cb,
                        );
                        last_voice_call_ended_at = Some(Instant::now());
                        let res = call_res?;
                        if res.stopped_by_user {
                            return Ok(res.summary);
                        }
                        if !res.answered {
                            Err(anyhow::anyhow!("{}", res.summary))
                        } else if res.wav_errors > 0 {
                            Err(anyhow::anyhow!(
                                "{} (ошибок WAV: {})",
                                res.summary,
                                res.wav_errors
                            ))
                        } else {
                            Ok(res.summary)
                        }
                    } else {
                        Err(anyhow::anyhow!("COM-порт {} недоступен", modem.port_at))
                    }
                }
                ScenarioStep::SendDtmf { digits } => {
                    if let Some(ref mut s) = session {
                        for ch in digits.chars() {
                            let _ = s.send_at(&format!("AT+VTS={ch}"), Duration::from_millis(400));
                        }
                        Ok(format!("DTMF {digits}"))
                    } else {
                        Err(anyhow::anyhow!("COM-порт {} недоступен", modem.port_at))
                    }
                }
                ScenarioStep::AddContact { name, number, storage } => {
                    let clean_name = name.trim();
                    let clean_num = number.trim();
                    if clean_name.is_empty() || clean_num.is_empty() {
                        return Err(anyhow::anyhow!("Укажите имя и номер контакта"));
                    }
                    let target_storage = if storage.eq_ignore_ascii_case("SIM") {
                        "SIM"
                    } else {
                        "SQLite"
                    };
                    let mut sim_note = String::new();
                    if target_storage == "SIM" {
                        if let Some(ref mut s) = session {
                            match s.write_sim_contact(clean_name, clean_num) {
                                Ok(_) => sim_note = " (SIM + SQLite)".into(),
                                Err(e) => sim_note = format!(" (только SQLite, ошибка SIM: {e})"),
                            }
                        } else {
                            sim_note = " (только SQLite, COM недоступен)".into();
                        }
                    }
                    db.upsert_contact(clean_name, clean_num, target_storage)
                        .map_err(|e| anyhow::anyhow!("Ошибка сохранения контакта: {e}"))?;
                    Ok(format!("Контакт сохранён: {clean_name} / {clean_num}{sim_note}"))
                }
            }
        })();

        let step_elapsed_sec = step_t0.elapsed().as_secs_f32();
        let dur_label = if step_elapsed_sec >= 60.0 {
            format_mm_ss(step_elapsed_sec.round() as u64)
        } else {
            format!("{step_elapsed_sec:.1}с")
        };
        let cmd_done = match step {
            ScenarioStep::VoiceCall { number, .. } => {
                format!("ATD{number}; · {dur_label}")
            }
            _ => format!("{base_cmd} · {dur_label}"),
        };

        match outcome {
            Ok(msg) => {
                db.log_system("INFO", &modem.label, &format!("Сценарий шаг {step_num}: OK ({msg})"));
                if let Some(cb) = on_progress {
                    cb(&modem.modem_id, pct, &format!("INFO: Шаг {step_num}/{total_steps} OK — {msg}"));
                }
                if let Some(scb) = on_step {
                    let st = if step_warn { "warn" } else { "ok" };
                    scb(ScenarioStepUpdate {
                        step_index: idx,
                        status: st,
                        command: cmd_done,
                        result: msg,
                    });
                }
            }
            Err(e) => {
                let err_s = format!("{e}");
                db.log_system("ERR", &modem.label, &format!("Сценарий шаг {step_num}: {err_s}"));
                if let Some(cb) = on_progress {
                    cb(&modem.modem_id, pct, &format!("ERR: Шаг {step_num}/{total_steps} — {err_s}"));
                }
                if let Some(scb) = on_step {
                    scb(ScenarioStepUpdate {
                        step_index: idx,
                        status: "error",
                        command: cmd_done,
                        result: err_s,
                    });
                }
                if matches!(scenario.error_policy, ErrorPolicy::Stop) {
                    break;
                }
            }
        }
    }

    // Quick SMS offload if any balance checkpoint is awaiting delayed SMS or if own_number is still unknown.
    if own_number.is_empty() || own_number == "—" || checkpoints.iter().any(|c| c.value.is_none() && c.pending_sms) {
        if let Some(ref mut s) = session {
            if let Ok(sms_list) = s.sync_sms_cmgl() {
                for (_indices, p) in &sms_list {
                    let _ = db.insert_sms_if_new(
                        &modem.imei,
                        "inbox",
                        &p.sender,
                        &p.body,
                        &p.timestamp,
                        true,
                        &p.pdu_hash,
                    );
                    if own_number.is_empty() || own_number == "—" {
                        if let Some(num) = extract_phone_number(&p.body) {
                            own_number = num.clone();
                            db.set_cached_own_number(&modem.imsi, &num);
                        }
                    }
                }
            }
        }
    }

    if own_number.is_empty() || own_number == "—" {
        if let Some(cached) = db.get_cached_own_number(&modem.imsi) {
            own_number = cached;
        }
    }

    let now_ms = Local::now().timestamp_millis();
    let (
        start_opt,
        end_opt,
        need_before,
        need_after,
        before_req_ms,
        after_req_ms,
        baseline_sms_id,
        sender_filter,
    ) = if checkpoints.is_empty() {
        let fallback = modem.balance.as_deref().and_then(extract_balance_value);
        (fallback, fallback, false, false, now_ms, now_ms, 0, String::new())
    } else if checkpoints.len() == 1 {
        let c = &checkpoints[0];
        (
            c.value,
            c.value,
            c.value.is_none() && c.pending_sms,
            false,
            c.req_ms,
            c.req_ms,
            c.baseline_sms_id,
            c.sender_filter.clone(),
        )
    } else {
        let first = &checkpoints[0];
        let last = &checkpoints[checkpoints.len() - 1];
        let sf = if !last.sender_filter.is_empty() {
            last.sender_filter.clone()
        } else {
            first.sender_filter.clone()
        };
        (
            first.value,
            last.value,
            first.value.is_none() && first.pending_sms,
            last.value.is_none() && last.pending_sms,
            first.req_ms,
            last.req_ms,
            first.baseline_sms_id,
            sf,
        )
    };

    let wait_sec = vad_opts.delayed_balance_sms_wait_sec.min(600);
    let can_wait_sms = wait_sec > 0 && (need_before || need_after);

    let no_balance_step = checkpoints.is_empty();
    let (mut start_v, mut end_v, mut diff, mut matched, mut balance_status) = if can_wait_sms {
        (
            start_opt.unwrap_or(0.0),
            end_opt.unwrap_or(0.0),
            0.0,
            false,
            "ОЖИДАЕТ SMS".to_string(),
        )
    } else if let (Some(sv), Some(ev)) = (start_opt, end_opt) {
        let (d, m) = ScenarioRunResult::evaluate_balance(sv, ev);
        let st = if m { "СОВПАЛ" } else { "НЕ СОВПАЛ" };
        (sv, ev, d, m, st.to_string())
    } else if no_balance_step {
        (0.0, 0.0, 0.0, true, "БЕЗ ПРОВЕРКИ".to_string())
    } else {
        (
            start_opt.unwrap_or(0.0),
            end_opt.unwrap_or(0.0),
            0.0,
            false,
            "НЕТ ДАННЫХ".to_string(),
        )
    };

    let mut res = ScenarioRunResult {
        timestamp: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        modem_label: modem.label.clone(),
        imei: modem.imei.clone(),
        imsi: modem.imsi.clone(),
        scenario_name: scenario.name.clone(),
        own_number: if own_number.is_empty() { "—".into() } else { own_number },
        balance_start: start_v,
        balance_end: end_v,
        balance_diff: diff,
        balance_matched: matched,
        balance_status: balance_status.clone(),
    };

    match db.insert_scenario_run_returning_id(&res) {
        Ok(run_id) => {
            if can_wait_sms {
                let job = PendingBalanceJob {
                    run_id,
                    imei: modem.imei.clone(),
                    modem_label: modem.label.clone(),
                    scenario_name: scenario.name.clone(),
                    before_req_ms,
                    after_req_ms,
                    before_val: start_opt,
                    after_val: end_opt,
                    need_before,
                    need_after,
                    baseline_sms_id,
                    sender_filter,
                    before_sms_id: None,
                    after_sms_id: None,
                    expires_at_ms: now_ms + i64::from(wait_sec) * 1000,
                    created_at: res.timestamp.clone(),
                };
                if let Err(e) = db.insert_pending_balance_job(&job) {
                    db.log_system(
                        "WARN",
                        &modem.label,
                        &format!("DIAG: не удалось поставить run_id={run_id} в очередь SMS-сверки: {e:#}"),
                    );
                } else {
                    for out in reconcile_pending_balance_runs(db, now_ms) {
                        if out.run_id == run_id {
                            start_v = out.balance_start;
                            end_v = out.balance_end;
                            diff = out.balance_diff;
                            matched = out.status == "СОВПАЛ";
                            balance_status = out.status;
                            res.balance_start = start_v;
                            res.balance_end = end_v;
                            res.balance_diff = diff;
                            res.balance_matched = matched;
                            res.balance_status = balance_status.clone();
                        }
                    }
                }
            }
        }
        Err(e) => {
            db.log_system(
                "WARN",
                &modem.label,
                &format!("DIAG: ошибка сохранения прогона сценария в SQLite: {e:#}"),
            );
        }
    }

    if let Some(cb) = on_progress {
        let final_msg = match balance_status.as_str() {
            "ОЖИДАЕТ SMS" => format!(
                "INFO: Готово — ожидание SMS о балансе до {wait_sec}с (Excel обновится автоматически)"
            ),
            "СОВПАЛ" => format!("INFO: Готово (СОВПАЛ: {start_v:.2} ₽ → {end_v:.2} ₽)"),
            "НЕ СОВПАЛ" => format!(
                "WARN: Готово (НЕ СОВПАЛ: {start_v:.2} ₽ → {end_v:.2} ₽, Δ {diff:+.2} ₽)"
            ),
            "БЕЗ ПРОВЕРКИ" => "INFO: Готово (шаг проверки баланса не задан)".to_string(),
            _ => "WARN: Готово (баланс не получен)".to_string(),
        };
        cb(&modem.modem_id, 100, &final_msg);
    }

    db.log_operation(&modem.label, &format!("Сценарий: {}", scenario.name), &balance_status);
    res
}

#[allow(clippy::too_many_arguments)]
pub fn run_batch_and_export(
    modems: Vec<ModemSnapshot>,
    scenario: Scenario,
    parallel: bool,
    stagger_ms: u64,
    baud: u32,
    sounds_dir: PathBuf,
    excel_path: PathBuf,
    columns: Vec<ExcelColumnConfig>,
    voice: VoiceService,
    db: Arc<Database>,
    stop_flag: Arc<AtomicBool>,
    on_progress: Option<ProgressCallback>,
) -> (Vec<ScenarioRunResult>, anyhow::Result<PathBuf>) {
    run_batch_and_export_with_opts(
        modems,
        scenario,
        parallel,
        stagger_ms,
        baud,
        sounds_dir,
        excel_path,
        columns,
        voice,
        db,
        stop_flag,
        &VoiceCallOptions::default(),
        on_progress,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn run_batch_and_export_with_opts(
    modems: Vec<ModemSnapshot>,
    scenario: Scenario,
    parallel: bool,
    stagger_ms: u64,
    baud: u32,
    sounds_dir: PathBuf,
    excel_path: PathBuf,
    columns: Vec<ExcelColumnConfig>,
    voice: VoiceService,
    db: Arc<Database>,
    stop_flag: Arc<AtomicBool>,
    vad_opts: &VoiceCallOptions,
    on_progress: Option<ProgressCallback>,
) -> (Vec<ScenarioRunResult>, anyhow::Result<PathBuf>) {
    let mut results = Vec::new();
    if parallel {
        let mut handles = Vec::new();
        for modem in modems {
            let sc = scenario.clone();
            let sd = sounds_dir.clone();
            let vc = voice.clone();
            let db_c = db.clone();
            let sf = stop_flag.clone();
            let vo = vad_opts.clone();
            let cb = on_progress.clone();
            handles.push(std::thread::spawn(move || {
                run_scenario_for_modem_with_opts(
                    &modem,
                    &sc,
                    baud,
                    &sd,
                    &vc,
                    &db_c,
                    &sf,
                    &vo,
                    cb.as_ref(),
                )
            }));
        }
        for h in handles {
            if let Ok(r) = h.join() {
                results.push(r);
            }
        }
    } else {
        for (i, modem) in modems.iter().enumerate() {
            if stop_flag.load(Ordering::SeqCst) {
                break;
            }
            if i > 0 && stagger_ms > 0 {
                std::thread::sleep(Duration::from_millis(stagger_ms));
            }
            results.push(run_scenario_for_modem_with_opts(
                modem,
                &scenario,
                baud,
                &sounds_dir,
                &voice,
                &db,
                &stop_flag,
                vad_opts,
                on_progress.as_ref(),
            ));
        }
    }

    let all_rows = db.list_scenario_runs().unwrap_or_else(|_| results.clone());
    let export_res = export_results(&excel_path, &columns, &all_rows);
    (results, export_res)
}
