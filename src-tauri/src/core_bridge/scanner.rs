use crate::com_guard::PortLockRegistry;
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
    pub busy_ports: HashSet<String>,
}

#[derive(Debug, Clone)]
pub struct OffloadedSmsItem {
    pub sms_id: Option<i64>,
    pub sender: String,
    pub body: String,
    pub timestamp: String,
    pub pdu_hash: String,
}

pub struct AutoOffloadStats {
    pub port: String,
    pub imei: String,
    pub imsi: String,
    pub read_count: u32,
    pub added_count: u32,
    pub cleared_count: u32,
    pub sim_used: Option<(u32, u32)>,
    pub me_used: Option<(u32, u32)>,
    pub sm_ok: bool,
    pub me_ok: bool,
    pub sm_read: u32,
    pub me_read: u32,
    pub undecoded_count: u32,
    pub duration_ms: u64,
    pub diag_summary: String,
    pub cnmi: Option<String>,
    pub cpms: Option<String>,
    pub error: Option<String>,
    pub newly_added_sms: Vec<OffloadedSmsItem>,
}

fn format_serial_error(full: String) -> String {
    let lower = full.to_lowercase();
    if lower.contains("access is denied")
        || lower.contains("os error 5")
        || lower.contains("отказано в доступе")
    {
        format!("{full} (порт занят другой программой — закройте Mobile Partner и повторите)")
    } else {
        full
    }
}

fn group_source_label(parent_id: &str) -> &'static str {
    if parent_id.starts_with("REG_") {
        "SERIALCOMM"
    } else if parent_id.starts_with("KNOWN_") {
        "FastPoll"
    } else if parent_id.starts_with("MANUAL_") {
        "Manual"
    } else {
        "PnP"
    }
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
    scan_huawei_ports_with_locks(
        baud,
        manual_port,
        auto_pin,
        pin_obf,
        master_pw,
        prev_attempted,
        db,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn scan_huawei_ports_with_locks(
    baud: u32,
    manual_port: &str,
    auto_pin: bool,
    pin_obf: &str,
    master_pw: Option<&str>,
    prev_attempted: &HashSet<String>,
    db: &Database,
    port_locks: Option<&PortLockRegistry>,
) -> ScanOutput {
    scan_huawei_ports_inner(
        baud,
        manual_port,
        auto_pin,
        pin_obf,
        master_pw,
        prev_attempted,
        db,
        None,
        port_locks,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn scan_huawei_ports_fast(
    baud: u32,
    manual_port: &str,
    auto_pin: bool,
    pin_obf: &str,
    master_pw: Option<&str>,
    prev_attempted: &HashSet<String>,
    db: &Database,
    known_groups: &[DiscoveredModemPorts],
    prev_diag: &[DebugPortDiagnosticDto],
) -> ScanOutput {
    scan_huawei_ports_fast_with_locks(
        baud,
        manual_port,
        auto_pin,
        pin_obf,
        master_pw,
        prev_attempted,
        db,
        known_groups,
        prev_diag,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn scan_huawei_ports_fast_with_locks(
    baud: u32,
    manual_port: &str,
    auto_pin: bool,
    pin_obf: &str,
    master_pw: Option<&str>,
    prev_attempted: &HashSet<String>,
    db: &Database,
    known_groups: &[DiscoveredModemPorts],
    prev_diag: &[DebugPortDiagnosticDto],
    port_locks: Option<&PortLockRegistry>,
) -> ScanOutput {
    let mut out = scan_huawei_ports_inner(
        baud,
        manual_port,
        auto_pin,
        pin_obf,
        master_pw,
        prev_attempted,
        db,
        Some(known_groups),
        port_locks,
    );
    if !prev_diag.is_empty() && (!out.snapshots.is_empty() || !out.busy_ports.is_empty()) {
        let mut merged = prev_diag.to_vec();
        for fresh in out.diagnostics {
            if let Some(existing) = merged.iter_mut().find(|d| d.port == fresh.port && d.role == fresh.role) {
                *existing = fresh;
            } else {
                merged.push(fresh);
            }
        }
        out.diagnostics = merged;
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn scan_huawei_ports_inner(
    baud: u32,
    manual_port: &str,
    auto_pin: bool,
    pin_obf: &str,
    master_pw: Option<&str>,
    prev_attempted: &HashSet<String>,
    db: &Database,
    known_groups: Option<&[DiscoveredModemPorts]>,
    port_locks: Option<&PortLockRegistry>,
) -> ScanOutput {
    let mut raw_diag = Vec::new();
    let mut discovered: Vec<DiscoveredModemPorts> = if let Some(known) = known_groups {
        known.to_vec()
    } else {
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
        let list =
            huawei_e173_studio::platform::windows::serial_pnp::enumerate_grouped_huawei_ports();
        #[cfg(not(target_os = "windows"))]
        let list: Vec<DiscoveredModemPorts> = Vec::new();
        list
    };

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
    let mut busy_ports = HashSet::new();

    for (idx, grp) in discovered.iter().enumerate() {
        let Some(ref port_at) = grp.pc_ui_port else {
            continue;
        };
        let _port_guard = if let Some(reg) = port_locks {
            match reg.try_acquire(port_at, "com_scan") {
                Some(guard) => Some(guard),
                None => {
                    busy_ports.insert(port_at.trim().to_ascii_uppercase());
                    let detail = reg
                        .lock_owner(port_at)
                        .unwrap_or_else(|| "Порт занят активной операцией".into());
                    if let Some(d) = raw_diag.iter_mut().find(|x| x.port == *port_at) {
                        d.open_ms = 0;
                        d.probe_ms = 0;
                        d.status = "Занят операцией".into();
                        d.detail = detail;
                    } else {
                        raw_diag.push(DebugPortDiagnosticDto {
                            port: port_at.clone(),
                            source: group_source_label(&grp.parent_id).into(),
                            role: "PC UI (AT)".into(),
                            description: grp.parent_id.clone(),
                            vid_pid: "12D1".into(),
                            open_ms: 0,
                            probe_ms: 0,
                            status: "Занят операцией".into(),
                            detail,
                        });
                    }
                    continue;
                }
            }
        } else {
            None
        };

        let t_open = Instant::now();
        let mut session = match SerialSession::open(port_at, baud) {
            Ok(s) => s,
            Err(e) => {
                let open_ms = t_open.elapsed().as_millis() as u64;
                let err_detail = format_serial_error(format!("{e:#}"));
                scan_errors += 1;
                if let Some(d) = raw_diag.iter_mut().find(|x| x.port == *port_at) {
                    d.open_ms = open_ms;
                    d.status = "Ошибка открытия".into();
                    d.detail = err_detail;
                } else {
                    raw_diag.push(DebugPortDiagnosticDto {
                        port: port_at.clone(),
                        source: group_source_label(&grp.parent_id).into(),
                        role: "PC UI (AT)".into(),
                        description: grp.parent_id.clone(),
                        vid_pid: "—".into(),
                        open_ms,
                        probe_ms: 0,
                        status: "Ошибка открытия".into(),
                        detail: err_detail,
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
                let err_detail = format_serial_error(format!("{e:#}"));
                scan_errors += 1;
                if let Some(d) = raw_diag.iter_mut().find(|x| x.port == *port_at) {
                    d.open_ms = open_ms;
                    d.probe_ms = probe_ms;
                    d.status = "Нет ответа AT".into();
                    d.detail = err_detail;
                } else {
                    raw_diag.push(DebugPortDiagnosticDto {
                        port: port_at.clone(),
                        source: group_source_label(&grp.parent_id).into(),
                        role: "PC UI (AT)".into(),
                        description: grp.parent_id.clone(),
                        vid_pid: "—".into(),
                        open_ms,
                        probe_ms,
                        status: "Нет ответа AT".into(),
                        detail: err_detail,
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
                source: group_source_label(&grp.parent_id).into(),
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
        busy_ports,
    }
}

/// Deletes only the exact SMS slot indices that were read into memory,
/// avoiding blind `AT+CMGD=1,4` wipes of messages arriving mid-sync.
pub fn delete_sms_raw_slots(
    sess: &mut SerialSession,
    raw_slots: &[(String, u32)],
) -> (u32, Option<String>) {
    let mut groups: Vec<(String, Vec<u32>)> = Vec::new();
    for (storage, idx) in raw_slots {
        if let Some((_, indices)) = groups.iter_mut().find(|(s, _)| s == storage) {
            if !indices.contains(idx) {
                indices.push(*idx);
            }
        } else {
            groups.push((storage.clone(), vec![*idx]));
        }
    }

    let mut cleared = 0u32;
    let mut errs = Vec::new();
    let mut used_named_storage = false;

    for (storage, indices) in groups {
        if !storage.is_empty() {
            used_named_storage = true;
            if let Err(e) = sess.select_sms_storage(&storage) {
                errs.push(format!("CPMS {storage}: {e}"));
                continue;
            }
        }
        for idx in indices {
            match sess.delete_sms_index(idx) {
                Ok(resp) if !resp.contains("ERROR") && !resp.contains("+CMS ERROR") => {
                    cleared += 1;
                }
                Ok(resp) => errs.push(format!("CMGD {storage}#{idx}: {}", resp.trim())),
                Err(e) => errs.push(format!("CMGD {storage}#{idx}: {e}")),
            }
        }
    }

    if used_named_storage {
        let _ = sess.select_sms_storage("ME");
    }

    let err_opt = (!errs.is_empty()).then(|| errs.join("; "));
    (cleared, err_opt)
}

pub fn offload_sms_from_port(
    port: &str,
    baud: u32,
    imei: &str,
    imsi: &str,
    delete_after_db: bool,
    read_only: bool,
    db: &Database,
) -> AutoOffloadStats {
    let t0 = Instant::now();
    let mut stats = AutoOffloadStats {
        port: port.to_string(),
        imei: imei.to_string(),
        imsi: imsi.to_string(),
        read_count: 0,
        added_count: 0,
        cleared_count: 0,
        sim_used: None,
        me_used: None,
        sm_ok: false,
        me_ok: false,
        sm_read: 0,
        me_read: 0,
        undecoded_count: 0,
        duration_ms: 0,
        diag_summary: String::new(),
        cnmi: None,
        cpms: None,
        error: None,
        newly_added_sms: Vec::new(),
    };

    let mut sess = match SerialSession::open(port, baud) {
        Ok(s) => s,
        Err(e) => {
            stats.duration_ms = t0.elapsed().as_millis() as u64;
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

    let (sm_before, me_before) = sess.query_sms_storage_usage();
    if read_only {
        stats.sim_used = sm_before;
        stats.me_used = me_before;
        stats.duration_ms = t0.elapsed().as_millis() as u64;
        stats.error = Some(
            "БД в режиме «только чтение» — автовыгрузка и очистка SMS отменены для сохранности".into(),
        );
        return stats;
    }

    let mut issues: Vec<String> = Vec::new();
    match sess.sync_sms_all_storages_with_raw() {
        Ok(bundle) => {
            stats.read_count = bundle.decoded.len() as u32;
            stats.sm_ok = bundle.sm_ok;
            stats.me_ok = bundle.me_ok;
            stats.sm_read = bundle.sm_read;
            stats.me_read = bundle.me_read;
            stats.undecoded_count = bundle.undecoded_slots.len() as u32;

            if let Some(e) = bundle.sm_error {
                issues.push(e);
            }
            if let Some(e) = bundle.me_error {
                issues.push(e);
            }
            if let Some((used, _)) = sm_before {
                if used > 0 && bundle.sm_read == 0 {
                    issues.push(format!("SM: счётчик {used}, но прочитано 0 (SIM ещё инициализируется?)"));
                }
            }
            if let Some((used, _)) = me_before {
                if used > 0 && bundle.me_read == 0 {
                    issues.push(format!("ME: счётчик {used}, но прочитано 0"));
                }
            }
            if !bundle.undecoded_slots.is_empty() {
                let slots_txt: Vec<String> = bundle
                    .undecoded_slots
                    .iter()
                    .take(6)
                    .map(|(st, idx)| format!("{st}#{idx}"))
                    .collect();
                issues.push(format!(
                    "не декодировано {} слот(ов) (не удалялись): {}",
                    bundle.undecoded_slots.len(),
                    slots_txt.join(", ")
                ));
            }

            let mut db_failed: Option<String> = None;
            for (_storage, _indices, part) in &bundle.decoded {
                match db.insert_sms_if_new(
                    imei,
                    "inbox",
                    &part.sender,
                    &part.body,
                    &part.timestamp,
                    true,
                    &part.pdu_hash,
                ) {
                    Ok(true) => {
                        stats.added_count += 1;
                        stats.newly_added_sms.push(OffloadedSmsItem {
                            sms_id: db.get_sms_id_by_hash(&part.pdu_hash),
                            sender: part.sender.clone(),
                            body: part.body.clone(),
                            timestamp: part.timestamp.clone(),
                            pdu_hash: part.pdu_hash.clone(),
                        });
                        let lc_body = part.body.to_lowercase();
                        let lc_sender = part.sender.to_lowercase();
                        if lc_body.contains("номер") || lc_sender.contains("mts") || lc_sender.contains("0887") || lc_sender.contains("111") {
                            if let Some(num) = huawei_e173_studio::core::scenario_parsers::extract_phone_number(&part.body) {
                                db.set_cached_own_number(imsi, &num);
                            }
                        }
                    }
                    Ok(false) => {}
                    Err(e) => {
                        db_failed = Some(format!("Ошибка записи SMS в SQLite (очистка отменена): {e}"));
                        break;
                    }
                }
            }
            if let Some(err) = db_failed {
                issues.push(err);
            } else if delete_after_db && !bundle.raw_slots.is_empty() {
                let (cleared, del_err) = delete_sms_raw_slots(&mut sess, &bundle.raw_slots);
                stats.cleared_count = cleared;
                if let Some(e) = del_err {
                    issues.push(e);
                }
            }
        }
        Err(e) => {
            issues.push(format!("{e}"));
        }
    }

    let (sm_after, me_after) = sess.query_sms_storage_usage();
    if stats.cleared_count > 0 {
        let (_, cpms_after) = sess.query_sms_diagnostics();
        if cpms_after != "—" {
            stats.cpms = Some(cpms_after);
        }
    }
    stats.sim_used = sm_after.or(sm_before);
    stats.me_used = me_after.or(me_before);
    stats.duration_ms = t0.elapsed().as_millis() as u64;

    let sm_b_txt = sm_before.map(|(u, t)| format!("{u}/{t}")).unwrap_or_else(|| "?".into());
    let me_b_txt = me_before.map(|(u, t)| format!("{u}/{t}")).unwrap_or_else(|| "?".into());
    stats.diag_summary = format!(
        "SM(ok={}, before={sm_b_txt}, read={}) ME(ok={}, before={me_b_txt}, read={}) add=+{} clr={} undec={} ms={}",
        stats.sm_ok, stats.sm_read, stats.me_ok, stats.me_read, stats.added_count, stats.cleared_count, stats.undecoded_count, stats.duration_ms
    );

    if !issues.is_empty() {
        stats.error = Some(issues.join(" | "));
    }
    stats
}
