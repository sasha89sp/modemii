use crate::app_state::{merge_builder_with_defaults, AppRuntime};
use crate::core::events::ModemEvent;
use crate::core::storage::BuilderPresetConfig;
use crate::core::voice_service::VoiceService;
use crate::core::webdav::{SyncMode, WebDavClient, WebDavConfig};
use crate::AppStore;
use chrono::Local;

pub fn wire_system_and_builder(store: &AppStore<'_>, state: &AppRuntime) {
    // ---- 9. Profiler Toggle, Embedded Log Filter, Clipboard & .txt Diagnostic Report ----
    {
        let st = state.clone();
        store.on_toggle_profiler(move |enabled| {
            st.touch_activity();
            st.profiler.set_enabled(enabled);
            if let Ok(mut s) = st.settings.lock() {
                s.profiler_enabled = enabled;
            }
            let _ = st.save_settings_now();
            st.for_each_store(|s| s.set_profiler_enabled(enabled));
        });
    }

    {
        let st = state.clone();
        store.on_export_profiler_report(move || {
            st.touch_activity();
            let (m, ports) = collect_metrics_and_ports(&st);
            let msg = match st
                .profiler
                .write_diagnostic_report(&st.storage.exports_dir(), &m, &ports)
            {
                Ok(p) => format!("Отчёт сохранён: {}", p.display()),
                Err(e) => format!("Ошибка отчёта: {e}"),
            };
            st.for_each_store(|s| s.set_prof_report_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_copy_profiler_report(move || {
            st.touch_activity();
            let (m, ports) = collect_metrics_and_ports(&st);
            let report = st.profiler.build_diagnostic_report(&m, &ports);
            let msg = match crate::platform::copy_to_clipboard(&report) {
                Ok(()) => "Диагностический отчёт скопирован в буфер обмена Windows".into(),
                Err(e) => format!("Ошибка буфера обмена: {e}"),
            };
            st.for_each_store(|s| s.set_prof_report_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_filter_profiler_log(move |lvl| {
            st.touch_activity();
            let l = lvl.to_string();
            let txt = st.format_system_log(&l);
            st.for_each_store(|s| {
                s.set_prof_log_filter(l.clone().into());
                s.set_syslog_output(txt.clone().into());
            });
        });
    }

    {
        let st = state.clone();
        store.on_collect_about_diagnostics(move || {
            st.touch_activity();
            #[cfg(target_os = "windows")]
            let m = crate::platform::windows::metrics::read_windows_process_metrics();
            #[cfg(not(target_os = "windows"))]
            let m = crate::platform::ProcessMetrics::default();

            let ports = st
                .modems
                .lock()
                .map(|list| {
                    if list.is_empty() {
                        "Подключённых модемов нет".into()
                    } else {
                        list.iter()
                            .map(|x| {
                                format!(
                                    "{} — AT:{} Voice:{} RAS:{} (IMEI: {}, IMSI: {}, FW: {}, Lock: {}, CVoice: {})",
                                    x.label,
                                    x.port_at,
                                    x.port_audio.as_deref().unwrap_or("—"),
                                    x.port_ras.as_deref().unwrap_or("—"),
                                    x.imei,
                                    x.imsi,
                                    x.firmware,
                                    x.cardlock,
                                    x.cvoice_status
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                })
                .unwrap_or_default();

            let msg = match st
                .profiler
                .write_diagnostic_report(&st.storage.exports_dir(), &m, &ports)
            {
                Ok(p) => {
                    st.db.log_system(
                        "DIAG",
                        "APP",
                        &format!("Собрана сводная диагностика: {}", p.display()),
                    );
                    format!("Диагностика собрана: {}", p.display())
                }
                Err(e) => format!("Ошибка сбора диагностики: {e}"),
            };
            st.for_each_store(|s| {
                s.set_settings_save_status(msg.clone().into());
                s.set_prof_report_status(msg.clone().into());
            });
            st.refresh_debug_all();
        });
    }

    // ---- 10. WebDAV (Async tokio: Test / Upload / Download / Smart Sync / Save) ----
    {
        let st = state.clone();
        store.on_save_webdav_config(move |url, dir, user, pass, inc_db, auto_sync| {
            st.touch_activity();
            let protected_pass = match st.protect_setting_secret(pass.as_str()) {
                Ok(p) => p,
                Err(e) => {
                    let msg = format!("Ошибка шифрования пароля WebDAV: {e}");
                    st.for_each_store(|s| s.set_webdav_status(msg.clone().into()));
                    return;
                }
            };
            if let Ok(mut s) = st.settings.lock() {
                s.webdav_url = url.to_string();
                s.webdav_remote_dir = dir.to_string();
                s.webdav_user = user.to_string();
                s.webdav_pass_obf = protected_pass;
                s.webdav_include_db = inc_db;
                s.webdav_auto_sync = auto_sync;
            }
            let ok = st.save_settings_now().is_ok();
            let msg = if ok {
                "Настройки WebDAV сохранены в settings.json (пароль зашифрован)"
            } else {
                "Ошибка сохранения settings.json"
            };
            st.for_each_store(|s| s.set_webdav_status(msg.into()));
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_test_webdav(move |url, dir, user, pass| {
            st.touch_activity();
            let cfg = WebDavConfig {
                base_url: url.to_string(),
                remote_dir: dir.to_string(),
                username: user.to_string(),
                app_password: pass.to_string(),
            };
            st.for_each_store(|s| s.set_webdav_status("Проверка WebDAV...".into()));
            let st_bg = st.clone();
            st.rt.spawn(async move {
                let client = WebDavClient::new(cfg);
                let msg = match client.test_connection().await {
                    Ok(true) => "Соединение WebDAV успешно (OK)".into(),
                    Ok(false) => {
                        "WebDAV ответил отказом (проверьте логин/пароль приложения)".into()
                    }
                    Err(e) => format!("Ошибка WebDAV: {e}"),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    st_bg.for_each_store(|s| s.set_webdav_status(msg.clone().into()));
                });
            });
        });
    }

    {
        let st = state.clone();
        store.on_upload_webdav(move |u, d, usr, pw, inc| {
            st.touch_activity();
            spawn_webdav_sync(
                st.clone(),
                SyncMode::Upload,
                u.into(),
                d.into(),
                usr.into(),
                pw.into(),
                inc,
            );
        });
    }
    {
        let st = state.clone();
        store.on_download_webdav(move |u, d, usr, pw, inc| {
            st.touch_activity();
            spawn_webdav_sync(
                st.clone(),
                SyncMode::Download,
                u.into(),
                d.into(),
                usr.into(),
                pw.into(),
                inc,
            );
        });
    }
    {
        let st = state.clone();
        store.on_smart_sync_webdav(move |u, d, usr, pw, inc| {
            st.touch_activity();
            spawn_webdav_sync(
                st.clone(),
                SyncMode::Smart,
                u.into(),
                d.into(),
                usr.into(),
                pw.into(),
                inc,
            );
        });
    }

    // ---- 11. Settings Persistence + Theme Sync + Audio/Power + Popup Tests ----
    {
        let st = state.clone();
        store.on_save_all_settings(move |dt, mt, ac, br, pp, ss, sp, ds, cr| {
            st.touch_activity();
            if let Ok(mut s) = st.settings.lock() {
                s.dark_theme = dt;
                if s.theme_mode != "system" {
                    s.theme_mode = if dt { "dark".into() } else { "light".into() };
                }
                s.minimize_to_tray = mt;
                s.auto_connect = ac;
                s.baud_rate = br.trim().parse::<u32>().unwrap_or(115200).clamp(9600, 921600);
                s.preferred_at_port = pp.trim().to_string();
                s.sms_sound_enabled = ss;
                s.sms_popup_enabled = sp;
                s.delete_sms_from_modem = ds;
                s.call_ringtone_enabled = cr;
            }
            let res = st.save_settings_now();
            let eff_dark = st.effective_dark_theme();
            st.set_all_dark_theme(eff_dark);
            st.apply_settings_all();
            let msg = match res {
                Ok(()) => "Настройки сохранены в UserData/settings.json".into(),
                Err(e) => format!("Ошибка сохранения: {e}"),
            };
            st.for_each_store(|s| s.set_settings_save_status(msg.clone().into()));
        });
    }

    {
        let st = state.clone();
        store.on_save_advanced_settings(move |sms_vol, call_vol, p_act, p_idle, p_tray, p_nosim| {
            st.touch_activity();
            if let Ok(mut s) = st.settings.lock() {
                s.sms_sound_volume = sms_vol.trim().parse::<u8>().unwrap_or(80).min(100);
                s.call_ringtone_volume = call_vol.trim().parse::<u8>().unwrap_or(85).min(100);
                s.poll_active_sec = p_act.trim().parse::<u64>().unwrap_or(5).clamp(2, 300);
                s.poll_idle_sec = p_idle.trim().parse::<u64>().unwrap_or(15).clamp(5, 600);
                s.poll_tray_sec = p_tray.trim().parse::<u64>().unwrap_or(30).clamp(5, 600);
                s.poll_no_sim_sec = p_nosim.trim().parse::<u64>().unwrap_or(60).clamp(10, 600);
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_cycle_sms_sound_file(move || {
            st.touch_activity();
            let mut choices = vec![String::new()];
            choices.extend(VoiceService::list_wav_files(&st.storage.sounds_dir()));
            if let Ok(mut s) = st.settings.lock() {
                let pos = choices.iter().position(|c| c == &s.sms_sound_file).unwrap_or(0);
                s.sms_sound_file = choices[(pos + 1) % choices.len()].clone();
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_cycle_call_ringtone_file(move || {
            st.touch_activity();
            let mut choices = vec![String::new()];
            choices.extend(VoiceService::list_wav_files(&st.storage.sounds_dir()));
            if let Ok(mut s) = st.settings.lock() {
                let pos = choices
                    .iter()
                    .position(|c| c == &s.call_ringtone_file)
                    .unwrap_or(0);
                s.call_ringtone_file = choices[(pos + 1) % choices.len()].clone();
            }
            let _ = st.save_settings_now();
            st.apply_settings_all();
        });
    }

    {
        let st = state.clone();
        store.on_test_sms_sound(move || {
            st.touch_activity();
            st.play_notification_sound(false, true);
        });
    }

    {
        let st = state.clone();
        store.on_test_call_ringtone(move || {
            st.touch_activity();
            st.play_notification_sound(true, true);
        });
    }

    {
        let st = state.clone();
        store.on_test_sms_popup(move || {
            st.touch_activity();
            let label = st
                .active_modem()
                .map(|m| m.label)
                .unwrap_or_else(|| "Huawei E173".into());
            st.show_popup(
                "sms",
                "Новое SMS (+CMTI)",
                "MTS",
                "Баланс: 450.00 руб. Проверка всплывающего уведомления поверх всех окон.",
                &label,
            );
        });
    }

    {
        let st = state.clone();
        store.on_test_call_popup(move || {
            st.touch_activity();
            let label = st
                .active_modem()
                .map(|m| m.label)
                .unwrap_or_else(|| "Huawei E173".into());
            st.show_popup(
                "call",
                "Входящий звонок (+CLIP)",
                "+7 (918) 555-01-92",
                "Нажмите «Принять» для запуска аудиомоста 8 кГц PCM или «Сбросить».",
                &label,
            );
        });
    }

    // ---- 12. Dynamic Workspace Builder (Presets + 3-Column Grid Packing) ----
    {
        let st = state.clone();
        store.on_select_builder_preset(move |name| {
            st.touch_activity();
            let found = st.settings.lock().ok().and_then(|s| {
                s.builder_presets
                    .iter()
                    .find(|p| p.name == name.as_str())
                    .map(|p| p.modules.clone())
            });
            if let Some(mods) = found {
                if let Ok(mut items) = st.builder_items.lock() {
                    *items = merge_builder_with_defaults(&mods);
                }
                if let Ok(mut p) = st.builder_active_preset.lock() {
                    *p = name.to_string();
                }
                let msg = format!("Загружен пресет «{name}»");
                st.for_each_store(|s| s.set_builder_status(msg.clone().into()));
                st.refresh_builder_all();
            }
        });
    }

    {
        let st = state.clone();
        store.on_save_builder_preset(move |name| {
            st.touch_activity();
            let preset_name = if name.trim().is_empty() {
                format!("Пресет {}", Local::now().format("%H:%M"))
            } else {
                name.trim().to_string()
            };
            let current = st.builder_items.lock().map(|g| g.clone()).unwrap_or_default();
            if let Ok(mut s) = st.settings.lock() {
                if let Some(existing) = s.builder_presets.iter_mut().find(|p| p.name == preset_name)
                {
                    existing.modules = current;
                } else {
                    s.builder_presets.push(BuilderPresetConfig {
                        name: preset_name.clone(),
                        modules: current,
                    });
                }
            }
            if let Ok(mut p) = st.builder_active_preset.lock() {
                *p = preset_name.clone();
            }
            let _ = st.save_settings_now();
            let msg = format!("Пресет «{preset_name}» сохранён в settings.json");
            st.for_each_store(|s| s.set_builder_status(msg.clone().into()));
            st.apply_settings_all();
            st.refresh_builder_all();
        });
    }

    {
        let st = state.clone();
        store.on_toggle_builder_item(move |idx| {
            st.touch_activity();
            if let Ok(mut items) = st.builder_items.lock() {
                if let Some(it) = items.get_mut(idx as usize) {
                    it.enabled = !it.enabled;
                }
            }
            st.refresh_builder_all();
        });
    }

    {
        let st = state.clone();
        store.on_cycle_builder_span(move |idx| {
            st.touch_activity();
            if let Ok(mut items) = st.builder_items.lock() {
                if let Some(it) = items.get_mut(idx as usize) {
                    it.span = match it.span {
                        1 => 2,
                        2 => 3,
                        _ => 1,
                    };
                }
            }
            st.refresh_builder_all();
        });
    }

    {
        let st = state.clone();
        store.on_move_builder_item(move |idx, delta| {
            st.touch_activity();
            if let Ok(mut items) = st.builder_items.lock() {
                let i = idx as isize;
                let target = i + delta as isize;
                if i >= 0
                    && target >= 0
                    && (i as usize) < items.len()
                    && (target as usize) < items.len()
                {
                    items.swap(i as usize, target as usize);
                }
            }
            st.refresh_builder_all();
        });
    }
}

fn collect_metrics_and_ports(st: &AppRuntime) -> (crate::platform::ProcessMetrics, String) {
    #[cfg(target_os = "windows")]
    let m = crate::platform::windows::metrics::read_windows_process_metrics();
    #[cfg(not(target_os = "windows"))]
    let m = crate::platform::ProcessMetrics::default();

    let ports = st
        .modems
        .lock()
        .map(|list| {
            if list.is_empty() {
                "Подключённых модемов нет".into()
            } else {
                list.iter()
                    .map(|x| format!("{} — {} ({})", x.label, x.port_at, x.imei))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        })
        .unwrap_or_default();
    (m, ports)
}

fn spawn_webdav_sync(
    st: AppRuntime,
    mode: SyncMode,
    url: String,
    dir: String,
    user: String,
    pass: String,
    inc_db: bool,
) {
    st.for_each_store(|s| {
        s.set_webdav_status("Синхронизация WebDAV (lock + VACUUM INTO)...".into());
        s.set_webdav_db_conflict(false);
    });
    let local_s = st
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let cfg = WebDavConfig {
        base_url: url,
        remote_dir: dir,
        username: user,
        app_password: pass,
    };
    let st_bg = st.clone();
    st.rt.spawn(async move {
        let client = WebDavClient::new(cfg);
        let (msg, merged_opt, has_conflict) = match client
            .sync_bundle_safe(&st_bg.storage, &st_bg.db, &local_s, inc_db, mode)
            .await
        {
            Ok(outcome) => {
                st_bg.db.log_operation("WebDAV", "Синхронизация", &outcome.message);
                (
                    outcome.message,
                    outcome.merged_settings,
                    outcome.db_conflict_detected,
                )
            }
            Err(e) => {
                st_bg.db.log_system("ERR", "WebDAV", &e.to_string());
                (format!("Ошибка WebDAV: {e}"), None, false)
            }
        };
        st_bg.event_bus.publish(ModemEvent::WebDavSynced {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            status: msg.clone(),
        });
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(merged) = merged_opt {
                if let Ok(mut guard) = st_bg.settings.lock() {
                    *guard = merged;
                }
                let eff_dark = st_bg.effective_dark_theme();
                st_bg.set_all_dark_theme(eff_dark);
                st_bg.apply_settings_all();
                st_bg.refresh_scenarios_all();
                st_bg.refresh_builder_all();
            }
            st_bg.for_each_store(|s| {
                s.set_webdav_status(msg.clone().into());
                s.set_webdav_db_conflict(has_conflict);
            });
        });
    });
}
