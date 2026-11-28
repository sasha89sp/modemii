use crate::core::excel::{default_columns, ExcelColumnConfig};
use crate::core::scenarios::{CallTimelineAction, ErrorPolicy, Scenario, ScenarioStep};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

pub const CURRENT_SETTINGS_SCHEMA: u32 = 7;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchOptions {
    pub custom_data_dir: Option<PathBuf>,
    pub start_minimized: bool,
}

/// Parses supported CLI flags: `--data-dir <path>` and `--minimized`.
pub fn parse_launch_args<I, S>(args: I) -> LaunchOptions
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut opts = LaunchOptions::default();
    let mut iter = args.into_iter();
    let _exe = iter.next();
    while let Some(arg) = iter.next() {
        let a = arg.as_ref();
        if a == "--minimized" {
            opts.start_minimized = true;
        } else if a == "--data-dir" {
            if let Some(val) = iter.next() {
                let trimmed = val.as_ref().trim();
                if !trimmed.is_empty() {
                    opts.custom_data_dir = Some(PathBuf::from(trimmed));
                }
            }
        } else if let Some(val) = a.strip_prefix("--data-dir=") {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                opts.custom_data_dir = Some(PathBuf::from(trimmed));
            }
        }
    }
    opts
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedUssdEntry {
    pub name: String,
    pub code: String,
    pub dcs: u8,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuilderModuleConfig {
    pub id: String,
    pub enabled: bool,
    pub span: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuilderPresetConfig {
    pub name: String,
    pub modules: Vec<BuilderModuleConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExcelPresetConfig {
    pub name: String,
    pub columns: Vec<ExcelColumnConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowGeometry {
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub x: Option<i32>,
    #[serde(default)]
    pub y: Option<i32>,
}

pub fn default_excel_presets() -> Vec<ExcelPresetConfig> {
    let full = default_columns();
    let brief: Vec<ExcelColumnConfig> = full
        .iter()
        .cloned()
        .map(|mut c| {
            c.enabled = matches!(
                c.key.as_str(),
                "timestamp" | "modem" | "own_number" | "balance_start" | "balance_end" | "status"
            );
            c
        })
        .collect();
    let balance_only: Vec<ExcelColumnConfig> = full
        .iter()
        .cloned()
        .map(|mut c| {
            c.enabled = matches!(
                c.key.as_str(),
                "modem" | "own_number" | "balance_start" | "balance_end" | "balance_diff" | "status"
            );
            c
        })
        .collect();

    vec![
        ExcelPresetConfig {
            name: "Полный".into(),
            columns: full,
        },
        ExcelPresetConfig {
            name: "Краткий".into(),
            columns: brief,
        },
        ExcelPresetConfig {
            name: "Только баланс".into(),
            columns: balance_only,
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub schema_version: u32,
    pub app_version: String,
    pub dark_theme: bool,
    pub minimize_to_tray: bool,
    pub baud_rate: u32,
    pub auto_connect: bool,
    pub preferred_at_port: String,
    pub ras_apn: String,
    pub ras_dial: String,
    pub ras_username: String,
    pub ras_password_obf: String,
    pub poll_active_sec: u64,
    pub poll_idle_sec: u64,
    pub poll_tray_sec: u64,
    pub poll_no_sim_sec: u64,
    pub sms_sound_enabled: bool,
    pub sms_sound_volume: u8,
    pub sms_sound_file: String,
    pub sms_popup_enabled: bool,
    pub delete_sms_from_modem: bool,
    pub call_ringtone_enabled: bool,
    pub call_ringtone_volume: u8,
    pub call_ringtone_file: String,
    pub audio_input_device: String,
    pub audio_output_device: String,
    pub profiler_enabled: bool,
    pub webdav_url: String,
    pub webdav_user: String,
    pub webdav_pass_obf: String,
    pub webdav_remote_dir: String,
    pub webdav_include_db: bool,
    pub webdav_auto_sync: bool,
    pub saved_ussd: Vec<SavedUssdEntry>,
    pub excel_columns: Vec<ExcelColumnConfig>,
    pub excel_presets: Vec<ExcelPresetConfig>,
    pub builder_presets: Vec<BuilderPresetConfig>,
    pub modem_labels: HashMap<String, String>,
    pub scenarios: Vec<Scenario>,
    pub main_window_geo: Option<WindowGeometry>,
    pub detached_window_geos: HashMap<String, WindowGeometry>,
    pub log_level: String,
    pub check_updates_enabled: bool,
    pub theme_mode: String,
    pub language: String,
    pub secret_mode: String,
    pub github_repo: String,
    pub updated_at: String,
    pub device_id: String,
    #[serde(flatten)]
    pub extra: HashMap<String, serde_json::Value>,
}

pub fn default_scenarios() -> Vec<Scenario> {
    vec![
        Scenario {
            id: "sc_balance_sms".into(),
            name: "Проверка номера + Баланс + SMS".into(),
            operator_filter: None,
            auto_run_on_register: false,
            error_policy: ErrorPolicy::ContinueAndLog,
            steps: vec![
                ScenarioStep::DetectOwnNumber {
                    ussd_code: "*111*0887#".into(),
                    parse_balance_too: true,
                },
                ScenarioStep::CheckBalance {
                    ussd_code: "*100#".into(),
                    wait_sms_timeout_sec: Some(3),
                    sender_filter: None,
                },
                ScenarioStep::Pause { duration_sec: 2 },
                ScenarioStep::CheckBalance {
                    ussd_code: "*100#".into(),
                    wait_sms_timeout_sec: Some(3),
                    sender_filter: None,
                },
            ],
        },
        Scenario {
            id: "sc_voice_ivr".into(),
            name: "Голосовой тест IVR + DTMF + Баланс".into(),
            operator_filter: Some("МТС".into()),
            auto_run_on_register: false,
            error_policy: ErrorPolicy::ContinueAndLog,
            steps: vec![
                ScenarioStep::CheckBalance {
                    ussd_code: "*100#".into(),
                    wait_sms_timeout_sec: Some(3),
                    sender_filter: None,
                },
                ScenarioStep::VoiceCall {
                    number: "0890".into(),
                    duration_sec: 10,
                    timeline: vec![
                        CallTimelineAction::SendDtmf {
                            at_sec: 3,
                            digits: "1".into(),
                        },
                        CallTimelineAction::PlayWav {
                            at_sec: 5,
                            file_name: "phrase_1.wav".into(),
                        },
                    ],
                },
                ScenarioStep::CheckBalance {
                    ussd_code: "*100#".into(),
                    wait_sms_timeout_sec: Some(3),
                    sender_filter: None,
                },
            ],
        },
    ]
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SETTINGS_SCHEMA,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            dark_theme: true,
            minimize_to_tray: true,
            baud_rate: 115200,
            auto_connect: true,
            preferred_at_port: String::new(),
            ras_apn: "internet.mts.ru".to_string(),
            ras_dial: "*99#".to_string(),
            ras_username: String::new(),
            ras_password_obf: String::new(),
            poll_active_sec: 5,
            poll_idle_sec: 15,
            poll_tray_sec: 30,
            poll_no_sim_sec: 60,
            sms_sound_enabled: true,
            sms_sound_volume: 80,
            sms_sound_file: String::new(),
            sms_popup_enabled: true,
            delete_sms_from_modem: false,
            call_ringtone_enabled: true,
            call_ringtone_volume: 85,
            call_ringtone_file: String::new(),
            audio_input_device: String::new(),
            audio_output_device: String::new(),
            profiler_enabled: false,
            webdav_url: "https://webdav.yandex.ru".to_string(),
            webdav_user: String::new(),
            webdav_pass_obf: String::new(),
            webdav_remote_dir: "/HuaweiE173Studio".to_string(),
            webdav_include_db: false,
            webdav_auto_sync: false,
            saved_ussd: vec![
                SavedUssdEntry { name: "Баланс".into(), code: "*100#".into(), dcs: 15, enabled: true },
                SavedUssdEntry { name: "Мой номер (МТС)".into(), code: "*111*0887#".into(), dcs: 15, enabled: true },
                SavedUssdEntry { name: "Остатки пакетов".into(), code: "*102#".into(), dcs: 15, enabled: true },
            ],
            excel_columns: default_columns(),
            excel_presets: default_excel_presets(),
            builder_presets: vec![
                BuilderPresetConfig {
                    name: "Оператор".into(),
                    modules: vec![
                        BuilderModuleConfig { id: "network".into(), enabled: true, span: 3 },
                        BuilderModuleConfig { id: "ussd".into(), enabled: true, span: 1 },
                        BuilderModuleConfig { id: "sms".into(), enabled: true, span: 2 },
                        BuilderModuleConfig { id: "calls".into(), enabled: true, span: 3 },
                    ],
                },
                BuilderPresetConfig {
                    name: "Автоматизация".into(),
                    modules: vec![
                        BuilderModuleConfig { id: "multimodem".into(), enabled: true, span: 3 },
                        BuilderModuleConfig { id: "scenarios".into(), enabled: true, span: 2 },
                        BuilderModuleConfig { id: "terminal".into(), enabled: true, span: 1 },
                    ],
                },
            ],
            modem_labels: HashMap::new(),
            scenarios: default_scenarios(),
            main_window_geo: None,
            detached_window_geos: HashMap::new(),
            log_level: "info".to_string(),
            check_updates_enabled: false,
            theme_mode: "system".to_string(),
            language: "ru".to_string(),
            secret_mode: "dpapi".to_string(),
            github_repo: crate::core::updater::DEFAULT_GITHUB_REPO.to_string(),
            updated_at: Local::now().to_rfc3339(),
            device_id: default_device_id(),
            extra: HashMap::new(),
        }
    }
}

fn default_device_id() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "portable-pc".into())
}
