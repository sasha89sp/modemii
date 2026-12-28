use crate::core::excel::{default_columns, ExcelColumnConfig};
use crate::core::scenarios::{CallTimelineAction, ErrorPolicy, Scenario, ScenarioStep};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

pub const CURRENT_SETTINGS_SCHEMA: u32 = 9;

fn default_true() -> bool {
    true
}

fn default_vad_rms_threshold() -> u32 {
    crate::core::audio_bridge::DEFAULT_VAD_RMS_THRESHOLD
}

fn default_vad_max_wait_sec() -> u32 {
    45
}

fn default_delayed_balance_sms_wait_sec() -> u32 {
    120
}

pub fn default_status_bar_buttons() -> Vec<String> {
    vec![
        "modem_reset".to_string(),
        "app_restart".to_string(),
        "copy_session".to_string(),
        "update_rc".to_string(),
    ]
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
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    #[serde(default)]
    pub width: i32,
    #[serde(default)]
    pub height: i32,
    #[serde(default)]
    pub minimized: bool,
    #[serde(default)]
    pub z_order: i32,
}

impl BuilderModuleConfig {
    pub fn with_rect(id: &str, enabled: bool, span: u8, x: i32, y: i32, width: i32, height: i32, z_order: i32) -> Self {
        Self {
            id: id.into(),
            enabled,
            span,
            x,
            y,
            width,
            height,
            minimized: false,
            z_order,
        }
    }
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
    #[serde(default)]
    pub maximized: bool,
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
    pub auto_sync_sms_on_attach: bool,
    pub delete_sms_from_modem: bool,
    pub auto_unlock_sim_pin: bool,
    pub sim_pin_obf: String,
    pub call_ringtone_enabled: bool,
    pub call_ringtone_volume: u8,
    pub call_ringtone_file: String,
    pub audio_input_device: String,
    pub audio_output_device: String,
    pub call_speaker_gain_pct: u32,
    pub call_mic_gain_pct: u32,
    pub profiler_enabled: bool,
    pub webdav_url: String,
    pub webdav_user: String,
    pub webdav_pass_obf: String,
    pub webdav_remote_dir: String,
    pub webdav_include_db: bool,
    pub webdav_auto_sync: bool,
    pub scheduled_backup_enabled: bool,
    pub scheduled_backup_interval_hours: u32,
    pub scheduled_backup_upload_webdav: bool,
    pub last_scheduled_backup_epoch: i64,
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
    pub sidebar_mode: String,
    pub mobile_bottom_bar: bool,
    pub mobile_status_bar_pos: String,
    #[serde(default = "default_status_bar_buttons")]
    pub status_bar_buttons: Vec<String>,
    #[serde(default)]
    pub top_bar_preset_ids: Vec<String>,
    #[serde(default = "default_vad_rms_threshold")]
    pub vad_rms_threshold: u32,
    #[serde(default = "default_vad_max_wait_sec")]
    pub vad_max_wait_sec: u32,
    #[serde(default = "default_true")]
    pub mute_mic_in_scenario: bool,
    #[serde(default = "default_delayed_balance_sms_wait_sec")]
    pub delayed_balance_sms_wait_sec: u32,
    #[serde(default)]
    pub balance_cusd_reset_before: bool,
    #[serde(default)]
    pub balance_ussd_retry_sec: u32,
    #[serde(default)]
    pub balance_post_call_cooldown_sec: u32,
    #[serde(default = "default_true")]
    pub trim_memory_on_minimize: bool,
    #[serde(default)]
    pub low_gpu_memory_mode: bool,
    pub language: String,
    pub secret_mode: String,
    pub popup_corner: String,
    pub sms_popup_timeout_sec: u32,
    pub remember_last_builder_preset: bool,
    pub last_builder_preset: String,
    pub remember_window_state: bool,
    pub last_active_tab: String,
    pub github_repo: String,
    pub updated_at: String,
    pub settings_revision: u64,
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
            auto_sync_sms_on_attach: true,
            delete_sms_from_modem: true,
            auto_unlock_sim_pin: false,
            sim_pin_obf: String::new(),
            call_ringtone_enabled: true,
            call_ringtone_volume: 85,
            call_ringtone_file: String::new(),
            audio_input_device: String::new(),
            audio_output_device: String::new(),
            call_speaker_gain_pct: 160,
            call_mic_gain_pct: 120,
            profiler_enabled: false,
            webdav_url: "https://webdav.yandex.ru".to_string(),
            webdav_user: String::new(),
            webdav_pass_obf: String::new(),
            webdav_remote_dir: "/HuaweiE173Studio".to_string(),
            webdav_include_db: false,
            webdav_auto_sync: false,
            scheduled_backup_enabled: false,
            scheduled_backup_interval_hours: 24,
            scheduled_backup_upload_webdav: true,
            last_scheduled_backup_epoch: 0,
            saved_ussd: default_ussd_catalog(),
            excel_columns: default_columns(),
            excel_presets: default_excel_presets(),
            builder_presets: vec![
                BuilderPresetConfig {
                    name: "Оператор".into(),
                    modules: vec![
                        BuilderModuleConfig::with_rect("network", true, 2, 16, 16, 560, 420, 1),
                        BuilderModuleConfig::with_rect("ussd", true, 1, 592, 16, 460, 420, 2),
                        BuilderModuleConfig::with_rect("sms", true, 2, 16, 452, 560, 520, 3),
                        BuilderModuleConfig::with_rect("calls", true, 2, 592, 452, 460, 520, 4),
                    ],
                },
                BuilderPresetConfig {
                    name: "Автоматизация".into(),
                    modules: vec![
                        BuilderModuleConfig::with_rect("multimodem", true, 3, 16, 16, 1036, 360, 1),
                        BuilderModuleConfig::with_rect("scenarios", true, 2, 16, 392, 560, 480, 2),
                        BuilderModuleConfig::with_rect("terminal", true, 1, 592, 392, 460, 480, 3),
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
            sidebar_mode: "expanded".to_string(),
            mobile_bottom_bar: true,
            mobile_status_bar_pos: "bottom".to_string(),
            status_bar_buttons: default_status_bar_buttons(),
            top_bar_preset_ids: Vec::new(),
            vad_rms_threshold: default_vad_rms_threshold(),
            vad_max_wait_sec: default_vad_max_wait_sec(),
            mute_mic_in_scenario: true,
            delayed_balance_sms_wait_sec: default_delayed_balance_sms_wait_sec(),
            balance_cusd_reset_before: false,
            balance_ussd_retry_sec: 0,
            balance_post_call_cooldown_sec: 0,
            trim_memory_on_minimize: true,
            low_gpu_memory_mode: false,
            language: "ru".to_string(),
            secret_mode: "dpapi".to_string(),
            popup_corner: "bottom-right".to_string(),
            sms_popup_timeout_sec: 10,
            remember_last_builder_preset: true,
            last_builder_preset: String::new(),
            remember_window_state: true,
            last_active_tab: "modem".to_string(),
            github_repo: crate::core::updater::DEFAULT_GITHUB_REPO.to_string(),
            updated_at: Local::now().to_rfc3339(),
            settings_revision: 1,
            device_id: default_device_id(),
            extra: HashMap::new(),
        }
    }
}

pub fn default_ussd_catalog() -> Vec<SavedUssdEntry> {
    let e = |name: &str, code: &str, enabled: bool| SavedUssdEntry {
        name: name.into(),
        code: code.into(),
        dcs: 15,
        enabled,
    };
    vec![
        // Безопасные проверки (включены по умолчанию)
        e("Баланс МТС / МегаФон", "*100#", true),
        e("Проверка номера (МТС)", "*111*0887#", true),
        e("Остатки пакетов", "*102#", true),
        // Общие / МТС (выключены по умолчанию — услуги/тарифы/блокировки)
        e("МТС: Номер проверка (краткая)", "*887#", false),
        e("МТС: Лёгкий платёж", "*115#", false),
        e("МТС: Б Spotify", "*123#", false),
        e("МТС: Вам звонили (откл.)", "*111*38#", false),
        e("МТС: Тариф", "*111*59#", false),
        e("МТС: Обещанный платёж", "*111*123#", false),
        e("МТС: Запрет контента (откл.)", "*985#", false),
        e("МТС: Запрет контента (подкл.)", "*984#", false),
        e("МТС: Гудок (откл.)", "*111*29#", false),
        e("МТС: Супер МТС", "*111*8888*1#", false),
        e("МТС: Посекундный", "*111*881#", false),
        e("МТС: На полном доверии", "*111*32#", false),
        e("МТС: Интернет-помощник", "*111*23#", false),
        e("МТС: Добровольная блокировка", "*111*157#", false),
        e("МТС: Антивирус (2р)", "*111*1118*1#", false),
        e("МТС: Везде как дома (5,2+5,2)", "*111*528#", false),
        e("МТС: Все сети (4,2+4,2)", "*345#", false),
        e("МТС: АнтиАОН (17р)", "*111*46#", false),
        e("МТС: Твоя страна", "*111*182*1#", false),
        e("МТС: Ред Энерджи", "*111*727*1#", false),
        e("МТС: Music (169р)", "*111*959#", false),
        e("МТС: Всё супер (откл.)", "*111*249#", false),
        e("МТС: Премиум", "*111*3751#", false),
        e("МТС: Ультра", "*777#", false),
        // МегаФон
        e("МегаФон: Переходи на ноль", "*926*9*9*2*1*1*1#", false),
        e("МегаФон: Переходи на ноль 2", "*105*3*2*9*9*2*1*1*1#", false),
        e("МегаФон: Переходи на ноль (кор.)", "*105*0048#", false),
        e("МегаФон: Пароль", "*105*00#", false),
        e("МегаФон: Проверка номера", "*205#", false),
    ]
}

fn default_device_id() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "portable-pc".into())
}
