use crate::core::db::Database;
use crate::core::storage::{AppSettings, PortableStorage};
use crate::core::sync_provider::{
    file_sha256, merge_settings_with_conflicts, DbConflictChoice, SyncProvider,
};
use anyhow::{anyhow, Result};
use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::time::Duration;

const LOCK_FILE_NAME: &str = ".sync.lock";
const LOCK_STALE_SECS: i64 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncMode {
    Upload,
    Download,
    Smart,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDavConfig {
    pub base_url: String,
    pub username: String,
    pub app_password: String,
    pub remote_dir: String,
}

impl WebDavConfig {
    pub fn yandex_preset() -> Self {
        Self {
            base_url: "https://webdav.yandex.ru".into(),
            username: String::new(),
            app_password: String::new(),
            remote_dir: "/HuaweiE173Studio".into(),
        }
    }

    pub fn mailru_preset() -> Self {
        Self {
            base_url: "https://webdav.cloud.mail.ru".into(),
            username: String::new(),
            app_password: String::new(),
            remote_dir: "/HuaweiE173Studio".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SyncOutcome {
    pub message: String,
    pub merged_settings: Option<AppSettings>,
    pub db_conflict_detected: bool,
}

#[derive(Serialize, Deserialize)]
struct RemoteLockPayload {
    device_id: String,
    epoch_secs: i64,
}

pub struct WebDavClient {
    http: Client,
    cfg: WebDavConfig,
}

impl WebDavClient {
    pub fn new(cfg: WebDavConfig) -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self { http, cfg }
    }

    fn remote_dir_url(&self) -> String {
        format!(
            "{}/{}",
            self.cfg.base_url.trim_end_matches('/'),
            self.cfg.remote_dir.trim_matches('/')
        )
    }

    fn remote_url(&self, file_name: &str) -> String {
        format!(
            "{}/{}",
            self.remote_dir_url(),
            file_name.trim_start_matches('/')
        )
    }

    pub async fn test_connection(&self) -> Result<bool> {
        let url = format!("{}/", self.cfg.base_url.trim_end_matches('/'));
        let resp = self
            .http
            .request(reqwest::Method::OPTIONS, &url)
            .basic_auth(&self.cfg.username, Some(&self.cfg.app_password))
            .send()
            .await?;
        Ok(resp.status().is_success() || resp.status().as_u16() == 207)
    }

    pub async fn ensure_remote_dir(&self) -> Result<()> {
        let mkcol = reqwest::Method::from_bytes(b"MKCOL")?;
        let _ = self
            .http
            .request(mkcol, self.remote_dir_url())
            .basic_auth(&self.cfg.username, Some(&self.cfg.app_password))
            .send()
            .await;
        Ok(())
    }

    pub async fn ensure_remote_subdir(&self, sub: &str) -> Result<()> {
        let mkcol = reqwest::Method::from_bytes(b"MKCOL")?;
        let _ = self
            .http
            .request(mkcol, self.remote_url(sub))
            .basic_auth(&self.cfg.username, Some(&self.cfg.app_password))
            .send()
            .await;
        Ok(())
    }

    /// Uploads a scheduled backup folder (`settings.json`, `modem_data.db`, `scenario_results.xlsx`) under `backups/<folder>/`.
    pub async fn upload_backup_folder(&self, backup_dir: &Path) -> Result<usize> {
        let folder_name = backup_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("scheduled");
        self.ensure_remote_dir().await?;
        self.ensure_remote_subdir("backups").await?;
        let remote_sub = format!("backups/{folder_name}");
        self.ensure_remote_subdir(&remote_sub).await?;

        let mut count = 0usize;
        if let Ok(entries) = std::fs::read_dir(backup_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        self.upload_file(&path, &format!("{remote_sub}/{name}")).await?;
                        count += 1;
                    }
                }
            }
        }
        Ok(count)
    }

    pub async fn upload_bytes_raw(&self, remote_name: &str, data: Vec<u8>) -> Result<()> {
        let resp = self
            .http
            .put(self.remote_url(remote_name))
            .basic_auth(&self.cfg.username, Some(&self.cfg.app_password))
            .body(data)
            .send()
            .await?;
        resp.error_for_status()?;
        Ok(())
    }

    pub async fn download_bytes_raw(&self, remote_name: &str) -> Result<Vec<u8>> {
        let resp = self
            .http
            .get(self.remote_url(remote_name))
            .basic_auth(&self.cfg.username, Some(&self.cfg.app_password))
            .send()
            .await?
            .error_for_status()?;
        Ok(resp.bytes().await?.to_vec())
    }

    pub async fn delete_remote_raw(&self, remote_name: &str) -> Result<()> {
        let _ = self
            .http
            .delete(self.remote_url(remote_name))
            .basic_auth(&self.cfg.username, Some(&self.cfg.app_password))
            .send()
            .await;
        Ok(())
    }

    pub async fn upload_file(&self, local_path: &Path, remote_name: &str) -> Result<()> {
        let data = tokio::fs::read(local_path).await?;
        self.upload_bytes_raw(remote_name, data).await
    }

    pub async fn download_file(&self, remote_name: &str, local_path: &Path) -> Result<()> {
        let bytes = self.download_bytes_raw(remote_name).await?;
        tokio::fs::write(local_path, bytes).await?;
        Ok(())
    }

    async fn acquire_remote_lock(&self, device_id: &str) -> Result<()> {
        let now = Utc::now().timestamp();
        if let Ok(existing) = self.download_bytes_raw(LOCK_FILE_NAME).await {
            if let Ok(lock) = serde_json::from_slice::<RemoteLockPayload>(&existing) {
                if lock.device_id != device_id && (now - lock.epoch_secs).abs() < LOCK_STALE_SECS {
                    return Err(anyhow!(
                        "Сервер занят синхронизацией устройства «{}». Повторите через минуту.",
                        lock.device_id
                    ));
                }
            }
        }
        let payload = serde_json::to_vec(&RemoteLockPayload {
            device_id: device_id.to_string(),
            epoch_secs: now,
        })?;
        self.upload_bytes_raw(LOCK_FILE_NAME, payload).await?;
        Ok(())
    }

    async fn release_remote_lock(&self) {
        let _ = self.delete_remote_raw(LOCK_FILE_NAME).await;
    }

    /// Safe sync bundle with remote `.sync.lock`, `VACUUM INTO` DB snapshot, field-level settings merge,
    /// automatic backup before overwrite, and 3-way DB conflict detection.
    pub async fn sync_bundle_safe(
        &self,
        storage: &PortableStorage,
        db: &Database,
        local_settings: &AppSettings,
        include_db: bool,
        mode: SyncMode,
    ) -> Result<SyncOutcome> {
        let device_id = if local_settings.device_id.is_empty() {
            "portable-pc"
        } else {
            local_settings.device_id.as_str()
        };

        self.ensure_remote_dir().await?;
        self.acquire_remote_lock(device_id).await?;
        let res = self
            .sync_bundle_inner(storage, db, local_settings, include_db, mode)
            .await;
        self.release_remote_lock().await;
        res
    }

    async fn sync_bundle_inner(
        &self,
        storage: &PortableStorage,
        db: &Database,
        local_settings: &AppSettings,
        include_db: bool,
        mode: SyncMode,
    ) -> Result<SyncOutcome> {
        let snap_path = storage.root_dir().join(".sync_snapshot.db");
        let cloud_db_tmp = storage.root_dir().join(".cloud_modem_data.db");

        match mode {
            SyncMode::Upload => {
                let mut uploaded = 0usize;
                if storage.settings_path().exists() {
                    self.upload_file(&storage.settings_path(), "settings.json")
                        .await?;
                    uploaded += 1;
                }
                let excel = storage.excel_path();
                if excel.exists() {
                    self.upload_file(&excel, "scenario_results.xlsx").await?;
                    uploaded += 1;
                }
                if include_db {
                    db.snapshot_to(&snap_path)?;
                    self.upload_file(&snap_path, "modem_data.db").await?;
                    let _ = std::fs::remove_file(&snap_path);
                    uploaded += 1;
                }
                Ok(SyncOutcome {
                    message: format!("Выгружено в облако: {uploaded} (снапшот VACUUM INTO + lock)"),
                    merged_settings: None,
                    db_conflict_detected: false,
                })
            }
            SyncMode::Download => {
                let _ = storage.create_migration_backup();
                let mut downloaded = 0usize;
                let mut merged_settings = None;
                if let Ok(bytes) = self.download_bytes_raw("settings.json").await {
                    if let Ok(remote_s) = serde_json::from_slice::<AppSettings>(&bytes) {
                        let merged = merge_settings_with_conflicts(local_settings, &remote_s);
                        let _ = storage.save_settings(&merged);
                        merged_settings = Some(merged);
                        downloaded += 1;
                    }
                }
                if self
                    .download_file("scenario_results.xlsx", &storage.excel_path())
                    .await
                    .is_ok()
                {
                    downloaded += 1;
                }
                let mut db_conflict = false;
                if include_db && self.download_file("modem_data.db", &cloud_db_tmp).await.is_ok() {
                    db_conflict = true;
                    downloaded += 1;
                }
                Ok(SyncOutcome {
                    message: if db_conflict {
                        format!("Загружено {downloaded}. Обнаружена облачная БД — выберите действие ниже.")
                    } else {
                        format!("Загружено из облака: {downloaded} (автобэкап выполнен)")
                    },
                    merged_settings,
                    db_conflict_detected: db_conflict,
                })
            }
            SyncMode::Smart => {
                let _ = storage.create_migration_backup();
                let mut synced = 0usize;

                // 1. Settings & presets conflict-aware merge
                let merged_settings = if let Ok(bytes) = self.download_bytes_raw("settings.json").await {
                    if let Ok(remote_s) = serde_json::from_slice::<AppSettings>(&bytes) {
                        let merged = merge_settings_with_conflicts(local_settings, &remote_s);
                        let _ = storage.save_settings(&merged);
                        self.upload_file(&storage.settings_path(), "settings.json")
                            .await?;
                        synced += 1;
                        Some(merged)
                    } else {
                        self.upload_file(&storage.settings_path(), "settings.json")
                            .await?;
                        synced += 1;
                        None
                    }
                } else {
                    if storage.settings_path().exists() {
                        self.upload_file(&storage.settings_path(), "settings.json")
                            .await?;
                        synced += 1;
                    }
                    None
                };

                // 2. Excel file
                let excel = storage.excel_path();
                if excel.exists() {
                    self.upload_file(&excel, "scenario_results.xlsx").await?;
                    synced += 1;
                } else if self.download_file("scenario_results.xlsx", &excel).await.is_ok() {
                    synced += 1;
                }

                // 3. Database snapshot (VACUUM INTO) & divergence detection
                let mut db_conflict = false;
                if include_db {
                    db.snapshot_to(&snap_path)?;
                    if self.download_file("modem_data.db", &cloud_db_tmp).await.is_ok() {
                        let local_hash = file_sha256(&snap_path);
                        let cloud_hash = file_sha256(&cloud_db_tmp);
                        if local_hash != cloud_hash {
                            db_conflict = true;
                        } else {
                            let _ = std::fs::remove_file(&cloud_db_tmp);
                        }
                    } else {
                        self.upload_file(&snap_path, "modem_data.db").await?;
                        synced += 1;
                    }
                    let _ = std::fs::remove_file(&snap_path);
                }

                Ok(SyncOutcome {
                    message: if db_conflict {
                        "Настройки объединены, но локальная и облачная БД различаются — выберите разрешение конфликта."
                            .to_string()
                    } else {
                        format!("Умная синхронизация завершена ({synced} файлов, lock освобождён)")
                    },
                    merged_settings,
                    db_conflict_detected: db_conflict,
                })
            }
        }
    }

    /// Applies user's explicit 3-way resolution for a diverged SQLite database (with auto-backup).
    pub async fn resolve_db_conflict(
        &self,
        storage: &PortableStorage,
        db: &Database,
        choice: DbConflictChoice,
    ) -> Result<String> {
        let cloud_tmp = storage.root_dir().join(".cloud_modem_data.db");
        let snap_path = storage.root_dir().join(".sync_snapshot.db");
        let _ = storage.create_migration_backup();

        match choice {
            DbConflictChoice::KeepLocal => {
                db.snapshot_to(&snap_path)?;
                self.upload_file(&snap_path, "modem_data.db").await?;
                let _ = std::fs::remove_file(&snap_path);
                let _ = std::fs::remove_file(&cloud_tmp);
                Ok("Конфликт БД решён: локальный снапшот (VACUUM INTO) выгружен в облако.".into())
            }
            DbConflictChoice::UseCloud => {
                if !cloud_tmp.exists() {
                    return Err(anyhow!("Временная облачная БД не найдена — повторите синхронизацию."));
                }
                let staged = storage.root_dir().join("modem_data.cloud_pending.db");
                std::fs::copy(&cloud_tmp, &staged)?;
                let _ = std::fs::remove_file(&cloud_tmp);
                Ok(format!(
                    "Облачная БД сохранена как {} (бэкап создан в Backups/). Перезапустите программу для замены основной БД.",
                    staged.display()
                ))
            }
            DbConflictChoice::KeepBoth => {
                let stamp = Utc::now().format("%Y%m%d_%H%M%S");
                let copy_path = storage
                    .exports_dir()
                    .join(format!("modem_data_cloud_{stamp}.db"));
                if cloud_tmp.exists() {
                    std::fs::copy(&cloud_tmp, &copy_path)?;
                    let _ = std::fs::remove_file(&cloud_tmp);
                }
                Ok(format!(
                    "Сохранены обе версии: локальная активна, облачная копия → {}",
                    copy_path.display()
                ))
            }
        }
    }
}

impl SyncProvider for WebDavClient {
    fn provider_name(&self) -> &'static str {
        "WebDAV"
    }

    fn test_connection<'a>(&'a self) -> Pin<Box<dyn Future<Output = Result<bool>> + Send + 'a>> {
        Box::pin(WebDavClient::test_connection(self))
    }

    fn upload_bytes<'a>(
        &'a self,
        remote_name: &'a str,
        data: Vec<u8>,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(self.upload_bytes_raw(remote_name, data))
    }

    fn download_bytes<'a>(
        &'a self,
        remote_name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send + 'a>> {
        Box::pin(self.download_bytes_raw(remote_name))
    }

    fn delete_remote<'a>(
        &'a self,
        remote_name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(self.delete_remote_raw(remote_name))
    }
}
