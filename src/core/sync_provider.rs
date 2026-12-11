use crate::core::storage::AppSettings;
use anyhow::Result;
use sha2::{Digest, Sha256};
use std::future::Future;
use std::path::Path;
use std::pin::Pin;

/// Provider-agnostic sync interface (implemented by WebDAV now, Google Drive later).
pub trait SyncProvider: Send + Sync {
    fn provider_name(&self) -> &'static str;

    fn test_connection<'a>(&'a self) -> Pin<Box<dyn Future<Output = Result<bool>> + Send + 'a>>;

    fn upload_bytes<'a>(
        &'a self,
        remote_name: &'a str,
        data: Vec<u8>,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;

    fn download_bytes<'a>(
        &'a self,
        remote_name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send + 'a>>;

    fn delete_remote<'a>(
        &'a self,
        remote_name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;
}

/// Resolution choice when local and cloud SQLite databases diverge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbConflictChoice {
    KeepLocal,
    UseCloud,
    KeepBoth,
}

/// Computes SHA-256 hex digest of a file for DB conflict detection.
pub fn file_sha256(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(hex::encode(Sha256::digest(&bytes)))
}

/// Merges local and remote `AppSettings` using monotonic `settings_revision` (clock-drift immune)
/// with `updated_at` & `device_id` tie-breakers. Named presets are merged additively.
pub fn merge_settings_with_conflicts(local: &AppSettings, remote: &AppSettings) -> AppSettings {
    let remote_newer = if remote.settings_revision != local.settings_revision {
        remote.settings_revision > local.settings_revision
    } else if remote.updated_at.is_empty() {
        false
    } else if local.updated_at.is_empty() {
        true
    } else if remote.updated_at != local.updated_at {
        remote.updated_at > local.updated_at
    } else {
        remote.device_id > local.device_id
    };

    let (mut winner, other) = if remote_newer {
        (remote.clone(), local)
    } else {
        (local.clone(), remote)
    };
    winner.settings_revision = local
        .settings_revision
        .max(remote.settings_revision)
        .saturating_add(1);

    // Never overwrite local machine-bound DPAPI secrets or local window geometry with remote ones
    winner.main_window_geo = local.main_window_geo.clone().or(remote.main_window_geo.clone());
    winner.detached_window_geos = local.detached_window_geos.clone();
    if local.webdav_pass_obf.starts_with("dpapi:") {
        winner.webdav_pass_obf = local.webdav_pass_obf.clone();
    }
    if local.ras_password_obf.starts_with("dpapi:") {
        winner.ras_password_obf = local.ras_password_obf.clone();
    }

    // Additive merge of Workspace Builder presets by name
    for bp in &other.builder_presets {
        if !winner.builder_presets.iter().any(|x| x.name == bp.name) {
            winner.builder_presets.push(bp.clone());
        }
    }

    // Additive merge of Excel column presets by name
    for ep in &other.excel_presets {
        if !winner.excel_presets.iter().any(|x| x.name == ep.name) {
            winner.excel_presets.push(ep.clone());
        }
    }

    // Additive merge of Scenarios by id
    for sc in &other.scenarios {
        if !winner.scenarios.iter().any(|x| x.id == sc.id) {
            winner.scenarios.push(sc.clone());
        }
    }

    // Additive merge of Saved USSD by code
    for u in &other.saved_ussd {
        if !winner.saved_ussd.iter().any(|x| x.code == u.code) {
            winner.saved_ussd.push(u.clone());
        }
    }

    // Merge modem custom labels
    for (k, v) in &other.modem_labels {
        winner.modem_labels.entry(k.clone()).or_insert_with(|| v.clone());
    }

    // Preserve unknown extra fields from both sides
    for (k, v) in &other.extra {
        winner.extra.entry(k.clone()).or_insert_with(|| v.clone());
    }

    winner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::storage::{BuilderModuleConfig, BuilderPresetConfig, SavedUssdEntry};

    #[test]
    fn test_merge_settings_revision_wins_over_clock_drift_and_merges_presets() {
        let mut local = AppSettings::default();
        local.settings_revision = 2;
        local.updated_at = "2026-11-28T12:00:00Z".into();
        local.device_id = "pc-alpha".into();
        local.poll_active_sec = 5;
        local.builder_presets.push(BuilderPresetConfig {
            name: "LocalOnly".into(),
            modules: vec![BuilderModuleConfig::with_rect("sms", true, 3, 16, 16, 540, 420, 1)],
        });

        let mut remote = AppSettings::default();
        remote.settings_revision = 5;
        remote.updated_at = "2026-11-28T11:30:00Z".into();
        remote.device_id = "pc-beta".into();
        remote.poll_active_sec = 12;
        remote.builder_presets.push(BuilderPresetConfig {
            name: "RemoteOnly".into(),
            modules: vec![BuilderModuleConfig::with_rect("ussd", true, 2, 16, 16, 460, 420, 1)],
        });
        remote.saved_ussd.push(SavedUssdEntry {
            name: "Bonus".into(),
            code: "*555#".into(),
            dcs: 15,
            enabled: true,
        });

        let merged = merge_settings_with_conflicts(&local, &remote);
        assert_eq!(merged.poll_active_sec, 12);
        assert_eq!(merged.settings_revision, 6);
        assert!(merged.builder_presets.iter().any(|p| p.name == "LocalOnly"));
        assert!(merged.builder_presets.iter().any(|p| p.name == "RemoteOnly"));
        assert!(merged.saved_ussd.iter().any(|u| u.code == "*555#"));
    }
}
