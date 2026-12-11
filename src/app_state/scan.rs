use super::AppRuntime;
use crate::core::events::ModemSnapshot;
use crate::core::serial_session::SerialSession;
use std::collections::HashMap;
use std::time::Instant;

impl AppRuntime {
    /// Blocking COM rescan (full USB/PnP discovery). Returns `(snapshots, state_changed)`.
    pub fn rescan_hardware_modems(&self) -> (Vec<ModemSnapshot>, bool) {
        let _com = self.com_lock.lock();
        self.rescan_hardware_modems_inner()
    }

    /// Lightweight telemetry poll for already-discovered COM ports without invoking SetupAPI PnP scan.
    /// Falls back to full PnP discovery only if no modems are currently known or a known port vanished.
    pub fn try_poll_known_modems_telemetry(&self) -> Option<(Vec<ModemSnapshot>, bool)> {
        let _com = self.com_lock.try_lock().ok()?;
        let existing = self.modems.lock().ok()?.clone();
        if existing.is_empty() {
            return Some(self.rescan_hardware_modems_inner());
        }
        let t0 = Instant::now();
        let baud = self.baud_rate();
        let custom_labels = self
            .settings
            .lock()
            .map(|s| s.modem_labels.clone())
            .unwrap_or_default();
        let mut snapshots = Vec::with_capacity(existing.len());
        let mut any_failed = false;
        for (idx, prev) in existing.iter().enumerate() {
            if let Ok(mut sess) = SerialSession::open(&prev.port_at, baud) {
                if let Ok(mut snap) =
                    sess.probe_snapshot(prev.port_audio.clone(), prev.port_ras.clone(), idx + 1)
                {
                    if let Some(custom) = custom_labels
                        .get(&snap.imei)
                        .or_else(|| custom_labels.get(&snap.modem_id))
                    {
                        if !custom.trim().is_empty() {
                            snap.label = custom.clone();
                        }
                    }
                    if snap.balance.is_none() {
                        snap.balance = prev.balance.clone();
                    }
                    snapshots.push(snap);
                    continue;
                }
            }
            any_failed = true;
        }
        if any_failed {
            return Some(self.rescan_hardware_modems_inner());
        }
        self.reconcile_scanned_modems(&mut snapshots);
        if let Ok(mut guard) = self.modems.lock() {
            *guard = snapshots.clone();
        }
        let changed = self.modem_manager.sync_snapshots(&snapshots);
        self.profiler.record("TELEMETRY", t0.elapsed(), false);
        Some((snapshots, changed))
    }

    fn rescan_hardware_modems_inner(&self) -> (Vec<ModemSnapshot>, bool) {
        let t0 = Instant::now();
        let baud = self.baud_rate();
        #[cfg(target_os = "windows")]
        let mut discovered = {
            use crate::platform::PlatformBackend;
            let win = crate::platform::windows::WindowsPlatform;
            win.discover_huawei_modems()
        };
        #[cfg(not(target_os = "windows"))]
        let mut discovered = Vec::new();

        let (pref_port, custom_labels) = self
            .settings
            .lock()
            .map(|s| (s.preferred_at_port.trim().to_string(), s.modem_labels.clone()))
            .unwrap_or_default();

        let prev_balances: HashMap<String, Option<String>> = self
            .modems
            .lock()
            .map(|list| {
                list.iter()
                    .map(|m| (m.modem_id.clone(), m.balance.clone()))
                    .collect()
            })
            .unwrap_or_default();

        if !pref_port.is_empty()
            && !discovered
                .iter()
                .any(|d| d.pc_ui_port.as_deref() == Some(pref_port.as_str()))
        {
            discovered.insert(
                0,
                crate::platform::DiscoveredModemPorts {
                    parent_id: format!("MANUAL_{pref_port}"),
                    pc_ui_port: Some(pref_port),
                    voice_app_port: None,
                    modem_ras_port: None,
                },
            );
        }

        let mut snapshots = Vec::new();
        for (idx, group) in discovered.into_iter().enumerate() {
            if let Some(at_port) = group.pc_ui_port {
                if let Ok(mut sess) = SerialSession::open(&at_port, baud) {
                    if let Ok(mut snap) =
                        sess.probe_snapshot(group.voice_app_port, group.modem_ras_port, idx + 1)
                    {
                        if let Some(custom) = custom_labels
                            .get(&snap.imei)
                            .or_else(|| custom_labels.get(&snap.modem_id))
                        {
                            if !custom.trim().is_empty() {
                                snap.label = custom.clone();
                            }
                        }
                        if snap.balance.is_none() {
                            if let Some(prev_bal) =
                                prev_balances.get(&snap.modem_id).cloned().flatten()
                            {
                                snap.balance = Some(prev_bal);
                            }
                        }
                        if let (Ok(mut known), Ok(mut sel)) =
                            (self.known_modem_ids.lock(), self.selected_modem_ids.lock())
                        {
                            if known.insert(snap.modem_id.clone()) {
                                sel.insert(snap.modem_id.clone());
                            }
                        }
                        snapshots.push(snap);
                    }
                }
            }
        }

        self.reconcile_scanned_modems(&mut snapshots);
        if let Ok(mut guard) = self.modems.lock() {
            *guard = snapshots.clone();
        }
        if let Ok(mut active) = self.active_modem_id.lock() {
            if active.is_none() || !snapshots.iter().any(|m| Some(&m.modem_id) == active.as_ref()) {
                *active = snapshots.first().map(|m| m.modem_id.clone());
            }
        }
        let changed = self.modem_manager.sync_snapshots(&snapshots);
        self.profiler.record("COM_SCAN", t0.elapsed(), false);
        (snapshots, changed)
    }

    fn reconcile_scanned_modems(&self, snapshots: &mut [ModemSnapshot]) {
        for m in snapshots.iter_mut() {
            if !m.imsi.is_empty() && m.imsi != "—" {
                if !m.own_number.trim().is_empty() {
                    self.db.set_cached_own_number(&m.imsi, &m.own_number);
                } else if let Some(cached) = self.db.get_cached_own_number(&m.imsi) {
                    m.own_number = cached;
                }
            }
        }

        if let Ok(mut offloaded) = self.sms_auto_offloaded_keys.lock() {
            offloaded.retain(|key| {
                let (imei, imsi) = key.split_once(':').unwrap_or((key.as_str(), ""));
                snapshots
                    .iter()
                    .any(|m| m.sim_ready && m.imei == imei && m.imsi == imsi)
            });
        }
        if let Ok(mut pin_keys) = self.pin_attempted_keys.lock() {
            pin_keys.retain(|imei| {
                snapshots
                    .iter()
                    .any(|m| &m.imei == imei && (m.sim_pin_required || m.sim_ready))
            });
        }
    }
}
