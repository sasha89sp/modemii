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
    pub fn emit_if_changed(&mut self, bus: &EventBus) -> bool {
        if self.last_emitted.as_ref() != Some(&self.snapshot) {
            self.last_emitted = Some(self.snapshot.clone());
            bus.publish(ModemEvent::TelemetryUpdated(self.snapshot.clone()));
            true
        } else {
            false
        }
    }
}

pub fn compute_poll_interval(
    sim_ready: bool,
    power: PowerState,
    active_sec: u64,
    idle_sec: u64,
    tray_sec: u64,
    no_sim_sec: u64,
) -> Duration {
    if !sim_ready {
        return Duration::from_secs(no_sim_sec.max(10));
    }
    match power {
        PowerState::Active => Duration::from_secs(active_sec.max(2)),
        PowerState::Idle => Duration::from_secs(idle_sec.max(5)),
        PowerState::MinimizedToTray => Duration::from_secs(tray_sec.max(10)),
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

    pub fn event_bus(&self) -> Arc<EventBus> {
        self.bus.clone()
    }

    pub fn attach_modem(&self, snapshot: ModemSnapshot) {
        let id = snapshot.modem_id.clone();
        let port = snapshot.port_at.clone();
        if let Ok(mut map) = self.modems.lock() {
            let mut instance = ModemInstance::new(snapshot);
            let _ = instance.emit_if_changed(&self.bus);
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

    /// Synchronizes scanned snapshots with ModemManager, publishing Attached/Detached/TelemetryUpdated
    /// events and returning `true` only if any snapshot actually changed (zero-redraw idle optimization).
    pub fn sync_snapshots(&self, scanned: &[ModemSnapshot]) -> bool {
        let mut changed = false;
        let incoming_ids: std::collections::HashSet<&str> =
            scanned.iter().map(|m| m.modem_id.as_str()).collect();
        let mut removed_ids = Vec::new();
        let mut added_ids = Vec::new();

        if let Ok(mut map) = self.modems.lock() {
            for existing_id in map.keys() {
                if !incoming_ids.contains(existing_id.as_str()) {
                    removed_ids.push(existing_id.clone());
                }
            }
            for id in &removed_ids {
                map.remove(id);
                changed = true;
            }
            for snap in scanned {
                if let Some(inst) = map.get_mut(&snap.modem_id) {
                    inst.snapshot = snap.clone();
                    if inst.emit_if_changed(&self.bus) {
                        changed = true;
                    }
                } else {
                    let mut inst = ModemInstance::new(snap.clone());
                    let _ = inst.emit_if_changed(&self.bus);
                    added_ids.push((snap.modem_id.clone(), snap.port_at.clone()));
                    map.insert(snap.modem_id.clone(), inst);
                    changed = true;
                }
            }
        }

        for id in removed_ids {
            self.bus.publish(ModemEvent::Detached { modem_id: id });
        }
        for (modem_id, port_at) in added_ids {
            self.bus.publish(ModemEvent::Attached { modem_id, port_at });
        }
        changed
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
