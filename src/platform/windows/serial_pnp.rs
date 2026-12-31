use crate::platform::DiscoveredModemPorts;
use std::collections::{HashMap, HashSet};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegEnumValueW, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ,
};

/// Read-only lookup of Windows `HKLM\HARDWARE\DEVICEMAP\SERIALCOMM` to catch COM ports
/// that are not returned with USB metadata by SetupAPI/PnP.
fn read_serialcomm_registry_ports() -> Vec<(String, String)> {
    let mut found = Vec::new();
    let subkey: Vec<u16> = "HARDWARE\\DEVICEMAP\\SERIALCOMM\0".encode_utf16().collect();
    let mut hkey_uninit = std::mem::MaybeUninit::<HKEY>::uninit();

    unsafe {
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            0,
            KEY_READ,
            hkey_uninit.as_mut_ptr(),
        ) != ERROR_SUCCESS
        {
            return found;
        }
        let hkey = hkey_uninit.assume_init();

        let mut index: u32 = 0;
        loop {
            let mut name_buf = [0u16; 256];
            let mut name_len: u32 = name_buf.len() as u32;
            let mut data_buf = [0u16; 128];
            let mut data_bytes: u32 = (data_buf.len() * std::mem::size_of::<u16>()) as u32;
            let mut val_type: u32 = 0;

            let rc = RegEnumValueW(
                hkey,
                index,
                name_buf.as_mut_ptr(),
                &mut name_len,
                std::ptr::null_mut(),
                &mut val_type,
                data_buf.as_mut_ptr() as *mut u8,
                &mut data_bytes,
            );
            if rc != ERROR_SUCCESS {
                break;
            }
            index += 1;

            if val_type == REG_SZ && data_bytes >= 2 {
                let dev_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                let u16_count = (data_bytes as usize) / 2;
                let port_raw = String::from_utf16_lossy(&data_buf[..u16_count]);
                let port_name = port_raw.trim_end_matches('\0').trim().to_string();
                if !port_name.is_empty() {
                    found.push((dev_name, port_name));
                }
            }
        }
        let _ = RegCloseKey(hkey);
    }

    found
}

/// Enumerates COM ports via serialport + PnP metadata + Read-Only HKLM SERIALCOMM fallback,
/// grouping Huawei E173 interfaces by USB Parent ID.
/// Priority:
/// 1) PC UI Interface -> AT/URC channel
/// 2) 3G Application Interface -> 8 kHz PCM voice audio
/// 3) 3G Modem -> Windows RAS Dial-Up
pub fn enumerate_grouped_huawei_ports() -> Vec<DiscoveredModemPorts> {
    let mut grouped: HashMap<String, DiscoveredModemPorts> = HashMap::new();
    let ports = serialport::available_ports().unwrap_or_default();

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

    // Fallback 1: if no labeled Huawei USB port was detected via serialport product string,
    // keep only USB ports with Huawei VID (0x12D1) whose description is not Voice/Application/Modem(RAS).
    if grouped.is_empty() {
        for info in &ports {
            if let serialport::SerialPortType::UsbPort(usb) = &info.port_type {
                let prod_up = usb.product.as_deref().unwrap_or("").to_uppercase();
                let is_voice = prod_up.contains("APPLICATION") || prod_up.contains("VOICE");
                let is_ras = prod_up.contains("MODEM") && !prod_up.contains("PC UI") && !prod_up.contains("PCUI");
                if usb.vid == 0x12D1 && !is_voice && !is_ras {
                    let parent_id = format!("PORT_{}", info.port_name);
                    grouped.insert(
                        parent_id.clone(),
                        DiscoveredModemPorts {
                            parent_id,
                            pc_ui_port: Some(info.port_name.clone()),
                            voice_app_port: None,
                            modem_ras_port: None,
                        },
                    );
                }
            }
        }
    }

    // Fallback 2: Read-Only HKLM\HARDWARE\DEVICEMAP\SERIALCOMM for Huawei ports missed by SetupAPI.
    // Strictly ignore non-Huawei COM ports and never assign Voice (Application) or RAS (Modem) ports to pc_ui_port.
    let reg_ports = read_serialcomm_registry_ports();
    if grouped.is_empty() {
        for (dev_name, port_name) in reg_ports {
            let upper = dev_name.to_uppercase();
            let is_huawei_reg = upper.contains("HUAWEI")
                || upper.contains("PCUI")
                || upper.contains("EW_")
                || upper.contains("MDM");
            if !is_huawei_reg {
                continue;
            }
            let is_voice = upper.contains("APPLICATION") || upper.contains("VOICE");
            let is_ras = upper.contains("MODEM") && !upper.contains("PCUI");
            if is_voice || is_ras {
                continue;
            }
            let parent_id = format!("REG_{port_name}");
            grouped.insert(
                parent_id.clone(),
                DiscoveredModemPorts {
                    parent_id,
                    pc_ui_port: Some(port_name),
                    voice_app_port: None,
                    modem_ras_port: None,
                },
            );
        }
    } else {
        let mut known: HashSet<String> = HashSet::new();
        for g in grouped.values() {
            if let Some(p) = &g.pc_ui_port { known.insert(p.to_uppercase()); }
            if let Some(p) = &g.voice_app_port { known.insert(p.to_uppercase()); }
            if let Some(p) = &g.modem_ras_port { known.insert(p.to_uppercase()); }
        }
        for (dev_name, port_name) in reg_ports {
            if !known.contains(&port_name.to_uppercase()) {
                let upper = dev_name.to_uppercase();
                let is_huawei_reg = upper.contains("HUAWEI")
                    || upper.contains("PCUI")
                    || upper.contains("EW_")
                    || upper.contains("MDM");
                let is_voice = upper.contains("APPLICATION") || upper.contains("VOICE");
                let is_ras = upper.contains("MODEM") && !upper.contains("PCUI");
                if is_huawei_reg && !is_voice && !is_ras {
                    let parent_id = format!("REG_{port_name}");
                    grouped.insert(
                        parent_id.clone(),
                        DiscoveredModemPorts {
                            parent_id,
                            pc_ui_port: Some(port_name),
                            voice_app_port: None,
                            modem_ras_port: None,
                        },
                    );
                }
            }
        }
    }

    let mut result: Vec<DiscoveredModemPorts> = grouped.into_values().collect();
    result.sort_by(|a, b| a.pc_ui_port.cmp(&b.pc_ui_port));
    result
}

/// Restarts the Huawei USB composite device via Windows `pnputil /restart-device` (elevated on demand via UAC).
/// Works even when the modem's AT COM port is completely frozen.
pub fn restart_huawei_usb_device(com_port: Option<&str>) -> anyhow::Result<String> {
    use base64::Engine;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x08000000;

    // Strictly sanitize COM port token to prevent any script injection (e.g. "COM5")
    let clean_com = com_port
        .map(|p| {
            let up = p.trim().to_ascii_uppercase();
            if up.starts_with("COM")
                && up.len() <= 8
                && up[3..].bytes().all(|b| b.is_ascii_digit())
            {
                up
            } else {
                String::new()
            }
        })
        .unwrap_or_default();

    let inner_script = format!(
        "$ids = @(); \
         $com = '{clean_com}'; \
         if ($com) {{ \
           $devs = Get-PnpDevice -Class Ports,Modem -ErrorAction SilentlyContinue | Where-Object {{ $_.FriendlyName -match \"\\($com\\)\" }}; \
           foreach ($d in $devs) {{ \
             $p = (Get-PnpDeviceProperty -InstanceId $d.InstanceId -KeyName 'DEVPKEY_Device_Parent' -ErrorAction SilentlyContinue).Data; \
             if ($p -and $p -like 'USB\\VID_12D1*') {{ $ids += $p }} else {{ $ids += $d.InstanceId }} \
           }} \
         }}; \
         if ($ids.Count -eq 0) {{ \
           $ids = @(Get-PnpDevice -ErrorAction SilentlyContinue | Where-Object {{ $_.InstanceId -like 'USB\\VID_12D1*' -and $_.InstanceId -notlike '*&MI_*' }} | Select-Object -ExpandProperty InstanceId) \
         }}; \
         if ($ids.Count -eq 0) {{ \
           $ids = @(Get-PnpDevice -ErrorAction SilentlyContinue | Where-Object {{ $_.InstanceId -like 'USB\\VID_12D1*' }} | Select-Object -ExpandProperty InstanceId) \
         }}; \
         $ids = $ids | Select-Object -Unique; \
         if ($ids.Count -eq 0) {{ exit 2 }}; \
         $failed = 0; $logs = @(); \
         foreach ($id in $ids) {{ \
           $res = (& pnputil.exe /restart-device $id 2>&1 | Out-String).Trim(); \
           $ec = $LASTEXITCODE; \
           $logs += \"[$id ec=$ec] $res\"; \
           if ($ec -ne 0) {{ $failed = $ec }} \
         }}; \
         [System.IO.File]::WriteAllText((Join-Path $env:TEMP 'e173_pnputil.log'), ($logs -join \"`n\"), [System.Text.Encoding]::UTF8); \
         exit $failed"
    );

    let utf16_bytes: Vec<u8> = inner_script
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(utf16_bytes);

    let launcher = format!(
        "$ErrorActionPreference = 'Stop'; \
         try {{ \
           $p = Start-Process -FilePath 'powershell.exe' -Verb RunAs -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile','-NonInteractive','-EncodedCommand','{encoded}'); \
           $p.WaitForExit(); \
           exit $p.ExitCode \
         }} catch {{ exit 1223 }}"
    );

    let output = Command::new("powershell.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-NoProfile", "-NonInteractive", "-Command", &launcher])
        .output()?;

    let pnp_log_path = std::env::temp_dir().join("e173_pnputil.log");
    let pnp_detail = std::fs::read_to_string(&pnp_log_path)
        .map(|s| s.trim().replace('\n', " | "))
        .unwrap_or_default();
    let _ = std::fs::remove_file(&pnp_log_path);

    match output.status.code() {
        Some(0) => Ok(if clean_com.is_empty() {
            format!(
                "USB-устройство Huawei переподключено (pnputil). Ожидание COM-портов...{}",
                if pnp_detail.is_empty() { String::new() } else { format!(" [{pnp_detail}]") }
            )
        } else {
            format!(
                "USB-модем ({clean_com}) переподключён через Windows PnP. Ожидание COM-портов...{}",
                if pnp_detail.is_empty() { String::new() } else { format!(" [{pnp_detail}]") }
            )
        }),
        Some(2) => Err(anyhow::anyhow!(
            "USB-устройство Huawei (VID_12D1) не найдено в Диспетчере устройств Windows."
        )),
        Some(1223) => Err(anyhow::anyhow!(
            "Сброс USB отменён (не подтверждён запрос прав администратора UAC)."
        )),
        code => {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let extra = if !pnp_detail.is_empty() {
                pnp_detail
            } else {
                err
            };
            Err(anyhow::anyhow!(
                "Сброс USB завершился с кодом {:?}{}",
                code,
                if extra.is_empty() { String::new() } else { format!(": {extra}") }
            ))
        }
    }
}
