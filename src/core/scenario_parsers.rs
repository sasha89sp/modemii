use crate::core::scenarios::{CallTimelineAction, ScenarioStep};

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
