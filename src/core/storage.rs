use crate::core::excel::{default_columns, ExcelColumnConfig};
use crate::core::scenarios::{CallTimelineAction, ErrorPolicy, Scenario, ScenarioStep};
use anyhow::{Context, Result};
use base64::Engine;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn default_true() -> bool {
    true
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
            schema_version: 6,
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
        }
    }
}

pub fn encode_secret(plain: &str) -> String {
    let key = b"HuaweiE173StudioPortableKey!";
    let xored: Vec<u8> = plain
        .as_bytes()
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ key[i % key.len()])
        .collect();
    base64::engine::general_purpose::STANDARD.encode(xored)
}

pub fn decode_secret(encoded: &str) -> String {
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(encoded.trim()) else {
        return String::new();
    };
    let key = b"HuaweiE173StudioPortableKey!";
    let plain: Vec<u8> = bytes
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ key[i % key.len()])
        .collect();
    String::from_utf8(plain).unwrap_or_default()
}

#[derive(Clone)]
pub struct PortableStorage {
    root: PathBuf,
}

impl PortableStorage {
    /// Resolves `UserData/` strictly beside the running executable (never AppData/Registry).
    pub fn initialize() -> Result<Self> {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));

        let root = exe_dir.join("UserData");
        for sub in ["Excel", "Sounds", "Exports", "Backups"] {
            fs::create_dir_all(root.join(sub))
                .with_context(|| format!("Failed to create UserData/{sub}"))?;
        }
        Ok(Self { root })
    }

    pub fn root_dir(&self) -> &Path {
        &self.root
    }

    pub fn db_path(&self) -> PathBuf {
        self.root.join("modem_data.db")
    }

    pub fn settings_path(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    pub fn ras_pbk_path(&self) -> PathBuf {
        self.root.join("rasphone.pbk")
    }

    pub fn excel_path(&self) -> PathBuf {
        self.root.join("Excel").join("scenario_results.xlsx")
    }

    pub fn sounds_dir(&self) -> PathBuf {
        self.root.join("Sounds")
    }

    pub fn exports_dir(&self) -> PathBuf {
        self.root.join("Exports")
    }

    pub fn load_or_migrate_settings(&self) -> Result<AppSettings> {
        let path = self.settings_path();
        if !path.exists() {
            let defaults = AppSettings::default();
            self.save_settings(&defaults)?;
            return Ok(defaults);
        }

        let raw = fs::read_to_string(&path)?;
        let mut settings: AppSettings = serde_json::from_str(&raw).unwrap_or_default();
        if settings.scenarios.is_empty() {
            settings.scenarios = default_scenarios();
        }
        if settings.excel_presets.is_empty() {
            settings.excel_presets = default_excel_presets();
        }
        let current_ver = env!("CARGO_PKG_VERSION");

        if settings.app_version != current_ver || settings.schema_version < 6 {
            self.create_migration_backup()?;
            settings.app_version = current_ver.to_string();
            settings.schema_version = 6;
            self.save_settings(&settings)?;
        }
        Ok(settings)
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let json = serde_json::to_string_pretty(settings)?;
        fs::write(self.settings_path(), json)?;
        Ok(())
    }

    /// Creates timestamped backup of settings.json + modem_data.db and keeps last 3 backups.
    pub fn create_migration_backup(&self) -> Result<()> {
        let backups_dir = self.root.join("Backups");
        let stamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
        let target = backups_dir.join(format!("backup_{stamp}"));
        fs::create_dir_all(&target)?;

        for file in [self.settings_path(), self.db_path()] {
            if file.exists() {
                if let Some(name) = file.file_name() {
                    let _ = fs::copy(&file, target.join(name));
                }
            }
        }

        let mut entries: Vec<PathBuf> = fs::read_dir(&backups_dir)?
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| p.is_dir())
            .collect();
        entries.sort();

        while entries.len() > 3 {
            if let Some(oldest) = entries.first().cloned() {
                let _ = fs::remove_dir_all(oldest);
                entries.remove(0);
            }
        }
        Ok(())
    }
}
