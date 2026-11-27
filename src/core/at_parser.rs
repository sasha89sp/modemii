use crate::core::events::UrcEvent;
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CommandPriority {
    Background = 1,
    Interactive = 2,
    Critical = 3,
}

#[derive(Debug, Clone)]
pub struct AtCommand {
    pub id: u64,
    pub command: String,
    pub priority: CommandPriority,
    pub timeout: Duration,
}

impl PartialEq for AtCommand {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl Eq for AtCommand {}

impl Ord for AtCommand {
    fn cmp(&self, other: &Self) -> Ordering {
        self.priority
            .cmp(&other.priority)
            .then_with(|| other.id.cmp(&self.id))
    }
}

impl PartialOrd for AtCommand {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Default)]
pub struct AtCommandQueue {
    heap: BinaryHeap<AtCommand>,
    next_id: u64,
}

impl AtCommandQueue {
    pub fn push(&mut self, command: impl Into<String>, priority: CommandPriority, timeout: Duration) {
        self.next_id += 1;
        self.heap.push(AtCommand {
            id: self.next_id,
            command: command.into(),
            priority,
            timeout,
        });
    }

    pub fn pop(&mut self) -> Option<AtCommand> {
        self.heap.pop()
    }
}

/// Parses Huawei E173 unsolicited result codes (URC).
pub fn parse_urc(line: &str) -> Option<UrcEvent> {
    let trimmed = line.trim();
    if trimmed == "RING" {
        return Some(UrcEvent::Ring);
    }
    if let Some(rest) = trimmed.strip_prefix("+CMTI:") {
        let parts: Vec<&str> = rest.split(',').collect();
        if parts.len() == 2 {
            let storage = parts[0].trim().trim_matches('"').to_string();
            if let Ok(index) = parts[1].trim().parse::<u32>() {
                return Some(UrcEvent::IncomingSms { storage, index });
            }
        }
    }
    if let Some(rest) = trimmed.strip_prefix("+CDS:") {
        return Some(UrcEvent::DeliveryReport {
            raw: rest.trim().to_string(),
        });
    }
    if let Some(rest) = trimmed.strip_prefix("+CLIP:") {
        if let Some(first) = rest.split(',').next() {
            let number = first.trim().trim_matches('"').to_string();
            return Some(UrcEvent::CallerId { number });
        }
    }
    if let Some(rest) = trimmed.strip_prefix("^CONN:") {
        let parts: Vec<&str> = rest.split(',').collect();
        if parts.len() >= 2 {
            let call_id = parts[0].trim().parse().unwrap_or(1);
            let call_type = parts[1].trim().parse().unwrap_or(0);
            return Some(UrcEvent::CallConnected { call_id, call_type });
        }
    }
    if let Some(rest) = trimmed.strip_prefix("^CEND:") {
        let parts: Vec<&str> = rest.split(',').collect();
        if parts.len() >= 2 {
            let call_id = parts[0].trim().parse().unwrap_or(1);
            let duration_sec = parts[1].trim().parse().unwrap_or(0);
            return Some(UrcEvent::CallEnded {
                call_id,
                duration_sec,
            });
        }
    }
    if let Some(rest) = trimmed.strip_prefix("^RSSI:") {
        if let Ok(rssi) = rest.trim().parse::<u8>() {
            return Some(UrcEvent::SignalStrength { rssi });
        }
    }
    if let Some(rest) = trimmed.strip_prefix("+CUSD:") {
        let parts: Vec<&str> = rest.splitn(3, ',').collect();
        let status = parts.first().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        let text = parts
            .get(1)
            .map(|s| s.trim().trim_matches('"').to_string())
            .unwrap_or_default();
        let dcs = parts.get(2).and_then(|s| s.trim().parse().ok()).unwrap_or(15);
        return Some(UrcEvent::UssdResponse { status, text, dcs });
    }
    None
}

pub fn rssi_to_percent_dbm(rssi: u8) -> (u8, i16) {
    if rssi == 99 || rssi == 0 {
        return (0, -113);
    }
    let clamped = rssi.min(31);
    let pct = ((clamped as f32 / 31.0) * 100.0).round() as u8;
    let dbm = -113 + (clamped as i16) * 2;
    (pct, dbm)
}

pub fn decode_mcc_mnc(code: &str) -> &'static str {
    match code.trim() {
        "25001" => "МТС (250-01)",
        "25002" => "МегаФон (250-02)",
        "25020" => "Tele2 (250-20)",
        "25099" => "Билайн (250-99)",
        _ => "Неизвестный оператор",
    }
}
