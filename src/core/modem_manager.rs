use crate::core::at_parser::{AtCommandQueue, CommandPriority};
use crate::core::db::Database;
use crate::core::events::{EventBus, ModemEvent, ModemSnapshot};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerState {
    Active,
    Idle,
    MinimizedToTray,
}

pub struct ModemInstance {
    pub snapshot: ModemSnapshot,
    pub queue: AtCommandQueue,
    last_emitted: Option<ModemSnapshot>,
}

impl ModemInstance {
    pub fn new(snapshot: ModemSnapshot) -> Self {
        Self {
            snapshot,
            queue: AtCommandQueue::default(),
            last_emitted: None,
        }
    }

    pub fn poll_interval(&self, power: PowerState) -> Duration {
        if !self.snapshot.sim_ready {
            // Power-saving rule: no SIM -> disable network/SMS polling, check SIM every 60s
            return Duration::from_secs(60);
        }
        match power {
            PowerState::Active => Duration::from_secs(5),
            PowerState::Idle => Duration::from_secs(15),
            PowerState::MinimizedToTray => Duration::from_secs(30),
        }
    }

    /// Emits TelemetryUpdated only when state actually changed to avoid redundant UI redraws.
    pub fn emit_if_changed(&mut self, bus: &EventBus) {
        if self.last_emitted.as_ref() != Some(&self.snapshot) {
            self.last_emitted = Some(self.snapshot.clone());
            bus.publish(ModemEvent::TelemetryUpdated(self.snapshot.clone()));
        }
    }
}

pub struct ModemManager {
    bus: Arc<EventBus>,
    _db: Arc<Database>,
    modems: Mutex<HashMap<String, ModemInstance>>,
    active_modem_id: Mutex<Option<String>>,
}

impl ModemManager {
    pub fn new(bus: Arc<EventBus>, db: Arc<Database>) -> Self {
        Self {
            bus,
            _db: db,
            modems: Mutex::new(HashMap::new()),
            active_modem_id: Mutex::new(None),
        }
    }

    pub fn attach_modem(&self, snapshot: ModemSnapshot) {
        let id = snapshot.modem_id.clone();
        let port = snapshot.port_at.clone();
        if let Ok(mut map) = self.modems.lock() {
            let mut instance = ModemInstance::new(snapshot);
            instance.emit_if_changed(&self.bus);
            map.insert(id.clone(), instance);
        }
        if let Ok(mut active) = self.active_modem_id.lock() {
            if active.is_none() {
                *active = Some(id.clone());
            }
        }
        self.bus.publish(ModemEvent::Attached {
            modem_id: id,
            port_at: port,
        });
    }

    pub fn detach_modem(&self, modem_id: &str) {
        if let Ok(mut map) = self.modems.lock() {
            map.remove(modem_id);
        }
        self.bus.publish(ModemEvent::Detached {
            modem_id: modem_id.to_string(),
        });
    }

    pub fn enqueue_at(&self, modem_id: &str, cmd: &str, priority: CommandPriority) {
        if let Ok(mut map) = self.modems.lock() {
            if let Some(m) = map.get_mut(modem_id) {
                m.queue.push(cmd, priority, Duration::from_secs(5));
            }
        }
    }

    pub fn list_snapshots(&self) -> Vec<ModemSnapshot> {
        self.modems
            .lock()
            .map(|m| m.values().map(|i| i.snapshot.clone()).collect())
            .unwrap_or_default()
    }
}
