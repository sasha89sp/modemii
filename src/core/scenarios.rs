use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ErrorPolicy {
    Stop,
    ContinueAndLog,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CallTimelineAction {
    PlayWav { at_sec: u32, file_name: String },
    SendDtmf { at_sec: u32, digits: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ScenarioStep {
    DetectOwnNumber {
        ussd_code: String,
        parse_balance_too: bool,
    },
    UssdQuery {
        ussd_code: String,
        dcs: u8,
    },
    CheckBalance {
        ussd_code: String,
        wait_sms_timeout_sec: Option<u32>,
        sender_filter: Option<String>,
    },
    SendSms {
        recipient: String,
        text: String,
        min_balance_threshold: Option<f64>,
    },
    Pause {
        duration_sec: u32,
    },
    VoiceCall {
        number: String,
        duration_sec: u32,
        timeline: Vec<CallTimelineAction>,
    },
    SendDtmf {
        digits: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scenario {
    pub id: String,
    pub name: String,
    pub operator_filter: Option<String>,
    pub auto_run_on_register: bool,
    pub error_policy: ErrorPolicy,
    pub steps: Vec<ScenarioStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioRunResult {
    pub timestamp: String,
    pub modem_label: String,
    pub imei: String,
    pub imsi: String,
    pub scenario_name: String,
    pub own_number: String,
    pub balance_start: f64,
    pub balance_end: f64,
    pub balance_diff: f64,
    pub balance_matched: bool,
}

impl ScenarioRunResult {
    pub fn evaluate_balance(start: f64, end: f64) -> (f64, bool) {
        let diff = ((end - start) * 100.0).round() / 100.0;
        (diff, diff.abs() < 0.005)
    }
}

#[derive(Default)]
pub struct AutoRunGuard {
    executed_sessions: HashSet<String>,
}

impl AutoRunGuard {
    /// Prevents duplicate auto-runs for the same SIM/IMEI session.
    pub fn try_claim(&mut self, imei: &str, imsi: &str) -> bool {
        self.executed_sessions.insert(format!("{imei}:{imsi}"))
    }
}
