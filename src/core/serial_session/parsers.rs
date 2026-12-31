use crate::core::at_parser::{decode_mcc_mnc, rssi_to_percent_dbm};
use crate::core::pdu::{decode_gsm7_packed, decode_ucs2_hex};

/// Checks if the accumulated buffer already contains a complete `+CUSD:` response.
pub(super) fn is_cusd_complete(acc: &str) -> bool {
    let Some(pos) = acc.find("+CUSD:") else {
        return false;
    };
    let tail = &acc[pos + 6..];
    if let Some(first_q) = tail.find('"') {
        let after_first = &tail[first_q + 1..];
        if let Some(last_q) = after_first.rfind('"') {
            let after_last = &after_first[last_q + 1..];
            return after_last.contains('\n') || after_last.contains('\r');
        }
        false
    } else {
        // Status-only response like "+CUSD: 2\r\n"
        tail.contains('\n')
    }
}

/// Extracts `(status, quoted_payload, dcs)` from a possibly multi-line `+CUSD:` modem buffer.
pub(super) fn extract_cusd_from_raw(raw: &str) -> Option<(u8, String, u8)> {
    let pos = raw.find("+CUSD:")?;
    let tail = raw[pos + 6..].trim_start();
    let status = tail
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or(0);

    if let Some(first_q) = tail.find('"') {
        let after_first = &tail[first_q + 1..];
        if let Some(last_q) = after_first.rfind('"') {
            let payload = after_first[..last_q].to_string();
            let after_last = &after_first[last_q + 1..];
            let dcs = after_last
                .trim_start_matches(',')
                .trim_start()
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .and_then(|s| s.parse::<u8>().ok())
                .unwrap_or(15);
            return Some((status, payload, dcs));
        }
    }
    Some((status, String::new(), 15))
}

pub fn is_valid_imei(imei: &str) -> bool {
    let t = imei.trim();
    (14..=16).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit())
}

fn is_urc_or_status_line(line: &str) -> bool {
    let u = line.to_ascii_uppercase();
    line.is_empty()
        || u == "OK"
        || u == "ERROR"
        || u == "RING"
        || u == "NO CARRIER"
        || u == "NO ANSWER"
        || u == "NO DIALTONE"
        || u == "BUSY"
        || u == "COMMAND NOT SUPPORT"
        || u.starts_with("AT")
        || line.starts_with('^')
        || line.starts_with('+')
}

pub(super) fn extract_first_value(raw: &str) -> Option<String> {
    raw.lines()
        .map(str::trim)
        .find(|l| !is_urc_or_status_line(l))
        .map(ToString::to_string)
}

pub(super) fn parse_imei_response(raw: &str) -> Option<String> {
    raw.lines()
        .map(str::trim)
        .find(|l| !is_urc_or_status_line(l) && is_valid_imei(l))
        .map(ToString::to_string)
}

pub(super) fn parse_imsi_response(raw: &str) -> Option<String> {
    raw.lines()
        .map(str::trim)
        .find(|l| {
            !is_urc_or_status_line(l)
                && (10..=16).contains(&l.len())
                && l.bytes().all(|b| b.is_ascii_digit())
        })
        .map(ToString::to_string)
}

pub(super) fn parse_csq_response(raw: &str) -> (u8, i16) {
    for line in raw.lines() {
        if let Some(rest) = line.trim().strip_prefix("+CSQ:") {
            if let Some(first) = rest.split(',').next() {
                if let Ok(rssi) = first.trim().parse::<u8>() {
                    return rssi_to_percent_dbm(rssi);
                }
            }
        }
    }
    (0, -113)
}

pub(super) fn parse_cops_response(raw: &str, imsi: &str) -> String {
    for line in raw.lines() {
        if let Some(rest) = line.trim().strip_prefix("+COPS:") {
            let parts: Vec<&str> = rest.split(',').collect();
            if parts.len() >= 3 {
                let op = parts[2].trim().trim_matches('"');
                if !op.is_empty() {
                    if op.chars().all(|c| c.is_ascii_digit()) {
                        return decode_mcc_mnc(op).to_string();
                    }
                    return op.to_string();
                }
            }
        }
    }
    if imsi.len() >= 5 {
        return decode_mcc_mnc(&imsi[..5]).to_string();
    }
    "Поиск сети...".into()
}

pub(super) fn parse_sysinfo_response(raw: &str) -> String {
    for line in raw.lines() {
        if let Some(rest) = line.trim().strip_prefix("^SYSINFO:") {
            let parts: Vec<&str> = rest.split(',').collect();
            let submode = parts.get(6).and_then(|s| s.trim().parse::<u8>().ok()).unwrap_or(0);
            let mode = parts.get(3).and_then(|s| s.trim().parse::<u8>().ok()).unwrap_or(0);
            return match submode {
                7 => "3G HSPA+".into(),
                5 | 6 => "3G HSDPA/HSUPA".into(),
                4 => "3G WCDMA".into(),
                3 => "2G EDGE".into(),
                2 => "2G GPRS".into(),
                _ => match mode {
                    5 => "3G WCDMA".into(),
                    3 => "2G GSM".into(),
                    _ => "Нет регистрации".into(),
                },
            };
        }
    }
    "3G / 2G".into()
}

pub(super) fn parse_cardlock_response(raw: &str) -> String {
    for line in raw.lines() {
        if let Some(rest) = line.trim().strip_prefix("^CARDLOCK:") {
            let clean = rest.trim();
            let status = clean.split(',').next().unwrap_or("").trim();
            return match status {
                "2" => format!("UNLOCKED ({clean})"),
                "1" => format!("LOCKED ({clean})"),
                "3" => format!("BLOCKED ({clean})"),
                _ => clean.to_string(),
            };
        }
    }
    "—".into()
}

pub(super) fn parse_creg_lac_cid(raw: &str) -> (String, String) {
    for line in raw.lines() {
        if let Some(rest) = line.trim().strip_prefix("+CREG:") {
            let parts: Vec<&str> = rest.split(',').map(str::trim).collect();
            if parts.len() >= 4 {
                let lac = parts[2].trim_matches('"').to_string();
                let cid = parts[3].trim_matches('"').to_string();
                if !lac.is_empty() || !cid.is_empty() {
                    return (
                        if lac.is_empty() { "—".into() } else { lac },
                        if cid.is_empty() { "—".into() } else { cid },
                    );
                }
            }
        }
    }
    ("—".into(), "—".into())
}

pub(super) fn parse_cvoice_response(raw: &str) -> String {
    for line in raw.lines() {
        if let Some(rest) = line.trim().strip_prefix("^CVOICE:") {
            let clean = rest.trim();
            let first = clean.split(',').next().unwrap_or("").trim();
            return match first {
                "0" => "Вкл (0)".into(),
                "1" => "Выкл (1)".into(),
                _ => clean.to_string(),
            };
        }
    }
    if raw.contains("ERROR") {
        "Не подд.".into()
    } else {
        "—".into()
    }
}

pub(super) fn is_hex_ucs2(s: &str) -> bool {
    s.len() >= 4 && s.len() % 4 == 0 && s.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn decode_ussd_payload(raw: &str, dcs: u8) -> String {
    let clean = raw.trim();
    if is_hex_ucs2(clean) && (dcs == 72 || clean.starts_with("04") || clean.starts_with("00")) {
        let decoded = decode_ucs2_hex(clean);
        if !decoded.is_empty() {
            return decoded;
        }
    }
    if (dcs == 15 || dcs == 0)
        && clean.len() >= 4
        && clean.len() % 2 == 0
        && clean.chars().all(|c| c.is_ascii_hexdigit())
    {
        if let Ok(bytes) = hex::decode(clean) {
            let septets = (bytes.len() * 8) / 7;
            let unpacked = decode_gsm7_packed(&bytes, septets, 0);
            let trimmed = unpacked.trim_end_matches('\0').trim_end_matches('@');
            if !trimmed.is_empty()
                && trimmed
                    .chars()
                    .all(|c| !c.is_control() || c == '\n' || c == '\r' || c == '\t')
            {
                return trimmed.to_string();
            }
        }
    }
    clean.to_string()
}

/// Parses MSISDN own phone number from `AT+CNUM` response (`+CNUM: "Name","+79161234567",145`).
pub(super) fn parse_cnum_response(raw: &str) -> String {
    for line in raw.lines() {
        if let Some(rest) = line.trim().strip_prefix("+CNUM:") {
            let parts: Vec<&str> = rest.split(',').collect();
            if let Some(raw_num) = parts.get(1) {
                let num = raw_num.trim().trim_matches('"').trim();
                if num.len() >= 3 && num.chars().any(|c| c.is_ascii_digit()) {
                    return num.to_string();
                }
            }
        }
    }
    String::new()
}
