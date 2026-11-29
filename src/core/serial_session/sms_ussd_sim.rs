use super::parsers::{decode_ussd_payload, extract_cusd_from_raw, is_hex_ucs2};
use super::SerialSession;
use crate::core::pdu::{
    decode_sms_deliver_pdu, decode_ucs2_hex, encode_gsm7_packed, encode_sms_submit_ucs2,
    encode_ucs2_hex, merge_multipart, DecodedSmsPart,
};
use anyhow::{anyhow, Result};
use std::collections::HashMap;
use std::io::Write;
use std::time::Duration;

impl SerialSession {
    /// Reads all SMS from modem memory via `AT+CMGF=0` + `AT+CMGL=4` and assembles UDH multipart SMS.
    pub fn sync_sms_cmgl(&mut self) -> Result<Vec<(Vec<u32>, DecodedSmsPart)>> {
        self.drain_rx();
        let _ = self.send_at("AT+CMGF=0", Duration::from_millis(800))?;
        let raw = self.send_at("AT+CMGL=4", Duration::from_secs(4))?;

        let lines: Vec<&str> = raw.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let mut single_items = Vec::new();
        let mut multipart_groups: HashMap<(String, u16), (Vec<u32>, Vec<DecodedSmsPart>)> =
            HashMap::new();

        let mut i = 0;
        while i < lines.len() {
            if let Some(rest) = lines[i].strip_prefix("+CMGL:") {
                let idx = rest
                    .split(',')
                    .next()
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .unwrap_or(0);
                if let Some(pdu_hex) = lines.get(i + 1) {
                    if let Some(part) = decode_sms_deliver_pdu(pdu_hex) {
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
                    }
                    i += 2;
                    continue;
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
        Ok(single_items)
    }

    pub fn delete_sms_index(&mut self, idx: u32) -> Result<String> {
        self.send_at(&format!("AT+CMGD={idx}"), Duration::from_secs(2))
    }

    /// Selects active SMS memory storage (`"SM"` for SIM card, `"ME"` for modem memory).
    pub fn select_sms_storage(&mut self, storage: &str) -> Result<String> {
        self.drain_rx();
        let cmd = format!("AT+CPMS=\"{storage}\",\"{storage}\",\"{storage}\"");
        let raw = self.send_at(&cmd, Duration::from_secs(2))?;
        if raw.contains("ERROR") || raw.contains("+CMS ERROR") {
            anyhow::bail!("Хранилище {storage} недоступно: {}", raw.trim());
        }
        Ok(raw)
    }

    /// Reads all SMS from a specific storage (`"SM"` or `"ME"`) via `AT+CPMS` + `AT+CMGL=4`.
    pub fn sync_sms_from_storage(&mut self, storage: &str) -> Result<Vec<(Vec<u32>, DecodedSmsPart)>> {
        self.select_sms_storage(storage)?;
        self.sync_sms_cmgl()
    }

    /// Reads all SMS from both SIM (`"SM"`) and modem memory (`"ME"`), returning `(storage, indices, part)`.
    /// Falls back to default active storage if the modem rejects explicit `AT+CPMS` switching.
    pub fn sync_sms_all_storages(&mut self) -> Result<Vec<(String, Vec<u32>, DecodedSmsPart)>> {
        let mut all = Vec::new();
        let mut any_ok = false;
        for storage in ["SM", "ME"] {
            if self.select_sms_storage(storage).is_ok() {
                any_ok = true;
                if let Ok(items) = self.sync_sms_cmgl() {
                    for (indices, part) in items {
                        all.push((storage.to_string(), indices, part));
                    }
                }
            }
        }
        if !any_ok {
            for (indices, part) in self.sync_sms_cmgl()? {
                all.push((String::new(), indices, part));
            }
        }
        Ok(all)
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
    /// Tries bulk `AT+CMGD=1,4` first and falls back to deleting each slot via `AT+CMGD=<idx>`.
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

    /// Sends an SMS in UCS-2 PDU mode (`AT+CMGF=0` -> `AT+CMGS=<tpdu_len>` -> `<pdu>\x1A`).
    pub fn send_sms_ucs2(&mut self, recipient: &str, text: &str, status_report: bool) -> Result<String> {
        self.drain_rx();
        self.send_at("AT+CMGF=0", Duration::from_secs(2))?;
        let (tpdu_len, pdu_hex) = encode_sms_submit_ucs2(recipient, text, status_report);
        let cmd = format!("AT+CMGS={tpdu_len}\r");
        self.port.write_all(cmd.as_bytes())?;
        let _ = self.port.flush();

        let prompt = self.read_until_terminal(Duration::from_secs(3), &[">"])?;
        if !prompt.contains('>') {
            return Err(anyhow!("Модем не выдал приглашение '>' на AT+CMGS: {}", prompt.trim()));
        }

        let mut body = pdu_hex.into_bytes();
        body.push(0x1A); // Ctrl+Z
        self.port.write_all(&body)?;
        let _ = self.port.flush();

        let resp = self.read_until_terminal(Duration::from_secs(15), &[])?;
        if resp.contains("ERROR") {
            return Err(anyhow!("Ошибка отправки SMS: {}", resp.trim()));
        }
        Ok(resp)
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

