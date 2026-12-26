use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModemSnapshot {
    pub modem_id: String,
    pub label: String,
    pub port_at: String,
    pub port_audio: Option<String>,
    pub port_ras: Option<String>,
    pub imei: String,
    pub imsi: String,
    pub firmware: String,
    #[serde(default)]
    pub cardlock: String,
    #[serde(default)]
    pub cvoice_status: String,
    pub operator_name: String,
    pub network_type: String,
    pub signal_percent: u8,
    pub signal_dbm: i16,
    pub sim_ready: bool,
    pub balance: Option<String>,
    #[serde(default)]
    pub own_number: String,
    #[serde(default)]
    pub sim_pin_required: bool,
    #[serde(default)]
    pub lac: String,
    #[serde(default)]
    pub cell_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum UrcEvent {
    IncomingSms { storage: String, index: u32 },
    DeliveryReport { raw: String },
    Ring,
    CallerId { number: String },
    CallConnected { call_id: u8, call_type: u8 },
    CallEnded { call_id: u8, duration_sec: u32 },
    UssdResponse { status: u8, text: String, dcs: u8 },
    SignalStrength { rssi: u8 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ModemEvent {
    Attached { modem_id: String, port_at: String },
    Detached { modem_id: String },
    TelemetryUpdated(ModemSnapshot),
    UrcReceived { modem_id: String, urc: UrcEvent },
    ScenarioProgress { modem_id: String, percent: u8, step: String },
    WebDavSynced { timestamp: String, status: String },
}

pub struct EventBus {
    tx: broadcast::Sender<ModemEvent>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity);
        Self { tx }
    }

    pub fn publish(&self, event: ModemEvent) {
        let _ = self.tx.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ModemEvent> {
        self.tx.subscribe()
    }
}
