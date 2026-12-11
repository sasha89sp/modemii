use crate::app_state::AppRuntime;
use crate::core::secrets::{protect_secret, unprotect_secret, SecretMode};
use crate::core::sync_provider::DbConflictChoice;
use crate::core::updater::{check_github_release, DEFAULT_GITHUB_REPO};
use crate::core::webdav::{WebDavClient, WebDavConfig};
use crate::platform::AutostartMode;
use crate::AppStore;

pub fn wire_stage2_settings_and_sync(store: &AppStore<'_>, state: &AppRuntime) {
    // 1. Theme Mode ("system" | "light" | "dark")
    {
        let st = state.clone();
        store.on_set_theme_mode(move |mode| {
            st.touch_activity();
            let norm = match mode.as_str() {
                "light" => "light",
                "dark" => "dark",
                _ => "system",
            };
            if let Ok(mut s) = st.settings.lock() {
                s.theme_mode = norm.to_string();
            }
            let dark = st.effective_dark_theme();
            if let Ok(mut s) = st.settings.lock() {
                s.dark_theme = dark;
            }
            let _ = st.save_settings_now();
            st.set_all_dark_theme(dark);
            st.apply_settings_all();
        });
    }

    // 2. Language ("ru" | "en")
    {
        let st = state.clone();
        store.on_set_language(move |lang| {
            st.touch_activity();
            let norm = if lang.as_str() == "en" { "en" } else { "ru" };
            if let Ok(mut s) = st.settings.lock() {
                s.language = norm.to_string();
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    // 3. Logging level ("error" | "warn" | "info" | "debug")
    {
        let st = state.clone();
        store.on_set_log_level(move |level| {
            st.touch_activity();
            let norm = match level.as_str() {
                "error" | "warn" | "debug" => level.as_str(),
                _ => "info",
            };
            if let Ok(mut s) = st.settings.lock() {
                s.log_level = norm.to_string();
            }
            let _ = st.save_settings_now();
            let msg = format!(
                "Уровень логов «{norm}» сохранён (применится к файлам UserData/Logs/ при следующем запуске)"
            );
            st.for_each_store(|s| s.set_settings_save_status(msg.clone().into()));
            st.apply_settings_all();
        });
    }

    // 4. SecretStore mode & master password unlock / re-encryption (DPAPI vs Argon2+ChaCha20)
    {
        let st = state.clone();
        store.on_set_secret_mode(move |mode, master_pass| {
            st.touch_activity();
            let target_mode = SecretMode::from_str_mode(mode.as_str());
            let mp_clean = master_pass.trim().to_string();

            if target_mode == SecretMode::MasterPassword && mp_clean.is_empty() {
                let msg = "Введите мастер-пароль для режима Argon2 + ChaCha20Poly1305.";
                st.for_each_store(|s| {
                    s.set_secret_status(msg.into());
                    s.set_settings_save_status(msg.into());
                });
                return;
            }

            let prev_mp = st.master_password.lock().ok().and_then(|g| g.clone());
            let (old_ras, old_wd, old_pin) = st
                .settings
                .lock()
                .map(|s| (s.ras_password_obf.clone(), s.webdav_pass_obf.clone(), s.sim_pin_obf.clone()))
                .unwrap_or_default();

            // Try decrypting with previous password first, then with newly entered password (unlock case)
            let decrypt_any = |stored: &str| -> Result<String, anyhow::Error> {
                if stored.trim().is_empty() {
                    return Ok(String::new());
                }
                if let Ok(p) = unprotect_secret(stored, prev_mp.as_deref()) {
                    return Ok(p);
                }
                if !mp_clean.is_empty() {
                    return unprotect_secret(stored, Some(mp_clean.as_str()));
                }
                unprotect_secret(stored, None)
            };

            let ras_plain = match decrypt_any(&old_ras) {
                Ok(v) => v,
                Err(e) => {
                    let msg = format!("Не удалось расшифровать пароль RAS: {e}");
                    st.for_each_store(|s| s.set_secret_status(msg.clone().into()));
                    return;
                }
            };
            let wd_plain = match decrypt_any(&old_wd) {
                Ok(v) => v,
                Err(e) => {
                    let msg = format!("Не удалось расшифровать пароль WebDAV: {e}");
                    st.for_each_store(|s| s.set_secret_status(msg.clone().into()));
                    return;
                }
            };

            let pin_plain = decrypt_any(&old_pin).unwrap_or_default();

            let mp_opt = if target_mode == SecretMode::MasterPassword {
                Some(mp_clean.as_str())
            } else {
                None
            };

            let new_ras = match protect_secret(&ras_plain, target_mode, mp_opt) {
                Ok(v) => v,
                Err(e) => {
                    let msg = format!("Ошибка шифрования RAS: {e}");
                    st.for_each_store(|s| s.set_secret_status(msg.clone().into()));
                    return;
                }
            };
            let new_wd = match protect_secret(&wd_plain, target_mode, mp_opt) {
                Ok(v) => v,
                Err(e) => {
                    let msg = format!("Ошибка шифрования WebDAV: {e}");
                    st.for_each_store(|s| s.set_secret_status(msg.clone().into()));
                    return;
                }
            };
            let new_pin = if pin_plain.is_empty() {
                String::new()
            } else {
                protect_secret(&pin_plain, target_mode, mp_opt).unwrap_or_default()
            };

            if let Ok(mut guard) = st.master_password.lock() {
                *guard = if target_mode == SecretMode::MasterPassword {
                    Some(mp_clean)
                } else {
                    None
                };
            }
            if let Ok(mut s) = st.settings.lock() {
                s.secret_mode = target_mode.as_str().to_string();
                s.ras_password_obf = new_ras;
                s.webdav_pass_obf = new_wd;
                s.sim_pin_obf = new_pin;
            }
            let save_res = st.save_settings_now();
            st.apply_settings_all();
            let note = match save_res {
                Ok(()) => match target_mode {
                    SecretMode::Dpapi => "Секреты перешифрованы через Windows DPAPI.",
                    SecretMode::MasterPassword => {
                        "Секреты перешифрованы (Argon2id + ChaCha20Poly1305) и разблокированы."
                    }
                }
                .to_string(),
                Err(e) => format!("Ошибка сохранения settings.json: {e}"),
            };
            st.for_each_store(|s| s.set_settings_save_status(note.clone().into()));
        });
    }

    // 5. Windows Autostart (mutually exclusive: Disabled / HKCU\Run / Startup .lnk) + Repair
    {
        let st = state.clone();
        store.on_set_autostart_mode(move |mode| {
            st.touch_activity();
            let target = match mode.as_str() {
                "registry" => AutostartMode::RegistryRun,
                "shortcut" => AutostartMode::StartupShortcut,
                _ => AutostartMode::Disabled,
            };
            match crate::platform::apply_autostart_mode(target) {
                Ok((applied, needs_repair, detail)) => {
                    let mode_s = match applied {
                        AutostartMode::Disabled => "disabled",
                        AutostartMode::RegistryRun => "registry",
                        AutostartMode::StartupShortcut => "shortcut",
                    };
                    st.for_each_store(|s| {
                        s.set_autostart_mode(mode_s.into());
                        s.set_autostart_needs_repair(needs_repair);
                        s.set_autostart_status(detail.clone().into());
                        s.set_settings_save_status(detail.clone().into());
                    });
                }
                Err(e) => {
                    let err_s = format!("Ошибка настройки автозапуска: {e}");
                    st.for_each_store(|s| s.set_autostart_status(err_s.clone().into()));
                }
            }
        });
    }

    {
        let st = state.clone();
        store.on_repair_autostart(move || {
            st.touch_activity();
            let (cur_mode, _, _) = crate::platform::inspect_autostart_status();
            let target = if cur_mode == AutostartMode::Disabled {
                AutostartMode::StartupShortcut
            } else {
                cur_mode
            };
            match crate::platform::apply_autostart_mode(target) {
                Ok((applied, needs_repair, detail)) => {
                    let mode_s = match applied {
                        AutostartMode::Disabled => "disabled",
                        AutostartMode::RegistryRun => "registry",
                        AutostartMode::StartupShortcut => "shortcut",
                    };
                    let msg = format!("Путь автозапуска обновлён: {detail}");
                    st.for_each_store(|s| {
                        s.set_autostart_mode(mode_s.into());
                        s.set_autostart_needs_repair(needs_repair);
                        s.set_autostart_status(msg.clone().into());
                    });
                }
                Err(e) => {
                    let msg = format!("Ошибка починки автозапуска: {e}");
                    st.for_each_store(|s| s.set_autostart_status(msg.clone().into()));
                }
            }
        });
    }

    // 6. Manual GitHub Releases Update Check (OFF by default; never downloads executables)
    {
        let st = state.clone();
        store.on_toggle_check_updates(move |enabled| {
            st.touch_activity();
            if let Ok(mut s) = st.settings.lock() {
                s.check_updates_enabled = enabled;
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_check_github_updates(move |repo| {
            st.touch_activity();
            let repo_clean = if repo.trim().is_empty() {
                DEFAULT_GITHUB_REPO.to_string()
            } else {
                repo.trim().to_string()
            };
            if let Ok(mut s) = st.settings.lock() {
                s.github_repo = repo_clean.clone();
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| {
                s.set_update_status("Проверка релизов GitHub...".into());
                s.set_update_url("".into());
            });

            let st_bg = st.clone();
            st.spawn_async(async move {
                let current = env!("CARGO_PKG_VERSION");
                let (status, url) = match check_github_release(&repo_clean, current).await {
                    Ok(res) if res.has_update => (
                        format!(
                            "Доступна новая версия v{} (у вас v{}). Скачайте .exe вручную на GitHub:",
                            res.latest_version, res.current_version
                        ),
                        res.release_url,
                    ),
                    Ok(res) => (
                        format!(
                            "Установлена актуальная версия v{} (последний релиз: v{}).",
                            res.current_version, res.latest_version
                        ),
                        res.release_url,
                    ),
                    Err(e) => (format!("Не удалось проверить обновления: {e}"), String::new()),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    st_bg.for_each_store(|s| {
                        s.set_update_status(status.clone().into());
                        s.set_update_url(url.clone().into());
                    });
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_copy_update_url(move |url| {
            st.touch_activity();
            if url.trim().is_empty() {
                return;
            }
            let msg = match crate::platform::copy_to_clipboard(url.as_str()) {
                Ok(()) => format!("Ссылка скопирована в буфер обмена: {url}"),
                Err(e) => format!("Ошибка копирования ссылки: {e}"),
            };
            st.for_each_store(|s| s.set_update_status(msg.clone().into()));
        });
    }

    // 7. WebDAV 3-way SQLite DB Conflict Resolution
    {
        let st = state.clone();
        store.on_resolve_webdav_db_conflict(move |choice| {
            st.touch_activity();
            let parsed = match choice.as_str() {
                "local" => DbConflictChoice::KeepLocal,
                "cloud" => DbConflictChoice::UseCloud,
                _ => DbConflictChoice::KeepBoth,
            };
            let local_s = match st.settings.lock() {
                Ok(s) => s.clone(),
                Err(_) => return,
            };
            let cfg = WebDavConfig {
                base_url: local_s.webdav_url.clone(),
                remote_dir: local_s.webdav_remote_dir.clone(),
                username: local_s.webdav_user.clone(),
                app_password: st.unprotect_setting_secret(&local_s.webdav_pass_obf),
            };
            st.for_each_store(|s| s.set_webdav_status("Применение решения конфликта БД...".into()));
            let st_bg = st.clone();
            st.spawn_async(async move {
                let client = WebDavClient::new(cfg);
                let (msg, resolved) = match client
                    .resolve_db_conflict(&st_bg.storage, &st_bg.db, parsed)
                    .await
                {
                    Ok(ok) => {
                        st_bg.db.log_operation("WebDAV", "Конфликт БД", &ok);
                        (ok, true)
                    }
                    Err(e) => {
                        st_bg.db.log_system("ERR", "WebDAV", &e.to_string());
                        (format!("Ошибка разрешения конфликта БД: {e}"), false)
                    }
                };
                let _ = slint::invoke_from_event_loop(move || {
                    st_bg.set_webdav_status_all(if resolved { "ok" } else { "error" }, &msg);
                    if resolved {
                        st_bg.for_each_store(|s| s.set_webdav_db_conflict(false));
                    }
                });
            });
        });
    }

    // 8. 3-Mode Desktop Sidebar, Mobile Bottom Bar, Mobile StatusBar Position
    {
        let st = state.clone();
        store.on_set_sidebar_mode(move |mode| {
            st.touch_activity();
            let norm = match mode.as_str() {
                "icons" | "hidden" => mode.as_str(),
                _ => "expanded",
            };
            if let Ok(mut s) = st.settings.lock() {
                s.sidebar_mode = norm.to_string();
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_set_mobile_bottom_bar(move |enabled| {
            st.touch_activity();
            if let Ok(mut s) = st.settings.lock() {
                s.mobile_bottom_bar = enabled;
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_set_mobile_status_bar_pos(move |pos| {
            st.touch_activity();
            let norm = match pos.as_str() {
                "top" | "hidden" => pos.as_str(),
                _ => "bottom",
            };
            if let Ok(mut s) = st.settings.lock() {
                s.mobile_status_bar_pos = norm.to_string();
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    // 9. Scheduled Full Backups & Manual Backup Trigger
    {
        let st = state.clone();
        store.on_save_backup_schedule(move |enabled, hours_str, upload_wd| {
            st.touch_activity();
            let hours = hours_str.trim().parse::<u32>().unwrap_or(24).clamp(1, 720);
            if let Ok(mut s) = st.settings.lock() {
                s.scheduled_backup_enabled = enabled;
                s.scheduled_backup_interval_hours = hours;
                s.scheduled_backup_upload_webdav = upload_wd;
            }
            let res = st.save_settings_now();
            st.apply_settings_all();
            let msg = match res {
                Ok(()) => format!(
                    "Расписание бэкапов сохранено ({}, каждые {hours} ч)",
                    if enabled { "вкл" } else { "выкл" }
                ),
                Err(e) => format!("Ошибка сохранения: {e}"),
            };
            st.for_each_store(|s| s.set_scheduled_backup_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_run_backup_now(move || {
            st.touch_activity();
            st.trigger_scheduled_backup(true);
        });
    }

    // 10. Auto-offload SMS on attach & Safe SIM PIN auto-unlock
    {
        let st = state.clone();
        store.on_set_auto_sync_sms_on_attach(move |enabled| {
            st.touch_activity();
            if let Ok(mut s) = st.settings.lock() { s.auto_sync_sms_on_attach = enabled; }
            let _ = st.save_settings_now();
            st.apply_settings_all();
            let note = if enabled { "Автовыгрузка SMS в SQLite при подключении включена" } else { "Автовыгрузка SMS при подключении отключена" };
            st.for_each_store(|s| s.set_settings_save_status(note.into()));
        });
    }

    {
        let st = state.clone();
        store.on_save_sim_pin_settings(move |enabled, pin_plain| {
            st.touch_activity();
            let pin = pin_plain.trim().to_string();
            if !pin.is_empty() && (!(4..=8).contains(&pin.len()) || !pin.chars().all(|c| c.is_ascii_digit())) {
                st.for_each_store(|s| s.set_settings_save_status("PIN SIM должен содержать 4–8 цифр (или оставьте пустым)".into()));
                return;
            }
            let enc = if pin.is_empty() { String::new() } else { st.protect_setting_secret(&pin).unwrap_or_default() };
            if let Ok(mut s) = st.settings.lock() { s.auto_unlock_sim_pin = enabled; s.sim_pin_obf = enc; }
            if let Ok(mut guard) = st.pin_attempted_keys.lock() { guard.clear(); }
            let res = st.save_settings_now();
            st.apply_settings_all();
            let msg = match res {
                Ok(()) => format!("Авто-PIN SIM: {}", if enabled && !pin.is_empty() { "включён (1 попытка за сессию)" } else if enabled { "вкл, но PIN пуст" } else { "выключен" }),
                Err(e) => format!("Ошибка сохранения PIN: {e}"),
            };
            st.for_each_store(|s| s.set_settings_save_status(msg.clone().into()));
        });
    }
}
