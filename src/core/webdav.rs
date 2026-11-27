use crate::core::storage::PortableStorage;
use anyhow::Result;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::path::Path;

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

pub struct WebDavClient {
    http: Client,
    cfg: WebDavConfig,
}

impl WebDavClient {
    pub fn new(cfg: WebDavConfig) -> Self {
        Self {
            http: Client::new(),
            cfg,
        }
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

    pub async fn upload_file(&self, local_path: &Path, remote_name: &str) -> Result<()> {
        let data = tokio::fs::read(local_path).await?;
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

    pub async fn download_file(&self, remote_name: &str, local_path: &Path) -> Result<()> {
        let resp = self
            .http
            .get(self.remote_url(remote_name))
            .basic_auth(&self.cfg.username, Some(&self.cfg.app_password))
            .send()
            .await?
            .error_for_status()?;
        let bytes = resp.bytes().await?;
        tokio::fs::write(local_path, bytes).await?;
        Ok(())
    }

    pub async fn sync_bundle(
        &self,
        storage: &PortableStorage,
        include_db: bool,
        mode: SyncMode,
    ) -> Result<String> {
        let mut files = vec![
            (storage.settings_path(), "settings.json"),
            (storage.excel_path(), "scenario_results.xlsx"),
        ];
        if include_db {
            files.push((storage.db_path(), "modem_data.db"));
        }

        match mode {
            SyncMode::Upload => {
                self.ensure_remote_dir().await?;
                let mut uploaded = 0usize;
                for (path, remote) in files {
                    if path.exists() {
                        self.upload_file(&path, remote).await?;
                        uploaded += 1;
                    }
                }
                Ok(format!("Выгружено файлов в облако: {uploaded}"))
            }
            SyncMode::Download => {
                let _ = storage.create_migration_backup();
                let mut downloaded = 0usize;
                for (path, remote) in files {
                    if self.download_file(remote, &path).await.is_ok() {
                        downloaded += 1;
                    }
                }
                Ok(format!("Загружено файлов из облака: {downloaded}"))
            }
            SyncMode::Smart => {
                self.ensure_remote_dir().await?;
                let mut synced = 0usize;
                for (path, remote) in files {
                    if path.exists() {
                        self.upload_file(&path, remote).await?;
                        synced += 1;
                    } else if self.download_file(remote, &path).await.is_ok() {
                        synced += 1;
                    }
                }
                Ok(format!("Умная синхронизация завершена ({synced} файлов)"))
            }
        }
    }
}
