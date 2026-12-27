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
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub type ProgressCallback = Arc<dyn Fn(&str, u8, &str) + Send + Sync>;

fn sleep_interruptible(total_sec: u32, stop_flag: &AtomicBool) -> bool {
    let total_ms = u64::from(total_sec) * 1000;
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
                cb(&modem.modem_id, 0, "Остановлено");
            }
            break;
        }
        let step_num = idx + 1;
        let pct = ((idx * 100) / total_steps) as u8;
        if let Some(cb) = on_progress {
            cb(&modem.modem_id, pct, &format!("Шаг {step_num}/{total_steps}: {}", describe_step(step)));
        }

        let outcome: anyhow::Result<String> = (|| -> anyhow::Result<String> {
            match step {
                ScenarioStep::DetectOwnNumber {
                    ussd_code,
                    parse_balance_too,
                } => {
                    if let Some(cached) = db.get_cached_own_number(&modem.imsi) {
                        own_number = cached.clone();
                        if !*parse_balance_too || balance_start_from_step {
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
                        let (reply, _raw) = s.send_ussd(ussd_code, 15)?;
                        let mut parsed = extract_balance_value(&reply);
                        if parsed.is_none() {
                            if let Some(wait_s) = wait_sms_timeout_sec {
                                let completed = sleep_interruptible((*wait_s).min(60), stop_flag);
                                if completed {
                                    if let Ok(sms_list) = s.sync_sms_cmgl() {
                                        let filter_lc = sender_filter
                                            .as_deref()
                                            .map(|f| f.trim().to_lowercase())
                                            .filter(|f| !f.is_empty());
                                        let matched_sms = match filter_lc {
                                            Some(ref f) => sms_list
                                                .iter()
                                                .rev()
                                                .find(|(_, p)| p.sender.to_lowercase().contains(f)),
                                            None => sms_list.last(),
                                        };
                                        if let Some((_, newest)) = matched_sms {
                                            parsed = extract_balance_value(&newest.body);
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(val) = parsed {
                            if !balance_start_from_step {
                                balance_start = Some(val);
                                balance_start_from_step = true;
                            }
                            balance_end = Some(val);
                            Ok(format!("{val:.2} ₽ ({reply})"))
                        } else {
                            balance_checks_failed = balance_checks_failed.saturating_add(1);
                            Err(anyhow::anyhow!(
                                "Не удалось распознать сумму баланса в ответе: {reply}"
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
                                db.log_system(
                                    "WARN",
                                    &modem.label,
                                    &format!("Шаг {step_num}: баланс {cur:.2} < порога {min_bal:.2}, SMS пропущено"),
                                );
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
                        let mut status_cb = |msg: &str| {
                            if let Some(cb) = on_progress {
                                cb(&modem_id, pct, msg);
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
                        if !res.answered {
                            Err(anyhow::anyhow!("{}", res.summary))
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

        match outcome {
            Ok(msg) => {
                db.log_system("INFO", &modem.label, &format!("Сценарий шаг {step_num}: OK ({msg})"));
            }
            Err(e) => {
                db.log_system("ERR", &modem.label, &format!("Сценарий шаг {step_num}: {e}"));
                if matches!(scenario.error_policy, ErrorPolicy::Stop) {
                    break;
                }
            }
        }
    }

    let start_v = balance_start.unwrap_or(0.0);
    let end_v = balance_end.unwrap_or(start_v);
    let (diff, raw_matched) = ScenarioRunResult::evaluate_balance(start_v, end_v);
    let matched = raw_matched && balance_checks_failed == 0;

    if let Some(cb) = on_progress {
        cb(
            &modem.modem_id,
            100,
            if balance_checks_failed > 0 {
                "Готово (баланс не распознан)"
            } else if matched {
                "Готово (СОВПАЛ)"
            } else {
                "Готово (НЕ СОВПАЛ)"
            },
        );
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
    db.log_operation(
        &modem.label,
        &format!("Сценарий: {}", scenario.name),
        if matched { "СОВПАЛ" } else { "НЕ СОВПАЛ" },
    );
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
