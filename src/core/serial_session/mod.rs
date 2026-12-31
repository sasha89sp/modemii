mod parsers;
mod sms_ussd_sim;

pub use parsers::{decode_ussd_payload, is_valid_imei};

use crate::core::at_parser::parse_urc;
use crate::core::events::{ModemSnapshot, UrcEvent};
use anyhow::{Context, Result};
use parsers::{
    extract_first_value, is_cusd_complete, parse_cardlock_response, parse_cnum_response,
    parse_cops_response, parse_creg_lac_cid, parse_csq_response, parse_cvoice_response,
    parse_imei_response, parse_imsi_response, parse_sysinfo_response,
};
use serialport::SerialPort;
use std::io::{Read, Write};
use std::time::{Duration, Instant};

pub struct SerialSession {
    pub(super) port_name: String,
    pub(super) port: Box<dyn SerialPort>,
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
    pub(super) fn read_until_terminal(
        &mut self,
        timeout: Duration,
        extra_stops: &[&str],
    ) -> Result<String> {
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
    pub(super) fn read_ussd_response(&mut self, timeout: Duration) -> Result<String> {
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
        let _ = self.send_at("AT+CPMS=\"ME\",\"ME\",\"ME\"", Duration::from_millis(500));

        let mut imei_opt = parse_imei_response(
            &self.send_at("AT+CGSN", Duration::from_millis(800)).unwrap_or_default(),
        );
        if imei_opt.is_none() {
            // Retry once in case Huawei URC (^BOOT:, ^RSSI:, etc.) arrived mid-response.
            self.drain_rx();
            std::thread::sleep(Duration::from_millis(80));
            imei_opt = parse_imei_response(
                &self.send_at("AT+CGSN", Duration::from_millis(800)).unwrap_or_default(),
            );
        }
        let imei = imei_opt.unwrap_or_else(|| format!("UNKNOWN_{}", self.port_name));
        let imsi = parse_imsi_response(
            &self.send_at("AT+CIMI", Duration::from_millis(800)).unwrap_or_default(),
        )
        .unwrap_or_else(|| "—".into());
        let firmware = extract_first_value(&self.send_at("AT+CGMR", Duration::from_millis(800)).unwrap_or_default())
            .unwrap_or_else(|| "Huawei E173".into());
        let cardlock_raw = self
            .send_at("AT^CARDLOCK?", Duration::from_millis(800))
            .unwrap_or_default();
        let cardlock = parse_cardlock_response(&cardlock_raw);

        let cpin_raw = self.send_at("AT+CPIN?", Duration::from_millis(800)).unwrap_or_default();
        let sim_ready = cpin_raw.contains("READY");
        let sim_pin_required = !sim_ready && cpin_raw.contains("SIM PIN");

        let (signal_percent, signal_dbm) = if sim_ready {
            let csq_raw = self.send_at("AT+CSQ", Duration::from_millis(800)).unwrap_or_default();
            parse_csq_response(&csq_raw)
        } else {
            (0, -113)
        };

        let operator_name = if sim_ready {
            let cops_raw = self.send_at("AT+COPS?", Duration::from_millis(1200)).unwrap_or_default();
            parse_cops_response(&cops_raw, &imsi)
        } else if sim_pin_required {
            "Требуется PIN-код SIM".into()
        } else {
            "Нет SIM-карты".into()
        };

        let network_type = if sim_ready {
            let sys_raw = self.send_at("AT^SYSINFO", Duration::from_millis(800)).unwrap_or_default();
            parse_sysinfo_response(&sys_raw)
        } else if sim_pin_required {
            "SIM PIN".into()
        } else {
            "SIM отсутствует".into()
        };

        let own_number = if sim_ready {
            let cnum_raw = self.send_at("AT+CNUM", Duration::from_millis(500)).unwrap_or_default();
            parse_cnum_response(&cnum_raw)
        } else {
            String::new()
        };

        let (lac, cell_id) = if sim_ready {
            let _ = self.send_at("AT+CREG=2", Duration::from_millis(350));
            let creg_raw = self.send_at("AT+CREG?", Duration::from_millis(600)).unwrap_or_default();
            parse_creg_lac_cid(&creg_raw)
        } else {
            ("—".into(), "—".into())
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
            own_number,
            sim_pin_required,
            lac,
            cell_id,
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
}
