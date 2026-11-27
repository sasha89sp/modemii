use anyhow::{Context, Result};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub schema_version: u32,
    pub app_version: String,
    pub dark_theme: bool,
    pub minimize_to_tray: bool,
    pub baud_rate: u32,
    pub auto_connect: bool,
    pub poll_active_sec: u64,
    pub poll_idle_sec: u64,
    pub poll_tray_sec: u64,
    pub poll_no_sim_sec: u64,
    pub sms_sound_enabled: bool,
    pub sms_sound_volume: u8,
    pub sms_popup_enabled: bool,
    pub delete_sms_from_modem: bool,
    pub call_ringtone_enabled: bool,
    pub call_ringtone_volume: u8,
    pub profiler_enabled: bool,
    pub webdav_url: String,
    pub webdav_user: String,
    pub webdav_remote_dir: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: 1,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            dark_theme: true,
            minimize_to_tray: true,
            baud_rate: 115200,
            auto_connect: true,
            poll_active_sec: 5,
            poll_idle_sec: 15,
            poll_tray_sec: 30,
            poll_no_sim_sec: 60,
            sms_sound_enabled: true,
            sms_sound_volume: 80,
            sms_popup_enabled: true,
            delete_sms_from_modem: false,
            call_ringtone_enabled: true,
            call_ringtone_volume: 85,
            profiler_enabled: false,
            webdav_url: "https://webdav.yandex.ru".to_string(),
            webdav_user: String::new(),
            webdav_remote_dir: "/HuaweiE173Studio".to_string(),
        }
    }
}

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
        let current_ver = env!("CARGO_PKG_VERSION");

        if settings.app_version != current_ver {
            self.create_migration_backup()?;
            settings.app_version = current_ver.to_string();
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
