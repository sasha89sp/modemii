use crate::updater::emit_progress;
use chrono::Local;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};
use tauri::AppHandle;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const MIN_EXE_BYTES: u64 = 500 * 1024;

pub struct HotSwapOutcome {
    pub should_exit: bool,
    pub message: String,
}

fn should_skip_backup_entry(rel: &Path) -> bool {
    for comp in rel.components() {
        let name = comp.as_os_str().to_string_lossy().to_ascii_lowercase();
        if matches!(
            name.as_str(),
            "logs" | "updates" | "backups" | "_staging" | "webview2"
        ) {
            return true;
        }
    }
    if let Some(fname) = rel.file_name().and_then(|n| n.to_str()) {
        let lower = fname.to_ascii_lowercase();
        if lower.ends_with(".part")
            || lower.ends_with(".tmp")
            || lower.ends_with(".sync.lock")
            || lower.ends_with(".log")
        {
            return true;
        }
    }
    false
}

/// Creates a ZIP snapshot of `UserData/` in `UserData/Backups/` before applying an update.
pub fn create_profile_backup_zip(user_data_dir: &Path, version: &str) -> Result<PathBuf, String> {
    let backups_dir = user_data_dir.join("Backups");
    fs::create_dir_all(&backups_dir)
        .map_err(|e| format!("Не удалось создать UserData/Backups: {e}"))?;

    let stamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let zip_path = backups_dir.join(format!("pre_update_v{version}_{stamp}.zip"));
    let out_file = File::create(&zip_path)
        .map_err(|e| format!("Не удалось создать архив бэкапа {}: {e}", zip_path.display()))?;

    let mut writer = ZipWriter::new(out_file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let mut stack = vec![user_data_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(rel) = path.strip_prefix(user_data_dir) else {
                continue;
            };
            if should_skip_backup_entry(rel) {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                let zip_name = rel.to_string_lossy().replace('\\', "/");
                if writer.start_file(&zip_name, options).is_ok() {
                    if let Ok(mut src) = File::open(&path) {
                        let _ = io::copy(&mut src, &mut writer);
                    }
                }
            }
        }
    }

    writer
        .finish()
        .map_err(|e| format!("Ошибка финализации ZIP-бэкапа: {e}"))?;
    Ok(zip_path)
}

pub fn validate_pe_header(path: &Path) -> Result<(), String> {
    let meta = fs::metadata(path)
        .map_err(|e| format!("Не найден исполняемый файл {}: {e}", path.display()))?;
    if meta.len() < MIN_EXE_BYTES {
        return Err(format!(
            "Размер исполняемого файла слишком мал ({} байт < 500 КБ)",
            meta.len()
        ));
    }
    let mut file = File::open(path)
        .map_err(|e| format!("Не удалось открыть {}: {e}", path.display()))?;
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic)
        .map_err(|e| format!("Ошибка чтения заголовка PE: {e}"))?;
    if &magic != b"MZ" {
        return Err("Файл не является корректным Windows PE (.exe без заголовка MZ)".into());
    }
    Ok(())
}

fn is_zip_entry_userdata(rel: &Path) -> bool {
    rel.components().any(|c| {
        c.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case("userdata")
    })
}

fn extract_zip_staging(zip_path: &Path, staging_dir: &Path) -> Result<Vec<PathBuf>, String> {
    if staging_dir.exists() {
        let _ = fs::remove_dir_all(staging_dir);
    }
    fs::create_dir_all(staging_dir)
        .map_err(|e| format!("Не удалось создать папку распаковки: {e}"))?;

    let file = File::open(zip_path)
        .map_err(|e| format!("Не удалось открыть ZIP {}: {e}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("Повреждённый ZIP-архив {}: {e}", zip_path.display()))?;

    let mut extracted_files = Vec::new();
    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| format!("Ошибка чтения элемента ZIP: {e}"))?;
        let Some(enclosed) = entry.enclosed_name() else {
            continue;
        };
        if is_zip_entry_userdata(&enclosed) {
            continue;
        }
        let target = staging_dir.join(&enclosed);
        if entry.is_dir() {
            let _ = fs::create_dir_all(&target);
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Ошибка создания директории распаковки: {e}"))?;
        }
        let mut out = File::create(&target)
            .map_err(|e| format!("Ошибка создания {}: {e}", target.display()))?;
        io::copy(&mut entry, &mut out)
            .map_err(|e| format!("Ошибка распаковки {}: {e}", target.display()))?;
        extracted_files.push(target);
    }
    Ok(extracted_files)
}

#[cfg(target_os = "windows")]
fn find_candidate_exe(files: &[PathBuf], current_exe: &Path) -> Option<PathBuf> {
    let cur_name = current_exe
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_ascii_lowercase());

    let exes: Vec<&PathBuf> = files
        .iter()
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("exe"))
                .unwrap_or(false)
        })
        .collect();

    if let Some(ref cur) = cur_name {
        if let Some(exact) = exes.iter().find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_ascii_lowercase() == *cur)
                .unwrap_or(false)
        }) {
            return Some((*exact).clone());
        }
    }

    exes.into_iter()
        .max_by_key(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .cloned()
}

#[cfg(target_os = "windows")]
fn collect_forwarded_args() -> Vec<String> {
    let mut forwarded = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--data-dir" {
            forwarded.push(arg);
            if let Some(val) = args.next() {
                forwarded.push(val);
            }
        }
    }
    forwarded
}

pub fn apply_downloaded_update(
    app: Option<&AppHandle>,
    downloaded: &Path,
    user_data_dir: &Path,
) -> Result<HotSwapOutcome, String> {
    #[cfg(target_os = "windows")]
    {
        emit_progress(app, "applying", 94, 0.0, 0.0, "Подготовка горячей замены исполняемого файла...");
        let current_exe = std::env::current_exe()
            .map_err(|e| format!("Не удалось определить путь текущего .exe: {e}"))?;
        let exe_dir = current_exe
            .parent()
            .ok_or_else(|| "Не определена папка приложения".to_string())?;
        let updates_dir = user_data_dir.join("Updates");
        let staging_dir = updates_dir.join("_staging");

        let is_zip = downloaded
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("zip"))
            .unwrap_or(false);
        let is_exe = downloaded
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(false);

        let new_exe = if is_zip {
            let extracted = extract_zip_staging(downloaded, &staging_dir)?;
            let candidate = find_candidate_exe(&extracted, &current_exe)
                .ok_or_else(|| "В ZIP-архиве обновления не найден файл .exe".to_string())?;
            for item in &extracted {
                if item == &candidate {
                    continue;
                }
                if let Some(fname) = item.file_name() {
                    let dest = exe_dir.join(fname);
                    let _ = fs::copy(item, dest);
                }
            }
            candidate
        } else if is_exe {
            downloaded.to_path_buf()
        } else {
            emit_progress(app, "completed", 100, 0.0, 0.0, "Файл обновления сохранён");
            return Ok(HotSwapOutcome {
                should_exit: false,
                message: format!("Файл сохранён в {}", downloaded.display()),
            });
        };

        validate_pe_header(&new_exe)?;

        let old_exe = current_exe.with_extension("old.exe");
        let backup_slot = if old_exe.exists() {
            if fs::remove_file(&old_exe).is_ok() {
                old_exe
            } else {
                current_exe.with_extension("asrx_old")
            }
        } else {
            old_exe
        };

        if backup_slot.exists() {
            let _ = fs::remove_file(&backup_slot);
        }

        fs::rename(&current_exe, &backup_slot).map_err(|e| {
            format!("Не удалось переименовать текущий .exe для горячей замены: {e}")
        })?;

        if let Err(copy_err) = fs::copy(&new_exe, &current_exe) {
            let _ = fs::rename(&backup_slot, &current_exe);
            return Err(format!(
                "Ошибка копирования нового .exe (выполнен откат): {copy_err}"
            ));
        }

        if staging_dir.exists() {
            let _ = fs::remove_dir_all(&staging_dir);
        }

        emit_progress(app, "restarting", 99, 0.0, 0.0, "Перезапуск обновлённой версии...");
        let mut cmd = Command::new(&current_exe);
        cmd.arg("--after-update")
            .arg("--wait-pid")
            .arg(std::process::id().to_string());
        for extra in collect_forwarded_args() {
            cmd.arg(extra);
        }
        cmd.spawn().map_err(|e| {
            format!("Обновление скопировано, но не удалось запустить новый процесс: {e}")
        })?;

        emit_progress(app, "completed", 100, 0.0, 0.0, "Обновление установлено, перезапуск...");
        return Ok(HotSwapOutcome {
            should_exit: true,
            message: "Обновление установлено. Перезапуск Huawei E173 Studio...".into(),
        });
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (user_data_dir, extract_zip_staging);
        emit_progress(
            app,
            "completed",
            100,
            0.0,
            0.0,
            "Файл обновления скачан и проверен по SHA-256",
        );
        Ok(HotSwapOutcome {
            should_exit: false,
            message: format!(
                "Пакет обновления скачан и проверен: {}. Откройте папку обновлений для ручной установки.",
                downloaded.display()
            ),
        })
    }
}

fn is_archive_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".zip")
        || lower.ends_with(".exe")
        || lower.ends_with(".appimage")
        || lower.ends_with(".dmg")
        || lower.ends_with(".apk")
}

/// Cleans temporary `.old.exe`/`.asrx_old` binaries and keeps at most 1 latest archive in `UserData/Updates/`.
pub fn cleanup_after_update(user_data_dir: &Path) {
    let is_after_update = std::env::args().any(|a| a == "--after-update");
    if is_after_update {
        std::thread::sleep(Duration::from_millis(550));
    }

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(dir) = exe_path.parent() {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        let lower = name.to_ascii_lowercase();
                        if lower.ends_with(".old.exe") || lower.ends_with(".asrx_old") {
                            let _ = fs::remove_file(&path);
                        }
                    }
                }
            }
        }
    }

    let updates_dir = user_data_dir.join("Updates");
    if !updates_dir.exists() {
        return;
    }

    let staging = updates_dir.join("_staging");
    if staging.exists() {
        let _ = fs::remove_dir_all(&staging);
    }

    let mut archives: Vec<(SystemTime, PathBuf)> = Vec::new();
    if let Ok(entries) = fs::read_dir(&updates_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                continue;
            }
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                let lower = name.to_ascii_lowercase();
                if lower.ends_with(".part") || lower.ends_with(".tmp") {
                    let _ = fs::remove_file(&path);
                    continue;
                }
            }
            if is_archive_file(&path) {
                let modified = fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                archives.push((modified, path));
            }
        }
    }

    archives.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, old_archive) in archives.into_iter().skip(1) {
        let _ = fs::remove_file(old_archive);
    }
}

pub fn open_updates_directory(user_data_dir: &Path) -> Result<String, String> {
    let updates_dir = user_data_dir.join("Updates");
    fs::create_dir_all(&updates_dir)
        .map_err(|e| format!("Не удалось открыть папку обновлений: {e}"))?;
    let display = updates_dir.to_string_lossy().to_string();

    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(&updates_dir)
            .spawn()
            .map_err(|e| format!("Не удалось открыть Explorer: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&updates_dir)
            .spawn()
            .map_err(|e| format!("Не удалось открыть Finder: {e}"))?;
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    {
        Command::new("xdg-open")
            .arg(&updates_dir)
            .spawn()
            .map_err(|e| format!("Не удалось открыть файловый менеджер: {e}"))?;
    }

    Ok(display)
}
