mod scanner;
mod scenario_meta;
mod settings;

pub use scanner::{
    delete_sms_raw_slots, offload_sms_from_port, scan_huawei_ports, scan_huawei_ports_fast,
    scan_huawei_ports_fast_with_locks, scan_huawei_ports_with_locks, AutoOffloadStats,
    OffloadedSmsItem,
};
pub use scenario_meta::{
    apply_step_meta_to_scenarios, apply_step_meta_to_steps, copy_scenario_step_meta,
    filter_enabled_steps, filter_enabled_steps_with_ids, migrate_legacy_task_presets,
    remove_scenario_step_meta, save_scenario_step_meta, stamp_step_last_run_at,
};
pub use settings::{
    app_settings_to_dto, apply_dto_to_app_settings, constructor_state_from_settings,
    sample_resources_and_subsystems, save_constructor_state_to_settings, scan_wav_files,
    ussd_presets_from_settings, webdav_dto_from_settings,
};

use crate::dto::{
    CallHistoryDto, ContactDto, ExcelColumnDto, ModemDto, ScenarioItemDto, ScenarioRunDto,
    ScenarioStepDto, SmsMessageDto,
};
use huawei_e173_studio::core::db::{CallHistoryRecord, ContactRecord, SmsRecord};
use huawei_e173_studio::core::events::ModemSnapshot;
use huawei_e173_studio::core::excel::ExcelColumnConfig;
use huawei_e173_studio::core::scenario_parsers::{
    format_call_timeline_spec, parse_call_timeline_spec,
};
use huawei_e173_studio::core::scenarios::{
    ErrorPolicy, Scenario, ScenarioRunResult, ScenarioStep,
};
use std::collections::HashMap;

/// Extracts a historical COM port token from a label such as `"МТС-1 (COM22)"` -> `"COM22"`.
/// Returns empty string if no port token is present (strictly distinct from live `active_port`).
pub fn extract_port_from_label(label: &str) -> String {
    if let (Some(open), Some(close)) = (label.rfind('('), label.rfind(')')) {
        if close > open + 1 {
            let inner = label[open + 1..close].trim();
            if inner.to_ascii_uppercase().starts_with("COM") || inner.starts_with("/dev/") {
                return inner.to_string();
            }
        }
    }
    String::new()
}

/// Converts a core `ModemSnapshot` into a Tauri `ModemDto` using custom user labels when present.
pub fn modem_snapshot_to_dto(
    snap: &ModemSnapshot,
    custom_labels: &HashMap<String, String>,
    checked: bool,
    progress_pct: u8,
    progress_note: &str,
) -> ModemDto {
    let display_name = custom_labels
        .get(&snap.imei)
        .or_else(|| custom_labels.get(&snap.modem_id))
        .cloned()
        .unwrap_or_else(|| {
            snap.label
                .split(" (")
                .next()
                .unwrap_or(&snap.label)
                .to_string()
        });
    let sim_state = if snap.sim_ready {
        "SIM готова".to_string()
    } else if snap.sim_pin_required {
        "Требуется PIN-код SIM".to_string()
    } else {
        "SIM отсутствует".to_string()
    };
    let poll_note = if snap.sim_ready {
        "Активный опрос (5с)".to_string()
    } else {
        "Нет SIM (опрос 60с)".to_string()
    };
    let csq = if snap.signal_percent == 0 {
        0
    } else {
        ((snap.signal_percent as u16 * 31) / 100).min(31) as u8
    };

    ModemDto {
        id: snap.modem_id.clone(),
        name: display_name,
        active_port: snap.port_at.clone(),
        voice_port: snap.port_audio.clone().unwrap_or_else(|| "—".into()),
        ras_port: snap.port_ras.clone().unwrap_or_else(|| "—".into()),
        online: snap.sim_ready,
        operator: snap.operator_name.clone(),
        net_type: snap.network_type.clone(),
        sim_state,
        signal_pct: snap.signal_percent,
        signal_dbm: snap.signal_dbm as i32,
        csq,
        balance: snap.balance.clone().unwrap_or_else(|| "—".into()),
        poll_note,
        imei: snap.imei.clone(),
        imsi: snap.imsi.clone(),
        sim_num: if snap.own_number.is_empty() {
            "—".into()
        } else {
            snap.own_number.clone()
        },
        firmware: snap.firmware.clone(),
        cardlock: if snap.cardlock.is_empty() {
            "—".into()
        } else {
            snap.cardlock.clone()
        },
        lac: if snap.lac.is_empty() { "—".into() } else { snap.lac.clone() },
        cell_id: if snap.cell_id.is_empty() { "—".into() } else { snap.cell_id.clone() },
        rx_kbps: 0,
        tx_kbps: 0,
        checked,
        progress_pct,
        progress_note: progress_note.to_string(),
    }
}

/// Converts a `ModemDto` back to a core `ModemSnapshot` for `scenario_runner`.
pub fn dto_to_modem_snapshot(dto: &ModemDto) -> ModemSnapshot {
    ModemSnapshot {
        modem_id: dto.id.clone(),
        label: format!("{} ({})", dto.name, dto.active_port),
        port_at: dto.active_port.clone(),
        port_audio: (dto.voice_port != "—" && !dto.voice_port.is_empty())
            .then(|| dto.voice_port.clone()),
        port_ras: (dto.ras_port != "—" && !dto.ras_port.is_empty())
            .then(|| dto.ras_port.clone()),
        imei: dto.imei.clone(),
        imsi: dto.imsi.clone(),
        firmware: dto.firmware.clone(),
        cardlock: dto.cardlock.clone(),
        cvoice_status: String::new(),
        operator_name: dto.operator.clone(),
        network_type: dto.net_type.clone(),
        signal_percent: dto.signal_pct,
        signal_dbm: dto.signal_dbm as i16,
        sim_ready: dto.online,
        balance: (dto.balance != "—" && !dto.balance.is_empty()).then(|| dto.balance.clone()),
        own_number: if dto.sim_num == "—" {
            String::new()
        } else {
            dto.sim_num.clone()
        },
        sim_pin_required: dto.sim_state.contains("PIN"),
        lac: dto.lac.clone(),
        cell_id: dto.cell_id.clone(),
    }
}

/// Maps a SQLite `SmsRecord` to DTO preserving historical `source_port` / `cached_label`.
pub fn sms_record_to_dto(
    rec: &SmsRecord,
    custom_labels: &HashMap<String, String>,
    source_port_by_imei: &HashMap<String, String>,
) -> SmsMessageDto {
    let imei_tail = if rec.modem_imei.len() > 4 {
        &rec.modem_imei[rec.modem_imei.len() - 4..]
    } else {
        rec.modem_imei.as_str()
    };
    let cached_label = custom_labels
        .get(&rec.modem_imei)
        .cloned()
        .unwrap_or_else(|| {
            if imei_tail.is_empty() {
                "SQLite".into()
            } else {
                format!("SIM •{imei_tail}")
            }
        });
    let source_port = source_port_by_imei
        .get(&rec.modem_imei)
        .cloned()
        .unwrap_or_else(|| extract_port_from_label(&cached_label));
    let utf16_len = rec.body.encode_utf16().count();
    let parts_count = if utf16_len <= 70 {
        1
    } else {
        ((utf16_len + 66) / 67).min(255) as u8
    };

    SmsMessageDto {
        id: rec.id.to_string(),
        folder: rec.folder.clone(),
        sender: rec.sender.clone(),
        cached_label,
        source_port,
        date: rec.timestamp.clone(),
        text: rec.body.clone(),
        unread: rec.unread,
        selected: false,
        parts_count,
    }
}

pub fn call_record_to_dto(rec: &CallHistoryRecord, in_contacts: bool) -> CallHistoryDto {
    let mins = rec.duration_sec / 60;
    let secs = rec.duration_sec % 60;
    let source_port = extract_port_from_label(&rec.modem_label);
    let label = if rec.contact_name.is_empty() {
        String::new()
    } else {
        format!("({})", rec.contact_name)
    };
    CallHistoryDto {
        id: rec.id.to_string(),
        number: rec.number.clone(),
        label,
        call_type: rec.direction.clone(),
        dur: format!("{mins:02}:{secs:02}"),
        cached_label: rec.modem_label.clone(),
        source_port,
        date: rec.timestamp.clone(),
        in_contacts,
    }
}

pub fn contact_record_to_dto(rec: &ContactRecord) -> ContactDto {
    let slot = if rec.storage.eq_ignore_ascii_case("SIM") {
        rec.sim_index
            .map(|i| format!("SIM #{i}"))
            .unwrap_or_else(|| "SIM".into())
    } else {
        "SQLite".into()
    };
    ContactDto {
        id: rec.id.to_string(),
        name: rec.name.clone(),
        phone: rec.number.clone(),
        source: rec.storage.clone(),
        slot,
        work_phone: rec.work_phone.clone(),
        home_phone: rec.home_phone.clone(),
        email: rec.email.clone(),
        notes: rec.notes.clone(),
    }
}

pub fn scenario_run_to_dto(run: &ScenarioRunResult) -> ScenarioRunDto {
    let st = run.resolved_status();
    let bal_start = if st == "ОЖИДАЕТ SMS" && run.balance_start == 0.0 {
        "ожидание SMS".into()
    } else {
        format!("{:.2} ₽", run.balance_start)
    };
    let bal_end = if st == "ОЖИДАЕТ SMS" && run.balance_end == 0.0 {
        "ожидание SMS".into()
    } else {
        format!("{:.2} ₽", run.balance_end)
    };
    ScenarioRunDto {
        ts: run.timestamp.clone(),
        cached_label: run.modem_label.clone(),
        source_port: extract_port_from_label(&run.modem_label),
        num: run.own_number.clone(),
        bal_start,
        bal_end,
        status: st,
    }
}

pub fn excel_cols_to_dto(cols: &[ExcelColumnConfig]) -> Vec<ExcelColumnDto> {
    cols.iter()
        .map(|c| ExcelColumnDto {
            key: c.key.clone(),
            title: c.header.clone(),
            enabled: c.enabled,
        })
        .collect()
}

pub fn dto_to_excel_cols(cols: &[ExcelColumnDto]) -> Vec<ExcelColumnConfig> {
    cols.iter()
        .map(|c| ExcelColumnConfig {
            key: c.key.clone(),
            header: c.title.clone(),
            enabled: c.enabled,
        })
        .collect()
}

pub fn scenario_item_to_dto(sc: &Scenario) -> ScenarioItemDto {
    ScenarioItemDto {
        id: sc.id.clone(),
        name: sc.name.clone(),
        op_filter: sc.operator_filter.clone().unwrap_or_default(),
        auto_start: sc.auto_run_on_register,
        continue_on_err: !matches!(sc.error_policy, ErrorPolicy::Stop),
        steps: scenario_steps_to_dto(&sc.steps),
    }
}

pub fn scenarios_list_to_dto(list: &[Scenario]) -> Vec<ScenarioItemDto> {
    list.iter().map(scenario_item_to_dto).collect()
}

pub fn scenario_steps_to_dto(steps: &[ScenarioStep]) -> Vec<ScenarioStepDto> {
    steps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let id = format!("st{}", i + 1);
            match s {
                ScenarioStep::DetectOwnNumber { ussd_code, .. } => ScenarioStepDto {
                    id,
                    step_type: "Номер USSD".into(),
                    param1: ussd_code.clone(),
                    param2: "DCS 15".into(),
                    param3: String::new(),
                    enabled: true,
                    note: String::new(),
                    last_run_at: String::new(),
                },
                ScenarioStep::UssdQuery { ussd_code, dcs } => ScenarioStepDto {
                    id,
                    step_type: "Произв. USSD".into(),
                    param1: ussd_code.clone(),
                    param2: format!("DCS {dcs}"),
                    param3: String::new(),
                    enabled: true,
                    note: String::new(),
                    last_run_at: String::new(),
                },
                ScenarioStep::CheckBalance {
                    ussd_code,
                    wait_sms_timeout_sec,
                    sender_filter,
                } => ScenarioStepDto {
                    id,
                    step_type: "Баланс".into(),
                    param1: ussd_code.clone(),
                    param2: wait_sms_timeout_sec.map(|v| v.to_string()).unwrap_or_default(),
                    param3: sender_filter.clone().unwrap_or_default(),
                    enabled: true,
                    note: String::new(),
                    last_run_at: String::new(),
                },
                ScenarioStep::SendSms {
                    recipient,
                    text,
                    min_balance_threshold,
                } => ScenarioStepDto {
                    id,
                    step_type: "Отпр. SMS".into(),
                    param1: recipient.clone(),
                    param2: text.clone(),
                    param3: min_balance_threshold.map(|v| v.to_string()).unwrap_or_default(),
                    enabled: true,
                    note: String::new(),
                    last_run_at: String::new(),
                },
                ScenarioStep::Pause { duration_sec } => ScenarioStepDto {
                    id,
                    step_type: "Пауза (с)".into(),
                    param1: duration_sec.to_string(),
                    param2: String::new(),
                    param3: String::new(),
                    enabled: true,
                    note: String::new(),
                    last_run_at: String::new(),
                },
                ScenarioStep::VoiceCall {
                    number,
                    duration_sec,
                    timeline,
                } => ScenarioStepDto {
                    id,
                    step_type: "Звонок+WAV/DTMF".into(),
                    param1: number.clone(),
                    param2: duration_sec.to_string(),
                    param3: format_call_timeline_spec(timeline),
                    enabled: true,
                    note: String::new(),
                    last_run_at: String::new(),
                },
                ScenarioStep::SendDtmf { digits } => ScenarioStepDto {
                    id,
                    step_type: "DTMF".into(),
                    param1: digits.clone(),
                    param2: String::new(),
                    param3: String::new(),
                    enabled: true,
                    note: String::new(),
                    last_run_at: String::new(),
                },
                ScenarioStep::AddContact { name, number, storage } => ScenarioStepDto {
                    id,
                    step_type: "Контакт".into(),
                    param1: name.clone(),
                    param2: number.clone(),
                    param3: if storage.eq_ignore_ascii_case("SIM") {
                        "SIM".into()
                    } else {
                        "SQLite".into()
                    },
                    enabled: true,
                    note: String::new(),
                    last_run_at: String::new(),
                },
            }
        })
        .collect()
}

pub fn dto_to_scenario_steps(dtos: &[ScenarioStepDto]) -> Vec<ScenarioStep> {
    dtos.iter()
        .map(|d| match d.step_type.as_str() {
            "Номер USSD" => ScenarioStep::DetectOwnNumber {
                ussd_code: d.param1.trim().to_string(),
                parse_balance_too: true,
            },
            "Произв. USSD" | "USSD" => ScenarioStep::UssdQuery {
                ussd_code: d.param1.trim().to_string(),
                dcs: if d.param2.contains("72") { 72 } else { 15 },
            },
            "Баланс" => ScenarioStep::CheckBalance {
                ussd_code: d.param1.trim().to_string(),
                wait_sms_timeout_sec: d.param2.trim().parse::<u32>().ok(),
                sender_filter: (!d.param3.trim().is_empty()).then(|| d.param3.trim().to_string()),
            },
            "Отпр. SMS" | "SMS" => ScenarioStep::SendSms {
                recipient: d.param1.trim().to_string(),
                text: d.param2.clone(),
                min_balance_threshold: d.param3.trim().parse::<f64>().ok(),
            },
            "Пауза (с)" => ScenarioStep::Pause {
                duration_sec: d.param1.trim().parse::<u32>().unwrap_or(2),
            },
            "Звонок+WAV/DTMF" | "Звонок" => ScenarioStep::VoiceCall {
                number: d.param1.trim().to_string(),
                duration_sec: d.param2.trim().parse::<u32>().unwrap_or(15).clamp(1, 1800),
                timeline: parse_call_timeline_spec(&d.param3),
            },
            "Контакт" | "AddContact" => ScenarioStep::AddContact {
                name: d.param1.trim().to_string(),
                number: d.param2.trim().to_string(),
                storage: if d.param3.to_ascii_uppercase().contains("SIM") {
                    "SIM".into()
                } else {
                    "SQLite".into()
                },
            },
            _ => ScenarioStep::SendDtmf {
                digits: d.param1.trim().to_string(),
            },
        })
        .collect()
}
