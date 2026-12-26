use crate::dto::{ApiResult, BackupEntryDto, APP_VERSION};
use crate::state::{save_settings_checked, AppState};
use crate::updater::apply::create_profile_backup_zip;
use chrono::{DateTime, Local};
use huawei_e173_studio::core::secrets::{protect_secret, unprotect_secret, SecretMode};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tauri::{AppHandle, State};
use zip::ZipArchive;

/// Re-encrypts all stored secrets (`PIN`, `WebDAV`, `RAS`, `Telegram bot token`) into Argon2+ChaCha20 format
/// using the supplied master password so `UserData/` becomes safely portable between different PCs.
#[tauri::command]
pub fn settings_migrate_secrets_to_argon2(
    state: State<'_, AppState>,
    password: String,
) -> Result<ApiResult<usize>, String> {
    let t0 = Instant::now();
    let trimmed = password.trim().to_string();
    if trimmed.len() < 4 {
        return Err("Мастер-пароль должен содержать минимум 4 символа".into());
    }

    let mut g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
    let prev_mp = g.master_password.clone();
    let mut migrated = 0usize;

    let mut reencrypt = |raw: &str| -> Result<Option<String>, String> {
        if raw.is_empty() {
            return Ok(None);
        }
        let plain = unprotect_secret(raw, prev_mp.as_deref())
            .or_else(|_| unprotect_secret(raw, Some(&trimmed)))
            .map_err(|e| format!("Не удалось расшифровать текущий секрет для переноса: {e}"))?;
        if plain.is_empty() {
            return Ok(None);
        }
        let enc = protect_secret(&plain, SecretMode::MasterPassword, Some(&trimmed))
            .map_err(|e| format!("Ошибка шифрования Argon2: {e}"))?;
        migrated += 1;
        Ok(Some(enc))
    };

    if let Some(enc) = reencrypt(&g.settings.sim_pin_obf.clone())? {
        g.settings.sim_pin_obf = enc;
    }
    if let Some(enc) = reencrypt(&g.settings.webdav_pass_obf.clone())? {
        g.settings.webdav_pass_obf = enc;
    }
    if let Some(enc) = reencrypt(&g.settings.ras_password_obf.clone())? {
        g.settings.ras_password_obf = enc;
    }
    let tg_raw = g
        .settings
        .extra
        .get("automationRules")
        .and_then(|v| v.get("telegramBotTokenObf"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if let Some(enc) = reencrypt(&tg_raw)? {
        if let Some(obj) = g
            .settings
            .extra
            .get_mut("automationRules")
            .and_then(|v| v.as_object_mut())
        {
            obj.insert("telegramBotTokenObf".into(), serde_json::Value::String(enc));
        }
    }

    g.settings.secret_mode = "master_password".into();
    g.settings.settings_revision = g.settings.settings_revision.saturating_add(1);
    g.master_password = Some(trimmed);
    save_settings_checked(&g.storage, &g.settings)?;

    let elapsed = t0.elapsed().as_millis() as u64;
    let msg = format!("Перешифровано секретов в Argon2: {migrated} (секреты маскированы)");
    g.activity
        .record("INFO", "SecretStore", "", "", &msg, Some(elapsed), None);
    Ok(ApiResult::ok(migrated, msg, elapsed))
}

fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            total = total.saturating_add(dir_size(&p));
        } else if let Ok(m) = fs::metadata(&p) {
            total = total.saturating_add(m.len());
        }
    }
    total
}

#[tauri::command]
pub fn backup_list(state: State<'_, AppState>) -> Result<ApiResult<Vec<BackupEntryDto>>, String> {
    let t0 = Instant::now();
    let backups_dir = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.storage.root_dir().join("Backups")
    };
    let mut list: Vec<(std::time::SystemTime, BackupEntryDto)> = Vec::new();
    if let Ok(entries) = fs::read_dir(&backups_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let is_dir = path.is_dir();
            let is_zip = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("zip"))
                .unwrap_or(false);
            if !is_dir && !is_zip {
                continue;
            }
            let meta = match fs::metadata(&path) {
                Ok(m) => m,
                Err(_) => continue,
            };
            let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            let dt: DateTime<Local> = mtime.into();
            let size_bytes = if is_dir { dir_size(&path) } else { meta.len() };
            list.push((
                mtime,
                BackupEntryDto {
                    name: name.to_string(),
                    kind: if is_dir { "dir".into() } else { "zip".into() },
                    size_bytes,
                    modified: dt.format("%Y-%m-%d %H:%M:%S").to_string(),
                },
            ));
        }
    }
    list.sort_by(|a, b| b.0.cmp(&a.0));
    let items: Vec<BackupEntryDto> = list.into_iter().map(|(_, dto)| dto).collect();
    let count = items.len();
    Ok(ApiResult::ok(
        items,
        format!("Найдено резервных копий: {count}"),
        t0.elapsed().as_millis() as u64,
    ))
}

fn is_safe_restore_rel(rel: &Path) -> bool {
    let mut comps = rel.components();
    let Some(first) = comps.next() else {
        return false;
    };
    let name = first.as_os_str().to_string_lossy().to_ascii_lowercase();
    matches!(
        name.as_str(),
        "settings.json" | "modem_data.db" | "excel" | "sounds"
    )
}

#[tauri::command]
pub async fn backup_restore(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<ApiResult<String>, String> {
    let t0 = Instant::now();
    let trimmed = name.trim().to_string();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
    {
        return Err("Некорректное имя резервной копии".into());
    }

    let (user_data_dir, read_only) = {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        (g.storage.root_dir().to_path_buf(), g.storage.is_read_only())
    };
    if read_only {
        return Err("Папка UserData/ открыта только для чтения — восстановление невозможно".into());
    }

    let target_path = user_data_dir.join("Backups").join(&trimmed);
    if !target_path.exists() {
        return Err(format!("Резервная копия «{trimmed}» не найдена"));
    }

    // Safety checkpoint + ZIP snapshot before overwriting active data.
    {
        let g = state.inner.lock().map_err(|_| "State lock poisoned".to_string())?;
        g.db.checkpoint_truncate();
    }
    let _ = create_profile_backup_zip(&user_data_dir, &format!("{APP_VERSION}_pre_restore"));

    // Remove stale WAL/SHM sidecars so restored SQLite opens cleanly.
    for sidecar in ["modem_data.db-wal", "modem_data.db-shm"] {
        let p = user_data_dir.join(sidecar);
        if p.exists() {
            let _ = fs::remove_file(p);
        }
    }

    let mut restored_files = 0usize;
    if target_path.is_dir() {
        let mut stack: Vec<PathBuf> = vec![target_path.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                let Ok(rel) = p.strip_prefix(&target_path) else {
                    continue;
                };
                if !is_safe_restore_rel(rel) {
                    continue;
                }
                if p.is_dir() {
                    stack.push(p);
                } else if p.is_file() {
                    let dest = user_data_dir.join(rel);
                    if let Some(parent) = dest.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    fs::copy(&p, &dest)
                        .map_err(|e| format!("Ошибка восстановления {}: {e}", rel.display()))?;
                    restored_files += 1;
                }
            }
        }
    } else {
        let file = File::open(&target_path)
            .map_err(|e| format!("Не удалось открыть архив бэкапа: {e}"))?;
        let mut archive = ZipArchive::new(file)
            .map_err(|e| format!("Повреждённый ZIP-архив: {e}"))?;
        for idx in 0..archive.len() {
            let mut entry = archive
                .by_index(idx)
                .map_err(|e| format!("Ошибка чтения архива: {e}"))?;
            let Some(enclosed) = entry.enclosed_name() else {
                continue;
            };
            if !is_safe_restore_rel(&enclosed) || entry.is_dir() {
                continue;
            }
            let dest = user_data_dir.join(&enclosed);
            if let Some(parent) = dest.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let mut out = File::create(&dest)
                .map_err(|e| format!("Ошибка записи {}: {e}", enclosed.display()))?;
            io::copy(&mut entry, &mut out)
                .map_err(|e| format!("Ошибка распаковки {}: {e}", enclosed.display()))?;
            restored_files += 1;
        }
    }

    let elapsed = t0.elapsed().as_millis() as u64;
    let msg = format!("Восстановлено из «{trimmed}» ({restored_files} ф.). Перезапуск...");
    if let Ok(mut g) = state.inner.lock() {
        g.activity
            .record("WARN", "Backup", "", "", &msg, Some(elapsed), None);
    }
    let _ = crate::commands::settings_backup::trigger_app_restart(&app, &state);
    Ok(ApiResult::ok(msg.clone(), msg, elapsed))
}
