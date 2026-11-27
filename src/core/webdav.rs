use anyhow::Result;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::path::Path;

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

    fn remote_url(&self, file_name: &str) -> String {
        format!(
            "{}/{}/{}",
            self.cfg.base_url.trim_end_matches('/'),
            self.cfg.remote_dir.trim_matches('/'),
            file_name.trim_start_matches('/')
        )
    }

    pub async fn test_connection(&self) -> Result<bool> {
        let url = format!(
            "{}/",
            self.cfg.base_url.trim_end_matches('/')
        );
        let resp = self
            .http
            .request(reqwest::Method::OPTIONS, &url)
            .basic_auth(&self.cfg.username, Some(&self.cfg.app_password))
            .send()
            .await?;
        Ok(resp.status().is_success() || resp.status().as_u16() == 207)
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
}
