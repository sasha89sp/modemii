use crate::core::db::Database;
use crate::core::events::ModemSnapshot;
use crate::core::excel::{export_results, ExcelColumnConfig};
use crate::core::scenarios::{
    CallTimelineAction, ErrorPolicy, Scenario, ScenarioRunResult, ScenarioStep,
};
use crate::core::serial_session::SerialSession;
use crate::core::voice_service::VoiceService;
use chrono::Local;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub type ProgressCallback = Arc<dyn Fn(&str, u8, &str) + Send + Sync>;

/// Extracts a phone number (e.g. `+79161234567` or `89161234567`) from a USSD/SMS string.
pub fn extract_phone_number(text: &str) -> Option<String> {
    let mut digits = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() || (ch == '+' && digits.is_empty()) {
            digits.push(ch);
            if digits.trim_start_matches('+').len() >= 11 {
                return Some(digits);
            }
        } else if !digits.is_empty() {
            if digits.trim_start_matches('+').len() >= 10 {
                return Some(digits);
            }
            digits.clear();
        }
    }
    if digits.trim_start_matches('+').len() >= 10 {
        Some(digits)
    } else {
        None
    }
}

/// Extracts the first decimal monetary value (supports `.` and `,` and negative balances).
pub fn extract_balance_value(text: &str) -> Option<f64> {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit()
            || (chars[i] == '-' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit())
        {
            let mut token = String::new();
            let mut has_sep = false;
            if chars[i] == '-' {
                token.push('-');
                i += 1;
            }
            while i < chars.len() {
                let c = chars[i];
                if c.is_ascii_digit() {
                    token.push(c);
                } else if (c == '.' || c == ',') && !has_sep {
                    token.push('.');
                    has_sep = true;
                } else {
                    break;
                }
                i += 1;
            }
            let raw_digits = token.trim_start_matches('-').split('.').next().unwrap_or("");
            if raw_digits.len() <= 7 {
                if let Ok(val) = token.parse::<f64>() {
                    return Some((val * 100.0).round() / 100.0);
                }
            }
        }
        i += 1;
    }
    None
}

pub fn describe_step(step: &ScenarioStep) -> String {
    match step {
        ScenarioStep::DetectOwnNumber { ussd_code, .. } => format!("Номер по USSD ({ussd_code})"),
        ScenarioStep::UssdQuery { ussd_code, dcs } => format!("USSD {ussd_code} (DCS {dcs})"),
        ScenarioStep::CheckBalance { ussd_code, .. } => format!("Баланс ({ussd_code})"),
        ScenarioStep::SendSms { recipient, text, min_balance_threshold } => {
            let thr = min_balance_threshold
                .map(|t| format!(", порог ≥ {t:.0}₽"))
                .unwrap_or_default();
            format!("SMS → {recipient}: \"{text}\"{thr}")
        }
        ScenarioStep::Pause { duration_sec } => format!("Пауза {duration_sec} сек"),
        ScenarioStep::VoiceCall { number, duration_sec, timeline } => {
            format!("Звонок {number} ({duration_sec}с, действий: {})", timeline.len())
        }
        ScenarioStep::SendDtmf { digits } => format!("DTMF: {digits}"),
    }
}

/// Converts an existing `ScenarioStep` back into `(kind, arg1, arg2, arg3, arg4)` for in-place UI editing.
pub fn step_to_editor_fields(step: &ScenarioStep) -> (&'static str, String, String, String, String) {
    match step {
        ScenarioStep::DetectOwnNumber { ussd_code, .. } => (
            "own_num",
            ussd_code.clone(),
            String::new(),
            String::new(),
            String::new(),
        ),
        ScenarioStep::UssdQuery { ussd_code, dcs } => (
            "ussd",
            ussd_code.clone(),
            dcs.to_string(),
            String::new(),
            String::new(),
        ),
        ScenarioStep::CheckBalance {
            ussd_code,
            wait_sms_timeout_sec,
            sender_filter,
        } => (
            "balance",
            ussd_code.clone(),
            wait_sms_timeout_sec.map(|v| v.to_string()).unwrap_or_default(),
            sender_filter.clone().unwrap_or_default(),
            String::new(),
        ),
        ScenarioStep::SendSms {
            recipient,
            text,
            min_balance_threshold,
        } => (
            "sms",
            recipient.clone(),
            text.clone(),
            min_balance_threshold.map(|v| format!("{v:.2}")).unwrap_or_default(),
            String::new(),
        ),
        ScenarioStep::Pause { duration_sec } => (
            "pause",
            duration_sec.to_string(),
            String::new(),
            String::new(),
            String::new(),
        ),
        ScenarioStep::VoiceCall {
            number,
            duration_sec,
            timeline,
        } => {
            let mut dtmf_parts = Vec::new();
            let mut wav_parts = Vec::new();
            for act in timeline {
                match act {
                    CallTimelineAction::SendDtmf { at_sec, digits } => {
                        dtmf_parts.push(format!("{at_sec}:{digits}"));
                    }
                    CallTimelineAction::PlayWav { at_sec, file_name } => {
                        wav_parts.push(format!("{at_sec}:{file_name}"));
                    }
                }
            }
            (
                "call",
                number.clone(),
                duration_sec.to_string(),
                dtmf_parts.join(","),
                wav_parts.join(","),
            )
        }
        ScenarioStep::SendDtmf { digits } => (
            "dtmf",
            digits.clone(),
            String::new(),
            String::new(),
            String::new(),
        ),
    }
}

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
    let mut own_number = String::new();
    let mut balance_start: Option<f64> = modem.balance.as_deref().and_then(extract_balance_value);
    let mut balance_end: Option<f64> = balance_start;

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
                        if !*parse_balance_too || balance_start.is_some() {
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
                                if balance_start.is_none() {
                                    balance_start = Some(bal);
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
                                std::thread::sleep(Duration::from_secs((*wait_s).min(10) as u64));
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
                        if let Some(val) = parsed {
                            if balance_start.is_none() {
                                balance_start = Some(val);
                            }
                            balance_end = Some(val);
                        }
                        Ok(reply)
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
                    std::thread::sleep(Duration::from_secs((*duration_sec).min(30) as u64));
                    Ok(format!("Пауза {} сек", duration_sec))
                }
                ScenarioStep::VoiceCall {
                    number,
                    duration_sec,
                    timeline,
                } => {
                    if let Some(ref mut s) = session {
                        let _ = s.send_at(&format!("ATD{number};"), Duration::from_secs(3))?;

                        // Wait up to 25s for answer via ^CONN: URC or AT+CLCC state 0 (Active)
                        let mut answered = false;
                        let mut remote_dropped = false;
                        let wait_start = std::time::Instant::now();
                        while wait_start.elapsed() < Duration::from_secs(25) {
                            if stop_flag.load(Ordering::SeqCst) {
                                break;
                            }
                            for ev in s.poll_urcs() {
                                match ev {
                                    crate::core::events::UrcEvent::CallConnected { .. } => {
                                        answered = true;
                                    }
                                    crate::core::events::UrcEvent::CallEnded { .. } => {
                                        remote_dropped = true;
                                    }
                                    _ => {}
                                }
                            }
                            if answered || remote_dropped {
                                break;
                            }
                            match s.query_call_state_clcc() {
                                Ok(Some((0, _))) => {
                                    answered = true;
                                    break;
                                }
                                Ok(None) if wait_start.elapsed() > Duration::from_secs(3) => {
                                    remote_dropped = true;
                                    break;
                                }
                                _ => {}
                            }
                            std::thread::sleep(Duration::from_millis(600));
                        }

                        if stop_flag.load(Ordering::SeqCst) || remote_dropped {
                            let _ = s.send_at("AT+CHUP", Duration::from_secs(2));
                            return Ok(format!(
                                "Звонок {number}: не принят ({})",
                                if remote_dropped { "отбой/занято" } else { "остановлено" }
                            ));
                        }

                        let _ = s.send_at("AT^DDSETEX=2", Duration::from_secs(2));
                        voice.start_bridge(modem.port_audio.clone(), baud);

                        let total = (*duration_sec).min(60);
                        let mut elapsed_talk = 0u32;
                        for sec in 0..total {
                            if stop_flag.load(Ordering::SeqCst) {
                                break;
                            }
                            for action in timeline {
                                match action {
                                    CallTimelineAction::PlayWav { at_sec, file_name } if *at_sec == sec => {
                                        let _ = voice.queue_wav_phrase(sounds_dir, file_name);
                                    }
                                    CallTimelineAction::SendDtmf { at_sec, digits } if *at_sec == sec => {
                                        for ch in digits.chars() {
                                            let _ = s.send_at(&format!("AT+VTS={ch}"), Duration::from_millis(400));
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            std::thread::sleep(Duration::from_secs(1));
                            elapsed_talk = sec + 1;
                        }
                        voice.stop_bridge();
                        let _ = s.send_at("AT+CHUP", Duration::from_secs(2));
                        let _ = db.insert_call(&modem.imei, &modem.label, number, "Исходящий", elapsed_talk);
                        Ok(format!(
                            "Звонок {number} ({elapsed_talk} сек, {})",
                            if answered { "ответ подтверждён" } else { "таймаут ожидания ответа" }
                        ))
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
    let (diff, matched) = ScenarioRunResult::evaluate_balance(start_v, end_v);

    if let Some(cb) = on_progress {
        cb(
            &modem.modem_id,
            100,
            if matched { "Готово (СОВПАЛ)" } else { "Готово (НЕ СОВПАЛ)" },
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
