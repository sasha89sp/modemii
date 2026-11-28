use crate::core::at_parser::{decode_mcc_mnc, parse_urc, rssi_to_percent_dbm};
use crate::core::events::{ModemSnapshot, UrcEvent};
use crate::core::pdu::{
    decode_gsm7_packed, decode_sms_deliver_pdu, decode_ucs2_hex, encode_gsm7_packed,
    encode_sms_submit_ucs2, encode_ucs2_hex, merge_multipart, DecodedSmsPart,
};
use anyhow::{anyhow, Context, Result};
use serialport::SerialPort;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::time::{Duration, Instant};

pub struct SerialSession {
    port_name: String,
    port: Box<dyn SerialPort>,
}

impl SerialSession {
    pub fn open(port_name: &str, baud_rate: u32) -> Result<Self> {
        let port = serialport::new(port_name, baud_rate)
            .timeout(Duration::from_millis(120))
            .open()
            .with_context(|| format!("Не удалось открыть COM-порт {port_name}"))?;
        Ok(Self {
            port_name: port_name.to_string(),
            port,
        })
    }

    pub fn port_name(&self) -> &str {
        &self.port_name
    }

    /// Drains stale bytes waiting in the serial RX buffer before sending a fresh command.
    pub fn drain_rx(&mut self) {
        let mut buf = [0u8; 512];
        for _ in 0..4 {
            match self.port.read(&mut buf) {
                Ok(n) if n > 0 => continue,
                _ => break,
            }
        }
    }

    /// Sends an AT command terminated with `\r` and collects lines until `OK`, `ERROR`, or timeout.
    pub fn send_at(&mut self, cmd: &str, timeout: Duration) -> Result<String> {
        let mut payload = cmd.trim().to_string();
        payload.push('\r');
        self.port.write_all(payload.as_bytes())?;
        let _ = self.port.flush();
        self.read_until_terminal(timeout, &[])
    }

    /// Reads raw bytes from the COM port until a terminal AT token or extra marker is seen.
    fn read_until_terminal(&mut self, timeout: Duration, extra_stops: &[&str]) -> Result<String> {
        let deadline = Instant::now() + timeout;
        let mut buf = [0u8; 512];
        let mut acc = String::new();

        while Instant::now() < deadline {
            match self.port.read(&mut buf) {
                Ok(n) if n > 0 => {
                    acc.push_str(&String::from_utf8_lossy(&buf[..n]));
                    for stop in extra_stops {
                        if acc.contains(stop) {
                            return Ok(acc);
                        }
                    }
                    let has_done = acc.lines().any(|l| {
                        let t = l.trim();
                        t == "OK"
                            || t == "ERROR"
                            || t.starts_with("+CME ERROR")
                            || t.starts_with("+CMS ERROR")
                            || t == "NO CARRIER"
                            || t == "BUSY"
                    });
                    if has_done {
                        break;
                    }
                }
                Ok(_) => std::thread::sleep(Duration::from_millis(15)),
                Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => {
                    std::thread::sleep(Duration::from_millis(15));
                }
                Err(e) => return Err(e.into()),
            }
        }
        Ok(acc)
    }

    /// Waits specifically for a complete `+CUSD:` network reply, ignoring the immediate `OK` ack.
    fn read_ussd_response(&mut self, timeout: Duration) -> Result<String> {
        let deadline = Instant::now() + timeout;
        let mut buf = [0u8; 512];
        let mut acc = String::new();
        let mut cusd_seen_at: Option<Instant> = None;

        while Instant::now() < deadline {
            match self.port.read(&mut buf) {
                Ok(n) if n > 0 => {
                    acc.push_str(&String::from_utf8_lossy(&buf[..n]));
                    if acc.contains("+CUSD:") {
                        cusd_seen_at = Some(Instant::now());
                        if is_cusd_complete(&acc) {
                            // Small grace wait for trailing CRLF
                            std::thread::sleep(Duration::from_millis(60));
                            break;
                        }
                    } else if acc.lines().any(|l| {
                        let t = l.trim();
                        t == "ERROR"
                            || t.starts_with("+CME ERROR")
                            || t.starts_with("+CMS ERROR")
                    }) {
                        break;
                    }
                }
                Ok(_) => {
                    if let Some(seen) = cusd_seen_at {
                        if seen.elapsed() >= Duration::from_millis(500) {
                            break;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => {
                    if let Some(seen) = cusd_seen_at {
                        if seen.elapsed() >= Duration::from_millis(500) {
                            break;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => return Err(e.into()),
            }
        }
        Ok(acc)
    }

    /// Reads any pending unsolicited result codes (URCs) without sending a command.
    pub fn poll_urcs(&mut self) -> Vec<UrcEvent> {
        let mut buf = [0u8; 512];
        let mut acc = String::new();
        for _ in 0..4 {
            match self.port.read(&mut buf) {
                Ok(n) if n > 0 => acc.push_str(&String::from_utf8_lossy(&buf[..n])),
                _ => break,
            }
        }
        acc.lines().filter_map(parse_urc).collect()
    }

    /// Initializes Huawei E173 URC modes and queries full telemetry into a `ModemSnapshot`.
    pub fn probe_snapshot(
        &mut self,
        port_audio: Option<String>,
        port_ras: Option<String>,
        index: usize,
    ) -> Result<ModemSnapshot> {
        self.drain_rx();
        let _ = self.send_at("ATE0", Duration::from_millis(500));
        let _ = self.send_at("AT+CMEE=2", Duration::from_millis(500));
        let _ = self.send_at("AT+CLIP=1", Duration::from_millis(500));
        let _ = self.send_at("AT+CNMI=2,1,0,2,0", Duration::from_millis(500));

        let imei = extract_first_value(&self.send_at("AT+CGSN", Duration::from_millis(800)).unwrap_or_default())
            .unwrap_or_else(|| format!("UNKNOWN_{}", self.port_name));
        let imsi = extract_first_value(&self.send_at("AT+CIMI", Duration::from_millis(800)).unwrap_or_default())
            .unwrap_or_else(|| "—".into());
        let firmware = extract_first_value(&self.send_at("AT+CGMR", Duration::from_millis(800)).unwrap_or_default())
            .unwrap_or_else(|| "Huawei E173".into());
        let cardlock_raw = self
            .send_at("AT^CARDLOCK?", Duration::from_millis(800))
            .unwrap_or_default();
        let cardlock = parse_cardlock_response(&cardlock_raw);

        let cpin_raw = self.send_at("AT+CPIN?", Duration::from_millis(800)).unwrap_or_default();
        let sim_ready = cpin_raw.contains("READY");

        let (signal_percent, signal_dbm) = if sim_ready {
            let csq_raw = self.send_at("AT+CSQ", Duration::from_millis(800)).unwrap_or_default();
            parse_csq_response(&csq_raw)
        } else {
            (0, -113)
        };

        let operator_name = if sim_ready {
            let cops_raw = self.send_at("AT+COPS?", Duration::from_millis(1200)).unwrap_or_default();
            parse_cops_response(&cops_raw, &imsi)
        } else {
            "Нет SIM-карты".into()
        };

        let network_type = if sim_ready {
            let sys_raw = self.send_at("AT^SYSINFO", Duration::from_millis(800)).unwrap_or_default();
            parse_sysinfo_response(&sys_raw)
        } else {
            "SIM отсутствует".into()
        };

        let cvoice_status = self.query_cvoice_status();

        let short_op = operator_name.split(' ').next().unwrap_or("Модем");
        let label = format!("{short_op}-{index} ({})", self.port_name);

        Ok(ModemSnapshot {
            modem_id: imei.clone(),
            label,
            port_at: self.port_name.clone(),
            port_audio,
            port_ras,
            imei,
            imsi,
            firmware,
            cardlock,
            cvoice_status,
            operator_name,
            network_type,
            signal_percent,
            signal_dbm,
            sim_ready,
            balance: None,
        })
    }

    /// Queries voice PCM capability via `AT^CVOICE?` (`0` = enabled, `1` = disabled).
    pub fn query_cvoice_status(&mut self) -> String {
        let raw = self
            .send_at("AT^CVOICE?", Duration::from_millis(800))
            .unwrap_or_default();
        parse_cvoice_response(&raw)
    }

    /// Runs a comprehensive one-click AT diagnostic sweep for the Debug module.
    pub fn run_full_diagnostics(&mut self) -> Vec<(String, String)> {
        self.drain_rx();
        let cmds = [
            "ATI",
            "AT+CGMR",
            "AT+CGSN",
            "AT+CIMI",
            "AT+CPIN?",
            "AT+CSQ",
            "AT+CREG?",
            "AT+COPS?",
            "AT^SYSINFO",
            "AT+CSCS?",
            "AT+CUSD?",
            "AT+CNMI?",
            "AT+CPMS?",
            "AT^CARDLOCK?",
            "AT^CVOICE?",
        ];
        let mut results = Vec::with_capacity(cmds.len());
        for cmd in cmds {
            let reply = self
                .send_at(cmd, Duration::from_millis(1200))
                .unwrap_or_else(|e| format!("ERR: {e}"));
            let compact = reply
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(" | ");
            results.push((cmd.to_string(), compact));
        }
        results
    }

    /// Queries `AT+CNMI?` and `AT+CPMS?` for SMS diagnostics card.
    pub fn query_sms_diagnostics(&mut self) -> (String, String) {
        let cnmi = self
            .send_at("AT+CNMI?", Duration::from_millis(800))
            .unwrap_or_default()
            .lines()
            .find(|l| l.trim().starts_with("+CNMI:"))
            .map(|l| l.trim().to_string())
            .unwrap_or_else(|| "+CNMI: —".into());
        let cpms = self
            .send_at("AT+CPMS?", Duration::from_millis(800))
            .unwrap_or_default()
            .lines()
            .find(|l| l.trim().starts_with("+CPMS:"))
            .map(|l| l.trim().to_string())
            .unwrap_or_else(|| "+CPMS: —".into());
        (cnmi, cpms)
    }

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

/// Checks if the accumulated buffer already contains a complete `+CUSD:` response.
fn is_cusd_complete(acc: &str) -> bool {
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
fn extract_cusd_from_raw(raw: &str) -> Option<(u8, String, u8)> {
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

fn extract_first_value(raw: &str) -> Option<String> {
    raw.lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && *l != "OK" && *l != "ERROR" && !l.starts_with("AT"))
        .map(ToString::to_string)
}

fn parse_csq_response(raw: &str) -> (u8, i16) {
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

fn parse_cops_response(raw: &str, imsi: &str) -> String {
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

fn parse_sysinfo_response(raw: &str) -> String {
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

fn parse_cardlock_response(raw: &str) -> String {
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

fn parse_cvoice_response(raw: &str) -> String {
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

fn is_hex_ucs2(s: &str) -> bool {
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
