use crate::platform::DiscoveredModemPorts;
use std::collections::HashMap;

/// Enumerates COM ports via serialport + PnP metadata and groups Huawei E173 interfaces by USB Parent ID.
/// Priority:
/// 1) PC UI Interface -> AT/URC channel
/// 2) 3G Application Interface -> 8 kHz PCM voice audio
/// 3) 3G Modem -> Windows RAS Dial-Up
pub fn enumerate_grouped_huawei_ports() -> Vec<DiscoveredModemPorts> {
    let mut grouped: HashMap<String, DiscoveredModemPorts> = HashMap::new();
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };

    for info in &ports {
        let (parent_id, desc, is_huawei_vid) = match &info.port_type {
            serialport::SerialPortType::UsbPort(usb) => {
                let parent = usb
                    .serial_number
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("VID_{:04X}_PID_{:04X}", usb.vid, usb.pid));
                let prod = usb.product.clone().unwrap_or_default();
                (parent, prod, usb.vid == 0x12D1)
            }
            _ => continue,
        };

        let upper = desc.to_uppercase();
        if !is_huawei_vid && !upper.contains("HUAWEI") && !upper.contains("PC UI") && !upper.contains("3G") {
            continue;
        }

        let entry = grouped.entry(parent_id.clone()).or_insert_with(|| DiscoveredModemPorts {
            parent_id,
            pc_ui_port: None,
            voice_app_port: None,
            modem_ras_port: None,
        });

        if upper.contains("PC UI") {
            entry.pc_ui_port = Some(info.port_name.clone());
        } else if upper.contains("APPLICATION") {
            entry.voice_app_port = Some(info.port_name.clone());
        } else if upper.contains("MODEM") {
            entry.modem_ras_port = Some(info.port_name.clone());
        } else if entry.pc_ui_port.is_none() {
            entry.pc_ui_port = Some(info.port_name.clone());
        }
    }

    // Fallback: if no labeled Huawei USB port was detected, expose generic COM ports so manual AT probing still works.
    if grouped.is_empty() {
        for info in ports {
            let parent_id = format!("PORT_{}", info.port_name);
            grouped.insert(
                parent_id.clone(),
                DiscoveredModemPorts {
                    parent_id,
                    pc_ui_port: Some(info.port_name),
                    voice_app_port: None,
                    modem_ras_port: None,
                },
            );
        }
    }

    let mut result: Vec<DiscoveredModemPorts> = grouped.into_values().collect();
    result.sort_by(|a, b| a.pc_ui_port.cmp(&b.pc_ui_port));
    result
}
