use huawei_e173_studio::core::db::Database;
use huawei_e173_studio::core::events::ModemSnapshot;
use huawei_e173_studio::core::secrets::unprotect_secret;
use huawei_e173_studio::core::serial_session::SerialSession;
use huawei_e173_studio::platform::DiscoveredModemPorts;
use std::collections::HashSet;

#[allow(clippy::too_many_arguments)]
pub fn scan_huawei_ports(
    baud: u32,
    manual_port: &str,
    auto_pin: bool,
    pin_obf: &str,
    master_pw: Option<&str>,
    prev_attempted: &HashSet<String>,
    db: &Database,
) -> (Vec<ModemSnapshot>, Vec<String>, usize) {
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
        let Ok(mut session) = SerialSession::open(port_at, baud) else {
            scan_errors += 1;
            continue;
        };
        let Ok(mut snap) = session.probe_snapshot(
            grp.voice_app_port.clone(),
            grp.modem_ras_port.clone(),
            idx + 1,
        ) else {
            scan_errors += 1;
            continue;
        };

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

        snapshots.push(snap);
    }

    (snapshots, newly_attempted_imeis, scan_errors)
}
