use super::parsers::{decode_ussd_payload, extract_cusd_from_raw, is_hex_ucs2};
use super::SerialSession;
use crate::core::pdu::{
    decode_sms_deliver_pdu, decode_ucs2_hex, encode_gsm7_packed, encode_sms_submit_ucs2_multipart,
    encode_ucs2_hex, merge_multipart, DecodedSmsPart,
};
use anyhow::{anyhow, Result};
use std::collections::HashMap;
use std::io::Write;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct SmsSyncBundle {
    pub decoded: Vec<(String, Vec<u32>, DecodedSmsPart)>,
    /// Slot indices that were successfully decoded and are safe to delete after SQLite write.
    pub raw_slots: Vec<(String, u32)>,
    /// Slot indices present in storage that failed PDU decoding (never auto-deleted).
    pub undecoded_slots: Vec<(String, u32)>,
    pub sm_ok: bool,
    pub me_ok: bool,
    pub sm_read: u32,
    pub me_read: u32,
    pub sm_error: Option<String>,
    pub me_error: Option<String>,
    pub cmgl_truncated: bool,
}

fn is_urc_noise_line(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('^')
        || t.starts_with("+CDSI:")
        || t.starts_with("+CMTI:")
        || t.starts_with("+CLIP:")
        || t.starts_with("+CRING:")
        || t.starts_with("+CUSD:")
        || t.starts_with("+CREG:")
        || t.starts_with("+CGREG:")
        || t == "RING"
        || t == "NO CARRIER"
        || t == "BUSY"
}

fn is_hex_pdu_candidate(line: &str) -> bool {
    let t = line.trim();
    t.len() >= 14 && t.len() % 2 == 0 && t.bytes().all(|b| b.is_ascii_hexdigit())
}

impl SerialSession {
    /// Reads all SMS from modem memory via `AT+CMGF=0` + `AT+CMGL=4` and assembles UDH multipart SMS.
    pub fn sync_sms_cmgl(&mut self) -> Result<Vec<(Vec<u32>, DecodedSmsPart)>> {
        self.sync_sms_cmgl_with_raw().map(|(decoded, _)| decoded)
    }

    /// Reads SMS via `AT+CMGL=4` and returns decoded messages plus safe decoded slot indices.
    pub fn sync_sms_cmgl_with_raw(
        &mut self,
    ) -> Result<(Vec<(Vec<u32>, DecodedSmsPart)>, Vec<u32>)> {
        let (decoded, decoded_slots, _undecoded, _truncated) = self.sync_sms_cmgl_detailed()?;
        Ok((decoded, decoded_slots))
    }

    /// Reads SMS via `AT+CMGL=4` (8s timeout, checks terminal OK, skips URC noise between `+CMGL:` and PDU).
    /// Returns `(decoded_items, decoded_slot_indices, undecoded_slot_indices, truncated)`.
    fn sync_sms_cmgl_detailed(
        &mut self,
    ) -> Result<(Vec<(Vec<u32>, DecodedSmsPart)>, Vec<u32>, Vec<u32>, bool)> {
        self.drain_rx();
        let cmgf = self.send_at("AT+CMGF=0", Duration::from_millis(1200))?;
        if cmgf.contains("ERROR") || cmgf.contains("+CMS ERROR") {
            anyhow::bail!("AT+CMGF=0 ошибка: {}", cmgf.trim());
        }
        let raw = self.send_at("AT+CMGL=4", Duration::from_secs(8))?;
        if raw.contains("+CMS ERROR") || raw.lines().any(|l| l.trim() == "ERROR") {
            let short: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
            let tail: String = short.chars().take(120).collect();
            anyhow::bail!("AT+CMGL=4 ошибка: {tail}");
        }
        let has_ok = raw.lines().any(|l| l.trim() == "OK");
        let truncated = !has_ok;

        let lines: Vec<&str> = raw.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let mut single_items = Vec::new();
        let mut decoded_indices = Vec::new();
        let mut undecoded_indices = Vec::new();
        let mut multipart_groups: HashMap<(String, u16), (Vec<u32>, Vec<DecodedSmsPart>)> =
            HashMap::new();

        let mut i = 0;
        while i < lines.len() {
            if let Some(rest) = lines[i].strip_prefix("+CMGL:") {
                let idx_opt = rest
                    .split(',')
                    .next()
                    .and_then(|s| s.trim().parse::<u32>().ok());
                let idx = idx_opt.unwrap_or(0);

                // Skip any interleaved URC lines before locating the actual PDU line.
                let mut j = i + 1;
                while j < lines.len() && is_urc_noise_line(lines[j]) {
                    j += 1;
                }

                let mut decoded_this = false;
                if let Some(pdu_hex) = lines.get(j) {
                    if !pdu_hex.starts_with("+CMGL:") && *pdu_hex != "OK" && is_hex_pdu_candidate(pdu_hex) {
                        if let Some(part) = decode_sms_deliver_pdu(pdu_hex) {
                            decoded_this = true;
                            if let Some(raw_idx) = idx_opt {
                                decoded_indices.push(raw_idx);
                            }
                            if let Some(ref_num) = part.ref_num {
                                if part.total_parts > 1 {
                                    let entry = multipart_groups
                                        .entry((part.sender.clone(), ref_num))
                                        .or_insert_with(|| (Vec::new(), Vec::new()));
                                    entry.0.push(idx);
                                    entry.1.push(part);
                                } else {
                                    single_items.push((vec![idx], part));
                                }
                            } else {
                                single_items.push((vec![idx], part));
                            }
                            i = j + 1;
                            continue;
                        }
                    }
                }
                if !decoded_this {
                    if let Some(raw_idx) = idx_opt {
                        undecoded_indices.push(raw_idx);
                    }
                }
            }
            i += 1;
        }

        for (_, (indices, parts)) in multipart_groups {
            if let Some(first) = parts.first().cloned() {
                let merged_body = merge_multipart(parts);
                single_items.push((
                    indices,
                    DecodedSmsPart {
                        body: merged_body,
                        ..first
                    },
                ));
            }
        }
        Ok((single_items, decoded_indices, undecoded_indices, truncated))
    }

    pub fn delete_sms_index(&mut self, idx: u32) -> Result<String> {
        self.send_at(&format!("AT+CMGD={idx}"), Duration::from_secs(2))
    }

    /// Selects active SMS memory storage (`"SM"` for SIM card, `"ME"` for modem memory).
    pub fn select_sms_storage(&mut self, storage: &str) -> Result<String> {
        self.drain_rx();
        let cmd = format!("AT+CPMS=\"{storage}\",\"{storage}\",\"{storage}\"");
        let raw = self.send_at(&cmd, Duration::from_secs(3))?;
        if raw.contains("ERROR") || raw.contains("+CMS ERROR") || raw.trim().is_empty() {
            let short: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
            let tail: String = short.chars().take(100).collect();
            anyhow::bail!("Хранилище {storage} недоступно: {tail}");
        }
        Ok(raw)
    }

    /// Reads all SMS from a specific storage (`"SM"` or `"ME"`) via `AT+CPMS` + `AT+CMGL=4`.
    pub fn sync_sms_from_storage(&mut self, storage: &str) -> Result<Vec<(Vec<u32>, DecodedSmsPart)>> {
        self.select_sms_storage(storage)?;
        self.sync_sms_cmgl()
    }

    /// Reads all SMS from both SIM (`"SM"`) and modem memory (`"ME"`), returning `(storage, indices, part)`.
    pub fn sync_sms_all_storages(&mut self) -> Result<Vec<(String, Vec<u32>, DecodedSmsPart)>> {
        self.sync_sms_all_storages_with_raw().map(|b| b.decoded)
    }

    /// Reads both `"SM"` and `"ME"` explicitly, tracking per-storage success, truncation, and undecoded slots.
    pub fn sync_sms_all_storages_with_raw(&mut self) -> Result<SmsSyncBundle> {
        let mut decoded = Vec::new();
        let mut raw_slots = Vec::new();
        let mut undecoded_slots = Vec::new();
        let mut sm_ok = false;
        let mut me_ok = false;
        let mut sm_read = 0u32;
        let mut me_read = 0u32;
        let mut sm_error: Option<String> = None;
        let mut me_error: Option<String> = None;
        let mut cmgl_truncated = false;

        for storage in ["SM", "ME"] {
            match self.select_sms_storage(storage) {
                Ok(_) => match self.sync_sms_cmgl_detailed() {
                    Ok((items, dec_idx, undec_idx, truncated)) => {
                        let count = items.len() as u32;
                        if truncated {
                            cmgl_truncated = true;
                        }
                        if storage == "SM" {
                            sm_ok = !truncated;
                            sm_read = count;
                            if truncated {
                                sm_error = Some("SM: ответ AT+CMGL=4 оборвался без OK".into());
                            }
                        } else {
                            me_ok = !truncated;
                            me_read = count;
                            if truncated {
                                me_error = Some("ME: ответ AT+CMGL=4 оборвался без OK".into());
                            }
                        }
                        for (indices, part) in items {
                            decoded.push((storage.to_string(), indices, part));
                        }
                        for idx in dec_idx {
                            raw_slots.push((storage.to_string(), idx));
                        }
                        for idx in undec_idx {
                            undecoded_slots.push((storage.to_string(), idx));
                        }
                    }
                    Err(e) => {
                        if storage == "SM" {
                            sm_error = Some(format!("SM: {e}"));
                        } else {
                            me_error = Some(format!("ME: {e}"));
                        }
                    }
                },
                Err(e) => {
                    if storage == "SM" {
                        sm_error = Some(format!("{e}"));
                    } else {
                        me_error = Some(format!("{e}"));
                    }
                }
            }
        }

        if !sm_ok && !me_ok && sm_error.is_some() && me_error.is_some() {
            // Last-resort fallback: try reading active storage directly.
            if let Ok((items, dec_idx, undec_idx, truncated)) = self.sync_sms_cmgl_detailed() {
                if truncated {
                    cmgl_truncated = true;
                }
                for (indices, part) in items {
                    decoded.push((String::new(), indices, part));
                }
                for idx in dec_idx {
                    raw_slots.push((String::new(), idx));
                }
                for idx in undec_idx {
                    undecoded_slots.push((String::new(), idx));
                }
            }
        } else if me_ok {
            // Keep modem storage active so new incoming SMS land in ME rather than 5-slot SM.
            let _ = self.select_sms_storage("ME");
        }

        Ok(SmsSyncBundle {
            decoded,
            raw_slots,
            undecoded_slots,
            sm_ok,
            me_ok,
            sm_read,
            me_read,
            sm_error,
            me_error,
            cmgl_truncated,
        })
    }

    /// Lists raw slot indices currently present in the active SMS storage (including undecodable slots).
    fn list_sms_slot_indices(&mut self) -> Vec<u32> {
        self.drain_rx();
        let _ = self.send_at("AT+CMGF=0", Duration::from_millis(800));
        let Ok(raw) = self.send_at("AT+CMGL=4", Duration::from_secs(4)) else {
            return Vec::new();
        };
        let mut indices = Vec::new();
        for line in raw.lines().map(str::trim) {
            if let Some(rest) = line.strip_prefix("+CMGL:") {
                if let Some(idx) = rest
                    .split(',')
                    .next()
                    .and_then(|s| s.trim().parse::<u32>().ok())
                {
                    indices.push(idx);
                }
            }
        }
        indices
    }

    /// Clears all SMS messages from the given storage (`"SM"` for SIM card, `"ME"` for modem).
    pub fn clear_sms_storage(&mut self, storage: &str) -> Result<usize> {
        self.select_sms_storage(storage)?;
        let indices = self.list_sms_slot_indices();
        let count = indices.len();
        if count == 0 {
            return Ok(0);
        }

        let bulk = self.send_at("AT+CMGD=1,4", Duration::from_secs(4))?;
        if !bulk.contains("ERROR") && !bulk.contains("+CMS ERROR") {
            return Ok(count);
        }

        let mut deleted = 0usize;
        for idx in indices {
            if let Ok(resp) = self.delete_sms_index(idx) {
                if !resp.contains("ERROR") && !resp.contains("+CMS ERROR") {
                    deleted += 1;
                }
            }
        }
        Ok(deleted)
    }

    /// Unlocks SIM card using `AT+CPIN="<pin>"` (should be called at most once per modem session).
    pub fn unlock_sim_pin(&mut self, pin: &str) -> Result<bool> {
        let clean = pin.trim();
        if clean.len() < 4 || clean.len() > 8 || !clean.chars().all(|c| c.is_ascii_digit()) {
            return Err(anyhow!("PIN должен содержать от 4 до 8 цифр"));
        }
        self.drain_rx();
        let resp = self.send_at(&format!("AT+CPIN=\"{clean}\""), Duration::from_secs(3))?;
        Ok(!resp.contains("ERROR") && !resp.contains("+CME ERROR"))
    }

    /// Sends an SMS (or UDH multipart SMS if > 70 UCS-2 code units) via `AT+CMGF=0` + `AT+CMGS`.
    pub fn send_sms_ucs2(&mut self, recipient: &str, text: &str, status_report: bool) -> Result<String> {
        self.drain_rx();
        self.send_at("AT+CMGF=0", Duration::from_secs(2))?;
        let parts = encode_sms_submit_ucs2_multipart(recipient, text, status_report);
        let mut last_resp = String::new();
        for (part_idx, (tpdu_len, pdu_hex)) in parts.iter().enumerate() {
            if part_idx > 0 {
                std::thread::sleep(Duration::from_millis(250));
            }
            let cmd = format!("AT+CMGS={tpdu_len}\r");
            self.port.write_all(cmd.as_bytes())?;
            let _ = self.port.flush();

            let prompt = self.read_until_terminal(Duration::from_secs(3), &[">"])?;
            if !prompt.contains('>') {
                return Err(anyhow!("Модем не выдал приглашение '>' на AT+CMGS: {}", prompt.trim()));
            }

            let mut body = pdu_hex.as_bytes().to_vec();
            body.push(0x1A); // Ctrl+Z
            self.port.write_all(&body)?;
            let _ = self.port.flush();

            let resp = self.read_until_terminal(Duration::from_secs(15), &[])?;
            if resp.contains("ERROR") || resp.contains("+CMS ERROR") {
                return Err(anyhow!("Ошибка отправки SMS (часть {}): {}", part_idx + 1, resp.trim()));
            }
            last_resp = resp;
        }
        Ok(last_resp)
    }

    /// Sends a USSD query on Huawei E173 with GSM-7 (DCS 15) or UCS-2 (DCS 72), waiting for actual `+CUSD:`.
    /// Returns `(decoded_text, raw_debug_trace)`.
    pub fn send_ussd(&mut self, code: &str, dcs: u8) -> Result<(String, String)> {
        self.drain_rx();
        let clean_code = code.trim();
        let encoded = if dcs == 72 {
            encode_ucs2_hex(clean_code)
        } else {
            encode_gsm7_packed(clean_code)
        };

        let first_cmd = format!("AT+CUSD=1,\"{encoded}\",{dcs}");
        self.port.write_all(format!("{first_cmd}\r").as_bytes())?;
        let _ = self.port.flush();

        let mut raw = self.read_ussd_response(Duration::from_secs(15))?;
        let mut trace = format!("TX: {first_cmd}\nRX: {}", raw.trim());

        // Fallback to plain-text USSD if firmware rejected packed GSM-7 or timed out without +CUSD:
        if !raw.contains("+CUSD:") && dcs == 15 {
            let fallback_cmd = format!("AT+CUSD=1,\"{clean_code}\",15");
            self.drain_rx();
            self.port.write_all(format!("{fallback_cmd}\r").as_bytes())?;
            let _ = self.port.flush();
            let raw_fb = self.read_ussd_response(Duration::from_secs(15))?;
            trace.push_str(&format!("\nFALLBACK TX: {fallback_cmd}\nRX: {}", raw_fb.trim()));
            if raw_fb.contains("+CUSD:") || !raw_fb.trim().is_empty() {
                raw = raw_fb;
            }
        }

        if let Some((status, payload, rdcs)) = extract_cusd_from_raw(&raw) {
            let decoded = if payload.is_empty() {
                match status {
                    2 => "Сессия USSD завершена сетью (status 2)".into(),
                    4 => "Операция не поддерживается сетью (status 4)".into(),
                    5 => "Таймаут сети USSD (status 5)".into(),
                    _ => format!("Пустой ответ +CUSD (status {status})"),
                }
            } else {
                decode_ussd_payload(&payload, rdcs)
            };
            return Ok((decoded, trace));
        }

        if raw.contains("ERROR") {
            return Err(anyhow!("Модем отклонил USSD: {}", raw.trim()));
        }
        Err(anyhow!(
            "Сеть не прислала +CUSD за 15 сек (сырой ответ: {})",
            raw.trim()
        ))
    }

    /// Reads SIM phonebook entries (`AT+CPBR=1,250`) decoding UCS-2 names.
    pub fn read_sim_contacts(&mut self) -> Result<Vec<(u32, String, String)>> {
        self.drain_rx();
        let _ = self.send_at("AT+CSCS=\"UCS2\"", Duration::from_secs(1));
        let _ = self.send_at("AT+CPBS=\"SM\"", Duration::from_secs(1));
        let raw = self.send_at("AT+CPBR=1,250", Duration::from_secs(4))?;

        let mut list = Vec::new();
        for line in raw.lines() {
            if let Some(rest) = line.trim().strip_prefix("+CPBR:") {
                let parts: Vec<&str> = rest.splitn(4, ',').collect();
                if parts.len() >= 4 {
                    let idx = parts[0].trim().parse::<u32>().unwrap_or(0);
                    let number = parts[1].trim().trim_matches('"').to_string();
                    let raw_name = parts[3].trim().trim_matches('"');
                    let name = if is_hex_ucs2(raw_name) {
                        decode_ucs2_hex(raw_name)
                    } else {
                        raw_name.to_string()
                    };
                    if !number.is_empty() {
                        list.push((idx, name, number));
                    }
                }
            }
        }
        Ok(list)
    }

    /// Writes a contact to SIM card in UCS-2 encoding (`AT+CPBW`).
    pub fn write_sim_contact(&mut self, name: &str, number: &str) -> Result<String> {
        self.drain_rx();
        let _ = self.send_at("AT+CSCS=\"UCS2\"", Duration::from_secs(1));
        let _ = self.send_at("AT+CPBS=\"SM\"", Duration::from_secs(1));
        let ucs2_name = encode_ucs2_hex(name.trim());
        let toa = if number.trim().starts_with('+') { 145 } else { 129 };
        self.send_at(
            &format!("AT+CPBW=,\"{}\",{toa},\"{ucs2_name}\"", number.trim()),
            Duration::from_secs(2),
        )
    }

    /// Queries SIM phonebook usage via `AT+CPBS="SM"` + `AT+CPBS?`, returning `(used, total)`.
    pub fn query_sim_phonebook_usage(&mut self) -> Result<(u32, u32)> {
        self.drain_rx();
        let _ = self.send_at("AT+CPBS=\"SM\"", Duration::from_secs(1));
        let raw = self.send_at("AT+CPBS?", Duration::from_secs(2))?;
        for line in raw.lines() {
            if let Some(rest) = line.trim().strip_prefix("+CPBS:") {
                let parts: Vec<&str> = rest.split(',').collect();
                if parts.len() >= 3 {
                    let used = parts[1].trim().parse::<u32>().unwrap_or(0);
                    let total = parts[2].trim().parse::<u32>().unwrap_or(0);
                    return Ok((used, total));
                }
            }
        }
        Err(anyhow!("Не удалось разобрать AT+CPBS?: {}", raw.trim()))
    }

    /// Queries SMS counts for SIM (`"SM"`) and modem memory (`"ME"`), returning `(sm_counts, me_counts)`.
    pub fn query_sms_storage_usage(&mut self) -> (Option<(u32, u32)>, Option<(u32, u32)>) {
        let mut sm = None;
        let mut me = None;
        if let Ok(raw) = self.select_sms_storage("SM") {
            sm = parse_cpms_pair(&raw);
        }
        if let Ok(raw) = self.select_sms_storage("ME") {
            me = parse_cpms_pair(&raw);
        }
        (sm, me)
    }

    /// Deletes a contact entry from SIM phonebook at `index` via `AT+CPBW=<index>`.
    pub fn delete_sim_contact(&mut self, index: u32) -> Result<String> {
        self.drain_rx();
        let _ = self.send_at("AT+CPBS=\"SM\"", Duration::from_secs(1));
        self.send_at(&format!("AT+CPBW={index}"), Duration::from_secs(2))
    }

    /// Queries current call state via `AT+CLCC` (`0`=Active, `2`=Dialing, `3`=Alerting, `4`=Incoming).
    pub fn query_call_state_clcc(&mut self) -> Result<Option<(u8, String)>> {
        let raw = self.send_at("AT+CLCC", Duration::from_millis(800))?;
        for line in raw.lines() {
            if let Some(rest) = line.trim().strip_prefix("+CLCC:") {
                let parts: Vec<&str> = rest.split(',').collect();
                if parts.len() >= 3 {
                    let stat = parts[2].trim().parse::<u8>().unwrap_or(255);
                    let number = parts
                        .get(5)
                        .map(|s| s.trim().trim_matches('"').to_string())
                        .unwrap_or_default();
                    return Ok(Some((stat, number)));
                }
            }
        }
        Ok(None)
    }
}

fn parse_cpms_pair(raw: &str) -> Option<(u32, u32)> {
    for line in raw.lines() {
        if let Some(rest) = line.trim().strip_prefix("+CPMS:") {
            let nums: Vec<u32> = rest
                .split(',')
                .filter_map(|p| p.trim().parse::<u32>().ok())
                .collect();
            if nums.len() >= 2 {
                return Some((nums[0], nums[1]));
            }
        }
    }
    None
}

