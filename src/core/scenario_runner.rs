pub use crate::core::scenario_parsers::{
    describe_step, extract_balance_value, extract_phone_number, format_call_timeline_spec,
    parse_call_timeline_spec, step_to_editor_fields,
};

use crate::core::db::Database;
use crate::core::events::ModemSnapshot;
use crate::core::excel::{export_results, ExcelColumnConfig};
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
    let mut own_number = String::new();
    let mut balance_start: Option<f64> = modem.balance.as_deref().and_then(extract_balance_value);
    let mut balance_start_from_step = false;
    let mut balance_end: Option<f64> = balance_start;
    let mut balance_checks_failed: u32 = 0;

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
                        let (reply, _raw) = s.send_ussd(ussd_code, 15)?;
                        if let Some(num) = extract_phone_number(&reply) {
                            own_number = num.clone();
                            db.set_cached_own_number(&modem.imsi, &num);
                        }
                        if *parse_balance_too {
                            if let Some(bal) = extract_balance_value(&reply) {
                                if !balance_start_from_step {
                                    balance_start = Some(bal);
                                    balance_start_from_step = true;
                                }
                                balance_end = Some(bal);
                                return Ok(format!("{bal:.2} ₽ ({reply})"));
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
                        Ok(reply)
                    } else if !own_number.is_empty() {
                        Ok(format!("Номер из кэша IMSI: {own_number}"))
                    } else {
                        Err(anyhow::anyhow!("COM-порт {} недоступен", modem.port_at))
                    }
                }
                ScenarioStep::UssdQuery { ussd_code, dcs } => {
                    if let Some(ref mut s) = session {
                        s.send_ussd(ussd_code, *dcs).map(|(decoded, _)| decoded)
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
                        let (baseline_sms_id, baseline_hashes) = inbox_baseline(db);
                        let sent_at = Local::now().format("%H:%M:%S").to_string();
                        let (reply, _raw) = s.send_ussd(ussd_code, 15)?;
                        if let Some(cb) = on_progress {
                            cb(&modem.modem_id, pct, &format!("USSD {ussd_code} [{sent_at}] -> {reply}"));
                        }
                        let mut parsed = extract_balance_value(&reply).map(|v| (v, reply.clone()));
                        if parsed.is_none() {
                            let reply_lc = reply.to_lowercase();
                            let reply_hints_sms = reply_lc.contains("sms") || reply_lc.contains("смс");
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
                            if !balance_start_from_step {
                                balance_start = Some(val);
                                balance_start_from_step = true;
                            }
                            balance_end = Some(val);
                            Ok(format!("{val:.2} ₽ ({detail})"))
                        } else {
                            balance_checks_failed = balance_checks_failed.saturating_add(1);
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
                        if let Some(cur) = balance_end {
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
                        let res = execute_voice_call_with_opts(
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
                        )?;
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

    let has_any_balance = balance_start.is_some();
    let start_v = balance_start.unwrap_or(0.0);
    let end_v = balance_end.unwrap_or(start_v);
    let (diff, raw_matched) = ScenarioRunResult::evaluate_balance(start_v, end_v);
    let matched = has_any_balance && raw_matched && balance_checks_failed == 0;

    if let Some(cb) = on_progress {
        let final_msg = if balance_checks_failed > 0 {
            "WARN: Готово (баланс не распознан)".to_string()
        } else if !has_any_balance {
            "WARN: Готово (баланс не получен)".to_string()
        } else if matched {
            format!("INFO: Готово (СОВПАЛ: {start_v:.2} ₽ → {end_v:.2} ₽)")
        } else {
            format!("WARN: Готово (НЕ СОВПАЛ: {start_v:.2} ₽ → {end_v:.2} ₽, Δ {diff:+.2} ₽)")
        };
        cb(&modem.modem_id, 100, &final_msg);
    }

    let res = ScenarioRunResult {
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
    };

    let _ = db.insert_scenario_run(&res);
    let op_status = if matched {
        "СОВПАЛ"
    } else if !has_any_balance {
        "НЕТ ДАННЫХ"
    } else {
        "НЕ СОВПАЛ"
    };
    db.log_operation(&modem.label, &format!("Сценарий: {}", scenario.name), op_status);
    res
}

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
    let mut results = Vec::new();
    if parallel {
        let mut handles = Vec::new();
        for modem in modems {
            let sc = scenario.clone();
            let sd = sounds_dir.clone();
            let vc = voice.clone();
            let db_c = db.clone();
            let sf = stop_flag.clone();
            let cb = on_progress.clone();
            handles.push(std::thread::spawn(move || {
                run_scenario_for_modem(&modem, &sc, baud, &sd, &vc, &db_c, &sf, cb.as_ref())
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
            results.push(run_scenario_for_modem(
                modem,
                &scenario,
                baud,
                &sounds_dir,
                &voice,
                &db,
                &stop_flag,
                on_progress.as_ref(),
            ));
        }
    }

    let all_rows = db.list_scenario_runs().unwrap_or_else(|_| results.clone());
    let export_res = export_results(&excel_path, &columns, &all_rows);
    (results, export_res)
}
