pub use crate::core::storage_types::*;

use anyhow::{anyhow, Context, Result};
use base64::Engine;
use chrono::Local;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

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
