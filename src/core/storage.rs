use crate::core::excel::{default_columns, ExcelColumnConfig};
use crate::core::scenarios::{CallTimelineAction, ErrorPolicy, Scenario, ScenarioStep};
use anyhow::{anyhow, Context, Result};
use base64::Engine;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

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
    read_only: Arc<AtomicBool>,
    warning_banner: Arc<Mutex<Option<String>>>,
}

impl PortableStorage {
    /// Resolves `UserData/` strictly beside the running executable (never AppData/Registry).
    pub fn initialize() -> Result<Self> {
        Self::initialize_with_dir(None)
    }

    /// Resolves `UserData/` beside `.exe` or at explicit `--data-dir <path>`.
    /// Never silently falls back to AppData/Registry; switches to read-only mode if unwritable.
    pub fn initialize_with_dir(custom_dir: Option<PathBuf>) -> Result<Self> {
        let root = match custom_dir {
            Some(dir) => dir,
            None => {
                let exe_dir = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(Path::to_path_buf))
                    .unwrap_or_else(|| PathBuf::from("."));
                exe_dir.join("UserData")
            }
        };

        let mut is_ro = false;
        let mut banner = None;

        if let Err(e) = fs::create_dir_all(&root) {
            is_ro = true;
            banner = Some(format!(
                "Папка данных недоступна для записи ({e}). Перенесите программу в папку с правом записи или запустите с --data-dir <путь>."
            ));
        } else {
            let probe = root.join(".write_probe.tmp");
            match File::create(&probe).and_then(|mut f| f.write_all(b"ok")) {
                Ok(_) => {
                    let _ = fs::remove_file(&probe);
                }
                Err(_) => {
                    is_ro = true;
                    banner = Some(
                        "Папка данных недоступна для записи. Перенесите программу в папку с правом записи или запустите с --data-dir <путь>."
                            .to_string(),
                    );
                }
            }
        }

        Ok(Self {
            root,
            read_only: Arc::new(AtomicBool::new(is_ro)),
            warning_banner: Arc::new(Mutex::new(banner)),
        })
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only.load(Ordering::Relaxed)
    }

    pub fn warning_banner(&self) -> Option<String> {
        self.warning_banner.lock().ok().and_then(|g| g.clone())
    }

    pub fn mark_read_only(&self, reason: String) {
        self.read_only.store(true, Ordering::Relaxed);
        if let Ok(mut g) = self.warning_banner.lock() {
            *g = Some(reason);
        }
    }

    fn ensure_subdir(&self, name: &str) -> PathBuf {
        let dir = self.root.join(name);
        if !self.is_read_only() {
            let _ = fs::create_dir_all(&dir);
        }
        dir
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
        self.ensure_subdir("Excel").join("scenario_results.xlsx")
    }

    pub fn sounds_dir(&self) -> PathBuf {
        self.ensure_subdir("Sounds")
    }

    pub fn exports_dir(&self) -> PathBuf {
        self.ensure_subdir("Exports")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("Logs")
    }

    pub fn crash_log_path(&self) -> PathBuf {
        self.root.join("crash.log")
    }

    pub fn load_or_migrate_settings(&self) -> Result<AppSettings> {
        let path = self.settings_path();
        if !path.exists() {
            let defaults = AppSettings::default();
            if !self.is_read_only() {
                self.save_settings(&defaults)?;
            }
            return Ok(defaults);
        }

        let raw = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read {}", path.display()))?;
        let mut settings: AppSettings = serde_json::from_str(&raw).unwrap_or_default();

        // Downgrade guard: never overwrite settings created by a newer application schema
        if settings.schema_version > CURRENT_SETTINGS_SCHEMA {
            self.mark_read_only(format!(
                "Данные (схема v{}) созданы более новой версией программы. Обновите программу. Включён режим «только чтение».",
                settings.schema_version
            ));
            return Ok(settings);
        }

        if settings.scenarios.is_empty() {
            settings.scenarios = default_scenarios();
        }
        if settings.excel_presets.is_empty() {
            settings.excel_presets = default_excel_presets();
        }
        let current_ver = env!("CARGO_PKG_VERSION");

        if !self.is_read_only()
            && (settings.app_version != current_ver
                || settings.schema_version < CURRENT_SETTINGS_SCHEMA)
        {
            self.create_migration_backup()?;
            settings.app_version = current_ver.to_string();
            settings.schema_version = CURRENT_SETTINGS_SCHEMA;
            self.save_settings(&settings)?;
        }
        Ok(settings)
    }

    /// Atomically writes `settings.json` via temp file + `sync_all()` + `fs::rename`.
    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        if self.is_read_only() {
            return Err(anyhow!(
                "Сохранение настроек отключено в режиме «только чтение»."
            ));
        }
        let target = self.settings_path();
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(settings)?;
        let tmp = self.root.join("settings.json.tmp");
        {
            let mut file = File::create(&tmp)?;
            file.write_all(json.as_bytes())?;
            file.sync_all()?;
        }
        fs::rename(&tmp, &target).with_context(|| {
            format!(
                "Atomic rename failed: {} -> {}",
                tmp.display(),
                target.display()
            )
        })?;
        Ok(())
    }

    /// Creates timestamped backup of settings.json + modem_data.db in `UserData/Backups/` (rotates last 3).
    pub fn create_migration_backup(&self) -> Result<()> {
        if self.is_read_only() {
            return Ok(());
        }
        let backups_dir = self.ensure_subdir("Backups");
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

#[cfg(test)]
#[path = "storage_tests.rs"]
mod tests;
