use crate::dto::DebugPortDiagnosticDto;
use huawei_e173_studio::core::db::Database;
use huawei_e173_studio::core::events::ModemSnapshot;
use huawei_e173_studio::core::secrets::unprotect_secret;
use huawei_e173_studio::core::serial_session::SerialSession;
use huawei_e173_studio::platform::DiscoveredModemPorts;
use std::collections::HashSet;
use std::time::Instant;

pub struct ScanOutput {
    pub snapshots: Vec<ModemSnapshot>,
    pub newly_attempted_imeis: Vec<String>,
    pub scan_errors: usize,
    pub diagnostics: Vec<DebugPortDiagnosticDto>,
}

pub struct AutoOffloadStats {
    pub port: String,
    pub imei: String,
    pub read_count: u32,
    pub added_count: u32,
    pub cleared_count: u32,
    pub sim_used: Option<(u32, u32)>,
    pub me_used: Option<(u32, u32)>,
    pub cnmi: Option<String>,
    pub cpms: Option<String>,
    pub error: Option<String>,
}

#[allow(clippy::too_many_arguments)]
pub fn scan_huawei_ports(
    baud: u32,
    manual_port: &str,
    auto_pin: bool,
    pin_obf: &str,
    master_pw: Option<&str>,
    prev_attempted: &HashSet<String>,
    db: &Database,
) -> ScanOutput {
    let mut raw_diag = Vec::new();

    if let Ok(all_ports) = serialport::available_ports() {
        for p in all_ports {
            let (desc, vid_pid) = match &p.port_type {
                serialport::SerialPortType::UsbPort(u) => (
                    u.product.clone().unwrap_or_default(),
                    format!("{:04X}:{:04X}", u.vid, u.pid),
                ),
                serialport::SerialPortType::BluetoothPort => ("Bluetooth COM".into(), "BT".into()),
                serialport::SerialPortType::PciPort => ("PCI Serial".into(), "PCI".into()),
                serialport::SerialPortType::Unknown => ("Unknown COM".into(), "—".into()),
            };
            let upper = desc.to_uppercase();
            let role = if upper.contains("PC UI") {
                "PC UI (AT)"
            } else if upper.contains("APPLICATION") {
                "Application (Voice)"
            } else if upper.contains("MODEM") {
                "Modem (RAS)"
            } else {
                "COM"
            };
            raw_diag.push(DebugPortDiagnosticDto {
                port: p.port_name,
                source: "SetupAPI".into(),
                role: role.into(),
                description: if desc.is_empty() { "Без описания".into() } else { desc },
                vid_pid,
                open_ms: 0,
                probe_ms: 0,
                status: "Найден".into(),
                detail: "В списке USB/COM хоста".into(),
            });
        }
    }

    #[cfg(target_os = "windows")]
    let mut discovered =
        huawei_e173_studio::platform::windows::serial_pnp::enumerate_grouped_huawei_ports();
    #[cfg(not(target_os = "windows"))]
    let mut discovered: Vec<DiscoveredModemPorts> = Vec::new();

    if !manual_port.is_empty()
        && !discovered
            .iter()
            .any(|d| d.pc_ui_port.as_deref() == Some(manual_port))
    {
        discovered.insert(
            0,
            DiscoveredModemPorts {
                parent_id: format!("MANUAL_{manual_port}"),
                pc_ui_port: Some(manual_port.to_string()),
                voice_app_port: None,
                modem_ras_port: None,
            },
        );
    }

    let mut snapshots = Vec::new();
    let mut newly_attempted_imeis = Vec::new();
    let mut scan_errors = 0usize;

    for (idx, grp) in discovered.iter().enumerate() {
        let Some(ref port_at) = grp.pc_ui_port else {
            continue;
        };
        let t_open = Instant::now();
        let mut session = match SerialSession::open(port_at, baud) {
            Ok(s) => s,
            Err(e) => {
                let open_ms = t_open.elapsed().as_millis() as u64;
                scan_errors += 1;
                if let Some(d) = raw_diag.iter_mut().find(|x| x.port == *port_at) {
                    d.open_ms = open_ms;
                    d.status = "Ошибка открытия".into();
                    d.detail = format!("{e}");
                } else {
                    raw_diag.push(DebugPortDiagnosticDto {
                        port: port_at.clone(),
                        source: if grp.parent_id.starts_with("REG_") {
                            "SERIALCOMM"
                        } else if grp.parent_id.starts_with("MANUAL_") {
                            "Manual"
                        } else {
                            "PnP"
                        }
                        .into(),
                        role: "PC UI (AT)".into(),
                        description: grp.parent_id.clone(),
                        vid_pid: "—".into(),
                        open_ms,
                        probe_ms: 0,
                        status: "Ошибка открытия".into(),
                        detail: format!("{e}"),
                    });
                }
                continue;
            }
        };
        let open_ms = t_open.elapsed().as_millis() as u64;
        let t_probe = Instant::now();
        let mut snap = match session.probe_snapshot(
            grp.voice_app_port.clone(),
            grp.modem_ras_port.clone(),
            idx + 1,
        ) {
            Ok(s) => s,
            Err(e) => {
                let probe_ms = t_probe.elapsed().as_millis() as u64;
                scan_errors += 1;
                if let Some(d) = raw_diag.iter_mut().find(|x| x.port == *port_at) {
                    d.open_ms = open_ms;
                    d.probe_ms = probe_ms;
                    d.status = "Нет ответа AT".into();
                    d.detail = format!("{e}");
                } else {
                    raw_diag.push(DebugPortDiagnosticDto {
                        port: port_at.clone(),
                        source: "PnP/Manual".into(),
                        role: "PC UI (AT)".into(),
                        description: grp.parent_id.clone(),
                        vid_pid: "—".into(),
                        open_ms,
                        probe_ms,
                        status: "Нет ответа AT".into(),
                        detail: format!("{e}"),
                    });
                }
                continue;
            }
        };
        let probe_ms = t_probe.elapsed().as_millis() as u64;

        // At most one automatic PIN unlock attempt per IMEI per session.
        if snap.sim_pin_required
            && auto_pin
            && !pin_obf.is_empty()
            && !prev_attempted.contains(&snap.imei)
        {
            newly_attempted_imeis.push(snap.imei.clone());
            if let Ok(plain_pin) = unprotect_secret(pin_obf, master_pw) {
                if !plain_pin.is_empty() && session.unlock_sim_pin(&plain_pin).unwrap_or(false) {
                    if let Ok(refreshed) = session.probe_snapshot(
                        grp.voice_app_port.clone(),
                        grp.modem_ras_port.clone(),
                        idx + 1,
                    ) {
                        snap = refreshed;
                    }
                }
            }
        }

        if snap.own_number.is_empty() && !snap.imsi.is_empty() && snap.imsi != "—" {
            if let Some(cached) = db.get_cached_own_number(&snap.imsi) {
                snap.own_number = cached;
            }
        } else if !snap.own_number.is_empty() && !snap.imsi.is_empty() && snap.imsi != "—" {
            db.set_cached_own_number(&snap.imsi, &snap.own_number);
        }

        let summary = format!(
            "IMEI={} · {} · {} · {}%",
            snap.imei,
            snap.operator_name,
            if snap.sim_ready { "SIM OK" } else { "Нет SIM" },
            snap.signal_percent
        );
        if let Some(d) = raw_diag.iter_mut().find(|x| x.port == *port_at) {
            d.open_ms = open_ms;
            d.probe_ms = probe_ms;
            d.status = "OK (Huawei AT)".into();
            d.detail = summary;
        } else {
            raw_diag.push(DebugPortDiagnosticDto {
                port: port_at.clone(),
                source: if grp.parent_id.starts_with("REG_") {
                    "SERIALCOMM"
                } else {
                    "Manual"
                }
                .into(),
                role: "PC UI (AT)".into(),
                description: grp.parent_id.clone(),
                vid_pid: "12D1".into(),
                open_ms,
                probe_ms,
                status: "OK (Huawei AT)".into(),
                detail: summary,
            });
        }

        snapshots.push(snap);
    }

    ScanOutput {
        snapshots,
        newly_attempted_imeis,
        scan_errors,
        diagnostics: raw_diag,
    }
}

pub fn offload_sms_from_port(
    port: &str,
    baud: u32,
    imei: &str,
    delete_after_db: bool,
    db: &Database,
) -> AutoOffloadStats {
    let mut stats = AutoOffloadStats {
        port: port.to_string(),
        imei: imei.to_string(),
        read_count: 0,
        added_count: 0,
        cleared_count: 0,
        sim_used: None,
        me_used: None,
        cnmi: None,
        cpms: None,
        error: None,
    };

    let mut sess = match SerialSession::open(port, baud) {
        Ok(s) => s,
        Err(e) => {
            stats.error = Some(format!("{e}"));
            return stats;
        }
    };

    let (cnmi, cpms) = sess.query_sms_diagnostics();
    if cnmi != "—" {
        stats.cnmi = Some(cnmi);
    }
    if cpms != "—" {
        stats.cpms = Some(cpms);
    }

    match sess.sync_sms_all_storages_with_raw() {
        Ok(bundle) => {
            stats.read_count = bundle.decoded.len() as u32;
            for (_storage, _indices, part) in &bundle.decoded {
                if let Ok(true) = db.insert_sms_if_new(
                    imei,
                    "inbox",
                    &part.sender,
                    &part.body,
                    &part.timestamp,
                    true,
                    &part.pdu_hash,
                ) {
                    stats.added_count += 1;
                }
            }
            if delete_after_db && !bundle.raw_slots.is_empty() {
                for storage in ["SM", "ME"] {
                    if let Ok(n) = sess.clear_sms_storage(storage) {
                        stats.cleared_count += n as u32;
                    }
                }
            }
        }
        Err(e) => {
            stats.error = Some(format!("{e}"));
        }
    }

    let (sm, me) = sess.query_sms_storage_usage();
    stats.sim_used = sm;
    stats.me_used = me;
    stats
}
