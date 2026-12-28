use crate::core::scenarios::{CallTimelineAction, ScenarioStep};

/// Extracts a phone number (e.g. `+7 (989) 425-85-92`, `8-989-425-85-92`, `+79894258592`) from a USSD/SMS string.
/// Normalizes Russian mobile numbers to E.164 `+79XXXXXXXXX` format.
pub fn extract_phone_number(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut i = 0;
    let mut best_candidate: Option<String> = None;

    while i < n {
        let ch = chars[i];
        if ch == '+' || ch.is_ascii_digit() {
            let is_time_or_date = i > 0
                && (chars[i - 1] == '.' || chars[i - 1] == ':')
                && (i >= 2 && chars[i - 2].is_ascii_digit());
            if is_time_or_date {
                i += 1;
                continue;
            }

            let mut digits = String::new();
            let mut has_plus = false;
            let mut last_was_sep = false;
            let mut invalid_sep = false;

            if ch == '+' {
                has_plus = true;
                i += 1;
            }

            while i < n {
                let c = chars[i];
                if c.is_ascii_digit() {
                    digits.push(c);
                    last_was_sep = false;
                } else if (c == ' ' || c == '-' || c == '(' || c == ')') && !last_was_sep {
                    last_was_sep = true;
                } else if c == '.' || c == '/' || c == ':' || c == '*' || c == '#' {
                    invalid_sep = true;
                    break;
                } else {
                    break;
                }
                i += 1;
            }

            if !invalid_sep {
                let d_len = digits.len();
                // 1) Russian mobile standard: 11 digits starting with 79 or 89 -> +79XXXXXXXXX
                if d_len == 11 && (digits.starts_with("79") || digits.starts_with("89")) {
                    return Some(format!("+7{}", &digits[1..]));
                }
                // 2) Russian mobile without country code: 10 digits starting with 9 -> +79XXXXXXXXX
                if d_len == 10 && digits.starts_with('9') {
                    return Some(format!("+7{}", digits));
                }
                // 3) Russian landline or other 11-digit: 8xxxxxxxxxx or 7xxxxxxxxxx
                if d_len == 11 && (digits.starts_with('7') || digits.starts_with('8')) {
                    if best_candidate.is_none() {
                        best_candidate = Some(format!("+7{}", &digits[1..]));
                    }
                }
                // 4) Explicit international with plus: +xxxxxxxxxx (10 to 14 digits)
                if has_plus && d_len >= 10 && d_len <= 14 {
                    return Some(format!("+{}", digits));
                }
            }
            continue;
        }
        i += 1;
    }

    best_candidate
}

fn extract_balance_scored(text: &str) -> Option<(i32, f64)> {
    let chars: Vec<char> = text.chars().collect();
    let mut best: Option<(i32, f64)> = None;
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit()
            || (chars[i] == '-' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit())
        {
            let start = i;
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
            let end = i;
            // Skip dates (e.g. 27.12.26 / .2026) and times (e.g. 14:35),
            // while keeping amounts right after a label colon (e.g. "Баланс:35,43р").
            let is_time_part = (end + 1 < chars.len()
                && chars[end] == ':'
                && chars[end + 1].is_ascii_digit())
                || (start >= 2 && chars[start - 1] == ':' && chars[start - 2].is_ascii_digit());
            let is_date_part = (end < chars.len()
                && chars[end] == '.'
                && end + 1 < chars.len()
                && chars[end + 1].is_ascii_digit())
                || (start > 0 && chars[start - 1] == '.' && start >= 2 && chars[start - 2].is_ascii_digit());
            if is_time_part || is_date_part {
                continue;
            }
            let int_part = token.trim_start_matches('-').split('.').next().unwrap_or("");
            // Skip phone numbers or long IDs (> 7 integer digits).
            if int_part.is_empty() || int_part.len() > 7 {
                continue;
            }
            let Ok(raw_val) = token.parse::<f64>() else {
                continue;
            };
            let val = (raw_val * 100.0).round() / 100.0;

            let prefix: String = chars[start.saturating_sub(24)..start]
                .iter()
                .collect::<String>()
                .to_lowercase();
            let suffix: String = chars[end..chars.len().min(end + 12)]
                .iter()
                .collect::<String>()
                .to_lowercase();
            let suffix_trim = suffix.trim_start();

            let mut score: i32 = 1;
            if suffix_trim.starts_with('₽')
                || suffix_trim.starts_with("руб")
                || suffix_trim.starts_with("rub")
                || suffix_trim.starts_with("rur")
                || {
                    let mut sc = suffix_trim.chars();
                    matches!(sc.next(), Some('р'))
                        && !matches!(sc.next(), Some(ch) if ch.is_alphabetic())
                }
                || prefix.trim_end().ends_with('₽')
            {
                score += 10;
            }
            if suffix_trim.starts_with('%') {
                score -= 6;
            }
            if prefix.contains("баланс")
                || prefix.contains("остаток")
                || prefix.contains("счете")
                || prefix.contains("счёте")
                || prefix.contains("balance")
                || prefix.contains("bal")
                || prefix.contains("доступно")
            {
                score += 6;
            }
            if prefix.trim_end().ends_with("от")
                || prefix.trim_end().ends_with("до")
                || prefix.trim_end().ends_with("№")
                || prefix.trim_end().ends_with("sms")
                || prefix.trim_end().ends_with("смс")
            {
                score -= 4;
            }
            if token.starts_with('-') && score >= 6 {
                score += 1;
            }
            if best.map(|(bs, _)| score > bs).unwrap_or(true) {
                best = Some((score, val));
            }
        } else {
            i += 1;
        }
    }
    best.filter(|(s, _)| *s > 0)
}

/// Extracts the monetary balance value from a USSD/SMS string.
/// Skips dates (DD.MM.YY), times (HH:MM), and phone numbers, preferring numbers near
/// currency markers (`₽`, `руб`, `р.`) or balance keywords (`баланс`, `остаток`, `balance`).
pub fn extract_balance_value(text: &str) -> Option<f64> {
    extract_balance_scored(text).map(|(_, v)| v)
}

/// Strict parser for asynchronous incoming SMS: ignores OTP/verification codes and random numbers,
/// accepting only messages with explicit currency markers or balance keywords (`score >= 6`).
pub fn extract_balance_from_sms(text: &str) -> Option<f64> {
    let lc = text.to_lowercase();
    let has_bal_kw = lc.contains("баланс")
        || lc.contains("остаток")
        || lc.contains("счете")
        || lc.contains("счёте")
        || lc.contains("balance")
        || lc.contains("доступно");
    let looks_like_otp = lc.contains("код")
        || lc.contains("otp")
        || lc.contains("парол")
        || lc.contains("pin")
        || lc.contains("подтвержд")
        || lc.contains("однораз")
        || lc.contains("никому не сообщ");
    if looks_like_otp && !has_bal_kw {
        return None;
    }
    extract_balance_scored(text)
        .filter(|(score, _)| *score >= 6)
        .map(|(_, val)| val)
}

/// Returns `true` for standard operator USSD codes that request the SIM's own phone number.
pub fn is_own_number_ussd_code(code: &str) -> bool {
    let c = code.trim();
    matches!(
        c,
        "*111*0887#"
            | "*110*10#"
            | "*205#"
            | "*201#"
            | "*103#"
            | "*100*0887#"
            | "*111*887#"
            | "*111*10#"
            | "*100*10#"
    ) || c.starts_with("*111*0887")
      || c.starts_with("*110*10")
      || c.starts_with("*205")
      || c.starts_with("*201")
      || c.starts_with("*103")
}

/// Detects USSD replies indicating that the phone number will arrive via SMS.
pub fn reply_hints_sms_own_number(code: &str, reply: &str) -> bool {
    let lc = reply.to_lowercase();
    let mentions_sms = lc.contains("смс")
        || lc.contains("sms")
        || lc.contains("направим")
        || lc.contains("сообщен")
        || lc.contains("ожидайте")
        || lc.contains("отправлен")
        || lc.contains("принят");
    if is_own_number_ussd_code(code) {
        return mentions_sms || lc.contains("регистрац");
    }
    mentions_sms && (lc.contains("номер") || lc.contains("телефон"))
}

/// Returns `true` for standard operator USSD balance codes.
pub fn is_balance_ussd_code(ussd_code: &str) -> bool {
    if is_own_number_ussd_code(ussd_code) {
        return false;
    }
    let c = ussd_code.trim();
    matches!(c, "*100#" | "*102#" | "*105#" | "*100*1#" | "*111*1#")
        || c.starts_with("*100*")
        || c.starts_with("*102*")
}

/// Detects USSD replies indicating that the answer (e.g. balance) will arrive via SMS later.
/// Never treats own-number USSD queries as balance queries.
pub fn reply_hints_sms_balance(ussd_code: &str, reply: &str) -> bool {
    if is_own_number_ussd_code(ussd_code) {
        return false;
    }
    let lc = reply.to_lowercase();
    let hints_sms = lc.contains("смс")
        || lc.contains("sms")
        || lc.contains("направим")
        || lc.contains("сообщен")
        || lc.contains("ожидайте");
    if hints_sms {
        return true;
    }
    is_balance_ussd_code(ussd_code) && !reply.trim().is_empty() && extract_balance_value(reply).is_none()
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
        ScenarioStep::AddContact { name, number, storage } => {
            let st = if storage.eq_ignore_ascii_case("SIM") { "SIM" } else { "SQLite" };
            format!("Контакт: {name} ({number}, {st})")
        }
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
                    CallTimelineAction::PlayWavAfterSilence {
                        file_name,
                        silence_ms,
                        max_wait_sec,
                    } => {
                        if *max_wait_sec != 45 && *max_wait_sec != 30 {
                            wav_parts.push(format!("vad:{silence_ms}:{max_wait_sec}:{file_name}"));
                        } else if *silence_ms != 1200 {
                            wav_parts.push(format!("vad:{silence_ms}:{file_name}"));
                        } else {
                            wav_parts.push(format!("vad:{file_name}"));
                        }
                    }
                    CallTimelineAction::FallbackIfNoSms { wait_sec, keyword } => {
                        if keyword.trim().is_empty() {
                            wav_parts.push(format!("||sms:{wait_sec}"));
                        } else {
                            wav_parts.push(format!("||sms:{wait_sec}:{keyword}"));
                        }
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
        ScenarioStep::AddContact { name, number, storage } => (
            "contact",
            name.clone(),
            number.clone(),
            storage.clone(),
            String::new(),
        ),
    }
}

fn parse_single_branch(raw: &str) -> Vec<CallTimelineAction> {
    let mut actions = Vec::new();
    for token in raw.split(',').map(str::trim).filter(|t| !t.is_empty()) {
        let low = token.to_lowercase();
        if let Some(rest) = low
            .strip_prefix("vad:")
            .or_else(|| low.strip_prefix("silence:"))
            .or_else(|| low.strip_prefix("тишина:"))
            .or_else(|| low.strip_prefix("пауза:"))
        {
            let orig_rest = &token[token.len() - rest.len()..];
            let mut parts = orig_rest.splitn(3, ':');
            let first = parts.next().unwrap_or("").trim();
            if let Some(second) = parts.next() {
                if let Ok(ms) = first.parse::<u32>() {
                    if let Some(third) = parts.next() {
                        if let Ok(max_w) = second.trim().parse::<u32>() {
                            let fname = third.trim();
                            if !fname.is_empty() {
                                actions.push(CallTimelineAction::PlayWavAfterSilence {
                                    file_name: fname.to_string(),
                                    silence_ms: ms.clamp(400, 5000),
                                    max_wait_sec: max_w.clamp(5, 300),
                                });
                                continue;
                            }
                        }
                    }
                    let fname = second.trim();
                    if !fname.is_empty() {
                        actions.push(CallTimelineAction::PlayWavAfterSilence {
                            file_name: fname.to_string(),
                            silence_ms: ms.clamp(400, 5000),
                            max_wait_sec: 45,
                        });
                        continue;
                    }
                }
            }
            if !orig_rest.trim().is_empty() {
                actions.push(CallTimelineAction::PlayWavAfterSilence {
                    file_name: orig_rest.trim().to_string(),
                    silence_ms: 1200,
                    max_wait_sec: 45,
                });
            }
            continue;
        }

        if let Some((sec_raw, payload_raw)) = token.split_once(':') {
            if let Ok(at_sec) = sec_raw.trim().parse::<u32>() {
                let payload = payload_raw.trim();
                if payload.to_ascii_lowercase().ends_with(".wav") {
                    actions.push(CallTimelineAction::PlayWav {
                        at_sec: at_sec.min(1800),
                        file_name: payload.to_string(),
                    });
                } else if !payload.is_empty() {
                    actions.push(CallTimelineAction::SendDtmf {
                        at_sec: at_sec.min(1800),
                        digits: payload.to_string(),
                    });
                }
                continue;
            }
        }

        if low.ends_with(".wav") {
            actions.push(CallTimelineAction::PlayWav {
                at_sec: 3,
                file_name: token.to_string(),
            });
        } else {
            actions.push(CallTimelineAction::SendDtmf {
                at_sec: 3,
                digits: token.to_string(),
            });
        }
    }
    actions
}

/// Parses a human-friendly voice call timeline string into `Vec<CallTimelineAction>`.
/// Supports:
/// - legacy DTMF (`1`, `12#`) or single WAV (`da.wav`)
/// - multi-step timed (`12:mob.wav,28:da.wav`, `3:1,12:mob.wav`)
/// - VAD wait-for-silence (`vad:da.wav,vad:mob.wav` or `vad:1500:da.wav`)
/// - optional fallback branch if no confirmation SMS arrives (`vad:da.wav || vad:mob.wav,vad:da.wav` or `... || sms:35:разблок | ...`)
pub fn parse_call_timeline_spec(spec: &str) -> Vec<CallTimelineAction> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    if let Some((left, right)) = trimmed.split_once("||") {
        let mut actions = parse_single_branch(left);
        let mut wait_sec = 35u32;
        let mut keyword = String::new();
        let mut fb_raw = right.trim();

        if let Some((cfg, rest)) = right.split_once('|') {
            let cfg_trim = cfg.trim();
            if let Some(after) = cfg_trim
                .strip_prefix("sms:")
                .or_else(|| cfg_trim.strip_prefix("SMS:"))
            {
                let mut parts = after.splitn(2, ':');
                if let Ok(sec) = parts.next().unwrap_or("").trim().parse::<u32>() {
                    wait_sec = sec.clamp(5, 90);
                }
                if let Some(kw) = parts.next() {
                    keyword = kw.trim().to_string();
                }
                fb_raw = rest.trim();
            }
        }

        let fb_actions = parse_single_branch(fb_raw);
        if !fb_actions.is_empty() {
            actions.push(CallTimelineAction::FallbackIfNoSms { wait_sec, keyword });
            actions.extend(fb_actions);
        }
        return actions;
    }

    parse_single_branch(trimmed)
}

/// Formats `Vec<CallTimelineAction>` back into the compact editable string used by UI tables and DTOs.
pub fn format_call_timeline_spec(timeline: &[CallTimelineAction]) -> String {
    let mut primary = Vec::new();
    let mut fallback = Vec::new();
    let mut fb_meta: Option<(u32, String)> = None;

    for act in timeline {
        if let CallTimelineAction::FallbackIfNoSms { wait_sec, keyword } = act {
            fb_meta = Some((*wait_sec, keyword.clone()));
            continue;
        }
        let formatted = match act {
            CallTimelineAction::PlayWav { at_sec, file_name } => format!("{at_sec}:{file_name}"),
            CallTimelineAction::SendDtmf { at_sec, digits } => format!("{at_sec}:{digits}"),
            CallTimelineAction::PlayWavAfterSilence {
                file_name,
                silence_ms,
                max_wait_sec,
            } => {
                if *max_wait_sec != 45 && *max_wait_sec != 30 {
                    format!("vad:{silence_ms}:{max_wait_sec}:{file_name}")
                } else if *silence_ms != 1200 {
                    format!("vad:{silence_ms}:{file_name}")
                } else {
                    format!("vad:{file_name}")
                }
            }
            CallTimelineAction::FallbackIfNoSms { .. } => continue,
        };
        if fb_meta.is_some() {
            fallback.push(formatted);
        } else {
            primary.push(formatted);
        }
    }

    if let Some((wait_sec, keyword)) = fb_meta {
        if !fallback.is_empty() {
            let cfg = if keyword.trim().is_empty() && wait_sec == 35 {
                String::new()
            } else if keyword.trim().is_empty() {
                format!("sms:{wait_sec} | ")
            } else {
                format!("sms:{wait_sec}:{keyword} | ")
            };
            return format!("{} || {}{}", primary.join(","), cfg, fallback.join(","));
        }
    }
    primary.join(",")
}

#[cfg(test)]
mod tests {
    use super::{extract_balance_from_sms, extract_balance_value, reply_hints_sms_balance};

    #[test]
    fn parses_label_colon_without_space_and_skips_times() {
        assert_eq!(extract_balance_value("Баланс:35,43р"), Some(35.43));
        assert_eq!(extract_balance_value("Баланс:8,84р"), Some(8.84));
        assert_eq!(extract_balance_value("Баланс:-12,50р\nТариф"), Some(-12.50));
        assert_eq!(extract_balance_value("Баланс: 35,43 руб."), Some(35.43));
        assert_eq!(
            extract_balance_value("На 27.12.26 14:35 Баланс:35,43р"),
            Some(35.43)
        );
        assert_eq!(extract_balance_value("Время 14:35:09"), None);
    }

    #[test]
    fn strict_sms_balance_ignores_otp_and_parses_real_balance() {
        assert_eq!(extract_balance_from_sms("Код подтверждения: 4829. Никому не сообщайте."), None);
        assert_eq!(extract_balance_from_sms("Ваш баланс 1126,02 руб. Тариф МТС"), Some(1126.02));
        assert!(reply_hints_sms_balance(
            "*100#",
            "Спасибо за обращение! Мы направим ответ на Ваш запрос в SMS."
        ));
    }

    #[test]
    fn parses_formatted_and_raw_phone_numbers() {
        use super::{extract_phone_number, is_own_number_ussd_code, reply_hints_sms_balance, reply_hints_sms_own_number};

        assert_eq!(extract_phone_number("Ваш номер: +7 (989) 425-85-92"), Some("+79894258592".into()));
        assert_eq!(extract_phone_number("Номер: 8-989-425-85-92."), Some("+79894258592".into()));
        assert_eq!(extract_phone_number("+7 989 425 85 92"), Some("+79894258592".into()));
        assert_eq!(extract_phone_number("89894258592"), Some("+79894258592".into()));
        assert_eq!(extract_phone_number("9894258592"), Some("+79894258592".into()));
        assert_eq!(extract_phone_number("+79185859134"), Some("+79185859134".into()));
        assert_eq!(extract_phone_number("Запрос отправлен, по факту регистрации Вы получите SMS"), None);
        assert_eq!(extract_phone_number("Баланс: 1126,02 руб."), None);
        assert_eq!(extract_phone_number("27.12.2026 14:35:09"), None);
        assert_eq!(extract_phone_number("*111*0887#"), None);

        assert!(is_own_number_ussd_code("*111*0887#"));
        assert!(is_own_number_ussd_code("*110*10#"));
        assert!(is_own_number_ussd_code("*205#"));
        assert!(!is_own_number_ussd_code("*100#"));

        assert!(reply_hints_sms_own_number("*111*0887#", "Запрос отправлен, по факту регистрации Вы получите SMS"));
        // Ensure own-number queries are NEVER mistaken for balance SMS hints!
        assert!(!reply_hints_sms_balance("*111*0887#", "Запрос отправлен, по факту регистрации Вы получите SMS"));
    }
}

